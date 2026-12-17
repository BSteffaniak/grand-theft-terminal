//! Normal input through the pinned client, including restored split identities.
use super::*;
use crate::store;

const CLOCK: &str = "service/street/trial/0/time";
const BEST: &str = "service/street/trial/0/jade-best";
const STRIPE: &str = "service/stripe/0";
const TUNE: &str = "service/tune/0";
const STREET: &str = "places:3:flat:x";
const DEED: &str = "service/first-rise/f2/owner";

fn press(action: char) -> Input {
    Input {
        action,
        ..Default::default()
    }
}

fn fixture() -> Game {
    let mut g = crate::fresh(0);
    for (id, count) in [(1, 2), (2, 2), (3, 1)] {
        assign(&mut g, &digest(&[id; 32]), count, 5).unwrap();
    }
    let ground = |x, z| Pos::new(x, crate::world::height(x, z), z);
    g.players[0].pos = ground(52., 74.8);
    g.players[1].pos = ground(4479., 240.);
    g.changes.insert(BEST.into(), 701);
    let shop = Pos::new(-84., 0., -36.);
    g.cars = vec![Car {
        pos: shop,
        ..Default::default()
    }];
    g.players[2].pos = shop;
    g.players[2].car = Some(0);
    g.players[2].owned.push(0);
    g.players[3].pos = Pos::new(24., 3.6, 30.5);
    g.players[3].cash = 2000;
    g.players[3].home = Some(ground(160., 0.));
    g.players[4].pos = ground(192., 3.);
    for _ in 0..4 {
        crate::jobs::act(&mut g, 4, 'j');
    }
    assert_eq!(g.players[4].job, "Boost");
    g
}

#[test]
fn home_switch_and_free_garage_removal_commit_before_publication() {
    let mut g = fixture();
    let street = g.players[3].home;
    let mut inputs = [Input::default(); 5];
    inputs[3] = press('f');
    assert!(advance_host(&mut g, &inputs));
    assert_eq!(g.players[3].home, Some(Pos::new(24., 3.6, 33.)));
    assert!(advance_host(&mut g, &inputs));
    assert_eq!(g.players[3].home, street);
    assert_eq!(g.players[3].cash, 1250);
    inputs[3] = Input::default();
    g.changes.insert(STRIPE.into(), 1);
    g.changes.insert("jobs:2:shop".into(), 4);
    inputs[2] = press('b');
    assert!(advance_host(&mut g, &inputs));
    assert!(!g.changes.contains_key(STRIPE));
    assert!(!advance_host(&mut g, &inputs));
}

#[test]
fn hidden_fleet_and_trial_changes_do_not_touch_public_baseline() -> io::Result<()> {
    let mut g = fixture();
    let mask = interest::Interest::new(&g, &[1]).mask(&g);
    let old = encode_public(&g, Some(&mask))?;
    for key in [
        STRIPE,
        TUNE,
        CLOCK,
        BEST,
        "service/street/trial/0/bank",
        "service/street/trial/0/speed",
        "service/street/trial/0/spin",
        "service/street/trial/0/gate",
        "service/street/trial/0/unknown",
        "service/stripe/1",
        "service/tune/x",
        "jobs:4:thorn:1",
        "jobs:4:dash:best",
        "jobs:4:flags:Sparks",
    ] {
        g.changes.insert(key.into(), 2);
    }
    assert_eq!(old, encode_public(&g, Some(&mask))?);
    let near = interest::Interest::new(&g, &[4]).mask(&g);
    let body = encode_public(&g, Some(&near))?;
    let public: Public = serde_json::from_slice(&body[4 + CAR_BYTES..])?;
    assert_eq!(public.world["service/street/trial/0/bank"], 2);
    assert!(!public.world.contains_key(BEST));
    assert!(!public.world.contains_key(CLOCK));
    assert!(!public.world.contains_key("service/street/trial/0/gate"));
    assert!(!public.world.contains_key("service/street/trial/0/unknown"));
    assert!(!public.world.contains_key(STRIPE));
    assert!(!public.world.keys().any(|k| k.starts_with("jobs:")));
    Ok(())
}

fn until(
    r: &mut client::Remote,
    inputs: Vec<Input>,
    ready: impl Fn(&Game) -> bool,
) -> io::Result<Game> {
    let deadline = Instant::now() + TIMEOUT;
    let held = inputs
        .iter()
        .map(|cmd| Input {
            action: '\0',
            ..*cmd
        })
        .collect::<Vec<_>>();
    let mut next = r.step(inputs)?;
    loop {
        if let Some(g) = next
            && ready(&g)
        {
            return Ok(g);
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other("play action timed out"));
        }
        thread::sleep(Duration::from_millis(10));
        next = r.step(held.clone())?;
    }
}

fn play(dir: &Path, restored: bool) -> io::Result<()> {
    let game = store::load(dir)?.unwrap();
    server_config(dir)?;
    let pin = fs::read(dir.join("server.der"))?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?.to_string();
    let path = dir.to_owned();
    let host = thread::spawn(move || run(listener, &path, game, "test".into(), 5));
    let result = std::panic::catch_unwind(|| -> io::Result<()> {
        let join =
            |id, count| client::Remote::join(&addr, count, "test".into(), pin.clone(), [id; 32]);
        let (mut riders, mut ride, seats) = join(1, 2)?;
        assert_eq!(seats, [0, 1]);
        assert_eq!(ride.changes[BEST], 701);
        let (mut owners, mut shop, seats) = join(2, 2)?;
        assert_eq!(seats, [2, 3]);
        let (mut runner, mut race, seats) = join(3, 1)?;
        assert_eq!(seats, [4]);
        if !restored {
            until(&mut riders, vec![press('e'); 2], |g| {
                crate::city::motor_rider(g, 0) && crate::city::motor_rider(g, 1)
            })?;
            ride = until(
                &mut riders,
                vec![
                    Input {
                        forward: 1.,
                        ..Default::default()
                    };
                    2
                ],
                |g| {
                    g.changes.contains_key(CLOCK)
                        && g.changes.contains_key("service/street/trial/1/time")
                },
            )?;
            riders.step(vec![Input::default(); 2])?;
            until(&mut owners, vec![press('k'), press('f')], |g| {
                g.changes.contains_key(DEED) && g.changes.contains_key("jobs:2:shop")
            })?;
            for action in ['b', 'k', 'k', 'b'] {
                owners.step(vec![press(action), Input::default()])?;
            }
            shop = until(&mut owners, vec![Input::default(); 2], |g| {
                g.changes.contains_key(TUNE)
            })?;
            until(&mut runner, vec![press('f')], |g| {
                g.players[4].job == "Flag board"
            })?;
            race = until(&mut runner, vec![press('f')], |g| {
                g.players[4].job == "Recover flag"
            })?;
        }
        assert_eq!(ride.changes["service/street/rider/0"], 3);
        assert_eq!(ride.changes["service/street/rider/1"], 4);
        assert!(ride.changes[CLOCK] > 0 && ride.changes["service/street/trial/1/time"] > 0);
        assert_eq!(shop.changes[STRIPE], 1);
        assert_eq!(shop.changes[TUNE], 1);
        assert_eq!(shop.players[2].cash, 255);
        assert_eq!(shop.players[3].cash, 1250);
        assert_eq!(shop.players[3].home, Some(Pos::new(24., 3.6, 33.)));
        assert_eq!(shop.changes[STREET], 160f32.to_bits() as i32);
        assert_eq!(race.players[4].job, "Recover flag");
        assert!(race.players[4].goal.is_some() && race.players[4].job_start > 0);
        assert_eq!(race.changes[DEED], 3);
        assert_eq!(race.cars[0].pos, HIDDEN);
        for key in [
            STRIPE,
            TUNE,
            BEST,
            CLOCK,
            STREET,
            "jobs:2:shop",
            "service/street/trial/1/time",
        ] {
            assert!(!race.changes.contains_key(key), "{key}");
        }
        assert!(race.players[3].home.is_none() && race.players[2].owned.is_empty());
        assert!(!shop.changes.contains_key(BEST));
        assert!(!shop.changes.contains_key(CLOCK));
        if restored {
            assert!(shop.players[4].job.is_empty() && shop.players[4].goal.is_none());
            until(&mut riders, vec![press('e'); 2], |g| {
                !crate::city::motor_rider(g, 0) && !crate::city::motor_rider(g, 1)
            })?;
            until(&mut runner, vec![press('x')], |g| {
                g.players[4].job.is_empty()
            })?;
        }
        Ok(())
    });
    fs::write(dir.join("STOP"), [])?;
    host.join().unwrap()?;
    result.unwrap_or_else(|e| std::panic::resume_unwind(e))
}

#[test]
fn split_trials_garage_home_and_flag_replay_over_tls() -> io::Result<()> {
    let root = env::temp_dir().join(format!("gtt-play-{}", std::process::id()));
    fs::create_dir(&root)?;
    store::save(&root, &fixture())?;
    play(&root, false)?;
    let slot = root.join("play.gtt");
    store::backup(&root, &slot)?;
    let dir = root.join("restored");
    store::restore(&dir, &slot)?;
    play(&dir, true)?;
    let saved = store::load(&dir)?.unwrap();
    assert!(!saved.changes.contains_key(CLOCK));
    assert_eq!(saved.changes[BEST], 701);
    assert!(saved.players[4].job.is_empty());
    fs::remove_dir_all(root)
}
