use super::*;
fn at(p: Pos) -> Game {
    Game {
        players: vec![Player {
            pos: p,
            hp: 100,
            ..Default::default()
        }],
        ..Default::default()
    }
}
fn interact() -> Input {
    Input {
        action: 'e',
        ..Default::default()
    }
}
#[test]
fn roof_rental_is_exclusive_and_releases_on_exit() {
    let mut g = at(fields()[0].pad);
    g.players.push(g.players[0].clone());
    assert!(prompt(&g, 0).unwrap().contains("board"));
    assert!(ride(&mut g, 0, interact()));
    assert_eq!(
        g.changes,
        std::collections::BTreeMap::from([
            ("flight:0:mode".into(), 1),
            ("flight:0:nav".into(), 1),
            ("flight:0:origin".into(), 0),
            ("flight:0:speed".into(), 0),
        ])
    );
    assert_eq!(g.players[0].pos, fields()[0].pad);
    assert!(ride(&mut g, 1, interact()));
    assert!(mounted(&g, 0) && !mounted(&g, 1));
    assert!(ride(&mut g, 0, interact()));
    assert!(!mounted(&g, 0));
    assert!(g.changes.is_empty());
    assert!(ride(&mut g, 1, interact()));
    assert_eq!(mode(&g, 1), Some(Heli));
}
#[test]
fn helicopter_to_suit_to_canopy() {
    let pad = fields()[0].pad;
    let mut g = at(pad);
    assert!(ride(&mut g, 0, interact()));
    for _ in 0..40 {
        assert!(ride(
            &mut g,
            0,
            Input {
                strafe: 1.,
                ..Default::default()
            }
        ));
    }
    assert!(g.players[0].pos.y > pad.y + 18.);
    ride(&mut g, 0, interact());
    assert_eq!(mode(&g, 0), Some(Suit));
    let before = g.players[0].pos;
    ride(&mut g, 0, interact());
    assert_eq!(mode(&g, 0), Some(Chute));
    assert!(g.players[0].pos.y < before.y);
    assert!(g.players[0].pos.z > before.z);
    let mut shapes = vec![];
    blocks(&g, 0, &mut shapes);
    assert!(shapes.iter().any(|b| b.pos.y > before.y + 4.));
    for _ in 0..1200 {
        if !ride(&mut g, 0, Input::default()) {
            break;
        }
    }
    assert!(!mounted(&g, 0));
    assert_eq!(world::relocate(g.players[0].pos, g.tick), g.players[0].pos);
}
#[test]
fn runway_roll_then_automatic_rotation() {
    for f in &fields()[1..] {
        let start = f.plane.unwrap();
        let mut g = crate::fresh(1);
        g.players[0].pos = start;
        assert_eq!(deck(start), start.y, "{} threshold", f.name);
        assert_eq!(deck(f.pad), f.pad.y, "{} pad", f.name);
        crate::advance(&mut g, &[interact()]);
        assert_eq!(mode(&g, 0), Some(Plane));
        for tick in 1..=45 {
            crate::advance(
                &mut g,
                &[Input {
                    forward: 1.,
                    ..Default::default()
                }],
            );
            assert_eq!(
                mode(&g, 0),
                Some(Plane),
                "{} tick {tick}: {}",
                f.name,
                g.players[0].msg
            );
            if tick == 10 {
                let pos = g.players[0].pos;
                assert!(pos.z > start.z && (pos.y - deck(pos)).abs() < 0.1);
            }
        }
        let p = g.players[0].pos;
        assert!(
            p.z > start.z + 20. && p.y > start.y + 4.,
            "{}: {:?} -> {:?}",
            f.name,
            start,
            p
        );
        let speed = get(&g, 0, "speed");
        crate::advance(
            &mut g,
            &[Input {
                turn: 1.,
                strafe: 1.,
                forward: -1.,
                ..Default::default()
            }],
        );
        assert!(
            g.players[0].pos.x > p.x && g.players[0].pos.y > p.y && get(&g, 0, "speed") < speed
        );
        crate::advance(
            &mut g,
            &[Input {
                action: 'x',
                ..Default::default()
            }],
        );
        assert!(!mounted(&g, 0));
        assert_eq!(g.players[0].pos, f.pad);
    }
}
#[test]
fn integrated_roof_flight_and_glide_controls() {
    let mut g = crate::fresh(1);
    let pad = fields()[0].pad;
    g.players[0].pos = pad;
    crate::advance(&mut g, &[interact()]);
    assert_eq!(mode(&g, 0), Some(Heli));
    for _ in 0..40 {
        crate::advance(
            &mut g,
            &[Input {
                strafe: 1.,
                ..Default::default()
            }],
        );
    }
    let high = g.players[0].pos;
    assert!(high.y > pad.y + 19.);
    let nav = get(&g, 0, "nav");
    crate::advance(
        &mut g,
        &[Input {
            action: 'f',
            turn: 1.,
            forward: 1.,
            strafe: -1.,
            ..Default::default()
        }],
    );
    let p = g.players[0].pos;
    assert_ne!(get(&g, 0, "nav"), nav);
    assert!(p.x > high.x && p.z > high.z && p.y < high.y);
    crate::advance(&mut g, &[interact()]);
    assert_eq!(mode(&g, 0), Some(Suit));
    for m in [Suit, Chute] {
        if m == Chute {
            crate::advance(&mut g, &[interact()]);
        }
        assert_eq!(mode(&g, 0), Some(m));
        let from = g.players[0].pos;
        crate::advance(
            &mut g,
            &[Input {
                turn: -1.,
                forward: 1.,
                ..Default::default()
            }],
        );
        let fast = g.players[0].pos;
        crate::advance(
            &mut g,
            &[Input {
                turn: -1.,
                forward: -1.,
                ..Default::default()
            }],
        );
        let slow = g.players[0].pos;
        assert!(fast.dist(from) > slow.dist(fast) && slow.x < fast.x);
        assert!(from.y - fast.y > fast.y - slow.y && slow.y < fast.y);
    }
}
#[test]
fn impact_blocks_tower_entry_and_wrong_floor_boarding() {
    let mut g = at(world::spawn());
    assert!(!ride(&mut g, 0, interact()));
    assert!(obstructed(&g, 0, world::spawn(), Plane));
    g.players[0].pos = fields()[0].pad;
    g.players[0].train = Some(0);
    assert!(!ride(&mut g, 0, interact()));
}
