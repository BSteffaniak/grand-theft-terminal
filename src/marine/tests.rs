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
