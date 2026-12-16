//! Repeatable rain course through the protected Lantern saddle. No artificial
//! road strips, terrain overrides, waypoint warps or skipped wall checks.
use super::*;
use crate::model::Player;
use crate::world::urban::Finish;

fn stake(name: &str, x: f32, z: f32) -> Pos {
    let (_, route) = world::road_routes().find(|(n, _)| *n == name).unwrap();
    let target = Pos::new(x, 0., z);
    let p = *route
        .iter()
        .min_by(|a, b| a.dist(target).total_cmp(&b.dist(target)))
        .unwrap();
    ground(p.x, p.z)
}

#[test]
fn saddle() {
    let a = stake("Lantern Drive", 535., 600.);
    let b = stake("Fern Junction", 645., 710.);
    assert!(b.y > a.y + 1.);
    for (a, b, direction) in [(a, b, 1.), (a, b, -1.), (b, a, 1.), (b, a, -1.)] {
        let yaw = (b.x - a.x).atan2(b.z - a.z) + if direction < 0. { PI } else { 0. };
        let mut g = Game {
            tick: 3500,
            players: vec![
                Player {
                    pos: a,
                    car: Some(0),
                    ..Default::default()
                },
                Player {
                    pos: b,
                    ..Default::default()
                },
            ],
            cars: vec![Car {
                pos: a,
                yaw,
                speed: direction * 6.,
                ..Default::default()
            }],
            ..Default::default()
        };
        settle(&mut g.cars[0], 0);
        let mut stage = 0;
        let mut split = false;
        let mut crest = a.y;
        let mut grades = (0f32, 0f32);
        let mut observed = false;
        let mut last = 0;
        let mut stop = 0;
        for t in 0..1800 {
            let c = &g.cars[0];
            let dist = c.pos.dist(b);
            let aim = (b.x - c.pos.x).atan2(b.z - c.pos.z);
            let err = aim - c.yaw;
            let turn = (err.sin() * 3.).clamp(-1., 1.);
            if stage == 0 && dist < 65. {
                stage = 1;
            }
            let cmd = if stage == 1 {
                Input {
                    handbrake: true,
                    forward: if c.speed.abs() > 0.3 { -direction } else { 0. },
                    ..Default::default()
                }
            } else {
                Input {
                    turn,
                    forward: direction * if c.speed.abs() < 8. { 1. } else { 0.45 },
                    ..Default::default()
                }
            };
            let prev = c.speed;
            step(&mut g, &[cmd], &[]);
            g.tick += 1;
            let c = &g.cars[0];
            let grass = supports(c, spec(0), |p| patch(p, g.tick))
                .iter()
                .filter(|q| q.mu == Finish::Grass.contact(1.).0)
                .count();
            if grass != last {
                let mut d = Dynamics::read(&g, 0);
                let mut probe = c.clone();
                advance(
                    &mut probe,
                    &mut d,
                    spec(0),
                    cmd,
                    supports(c, spec(0), |p| patch(p, g.tick)),
                    DT / 4.,
                );
                eprintln!(
                    "t={t} wet grass={grass} v={prev:.2}->{:.2} loads N={:.0?} slip={:.3?}",
                    c.speed, d.loads, d.slip
                );
                assert!((prev - c.speed).abs() < 0.6);
                split |= grass == 2;
                // A second seat only needs the public mean and phase offsets.
                // Rendering without any drive/* continuation state must agree.
                let mut public = g.clone();
                public.changes.retain(|k, _| k.starts_with("service/"));
                let phases = state::phases(&public, 0, &public.cars[0]);
                assert_eq!(phases, state::phases(&g, 0, c));
                observed |= phases[0] != phases[2];
                last = grass;
            }
            crest = crest.max(c.pos.y);
            grades = (
                grades.0.max(c.pitch * direction),
                grades.1.min(c.pitch * direction),
            );
            if stage == 1 && c.speed == 0. {
                stop += 1;
                if stop == 60 {
                    assert_eq!(grass, 4);
                    let parked = c.pos;
                    g.players[0].car = None;
                    let dir = std::env::temp_dir()
                        .join(format!("gtt-saddle-{}-{direction}", std::process::id()));
                    std::fs::create_dir(&dir).unwrap();
                    crate::store::save(&dir, &g).unwrap();
                    let loaded = crate::store::load(&dir).unwrap().unwrap();
                    std::fs::remove_dir_all(dir).unwrap();
                    assert_eq!(crate::hash(&g), crate::hash(&loaded));
                    g = loaded;
                    step(&mut g, &[], &[]);
                    assert_eq!(g.cars[0].pos, parked);
                    g.players[0].car = Some(0);
                    stage = 2;
                }
            } else if dist < 2. {
                break;
            }
        }
        let c = &g.cars[0];
        eprintln!(
            "Lantern {a:?} -> Fern {b:?}: {direction} crest={crest} pitch={grades:?} end={c:?}"
        );
        assert!(
            observed
                && split
                && stage == 2
                && c.pos.dist(b) < 2.
                && world::road_distance(c.pos.x, c.pos.z) < 2.
        );
    }
}

#[test]
fn launch_and_brake() {
    for id in 0..3 {
        let mut last = (f32::INFINITY, 0.);
        for (finish, wet) in [
            (Finish::Asphalt, 0.),
            (Finish::Grass, 0.),
            (Finish::Grass, 1.),
        ] {
            let (mu, drag) = finish.contact(wet);
            let patches = [Patch { mu, drag, y: 0. }; 4];
            let mut c = Car::default();
            let mut d = Dynamics::new(&c);
            for _ in 0..240 {
                advance(
                    &mut c,
                    &mut d,
                    spec(id),
                    Input {
                        forward: 1.,
                        run: true,
                        ..Default::default()
                    },
                    patches,
                    DT / 4.,
                );
            }
            let speed = c.speed;
            c = Car {
                speed: 18.,
                ..Default::default()
            };
            d = Dynamics::new(&c);
            for _ in 0..1200 {
                advance(
                    &mut c,
                    &mut d,
                    spec(id),
                    Input {
                        forward: -1.,
                        ..Default::default()
                    },
                    patches,
                    DT / 4.,
                );
                if c.speed == 0. {
                    break;
                }
            }
            eprintln!(
                "class={id} mu={mu:.3} launch@2s={speed:.2} stop@18={:.2}",
                c.pos.z
            );
            assert!(speed < last.0 && speed > 0. && c.speed == 0. && c.pos.z > last.1);
            last = (speed, c.pos.z);
        }
    }
}
