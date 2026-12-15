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
    game.tick = transit::LEG / 3;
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
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?.to_string();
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
fn empty_host_live_reconnect() -> io::Result<()> {
    for pause in [true, false] {
        let root = env::temp_dir().join(format!("gtt-empty-{}-{pause}", std::process::id()));
        fs::create_dir(&root)?;
        server_config(&root)?;
        let cert = fs::read(root.join("server.der"))?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?.to_string();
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
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?.to_string();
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
        let mut select = neutral.clone();
        select[1].action = 'j';
        split.step(select)?;
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if split
                .step(neutral.clone())?
                .is_some_and(|g| g.players[1].job == "Duel")
            {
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
    let worker = thread::spawn(move || reply(&mut server, &frame, Some(&old), 1));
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
