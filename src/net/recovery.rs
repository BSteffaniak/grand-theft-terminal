use super::*;
use crate::{places, transit};

// Peers sample different ticks. Compare each against the same Ridge departure
// and off-centre cabin position, not the other peer's stale world coordinates.
fn check_run(view: &Game) {
    assert_eq!(view.players.len(), 2);
    let rider = &view.players[0];
    assert_eq!(rider.train, Some(0));
    assert_eq!(
        transit::ridge_event(view.tick, rider.train.unwrap()),
        transit::ridge_event(0, 0)
    );
    let expected = transit::passenger(view.tick, 0, 3., 0.5);
    assert!(
        rider.pos.dist(expected).hypot(rider.pos.y - expected.y) < 0.03,
        "tick {}: {:?} vs {expected:?}",
        view.tick,
        rider.pos
    );
}

fn check_payout(view: &Game) {
    assert_eq!(view.changes[places::STALL], 0);
    let worker = &view.players[1];
    assert_eq!((worker.cash, worker.score), (350 + 260 + 14, 1));
}

fn observe(
    remote: &mut client::Remote,
    after: u64,
    rounds: usize,
    ready: impl Fn(&Game) -> bool,
) -> io::Result<Game> {
    let deadline = Instant::now() + TIMEOUT;
    let mut last = after;
    let mut seen = 0;
    loop {
        if Instant::now() >= deadline {
            return Err(io::Error::other(format!(
                "only {seen}/{rounds} observations after tick {after}, last {last}"
            )));
        }
        if let Some(view) = remote.step(vec![Input::default()])?
            && view.tick > last
        {
            check_run(&view);
            last = view.tick;
            if seen > 0 || ready(&view) {
                assert!(ready(&view), "state regressed at tick {last}");
                seen += 1;
                if seen == rounds {
                    return Ok(view);
                }
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn impaired_ridge_late_join_reconnect_and_restart() -> io::Result<()> {
    let root = env::temp_dir().join(format!(
        "gtt-ridge-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root)?;
    let rider_id = client::identity(&root.join("rider.id"))?;
    let worker_id = client::identity(&root.join("worker.id"))?;
    server_config(&root)?;
    let pin = fs::read(root.join("server.der"))?;
    let mut game = crate::fresh(0);
    for id in [rider_id, worker_id] {
        assign(&mut game, &digest(&id), 1, 2).unwrap();
    }
    // Approach the observer's market stop inside its live subscription.
    game.tick = transit::LEG * 7 / 10;
    game.players[0].train = Some(0);
    game.players[0].pos = transit::passenger(game.tick, 0, 3., 0.5);
    let worker = &mut game.players[1];
    worker.pos = places::market_roof();
    worker.goal = Some(worker.pos);
    worker.job = "Raise stall".into();
    worker.job_start = game.tick - 90;
    let mut yaw = game.players[0].yaw;

    for restart in [false, true] {
        let start = game.tick;
        let listener = HostListener::bind("127.0.0.1:0", &root)?;
        let addr = listener.socket.local_addr()?.to_string();
        let dir = root.clone();
        let host = thread::spawn(move || run(listener, &dir, game, "test".into(), 2));
        let result = std::panic::catch_unwind(|| -> io::Result<u64> {
            let join = |id, seat: usize| {
                let (remote, view, seats) =
                    client::Remote::join_impaired(&addr, 1, "test".into(), pin.clone(), id)?;
                assert_eq!(seats, [seat]);
                check_run(&view);
                Ok::<_, io::Error>((remote, view))
            };
            let (mut rider, first) = join(rider_id, 0)?;
            assert!(first.tick > start);
            assert!((first.players[0].yaw - yaw).abs() < 1e-5);
            let moving = observe(&mut rider, first.tick, 2, |_| true)?;
            assert!(moving.players[0].pos.dist(first.players[0].pos) > 0.1);
            let (mut observer, late) = join(worker_id, 1)?;
            assert!(late.tick > moving.tick);
            if restart {
                check_payout(&late);
                assert_eq!(first.changes[places::STALL], 0);
            } else {
                assert!(!late.changes.contains_key(places::STALL));
                observer.step(vec![Input {
                    action: 'f',
                    ..Default::default()
                }])?;
            }
            // Only the other socket can confirm this isn't camera prediction.
            rider.step(vec![Input {
                look_yaw: 0.375,
                ..Default::default()
            }])?;
            let confirmed = observe(&mut observer, late.tick, 5, |v| {
                // The roof also pays its independent three-second shift.
                v.players[1].cash == 624
                    && v.changes.contains_key(places::STALL)
                    && (v.players[0].yaw - (yaw + 0.375)).abs() < 1e-5
            })?;
            check_payout(&confirmed);
            let shared = observe(&mut rider, confirmed.tick, 2, |v| {
                v.changes.contains_key(places::STALL)
            })?;
            assert_eq!(
                shared.changes[places::STALL],
                confirmed.changes[places::STALL]
            );
            assert_eq!(shared.players[1].cash, 0);
            if restart {
                return Ok(shared.tick);
            }
            check_payout(&crate::store::load(&root)?.unwrap());
            drop(rider);
            let away = observe(&mut observer, shared.tick, 2, |_| true)?;
            assert!(away.players[0].pos.dist(shared.players[0].pos) > 0.1);
            let (mut back, recovered) = join(rider_id, 0)?;
            assert!(recovered.tick > away.tick);
            assert_eq!(recovered.changes[places::STALL], 0);
            assert!((recovered.players[0].yaw - (yaw + 0.375)).abs() < 1e-5);
            Ok(observe(&mut back, recovered.tick, 5, |v| {
                v.changes.get(places::STALL) == Some(&0)
            })?
            .tick)
        });
        fs::write(root.join("STOP"), [])?;
        host.join().unwrap()?;
        let last = result.unwrap_or_else(|err| std::panic::resume_unwind(err))?;
        game = crate::store::load(&root)?.unwrap();
        assert!(game.tick >= last);
        check_run(&game);
        check_payout(&game);
        yaw += 0.375;
        assert!((game.players[0].yaw - yaw).abs() < 1e-5);
    }
    fs::remove_dir_all(root)
}

#[test]
fn split_and_remote_reunite_on_moving_ridge_after_restore() -> io::Result<()> {
    use crate::store;

    let root = env::temp_dir().join(format!("gtt-ridge-split-{}", std::process::id()));
    fs::create_dir(&root)?;
    let household = client::identity(&root.join("split.id"))?;
    let solo = client::identity(&root.join("solo.id"))?;
    let mut game = crate::fresh(0);
    assert_eq!(
        assign(&mut game, &digest(&household), 2, 3),
        Some(vec![0, 1])
    );
    assert_eq!(assign(&mut game, &digest(&solo), 1, 3), Some(vec![2]));
    game.tick = transit::LEG / 2;
    let offsets = [(-4., 0.5), (1., -0.75), (5., 0.25)];
    let balances = [311, 422, 533];
    for (i, p) in game.players.iter_mut().enumerate() {
        p.train = Some(0);
        p.pos = transit::passenger(game.tick, 0, offsets[i].0, offsets[i].1);
        p.cash = balances[i];
    }
    let check = |g: &Game, seats: &[usize]| {
        assert_eq!(g.players.len(), 3);
        assert_eq!(transit::ridge_event(g.tick, 0), transit::ridge_event(0, 0));
        assert!(g.changes.keys().all(|k| !k.starts_with(PREFIX)));
        for (i, p) in g.players.iter().enumerate() {
            assert_eq!(p.train, Some(0));
            let expected = transit::passenger(g.tick, 0, offsets[i].0, offsets[i].1);
            assert!(
                p.pos.dist(expected).hypot(p.pos.y - expected.y) < 0.03,
                "seat {i} at tick {}: {:?} vs {expected:?}",
                g.tick,
                p.pos
            );
            assert_eq!(p.cash, if seats.contains(&i) { balances[i] } else { 0 });
        }
    };
    let mut yaw = [game.players[0].yaw; 3];
    let matches_yaw = |g: &Game, angles: [f32; 3]| {
        g.players
            .iter()
            .zip(angles)
            .all(|(p, a)| (p.yaw - a).abs() < 1e-5)
    };
    let restored = root.join("restored");
    for dir in [&root, &restored] {
        let start = game.tick;
        let listener = HostListener::bind("127.0.0.1:0", dir)?;
        let pin = fs::read(dir.join("server.der"))?;
        let addr = listener.socket.local_addr()?.to_string();
        let path = dir.clone();
        let host = thread::spawn(move || run(listener, &path, game, "test".into(), 3));
        let target = [yaw[0] + 0.25, yaw[1] - 0.5, yaw[2] + 0.125];
        let result = std::panic::catch_unwind(|| -> io::Result<u64> {
            let join = |id, expected: &[usize], angles| {
                let (peer, view, seats) =
                    client::Remote::join(&addr, expected.len(), "test".into(), pin.clone(), id)?;
                assert_eq!(seats, expected);
                check(&view, expected);
                assert!(view.tick > start && matches_yaw(&view, angles));
                Ok::<_, io::Error>((peer, view))
            };
            // Reverse admission after restore: ownership must not follow join order.
            let split = || join(household, &[0, 1], yaw);
            let single = || join(solo, &[2], yaw);
            let ((mut pair, local), (mut other, remote)) = if dir == &root {
                (split()?, single()?)
            } else {
                let first = single()?;
                (split()?, first)
            };
            let turn = |look_yaw| Input {
                look_yaw,
                ..Default::default()
            };
            pair.step(vec![turn(0.25), turn(-0.5)])?;
            other.step(vec![turn(0.125)])?;
            // Each socket must witness the other's turns, not just local prediction.
            let deadline = Instant::now() + TIMEOUT;
            let mut confirmed = [None; 2];
            loop {
                assert!(Instant::now() < deadline, "confirmed ticks: {confirmed:?}");
                for (index, peer, seats) in [(0, &mut pair, &[0, 1][..]), (1, &mut other, &[2][..])]
                {
                    if let Some(view) = peer.step(vec![Input::default(); seats.len()])? {
                        check(&view, seats);
                        if view.tick > local.tick.max(remote.tick)
                            && matches_yaw(&view, target)
                            && view.players[0].pos.dist(local.players[0].pos) > 0.1
                        {
                            confirmed[index] = Some(view.tick);
                        }
                    }
                }
                if let [Some(a), Some(b)] = confirmed {
                    drop(pair);
                    let (_back, reunited) = join(household, &[0, 1], target)?;
                    assert!(reunited.tick > a.max(b));
                    return Ok(reunited.tick);
                }
                thread::sleep(Duration::from_millis(10));
            }
        });
        fs::write(dir.join("STOP"), [])?;
        host.join().unwrap()?;
        let last = result.unwrap_or_else(|e| std::panic::resume_unwind(e))?;
        if dir == &root {
            let slot = root.join("ridge.gtt");
            store::backup(dir, &slot)?;
            store::restore(&restored, &slot)?;
            game = store::load(&restored)?.unwrap();
        } else {
            game = store::load(dir)?.unwrap();
        }
        yaw = target;
        assert!(game.tick >= last && matches_yaw(&game, yaw));
    }
    fs::remove_dir_all(root)
}

#[test]
fn empty_host_live_reconnect() -> io::Result<()> {
    for pause in [true, false] {
        let root = env::temp_dir().join(format!("gtt-empty-{}-{pause}", std::process::id()));
        fs::create_dir(&root)?;
        let listener = HostListener::bind("127.0.0.1:0", &root)?;
        let cert = fs::read(root.join("server.der"))?;
        let addr = listener.socket.local_addr()?.to_string();
        let dir = root.clone();
        let game = crate::fresh(0);
        let host = thread::spawn(move || {
            host_loop(
                listener,
                &dir,
                game,
                "test".into(),
                1,
                HostOptions {
                    pause_when_empty: pause,
                    ..Default::default()
                },
                None,
            )
        });
        let result = std::panic::catch_unwind(|| -> io::Result<()> {
            let join = || client::Remote::join(&addr, 1, "test".into(), cert.clone(), [42; 32]);
            thread::sleep(TICK * 6);
            let (mut remote, first, seats) = join()?;
            assert_eq!(seats, [0]);
            if pause {
                assert_eq!(first.tick, 1);
            }
            let deadline = Instant::now() + TIMEOUT;
            let last = loop {
                if let Some(view) = remote.step(vec![Input::default()])?
                    && view.tick > first.tick
                {
                    break view.tick;
                }
                assert!(Instant::now() < deadline);
                thread::sleep(TICK);
            };
            drop(remote);
            // Admission saved the first tick. Wait for the distinct checkpoint
            // taken after the worker has actually observed the disconnect.
            let mut frozen = last;
            if pause {
                let deadline = Instant::now() + TIMEOUT;
                loop {
                    frozen = crate::store::load(&root)?.unwrap().tick;
                    if frozen >= last {
                        break;
                    }
                    assert!(Instant::now() < deadline);
                    thread::sleep(TICK);
                }
            }
            thread::sleep(TICK * 12);
            let (again, resumed, mapping) = join()?;
            assert_eq!(mapping, seats);
            assert_eq!(resumed.players[0].cash, first.players[0].cash);
            if pause {
                assert_eq!(resumed.tick, frozen + 1);
            } else {
                assert!(resumed.tick > last + 1);
            }
            drop(again);
            thread::sleep(TICK * 4);
            Ok(())
        });
        fs::write(root.join("STOP"), [])?;
        host.join().unwrap()?;
        assert!(!root.join("STOP").exists());
        assert_eq!(crate::store::load(&root)?.unwrap().players.len(), 1);
        fs::remove_dir_all(root)?;
        result.unwrap_or_else(|e| std::panic::resume_unwind(e))?;
    }
    Ok(())
}

#[test]
fn live_roster_ban_and_session_consent() -> io::Result<()> {
    let root = env::temp_dir().join(format!("gtt-roster-{}", std::process::id()));
    fs::create_dir(&root)?;
    server_config(&root)?;
    let pin = fs::read(root.join("server.der"))?;
    let mut game = crate::fresh(0);
    game.pvp = true;
    let id = [17; 32];
    assign(&mut game, &digest(&id), 2, 4).unwrap();
    game.players[0].job = "Duel".into();
    game.players[1].job = "Park sprint".into();
    let listener = HostListener::bind("127.0.0.1:0", &root)?;
    let addr = listener.socket.local_addr()?.to_string();
    let dir = root.clone();
    let host = thread::spawn(move || {
        host_loop(
            listener,
            &dir,
            game,
            "test".into(),
            4,
            HostOptions {
                pause_when_empty: true,
                locked_roster: true,
            },
            None,
        )
    });
    let result = std::panic::catch_unwind(|| -> io::Result<()> {
        let join = |key| client::Remote::join(&addr, 2, "test".into(), pin.clone(), key);
        assert!(join([18; 32]).is_err());
        let (mut split, first, seats) = join(id)?;
        assert_eq!(seats, [0, 1]);
        assert!(first.pvp && first.players[0].job.is_empty());
        assert_eq!(first.players.len(), 2);
        let neutral = vec![Input::default(); 2];
        // Cold simulation ticks can outlast STALE and legitimately revoke a
        // Duel before the client sees it. Let the host catch up on neutral
        // input before sending the single opt-in.
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(view) = split.step(neutral.clone())?
                && view.tick >= first.tick + 3
            {
                assert_eq!(view.players[1].job, "Park sprint");
                break;
            }
            assert!(Instant::now() < deadline, "split session never advanced");
            thread::sleep(TICK);
        }
        let mut select = neutral.clone();
        select[1].action = 'j';
        split.step(select)?;
        loop {
            if let Some(view) = split.step(neutral.clone())?
                && view.players[1].job == "Duel"
            {
                assert!(view.players[0].job.is_empty());
                break;
            }
            assert!(Instant::now() < deadline, "second seat never opted in");
            thread::sleep(TICK);
        }
        // Superseding a still-live session must revoke consent too.
        let (mut back, view, _) = join(id)?;
        assert!(view.players[1].job.is_empty());
        fs::write(root.join("DENY.next"), "1\n")?;
        fs::rename(root.join("DENY.next"), root.join("DENY"))?;
        let deadline = Instant::now() + TIMEOUT;
        while back.step(neutral.clone()).is_ok() {
            assert!(Instant::now() < deadline, "denied split stayed connected");
            thread::sleep(TICK);
        }
        assert!(join(id).is_err());
        fs::remove_file(root.join("DENY"))?;
        let (_, view, ids) = join(id)?;
        assert_eq!(ids, seats);
        assert!(view.players.iter().all(|p| p.job.is_empty()));
        Ok(())
    });
    fs::write(root.join("STOP"), [])?;
    host.join().unwrap()?;
    result.unwrap_or_else(|e| std::panic::resume_unwind(e))?;
    fs::remove_dir_all(root)
}

#[test]
fn v9_separated_split_interest_over_tls() -> io::Result<()> {
    assert_eq!(VERSION, 9);
    let root = env::temp_dir().join(format!("gtt-interest-{}", std::process::id()));
    fs::create_dir(&root)?;
    server_config(&root)?;
    let pin = fs::read(root.join("server.der"))?;
    let mut game = crate::fresh(0);
    let household = [7; 32];
    let solo = [9; 32];
    assign(&mut game, &digest(&household), 2, 5).unwrap();
    assign(&mut game, &digest(&solo), 1, 5).unwrap();
    assign(&mut game, &digest(&[12; 32]), 2, 5).unwrap();
    game.players[1].pos = places::market_roof();
    game.players[3].pos = game.players[1].pos;
    game.players[4].pos = Pos::new(-1440., crate::world::height(-1440., 0.), 0.);
    game.players[4].msg = "not for subscribers".into();
    game.changes.insert("places:3:pin".into(), 2);
    let lights = ["light/24/27/5/0", "light/504/27/0/1", "light/-1440/0/0/1"];
    for key in lights {
        game.changes.insert(key.into(), 1);
    }
    let listener = HostListener::bind("127.0.0.1:0", &root)?;
    let addr = listener.socket.local_addr()?.to_string();
    let dir = root.clone();
    let host = thread::spawn(move || run(listener, &dir, game, "test".into(), 5));
    let result = std::panic::catch_unwind(|| -> io::Result<()> {
        let join = |n, id| client::Remote::join(&addr, n, "test".into(), pin.clone(), id);
        let (mut split, initial, seats) = join(2, household)?;
        assert_eq!(seats, [0, 1]);
        let (_other, single, _) = join(1, solo)?;
        assert_eq!(single.players[1].pos, HIDDEN);
        assert_eq!(single.players[3].pos, HIDDEN);
        assert!(!single.changes.contains_key(lights[1]));
        let check = |g: &Game| {
            assert_eq!(g.players.len(), 5);
            assert!(g.players[..4].iter().all(|p| p.pos != HIDDEN));
            assert_eq!(g.players[4].pos, HIDDEN);
            assert!(g.players[4].msg.is_empty() && g.players[3].cash == 0);
            assert!(!g.changes.contains_key("places:3:pin"));
            assert!(g.changes.contains_key(lights[0]) && g.changes.contains_key(lights[1]));
            assert!(!g.changes.contains_key(lights[2]));
            assert!(g.cars.iter().any(|c| c.pos == HIDDEN));
            assert!(g.cars.iter().any(|c| c.pos != HIDDEN));
        };
        check(&initial);
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(next) = split.step(vec![Input::default(); 2])?
                && next.tick > single.tick
            {
                check(&next);
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(TICK);
        }
        let (_, view, restored) = join(2, household)?;
        assert_eq!(restored, seats);
        check(&view);
        Ok(())
    });
    fs::write(root.join("STOP"), [])?;
    host.join().unwrap()?;
    let saved = crate::store::load(&root)?.unwrap();
    fs::remove_dir_all(root)?;
    result.unwrap_or_else(|e| std::panic::resume_unwind(e))?;
    assert!(saved.players.iter().all(|p| p.pos != HIDDEN));
    assert!(saved.cars.iter().all(|c| c.pos != HIDDEN));
    assert!(saved.changes.contains_key(lights[2]));
    Ok(())
}

#[test]
fn restored_split_delivers_ice_and_sells_iced_trays_over_tls() -> io::Result<()> {
    use crate::{jobs, store, world};
    let root = env::temp_dir().join(format!("gtt-ice-split-{}", std::process::id()));
    fs::create_dir(&root)?;
    let traders = [21; 32];
    let riders = [22; 32];
    let mut game = crate::fresh(0);
    for id in [traders, riders] {
        assign(&mut game, &digest(&id), 2, 4).unwrap();
    }
    // Prepare real contracts, then checkpoint at the two delivery points.
    game.players[0].pos = Pos::new(0., world::height(0., 0.), 0.);
    jobs::act(&mut game, 0, 'j');
    jobs::act(&mut game, 0, 'f');
    assert_eq!(game.players[0].job, "Cold drop");
    game.players[0].pos = game.players[0].goal.unwrap();
    for _ in 0..32 {
        jobs::act(&mut game, 1, 'j');
        if game.players[1].job == "Market setup" {
            break;
        }
    }
    jobs::act(&mut game, 1, 'k');
    game.players[1].pos = crate::buses::lantern();
    jobs::act(&mut game, 1, 'f');
    jobs::act(&mut game, 1, 'f');
    assert_eq!(game.players[1].job, "Cart: 2 trays");
    game.players[1].pos = places::bakery();

    // Crown A lobby and F49 hall station, on the same side of the shared bank.
    let (s, c) = (-0.20011_f32).sin_cos();
    let landing = |y| Pos::new(432. + 18.3 * c - 2.75 * s, y, -55.6 - 18.3 * s - 2.75 * c);
    game.players[2].pos = landing(0.);
    game.players[3].pos = landing(8. + 47. * 4.3);
    assert!(world::interact(&mut game, 2));
    for _ in 0..3 {
        assert!(world::select_floor(&mut game, 2));
    }
    assert!(world::interact(&mut game, 2));
    assert!(world::interact(&mut game, 3));
    assert_eq!(
        world::prompt(&game, 3).as_deref(),
        Some("Called F49 • Lift B F56 of 56")
    );
    assert!(world::select_floor(&mut game, 2));
    game.players[3].car = Some(0);
    game.players[3].pos = game.cars[0].pos;
    crate::advance(&mut game, &[]);
    let check_routes = |g: &Game| {
        let bank = "service/lift/fff00000";
        assert_eq!(g.changes[&format!("{bank}/0")], 2);
        assert_eq!(g.changes[&format!("{bank}/b/0")], 48);
        for (key, value) in game.changes.iter().filter(|(k, _)| k.starts_with(bank)) {
            assert_eq!(g.changes.get(key), Some(value), "{key}");
        }
    };
    let slot = root.join("delivery.gtt");
    store::save(&root, &game)?;
    store::backup(&root, &slot)?;
    let dir = root.join("restored");
    store::restore(&dir, &slot)?;
    let restored = store::load(&dir)?.unwrap();
    let listener = HostListener::bind("127.0.0.1:0", &dir)?;
    let pin = fs::read(dir.join("server.der"))?;
    let addr = listener.socket.local_addr()?.to_string();
    let path = dir.clone();
    let host = thread::spawn(move || run(listener, &path, restored, "test".into(), 4));
    let result = std::panic::catch_unwind(|| -> io::Result<()> {
        let join = |id| client::Remote::join(&addr, 2, "test".into(), pin.clone(), id);
        let (mut sellers, before, seats) = join(traders)?;
        assert_eq!(seats, [0, 1]);
        assert_eq!(before.changes["jobs:0:ice:cases"], 1);
        assert_eq!(before.changes["jobs:1:cart"], 1);
        check_routes(&before);
        assert!(!before.changes.contains_key("lift/panel/2"));
        let (mut other, witness, seats) = join(riders)?;
        assert_eq!(seats, [2, 3]);
        let check = |g: &Game| {
            assert_eq!(g.changes["lift/panel/2"], 0);
            assert!(g.changes.contains_key("service/wheels/0"));
            check_routes(g);
            assert!(!g.changes.keys().any(|k| k.starts_with("drive/")
                || k.starts_with("jobs:0:")
                || k.starts_with("jobs:1:")));
            assert_eq!(g.players[1].cash, 0);
            assert!(g.players[0].job.is_empty());
        };
        check(&witness);
        // Ordered split inputs: the second seat consumes the first seat's delivery.
        sellers.step(vec![
            Input {
                action: 'f',
                ..Default::default()
            };
            2
        ])?;
        let deadline = Instant::now() + TIMEOUT;
        for (remote, owner) in [(&mut sellers, true), (&mut other, false)] {
            loop {
                if let Some(g) = remote.step(vec![Input::default(); 2])?
                    && g.changes.get(places::STOCK) == Some(&2)
                {
                    assert_eq!(g.changes["service/ice/market/Switchback"], 0);
                    assert_eq!(g.changes["service/ice/works/Switchback"], 5);
                    assert!(!g.changes.contains_key("jobs:0:ice:cases"));
                    if owner {
                        assert_eq!(g.players[1].cash, 350 - 240 - 30 + 110 + 15);
                        assert_eq!(g.changes["jobs:1:cart"], 1);
                        assert!(!g.changes.contains_key("lift/panel/2"));
                    } else {
                        check(&g);
                    }
                    break;
                }
                assert!(Instant::now() < deadline);
                thread::sleep(TICK);
            }
        }
        Ok(())
    });
    fs::write(dir.join("STOP"), [])?;
    host.join().unwrap()?;
    let saved = store::load(&dir)?.unwrap();
    fs::remove_dir_all(root)?;
    result.unwrap_or_else(|e| std::panic::resume_unwind(e))?;
    assert_eq!(saved.changes[places::STOCK], 2);
    check_routes(&saved);
    assert_eq!(saved.players[1].cash, 205);
    assert!(saved.changes.contains_key("drive/body/0"));
    Ok(())
}

#[test]
fn stale_public_base_repairs_same_tick_without_duplicate_input() -> io::Result<()> {
    let mut game = crate::fresh(2);
    let old = public_frame(&game)?;
    game.tick += 1;
    game.players[0].msg = "owner only".into();
    game.players[1].msg = "other".into();
    let frame = observation(&game, &[0], public_frame(&game)?)?;
    assert!(delta::encode(Some(&old), &frame.public)?.len() < frame.public.len());
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let mut socket = TcpStream::connect(listener.local_addr()?)?;
    let (mut server, _) = listener.accept()?;
    configure(&socket)?;
    configure(&server)?;
    let worker = thread::spawn(move || reply(&mut server, &frame, Some(&old), 1, &mut Vec::new()));
    let mut base = Some(vec![42]);
    let (view, seats) = client::snapshot(&mut socket, &mut base)?;
    assert_eq!(view.tick, game.tick);
    assert_eq!(seats, [0]);
    assert_eq!(view.players[0].msg, "owner only");
    assert!(view.players[1].msg.is_empty());
    assert_eq!(base.as_deref(), Some(public_frame(&game)?.as_slice()));
    let input = Input {
        look_yaw: 0.375,
        ..Default::default()
    };
    send(&mut socket, &serde_json::to_vec(&[input])?, COMMAND)?;
    assert_eq!(worker.join().unwrap()?[0].look_yaw, 0.375);
    Ok(())
}
