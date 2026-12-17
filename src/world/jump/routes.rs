use super::*;
use crate::model::Input;

fn houses_in_city() -> impl Iterator<Item = House> {
    (-62..62).flat_map(|i| (-50..50).flat_map(move |j| settlement::lots(i, j).iter().copied()))
}

#[test]
fn street_to_roof_without_releasing_jump() {
    let mut sites: Vec<_> = houses_in_city()
        .filter(|h| h.landmark().is_some())
        .collect();
    assert_eq!(sites.len(), 6);
    sites.push(house(0, 0, 0).unwrap());
    sites.push(
        houses_in_city()
            .filter(|h| h.modern() && h.landmark().is_none())
            .max_by_key(|h| h.floors)
            .unwrap(),
    );
    for h in sites {
        let mut g = crate::fresh(1);
        let p = &mut g.players[0];
        p.pos = h.point(-h.w() * 0.22, h.c.y, -h.d() / 2. - 1.4);
        p.yaw = h.yaw;
        let mut grips = 0;
        let roof = h.y(h.floors);
        for _ in 0..2600 {
            let old = g.players[0].pos;
            crate::advance(
                &mut g,
                &[Input {
                    forward: 1.,
                    handbrake: true,
                    ..Default::default()
                }],
            );
            let p = &g.players[0];
            assert!(
                p.pos.dist(old) < 0.33 && (p.pos.y - old.y).abs() < 0.25,
                "{:?} {:?} -> {:?}",
                h,
                old,
                p.pos
            );
            if p.gait.airborne && p.perched {
                grips += 1;
                assert!(!inside(p.pos));
            }
            if !p.gait.airborne && !p.perched && (p.pos.y - roof).abs() < 0.01 {
                break;
            }
        }
        let p = &g.players[0];
        eprintln!(
            "{:?} {} floors, {} ticks, {} grip ticks, y={} goal={roof}",
            h.landmark(),
            h.floors,
            g.tick,
            grips,
            p.pos.y
        );
        assert!(
            grips > 6
                && !p.gait.airborne
                && !p.perched
                && (p.pos.y - roof).abs() < 0.01
                && p.hp == 100,
            "{h:?} {p:?}"
        );
    }
}

#[test]
fn shimmy_round_corner_descend_drop_and_kick() {
    let h = house(0, 0, 0).unwrap();
    let mut p = Player {
        pos: h.point(11.9, h.c.y, -9.7),
        hp: 100,
        ..Default::default()
    };
    for t in 0..30 {
        motion(&mut p, 0., 0.1, true, t);
    }
    let y = p.pos.y;
    assert!(p.perched && p.gait.airborne && y > 3.);
    for t in 30..52 {
        let (s, c) = p.yaw.sin_cos();
        motion(&mut p, c * 0.1, -s * 0.1, true, t);
    }
    assert!(
        p.yaw.sin() < -0.99 && (p.pos.y - y).abs() < 0.01 && h.metric(p.pos).1 > -9.,
        "{p:?}"
    );
    let saved = serde_json::to_vec(&p).unwrap();
    p = serde_json::from_slice(&saved).unwrap();
    motion(&mut p, 0.1, 0., true, 52);
    assert!(p.pos.y < y && p.perched);
    motion(&mut p, 0., 0., false, 53);
    assert!(p.gait.airborne && !p.perched && p.vertical_speed < 0.);
    motion(&mut p, -0.1, 0., true, 54);
    assert!(p.drift[0] > 0.25 && p.vertical_speed > 5.);
}

#[test]
fn ladder_is_faster_and_balcony_catches_a_drop() {
    let h = house(0, 0, 0).unwrap();
    let mut p = Player {
        pos: h.point(12.7, h.c.y, 0.),
        hp: 100,
        ..Default::default()
    };
    for t in 0..25 {
        motion(&mut p, -0.1, 0., true, t);
    }
    assert!(p.vertical_speed > 5. && p.pos.y > h.y(1));
    for t in 25..36 {
        motion(&mut p, 0., 0.1, true, t);
    }
    for t in 36..60 {
        motion(&mut p, 0., 0., false, t);
    }
    assert!(
        p.perched && !p.gait.airborne && (p.pos.y - h.y(1)).abs() < 0.01,
        "{p:?}"
    );
}

#[test]
fn crosses_to_adjacent_roof_and_catches_edge() {
    let h = house(0, 0, 0).unwrap();
    let next = house(0, 0, 1).unwrap();
    let mut p = Player {
        // The receiving roof's west stairwell spans local z=-5..5.
        pos: h.point(11., h.y(h.floors), -6.),
        hp: 100,
        ..Default::default()
    };
    for t in 0..150 {
        motion(&mut p, 0.2, 0., true, t);
        if !p.gait.airborne && !p.perched && next.contains(p.pos, -0.4) {
            break;
        }
    }
    assert!(
        next.contains(p.pos, -0.4) && (p.pos.y - next.y(next.floors)).abs() < 0.01,
        "{p:?} next={next:?}"
    );
}

#[test]
fn broken_planter_no_longer_supports_a_landing() {
    use crate::model::Car;
    let ground = Pos::new(22., height(22., 11.), 11.);
    let mut changes = Changes::new();
    let top = crate::impact::top(ground, &changes).unwrap();
    let land = |changes: &Changes| {
        let mut p = Player {
            pos: Pos {
                y: top + 0.1,
                ..ground
            },
            hp: 100,
            ..Default::default()
        };
        p.gait.airborne = true;
        for tick in 1..=30 {
            motion_live(&mut p, 0., 0., false, tick, changes);
            if !p.gait.airborne {
                break;
            }
        }
        p
    };
    let before = land(&changes);
    assert!(before.perched && before.pos.y == top);
    let mut car = Car {
        pos: Pos {
            z: ground.z - 2.2,
            ..ground
        },
        speed: 8.,
        ..Default::default()
    };
    assert!(crate::impact::collide(
        &mut changes,
        0,
        &mut car,
        2.05,
        1110.
    ));
    let after = land(&changes);
    assert!(!after.perched && !after.gait.airborne && after.pos == ground);
}

#[test]
fn early_press_is_buffered_but_held_takeoff_does_not_repeat() {
    let mut p = Player {
        pos: Pos::new(0., height(0., 15.) + 0.48, 15.),
        vertical_speed: -5.,
        hp: 100,
        ..Default::default()
    };
    p.gait.airborne = true;
    for t in 1..=3 {
        motion(&mut p, 0., 0., true, t);
    }
    assert!(p.gait.airborne && p.vertical_speed > 4.);
    for t in 4..=45 {
        motion(&mut p, 0., 0., true, t);
    }
    assert!(!p.gait.airborne && p.vertical_speed == 0.);
}

#[test]
fn roll_slide_and_no_jump_map_clamp() {
    let mut p = Player {
        pos: Pos::new(0., height(0., 15.) + 4., 15.),
        hp: 100,
        ..Default::default()
    };
    p.gait.airborne = true;
    for t in 0..40 {
        motion(&mut p, 0.2, 0., false, t);
        if !p.gait.airborne {
            break;
        }
    }
    assert!(p.vertical_speed > 0. && !p.gait.airborne);
    for t in 40..60 {
        motion(&mut p, 0., 0., false, t);
    }
    motion(&mut p, 0., 0.2, false, 59);
    p.gait.run = crate::model::Gait::STEPS;
    let z = p.pos.z;
    motion(&mut p, 0., -0.2, false, 60);
    assert!(p.vertical_speed < 0. && p.pos.z > z);
    let mut p = Player {
        pos: Pos::new(5100., 300., 4100.),
        ..Default::default()
    };
    p.gait.airborne = true;
    motion(&mut p, 0.1, 0.1, false, 1);
    assert!(p.pos.x > 5100. && p.pos.z > 4100.);
}
