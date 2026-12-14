use super::*;
use crate::{model::Player, world};
fn game(stop: Stop, count: usize) -> Game {
    Game {
        players: vec![
            Player {
                pos: stop.gate(),
                ..Default::default()
            };
            count
        ],
        ..Default::default()
    }
}
fn e() -> Input {
    Input {
        action: 'e',
        ..Default::default()
    }
}

#[test]
fn timed_ferry_to_bus_and_back_on_foot() {
    use crate::buses;
    let mut g = game(Steps, 1);
    g.tick = LEG;
    assert!(ride(&mut g, 0, e()));
    g.tick = 2 * LEG;
    assert!(ride(&mut g, 0, e()));
    assert_eq!(g.players[0].pos, crane_quay());
    assert!(prompt(&g, 0).unwrap().contains("catch Quay 6"));
    let walk = |g: &mut Game, target: Pos| {
        for _ in 0..1100 {
            let p = g.players[0].pos;
            if p.dist(target) < 0.01 {
                return;
            }
            g.tick += 1;
            let dx = (target.x - p.x).clamp(-0.1, 0.1);
            let dz = (target.z - p.z).clamp(-0.1, 0.1);
            g.players[0].pos = world::walk(p, dx, dz, g.tick);
        }
        panic!("blocked at {:?}", g.players[0].pos);
    };
    walk(&mut g, buses::quay_bay());
    eprintln!("quay walk: {} ticks", g.tick - 2 * LEG);
    assert!(buses::prompt(&g, 0).unwrap().starts_with("E board Quay 6"));
    assert!(buses::ride(&mut g, 0, e()));
    g.tick = 3 * LEG + 495;
    assert!(buses::ride(&mut g, 0, Input::default()));
    assert!(buses::prompt(&g, 0).unwrap().contains("Freight Yard"));
    g.tick = 4 * LEG;
    assert!(buses::ride(&mut g, 0, e()));
    assert_eq!(g.players[0].pos, buses::quay_bay());
    walk(&mut g, crane_quay());
    assert!(!ride(&mut g, 0, e()));
    g.tick = 5 * LEG;
    assert!(ride(&mut g, 0, e()));
    assert!(ticket(&g, 0).is_some());
}

#[test]
fn late_ferry_rider_misses_bus_without_disrupting_next_departure() {
    use crate::buses;
    let mut g = game(Works, 1);
    g.tick = DWELL - 1;
    assert!(prompt(&g, 0).unwrap().contains("next Quay 6"));
    g.tick = LEG - 60;
    g.players[0].pos = buses::quay_bay();
    assert!(buses::ride(&mut g, 0, e()));
    assert!(buses::prompt(&g, 0).unwrap().starts_with("Queued"));
    g.tick = 2 * LEG;
    buses::advance(&mut g);
    assert!(buses::prompt(&g, 0).unwrap().starts_with("E board"));
    assert!(buses::ride(&mut g, 0, e()));
    assert!(buses::prompt(&g, 0).unwrap().contains("E leave"));
}

#[test]
fn excursion_and_return() {
    let mut g = game(Steps, 1);
    for (leg, to) in [Works, Mouth, Steps].into_iter().enumerate() {
        assert!(prompt(&g, 0).unwrap().contains(to.name()));
        assert!(ride(&mut g, 0, e()));
        let end = (leg as u64 + 1) * LEG;
        while g.tick < end - 1 {
            g.tick += 1;
            let before = g.players[0].pos;
            let input = if g.tick % LEG == DWELL {
                e()
            } else {
                Input::default()
            };
            assert!(ride(&mut g, 0, input));
            assert!(ticket(&g, 0).is_some());
            assert!(before.dist(g.players[0].pos) < 0.4);
        }
        g.tick = end;
        assert!(ride(&mut g, 0, e()));
        assert_eq!(g.players[0].pos, to.gate());
        assert!(ticket(&g, 0).is_none());
    }
    assert_eq!(g.players[0].pos, landing());
}

#[test]
fn no_boarding_from_water_above_gate_or_after_departure() {
    let mut g = game(Steps, 1);
    for p in [
        Steps.mooring(),
        Pos { y: 3., ..landing() },
        Pos {
            z: 261.9,
            ..landing()
        },
    ] {
        g.players[0].pos = p;
        assert!(!ride(&mut g, 0, e()));
        assert!(prompt(&g, 0).is_none());
    }
    g.players[0].pos = landing();
    g.tick = DWELL;
    assert!(!ride(&mut g, 0, e()));
    assert_eq!(g.players[0].pos, landing());
}

#[test]
fn full_before_maintenance_compares_walk_with_wait() {
    let mut g = game(Steps, SEATS + 1);
    g.tick = 6 * LEG + 90;
    for i in 0..SEATS {
        assert!(ride(&mut g, i, e()));
    }
    let text = prompt(&g, SEATS).unwrap();
    assert!(
        text.contains("Full") && text.contains("West Pier") && text.contains("37s"),
        "{text}"
    );
    assert!(ride(&mut g, SEATS, e()));
    assert!(g.players[SEATS].msg.contains("West Pier"));
    // The same detour is useless if the spare pier will close before
    // we get there. Wait for the normal sailing instead.
    g.tick = 7 * LEG - 1;
    let text = prompt(&g, SEATS).unwrap();
    assert!(
        text.contains("Basin Steps") && text.contains("41s"),
        "{text}"
    );
    g.tick = 8 * LEG;
    assert!(ride(&mut g, SEATS, e()));
    assert!(ticket(&g, SEATS).is_some());
}

#[test]
fn full_launch_reload_and_maintenance() {
    let mut g = game(Mouth, SEATS + 1);
    g.tick = 6 * LEG;
    assert!(prompt(&g, 0).unwrap().contains(Relief.name()));
    for i in 0..SEATS {
        assert!(ride(&mut g, i, e()));
        for j in 0..i {
            assert_ne!(g.players[i].pos, g.players[j].pos);
        }
    }
    assert!(ride(&mut g, SEATS, e()));
    assert_eq!(ticket(&g, SEATS), None);
    g.tick += LEG / 2;
    let mut copy: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    for game in [&mut g, &mut copy] {
        assert!(ride(game, 0, Input::default()));
    }
    assert_eq!(g.players[0].pos, copy.players[0].pos);
    g.tick = 7 * LEG;
    assert!(ride(&mut g, 0, e()));
    assert_eq!(g.players[0].pos, Relief.gate());
    g.players[SEATS].pos = landing();
    assert!(!ride(&mut g, SEATS, e()));
    assert!(prompt(&g, SEATS).unwrap().contains("Closed"));
    g.tick = 8 * LEG;
    assert!(ride(&mut g, SEATS, e()));
}

#[test]
fn crane_quay_to_east_ridge_and_back() {
    let mut g = game(Works, 1);
    assert!(ridge_connection(0).contains("train 120s"));
    assert!(ridge_connection(911).contains("train 150s"));
    let mut p = Works.gate();
    // Detour around the east end of the freight viaduct's solid approach.
    for (x, z) in [
        (4772., 120.),
        (4824., 120.),
        (4824., 60.),
        (4800., 60.),
        (4800., 6.),
        (4800., 60.),
        (4824., 60.),
        (4824., 120.),
        (4772., 120.),
        (4772., 199.),
    ] {
        let target = Pos::new(x, 0., z);
        for _ in 0..800 {
            if p.dist(target) < 0.01 {
                break;
            }
            g.tick += 1;
            p = world::walk(
                p,
                (x - p.x).clamp(-0.125, 0.125),
                (z - p.z).clamp(-0.125, 0.125),
                g.tick,
            );
        }
        assert!(p.dist(target) < 0.01, "{p:?} to {target:?}");
    }
    g.players[0].pos = p;
    assert_eq!(nearby(&g, 0), Some(Works));
}

#[test]
fn ramp_tracks_deck_and_retracts() {
    let mut g = game(Steps, 1);
    for t in [0, 67 * LEG, 202 * LEG, DWELL] {
        g.tick = t;
        let mut scene = Vec::new();
        blocks(&g, 0, &mut scene);
        let ramp = scene
            .iter()
            .find(|b| b.color == 0xefbd65 && b.pos.x == landing().x);
        if t == DWELL {
            assert!(ramp.is_none());
            continue;
        }
        let b = ramp.unwrap();
        let dy = b.size.z * b.pitch.sin() / 2.;
        assert!((b.pos.y + dy).abs() < 0.001);
        assert!((b.pos.y - dy - deck(t)).abs() < 0.001);
    }
}

#[test]
fn clearance_and_step_free_landings() {
    for stop in [Steps, Works, Mouth, Relief] {
        let mut p = stop.gate();
        for _ in 0..140 {
            p = world::walk(p, 0., stop.inland() * 0.2, 0);
        }
        assert!(p.dist(stop.gate()) > 27., "{stop:?} {p:?}");
    }
    // Car collision rejects all water. Inspect the actual span panels.
    let mut scene = Vec::new();
    world::blocks(&game(Mouth, 1), 0, &mut scene);
    let bridge: Vec<_> = scene
        .iter()
        .filter(|b| (b.pos.x - 4880.).abs() < 12. && (b.pos.z - 240.).abs() < 100. && b.pos.y > 0.)
        .collect();
    assert!(!bridge.is_empty());
    for t in 0..9 * LEG {
        for id in 0..3 {
            let p = boat(id, t);
            for j in 0..id {
                let q = boat(j, t);
                assert!(
                    (p.x - q.x).abs() > 9.2 || (p.z - q.z).abs() > 4.,
                    "{t}: {p:?} {q:?}"
                );
            }
            if t % 10 != 0 {
                continue;
            }
            for x in [p.x - 4.6, p.x, p.x + 4.6] {
                for z in [p.z - 2., p.z + 2.] {
                    assert!(world::height(x, z) < -1., "{t}: {x} {z}");
                    if (x - 4880.).abs() <= 9. {
                        let soffit = bridge
                            .iter()
                            .filter(|b| {
                                (x - b.pos.x).abs() <= b.size.x / 2.
                                    && (z - b.pos.z).abs() <= b.size.z / 2.
                            })
                            .map(|b| b.pos.y - b.size.y / 2.)
                            .reduce(f32::min)
                            .expect("under bridge");
                        assert!(soffit > 2.6, "{x} {z}: {soffit}");
                    }
                }
            }
        }
    }
}
