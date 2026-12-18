//! Survey geometry gives directions, never motion. Each outing starts once;
//! from there even boarding, braking and catching a wall go through the host.
use super::{Game, Input, Trip, env, world};
use crate::model::{Car, Pos};

fn ground(x: f32, z: f32) -> Pos {
    Pos::new(x, world::height(x, z), z)
}

fn start(pos: Pos, yaw: f32) -> Trip {
    let mut player = crate::new_player(0);
    player.pos = pos;
    player.yaw = yaw;
    Trip {
        game: Game {
            players: vec![player],
            ..Default::default()
        },
        script: Vec::new(),
    }
}

fn bearing(a: Pos, b: Pos) -> f32 {
    (b.x - a.x).atan2(b.z - a.z)
}

fn drive(name: &str, from: (f32, f32), to: (f32, f32)) {
    let (_, survey) = world::road_routes().find(|&(n, _)| n == name).unwrap();
    let first = survey.iter().position(|p| (p.x, p.z) == from).unwrap();
    let road = &survey[first..];
    let finish = *road.last().unwrap();
    assert_eq!((finish.x, finish.z), to);
    let origin = ground(from.0, from.1);
    let yaw = bearing(origin, road[1]);
    let mut trip = start(
        ground(origin.x - 2. * yaw.cos(), origin.z + 2. * yaw.sin()),
        yaw,
    );
    trip.game.cars.push(Car {
        pos: origin,
        yaw,
        ..Default::default()
    });
    trip.interact();
    assert_eq!(trip.game.players[0].car, Some(0));

    let mut cursor = 0;
    let mut mark = origin;
    let mut headings = Vec::new();
    let (mut up, mut down) = (0., 0.);
    let mut steering_ticks = 0;
    for _ in 0..30 * 240 {
        let car = &trip.game.cars[0];
        let p = car.pos;
        // Stay on consecutive chords even when a bend doubles back.
        while cursor + 1 < road.len() && p.dist(road[cursor + 1]) < p.dist(road[cursor]) {
            cursor += 1;
        }
        assert!(p.dist(road[cursor]) < 4., "{name}: lost road at {p:?}");
        let left = p.dist(finish);
        if cursor + 3 >= road.len() && left < 3. && car.speed.abs() < 0.8 {
            break;
        }
        let target = road[cursor..]
            .iter()
            .copied()
            .find(|&q| p.dist(q) >= 10.)
            .unwrap_or(finish);
        let error = bearing(p, target) - car.yaw;
        let turn = if left < 5. {
            0.
        } else {
            (2.4 * error.sin().atan2(error.cos())).clamp(-1., 1.)
        };
        let speed = (6. * (left - 2.).max(0.)).sqrt().min(11.);
        trip.step(Input {
            forward: (speed - car.speed).clamp(-1., 1.),
            turn,
            ..Default::default()
        });
        let car = &trip.game.cars[0];
        let q = car.pos;
        let driver = &trip.game.players[0];
        assert_eq!(driver.car, Some(0));
        assert_eq!(driver.pos, q);
        assert!(
            p.dist(q) < 0.65 && (q.y - p.y).abs() < 0.2,
            "{name}: {p:?} -> {q:?}"
        );
        assert_eq!(world::surface(q.x, q.z), (1., 0.14), "{name}: {q:?}");
        assert!((q.y - world::drive_height(q.x, q.z, p.y)).abs() < 0.25);
        if turn.abs() > 0.02 && car.steer * turn > 0. && car.speed > 4. {
            steering_ticks += 1;
        }
        // Measure sustained grade and direction from driven chords, not
        // wheel jitter, wrapped yaw, or the planned (flat) survey samples.
        if mark.dist(q) >= 25. {
            headings.push(bearing(mark, q));
            up += (q.y - mark.y).max(0.);
            down += (mark.y - q.y).max(0.);
            mark = q;
        }
    }
    let car = &trip.game.cars[0];
    assert!(
        car.pos.dist(finish) < 3. && car.speed.abs() < 0.8,
        "{name}: {car:?}"
    );
    assert!(
        headings.len() >= 45 && steering_ticks > 60,
        "{name}: {steering_ticks} steering ticks"
    );
    assert!(
        headings
            .iter()
            .any(|a| headings.iter().any(|b| (a - b).cos() < 0.8)),
        "{name}: no sustained turn"
    );
    assert!(
        up > 5. && down > 15.,
        "{name}: climbed {up}, descended {down}"
    );
    trip.interact();
    assert_eq!(trip.game.players[0].car, None);
    assert_eq!(trip.game.cars[0].speed, 0.);
    assert!(trip.game.players[0].pos.dist(finish) < 6.);
}

#[test]
fn sunhaven_ridge_road() {
    // Goat Hill Rise junction (75,163) to Fullers Lane (151,53).
    drive("Ridge Road", (1700., -6296.), (2612., -4976.));
}

#[test]
fn redstone_headframe_avenue() {
    // Jackrabbit Grade (48,91) to the original north approach monument.
    drive("Headframe Avenue", (-8424., 1508.), (-7200., 2256.));
}

#[test]
fn run_up_the_open_hillsides() {
    // West of Broom Hill in Sunhaven and above Bullion Exchange in Redstone.
    for origin in [ground(1448., -5852.), ground(-8484., 908.)] {
        let mut trip = start(origin, 0.);
        for _ in 0..1200 {
            let old = trip.game.players[0].pos;
            trip.step(Input {
                forward: 1.,
                run: true,
                ..Default::default()
            });
            let runner = &trip.game.players[0];
            let p = runner.pos;
            assert!(
                old.dist(p) < 0.21 && (p.y - old.y).abs() < 0.05,
                "{old:?} -> {p:?}"
            );
            assert!(
                world::road_distance(p.x, p.z) > 15. && !env::covered(p),
                "{p:?}"
            );
            assert!(!runner.gait.airborne && !runner.perched && runner.car.is_none());
            assert!((p.y - world::height(p.x, p.z)).abs() < 0.02);
        }
        let end = trip.game.players[0].pos;
        assert!(
            end.z - origin.z > 238. && end.y - origin.y > 8.,
            "{origin:?} -> {end:?}"
        );
    }
}

// Pick a multi-storey frontage before starting the run. The public approach
// gives the wall normal; offset from the doorway to catch solid masonry.
fn frontage(near: Pos) -> (Pos, f32, f32) {
    for (_, door) in world::urban::door_inventory().filter(|(_, p)| p.dist(near) < 350.) {
        let Some(path) = world::urban::street_exit(door) else {
            continue;
        };
        let Some(&outside) = path.iter().find(|p| p.dist(door) > 1.) else {
            continue;
        };
        let yaw = bearing(outside, door);
        let (s, c) = yaw.sin_cos();
        let wall = Pos::new(door.x + 4. * c, door.y, door.z - 4. * s);
        let point = |d: f32| Pos::new(wall.x + d * s, door.y, wall.z + d * c);
        if let Some(roof) = world::roof(point(0.2))
            && (9. ..30.).contains(&(roof - door.y))
            && world::roof(point(-0.2)).is_none()
            && world::roof(point(3.)) == Some(roof)
        {
            let p = point(-1.4);
            return (ground(p.x, p.z), yaw, roof);
        }
    }
    panic!("no street-facing roof near {near:?}");
}

#[test]
fn climb_from_the_street_onto_both_city_roofs() {
    for near in [ground(3200., -6500.), ground(-7980., 1690.)] {
        let (origin, yaw, roof) = frontage(near);
        assert!(!env::covered(origin));
        let mut trip = start(origin, yaw);
        let mut climbed = 0.;
        for _ in 0..360 {
            let old = trip.game.players[0].pos;
            trip.step(Input {
                forward: 1.,
                handbrake: true,
                ..Default::default()
            });
            let p = &trip.game.players[0];
            assert!(
                old.dist(p.pos) < 0.34 && (old.y - p.pos.y).abs() < 0.26,
                "{old:?} -> {:?}",
                p.pos
            );
            assert!(!env::covered(p.pos) && p.car.is_none());
            if p.perched && p.gait.airborne {
                climbed += p.pos.y - old.y;
            }
            if !p.perched && !p.gait.airborne && (p.pos.y - roof).abs() < 0.01 {
                break;
            }
        }
        let p = &trip.game.players[0];
        assert!(
            climbed > 5. && !p.perched && !p.gait.airborne && p.hp == 100,
            "{origin:?} -> {p:?}"
        );
        assert_eq!(world::roof(p.pos), Some(roof));
        assert!((p.pos.y - roof).abs() < 0.01);
    }
}
