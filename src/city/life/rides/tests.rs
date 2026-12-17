use super::*;

fn at(c: &Course) -> Game {
    Game {
        players: vec![crate::model::Player {
            pos: ground(c.station.0, c.station.1),
            hp: 100,
            ..Default::default()
        }],
        ..Default::default()
    }
}
fn press(g: &mut Game) {
    crate::advance(
        g,
        &[Input {
            action: 'e',
            ..Default::default()
        }],
    );
}
fn reload(g: &Game) -> Game {
    let dir = std::env::temp_dir().join(format!(
        "gtt-trial-{}-{}-{}",
        std::process::id(),
        g.tick,
        get(g, &mode(0))
    ));
    std::fs::create_dir(&dir).unwrap();
    crate::store::save(&dir, g).unwrap();
    let loaded = crate::store::load(&dir).unwrap().unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(loaded.players[0].pos, g.players[0].pos);
    assert_eq!(loaded.changes, g.changes);
    loaded
}
#[test]
fn both_trials_through_live_controls_reload_and_pay_once() {
    for c in [&JADE, &MILL] {
        let mut g = at(c);
        let hint = crate::prompt(&g, 0);
        assert!(hint.contains(c.name), "{hint}");
        press(&mut g);
        assert!(crate::city::motor_rider(&g, 0));
        let mut leaned = false;
        for t in 0..c.seconds * 30 {
            let Some((x, z)) = c.target(&g, 0) else { break };
            let p = &g.players[0];
            let delta = (x - p.pos.x).atan2(z - p.pos.z) - p.yaw;
            let turn = if delta.sin().abs() < 0.03 {
                0.
            } else {
                delta.sin().signum()
            };
            let forward = if speed(&g, 0) < if c.mode == MOTO { 17. } else { 10. } {
                1.
            } else {
                0.
            };
            crate::advance(
                &mut g,
                &[Input {
                    forward,
                    turn,
                    ..Default::default()
                }],
            );
            leaned |= bank(&g, 0).abs() > 0.08;
            if t == 75 {
                g = reload(&g);
            }
            if t == 95 {
                let mut blocks = vec![];
                ride_blocks(&g, 0, &mut blocks);
                assert!(blocks.len() > 40);
                if c.mode == BOAT {
                    assert!(blocks.iter().any(|b| b.color == 0xe4fffa))
                } else {
                    assert!(blocks.iter().any(|b| b.wheel))
                }
            }
        }
        let pay = g.players[0].cash;
        assert!(
            matches!(pay, 60 | 120),
            "{} {:?} gate {} v {} yaw {}",
            c.name,
            g.players[0].pos,
            get(&g, &field(0, "gate")),
            speed(&g, 0),
            g.players[0].yaw
        );
        assert!(leaned);
        g = reload(&g);
        assert!(get(&g, &c.best(0)) > 0);
        crate::advance(&mut g, &[Input::default()]);
        assert_eq!(g.players[0].cash, pay);
        press(&mut g);
        assert!(!motor_rider(&g, 0));
        if c.mode == BOAT {
            assert!(near(g.players[0].pos, c.station))
        }
    }
}
#[test]
fn trials_reserve_seats_timeout_and_clear_on_transfer() {
    for c in [&JADE, &MILL] {
        let mut g = at(c);
        g.players.push(g.players[0].clone());
        let e = Input {
            action: 'e',
            ..Default::default()
        };
        crate::advance(&mut g, &[e, e]);
        assert!(motor_rider(&g, 0) && !motor_rider(&g, 1));
        set(&mut g, &field(0, "time"), c.seconds * 30);
        crate::advance(&mut g, &[]);
        assert!(c.target(&g, 0).is_none());
        assert_eq!(g.players[0].cash, 0);
        g.players[0].train = Some(0);
        super::super::advance(&mut g);
        assert!(!motor_rider(&g, 0));
        assert_eq!(get(&g, &field(0, "time")), 0);
    }
}
#[test]
fn jade_passenger_can_request_and_leave_with_motorcycle_active() {
    let mut g = at(&JADE);
    g.players.push(crate::model::Player {
        pos: ground(25., 87.6),
        hp: 100,
        ..Default::default()
    });
    let e = Input {
        action: 'e',
        ..Default::default()
    };
    let idle = Input::default();
    assert!(crate::prompt(&g, 1).starts_with("E board Jade 1"));
    crate::advance(&mut g, &[e, e]);
    let coach = g.changes["places:1:jade"];
    while g.tick < 930 {
        let request = if g.tick == 400 { e } else { idle };
        let drive = Input {
            forward: if g.tick < 50 { 1. } else { 0. },
            ..idle
        };
        crate::advance(&mut g, &[drive, request]);
        assert_eq!(g.changes["places:1:jade"], coach);
        assert!(motor_rider(&g, 0) && !motor_rider(&g, 1));
        assert!(street_prompt(&g, 1).is_none());
    }
    assert_eq!(crate::prompt(&g, 1), "E leave · Lantern Court");
    crate::advance(&mut g, &[idle, e]);
    assert!(!g.changes.contains_key("places:1:jade"));
    assert_eq!(g.players[1].pos, crate::buses::lantern());
    assert!(motor_rider(&g, 0));
}

#[test]
fn motorcycle_stops_for_a_car_on_its_own_deck() {
    let mut g = at(&JADE);
    press(&mut g);
    let start = g.players[0].pos;
    let (s, c) = g.players[0].yaw.sin_cos();
    let obstacle = ground(start.x + 10. * s, start.z + 10. * c);
    g.cars.push(Car {
        pos: obstacle,
        ..Default::default()
    });
    let throttle = Input {
        forward: 1.,
        ..Default::default()
    };
    for _ in 0..90 {
        assert!(street_ride(&mut g, 0, throttle));
        assert!(g.players[0].pos.dist(obstacle) >= 2.25);
    }
    assert!(g.players[0].pos.dist(start) > 7.);
    assert_eq!(speed(&g, 0), 0.);
    g.cars[0].pos.y += 5.;
    for _ in 0..30 {
        street_ride(&mut g, 0, throttle);
    }
    assert!(g.players[0].pos.dist(start) > 10.);
}

#[test]
fn scene_uses_one_seated_body_instead_of_walking_avatar() {
    for (course, coat) in [(&JADE, 0xb53e28), (&MILL, 0xff7029)] {
        let mut g = at(course);
        press(&mut g);
        let (blocks, local) = crate::scene::with_avatar(&g, 0);
        assert_eq!(local, blocks.len(), "standing avatar on ride");
        assert_eq!(
            blocks
                .iter()
                .filter(|b| b.shape == crate::model::Shape::Jacket
                    && b.color == coat
                    && b.pos.dist(g.players[0].pos) < 0.5)
                .count(),
            1
        );
        press(&mut g);
        let (blocks, local) = crate::scene::with_avatar(&g, 0);
        assert!(local < blocks.len());
    }
}

#[test]
fn directions_do_not_take_e_and_banks_stop_motion() {
    for c in [&JADE, &MILL] {
        let mut g = at(c);
        g.players[0].pos.x -= 7.;
        assert!(street_prompt(&g, 0).unwrap().contains(c.name));
        assert!(!street_ride(
            &mut g,
            0,
            Input {
                action: 'e',
                ..Default::default()
            }
        ));
        g = at(c);
        press(&mut g);
        g.players[0].yaw = PI;
        for _ in 0..90 {
            crate::advance(
                &mut g,
                &[Input {
                    forward: 1.,
                    ..Default::default()
                }],
            );
        }
        let p = g.players[0].pos;
        if c.mode == BOAT {
            assert!(water::safe(p.x, p.z, PI))
        } else {
            assert!(world::road_distance(p.x, p.z) <= 6.2)
        }
        assert_eq!(speed(&g, 0), 0.);
        assert_eq!(get(&g, &field(0, "gate")), 0);
    }
}
