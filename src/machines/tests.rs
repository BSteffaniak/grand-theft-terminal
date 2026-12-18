use super::*;
use crate::model::{Car, Player};
fn game(r: Rig) -> Game {
    let p = Player {
        pos: r.start().p,
        ..Default::default()
    };
    Game {
        players: vec![p.clone(), p],
        ..Default::default()
    }
}
fn key(action: char) -> Input {
    Input {
        action,
        ..Default::default()
    }
}
#[test]
fn rider_rechecks_saved_pose_in_fleet_order() {
    let mut g = game(Hook);
    let pose = Pose {
        p: Pos::new(17.125, 2., -3.5),
        yaw: 0.75,
    };
    g.players[0].pos = pose.p;
    for r in [Bed, Hook] {
        r.save(&mut g, pose);
        r.set(&mut g, "seat", 1);
    }
    let (r, t) = rider(&g, 0).unwrap();
    assert_eq!(r, Hook);
    assert_eq!(t.p, pose.p);
    assert_eq!(t.yaw.to_bits(), pose.yaw.to_bits());
    g.changes.insert("service/machines/0/y".into(), 4000);
    assert_eq!(rider(&g, 0).unwrap().0, Bed);
    Bed.set(&mut g, "seat", 0);
    assert!(!g.changes.contains_key("service/machines/1/seat"));
    assert!(!mounted(&g, 0));
}

#[test]
fn seat_is_exclusive_and_released() {
    let mut g = game(Fork);
    assert!(ride(&mut g, 0, key('e')));
    assert!(mounted(&g, 0));
    assert!(!ride(&mut g, 1, key('e')));
    assert!(ride(&mut g, 0, key('e')));
    assert!(!mounted(&g, 0));
    assert!(ride(&mut g, 1, key('e')));
}
#[test]
fn winches_move_the_original_fleet_slot() {
    for r in [Hook, Bed] {
        let mut g = game(r);
        let t = r.start();
        let pos = t.floor(0., -r.length() - 2.6);
        g.cars.push(Car {
            pos,
            ..Default::default()
        });
        g.players[1].car = Some(0);
        r.operate(&mut g, t, 0);
        assert!(!r.active(&g));
        g.players[1].car = None;
        r.operate(&mut g, t, 0);
        assert!(r.active(&g));
        let end = Pose {
            p: t.floor(0., 1.),
            ..t
        };
        assert!(r.follow(&mut g, end));
        assert!(g.cars[0].pos.dist(pos) > 0.5);
        r.operate(&mut g, end, 0);
        assert!(!r.active(&g));
        assert_eq!(g.cars.len(), 1);
        assert!(g.cars[0].pos.dist(end.p) > 4.);
    }
}
#[test]
fn implements_change_the_world() {
    for r in [Fork, Blade, Tractor] {
        let mut g = game(r);
        let t = r.start();
        let old = r.cargo(&g);
        r.operate(&mut g, t, 0);
        assert!(r.active(&g));
        let end = Pose {
            p: t.floor(0., 0.8),
            ..t
        };
        assert!(r.follow(&mut g, end));
        assert!(r.cargo(&g).p.dist(old.p) > 0.4);
        r.operate(&mut g, end, 0);
        assert!(!r.active(&g));
    }
}
#[test]
fn no_fare_for_reopening_doors() {
    let mut g = game(Bus);
    for n in [0, 0, 1, 1] {
        let (x, z) = STOPS[n];
        Bus.operate(
            &mut g,
            Pose {
                p: ground(x, z),
                yaw: 0.,
            },
            0,
        );
    }
    assert_eq!(g.players[0].cash, 12);
    assert_eq!(Bus.stop(&g), 2);
}
#[test]
fn trailer_respects_marine_ownership() {
    let mut g = game(Launch);
    let key = "service/marine/0/seat";
    g.changes.insert(key.into(), 2);
    Launch.operate(&mut g, Launch.start(), 0);
    assert!(!Launch.ski(&g));
    assert_eq!(g.changes[key], 2);
    g.changes.remove(key);
    Launch.operate(&mut g, Launch.start(), 0);
    assert!(Launch.ski(&g));
    g.changes.remove(key);
    assert!(!Launch.ski(&g));
}
