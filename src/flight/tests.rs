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
        let mut g = at(start);
        assert!(ride(&mut g, 0, interact()));
        assert_eq!(mode(&g, 0), Some(Plane));
        for _ in 0..45 {
            assert!(ride(
                &mut g,
                0,
                Input {
                    forward: 1.,
                    ..Default::default()
                }
            ));
        }
        let p = g.players[0].pos;
        assert!(
            p.z > start.z + 20. && p.y > start.y + 4.,
            "{}: {:?} -> {:?}",
            f.name,
            start,
            p
        );
        ride(
            &mut g,
            0,
            Input {
                action: 'x',
                ..Default::default()
            },
        );
        assert!(!mounted(&g, 0));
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
