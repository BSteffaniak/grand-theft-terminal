use super::*;
use crate::model::Car;

fn at(pos: Pos) -> Game {
    Game {
        players: vec![
            Player {
                pos,
                hp: 100,
                ..Default::default()
            };
            2
        ],
        ..Default::default()
    }
}
fn key(action: char) -> Input {
    Input {
        action,
        ..Default::default()
    }
}
fn tick(g: &mut Game, cmd: Input) {
    g.tick += 1;
    assert!(ride(g, 0, cmd));
}

#[test]
fn duplicate_seats_keep_first_valid_boat_and_clear_all_stale_fields() {
    let mut g = at(BAYS[0].point(0., 16.));
    g.changes.insert("service/marine/1/seat".into(), 2);
    let other = g.changes.clone();
    for n in [0, 3, 5] {
        for field in ["seat", "x", "z", "yaw", "speed"] {
            g.changes.insert(format!("service/marine/{n}/{field}"), 1);
        }
    }
    let before = g.changes.clone();
    assert!(Boat::rider_or_release(&mut g, 0) == Boat::all().next());
    assert_eq!(g.changes, before);
    g.players[0].pos = Pos::default();
    assert!(Boat::rider_or_release(&mut g, 0).is_none());
    assert_eq!(g.changes, other);
}

#[test]
fn shore_to_deep_and_back() {
    let b = BAYS[0];
    let mut g = at(b.point(0., 3.));
    g.players[0].yaw = b.yaw;
    tick(&mut g, Input::default());
    assert!(!mounted(&g, 0));
    assert_eq!(g.players[0].pos.y, -depth(g.players[0].pos));
    for _ in 0..180 {
        tick(
            &mut g,
            Input {
                forward: 1.,
                ..Default::default()
            },
        );
    }
    assert!(mounted(&g, 0));
    for _ in 0..60 {
        tick(
            &mut g,
            Input {
                handbrake: true,
                ..Default::default()
            },
        );
    }
    assert!(g.players[0].pos.y < FLOAT - 1.);
    for _ in 0..120 {
        tick(&mut g, Input::default());
    }
    assert!((g.players[0].pos.y - FLOAT).abs() < 0.01);
    for _ in 0..300 {
        if !ride(
            &mut g,
            0,
            Input {
                forward: -1.,
                ..Default::default()
            },
        ) {
            break;
        }
    }
    assert_eq!(depth(g.players[0].pos), 0.);
    assert!(!mounted(&g, 0));
}

#[test]
fn dry_ground_and_canal_are_not_sea() {
    for p in [Pos::default(), Pos::new(4488., -0.32, 240.)] {
        let mut g = at(p);
        assert!(!ride(&mut g, 0, key('e')));
        assert!(prompt(&g, 0).is_none());
        assert!(!mounted(&g, 0));
        assert!(g.changes.is_empty());
    }
}

#[test]
fn deep_water_ejects_driver_not_overhead_traffic() {
    let mut g = at(BAYS[1].buoy());
    g.players[0].car = Some(0);
    g.cars.push(Car {
        pos: Pos {
            y: 3.,
            ..g.players[0].pos
        },
        speed: 10.,
        ..Default::default()
    });
    assert!(!ride(&mut g, 0, Input::default()));
    g.cars[0].pos.y = 0.;
    tick(&mut g, Input::default());
    assert_eq!(g.players[0].car, None);
    assert_eq!(g.cars[0].speed, 0.);
    assert_eq!(g.players[0].pos.y, FLOAT);
}

#[test]
fn station_storage_occupancy_and_anchor() {
    for b in Boat::all() {
        let mut g = at(b.dock());
        tick(&mut g, key('f'));
        assert!(b.stored(&g));
        tick(&mut g, key('e'));
        assert_eq!(b.owner(&g), Some(0));
        ride(&mut g, 1, key('e'));
        assert_eq!(b.owner(&g), Some(0));
        for _ in 0..120 {
            tick(
                &mut g,
                Input {
                    forward: 1.,
                    ..Default::default()
                },
            );
        }
        let q = g.players[0].pos;
        assert!(q.dist(b.dock()) > 20.);
        tick(&mut g, key('e'));
        assert!(b.owner(&g).is_none());
        assert!(b.pose(&g).0.dist(q) < 0.02);
        tick(&mut g, key('e'));
        assert_eq!(b.owner(&g), Some(0));
        let mut out = Vec::new();
        blocks(&g, 0, &mut out);
        assert!(!out.is_empty());
    }
}

#[test]
fn jet_ski_jumps_and_lands() {
    let b = BAYS[0];
    let mut g = at(b.point(0., 0.));
    tick(&mut g, key('e'));
    for _ in 0..180 {
        if g.players[0].pos.dist(b.crest()) < 6. {
            break;
        }
        tick(
            &mut g,
            Input {
                forward: 1.,
                ..Default::default()
            },
        );
    }
    tick(
        &mut g,
        Input {
            handbrake: true,
            ..Default::default()
        },
    );
    assert!(g.players[0].pos.y > 0.);
    for _ in 0..45 {
        tick(&mut g, Input::default());
    }
    assert_eq!(g.players[0].pos.y, 0.);
}

#[test]
fn discovery_requires_depth_and_pays_once_per_seat() {
    for b in BAYS {
        let mut g = at(b.buoy());
        tick(&mut g, key('e'));
        assert_eq!(g.players[0].cash, 0);
        for _ in 0..300 {
            tick(
                &mut g,
                Input {
                    handbrake: true,
                    ..Default::default()
                },
            );
        }
        assert!(prompt(&g, 0).unwrap().contains(b.wreck));
        g.players[1].pos = g.players[0].pos;
        tick(&mut g, key('e'));
        tick(&mut g, key('e'));
        assert_eq!(g.players[0].cash, 150);
        assert!(ride(&mut g, 1, key('e')));
        assert_eq!(g.players[1].cash, 150);
    }
}

#[test]
fn north_quay_sail_crosses_the_fairway_and_passes_under_lock_bridge() {
    let bay = BAYS[2];
    let mut g = at(bay.point(12., 0.));
    tick(&mut g, key('e'));
    let sail = Boat::rider(&g, 0).unwrap();
    assert!(sail.sail());
    for _ in 0..1300 {
        tick(
            &mut g,
            Input {
                forward: 1.,
                ..Default::default()
            },
        );
        if g.players[0].pos.z < -7060. {
            break;
        }
    }
    let p = g.players[0].pos;
    assert!(p.z < -7060., "grounded before Lock Bridge: {p:?}");
    assert_eq!(p.y, 0.);
    tick(&mut g, key('e'));
    assert!(mounted(&g, 0) && sail.owner(&g).is_none());
    assert!(prompt(&g, 0).unwrap().contains("board sailboat"));
    tick(&mut g, key('e'));
    assert_eq!(sail.owner(&g), Some(0));
    // Chime Island is not a shortcut between the channels.
    assert_eq!(depth(Pos::new(2960., 0., -7052.)), 0.);
}

#[test]
fn swim_and_dive_inside_sunhaven_spit() {
    // Survey (270,142), inside the hooked spit, well west of the ocean.
    let start = Pos::new(4040., 0., -6044.);
    let mut g = at(start);
    assert_eq!(level(start), Some(0.));
    for _ in 0..60 {
        tick(
            &mut g,
            Input {
                forward: 1.,
                handbrake: true,
                ..Default::default()
            },
        );
    }
    let p = g.players[0].pos;
    assert!(mounted(&g, 0) && p.dist(start) > 4. && p.y < -3., "{p:?}");
    assert!(p.y >= world::height(p.x, p.z));
    for _ in 0..150 {
        tick(&mut g, Input::default());
    }
    assert!((g.players[0].pos.y - FLOAT).abs() < 0.01);
}

#[test]
fn redstone_swims_above_sea_level_but_not_on_the_span() {
    let mut g = at(Pos::new(-6592., 110., 141.));
    assert_eq!(level(g.players[0].pos), Some(40.));
    assert!(!ride(&mut g, 0, Input::default()));
    g.players[0].pos.y = 40.;
    for _ in 0..80 {
        tick(
            &mut g,
            Input {
                handbrake: true,
                forward: 1.,
                ..Default::default()
            },
        );
    }
    let p = g.players[0].pos;
    assert!(p.z > 146. && p.y > 0. && p.y < 36.);
    assert_eq!(p.y, world::height(p.x, p.z));
    assert!(prompt(&g, 0).unwrap().contains("Dive"));
    let mut out = Vec::new();
    blocks(&g, 0, &mut out);
    assert!(out.iter().any(|b| b.shape == crate::model::Shape::Glass));
    for _ in 0..120 {
        tick(&mut g, Input::default());
    }
    assert!((g.players[0].pos.y - (40. + FLOAT)).abs() < 0.01);
}
