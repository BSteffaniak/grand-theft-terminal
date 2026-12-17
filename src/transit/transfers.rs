use super::*;
use crate::{model::Player, world};

fn use_door(g: &mut Game) -> bool {
    ride(
        g,
        0,
        Input {
            action: 'e',
            ..Input::default()
        },
    )
}
fn walk_to(g: &mut Game, x: f32, z: f32) {
    for _ in 0..500 {
        let p = g.players[0].pos;
        let dx = x - p.x;
        let dz = z - p.z;
        if dx.hypot(dz) < 0.01 {
            return;
        }
        let scale = 0.1 / dx.hypot(dz).max(0.1);
        g.tick += 1;
        g.players[0].pos = world::walk(p, dx * scale, dz * scale, g.tick);
    }
    panic!("transfer blocked at {:?}", g.players[0].pos);
}
fn board(g: &mut Game, line: Line, heading: &str) {
    for _ in 0..=2 * LEG {
        g.tick += 1;
        let text = prompt(g, 0).expect("departure board");
        assert!(
            text.contains(line.label()) && text.contains(heading),
            "{text}"
        );
        if text.contains("E board") {
            assert!(use_door(g));
            assert!(Line::for_id(g.players[0].train.unwrap()) == line);
            return;
        }
        assert!(!use_door(g));
    }
    panic!("no departure");
}
fn travel(g: &mut Game, legs: u64) {
    let end = (g.tick / LEG + legs) * LEG;
    while g.tick < end {
        g.tick += 1;
        if g.tick == end {
            assert!(use_door(g));
        } else {
            assert!(ride(g, 0, Input::default()));
        }
    }
    let p = &g.players[0];
    assert_eq!(p.train, None);
    assert_eq!(p.pos.y, world::height(p.pos.x, p.pos.z));
}

#[test]
fn missed_ridge_pulse_to_two_front_doors() {
    for home in [24., 184.] {
        let (missed, _) = connections::ridge_doors(0, -480., 1.);
        let close = Run::at(0, missed).departure() - HZ;
        let (next, opens) = connections::ridge_doors(close, -480., 1.);
        let platform = Pos::new(-480., world::height(-480., 6.), 6.);
        let mut g = Game {
            tick: close,
            players: vec![Player {
                pos: platform,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_ne!(missed, next);
        assert!(prompt(&g, 0).unwrap().contains("Doors closed"));
        while g.tick < opens {
            assert!(!use_door(&mut g));
            assert_eq!(g.players[0].pos, platform);
            g.tick += 1;
        }
        assert!(use_door(&mut g));
        assert_eq!(g.players[0].train, Some(next));
        travel(&mut g, 1);
        assert_eq!(station(g.players[0].pos.x), "Salt Exchange");
        walk_to(&mut g, 0., 15.);
        walk_to(&mut g, 24., 15.);
        if home != 24. {
            // Follow the audited Ridge sidewalk, not a straight line through facades.
            let route =
                world::urban::accessible_walk(Pos::new(24., 0., 18.), Pos::new(home, 0., 18.))
                    .unwrap();
            for q in route {
                walk_to(&mut g, q.x, q.z);
                assert!((g.players[0].pos.y - q.y).abs() < 0.01);
            }
        }
        let wall = Pos::new(home + 4., 0., 15.);
        assert!(!world::inside(world::walk(wall, 0., 6., g.tick)));
        walk_to(&mut g, home, 20.);
        assert!(world::inside(g.players[0].pos));
        eprintln!(
            "Ridge {missed} missed at {close}, {next} at {opens}, home {home} at {}",
            g.tick
        );
    }
}

#[test]
fn ridge_to_north_to_coast_on_foot() {
    let mut g = Game {
        players: vec![Player {
            pos: Pos::new(0., 0., -6.),
            ..Player::default()
        }],
        ..Game::default()
    };
    board(&mut g, Line::Ridge, "West");
    travel(&mut g, 1);
    assert!(prompt(&g, 0).unwrap().contains("32m N"));
    walk_to(&mut g, -474., 32.);
    board(&mut g, Line::North, "South");
    let id = g.players[0].train.unwrap();
    for _ in 0..360 {
        g.tick += 1;
        assert!(ride(
            &mut g,
            0,
            Input {
                forward: 1.,
                strafe: 1.,
                ..Input::default()
            }
        ));
    }
    let p = g.players[0].pos;
    let base = train_pos(g.tick, id);
    assert!((p.z - base.z - 8.4).abs() < 0.01 && (p.x - base.x - 1.2).abs() < 0.01);
    assert!(use_door(&mut g));
    assert_eq!(g.players[0].train, Some(id));
    travel(&mut g, 2);
    assert!(prompt(&g, 0).unwrap().contains("Coast 32m S"));
    walk_to(&mut g, -480., -954.);
    board(&mut g, Line::Coast, "East");
    travel(&mut g, 3);
    assert_eq!(world::district(g.players[0].pos), "Glass Mile");
    assert!(prompt(&g, 0).unwrap().contains("Prism Link"));
}

#[test]
fn each_new_berth_has_a_train_platform_and_return_service() {
    assert_eq!(TRAIN_COUNT, 66);
    for line in [Line::North, Line::Coast] {
        let mut g = Game {
            players: vec![Player::default()],
            ..Game::default()
        };
        for k in 0..line.legs() * 2 {
            g.tick = LEG * k as u64;
            let run = Run::at(g.tick, line.first());
            let side = 6. * run.dir;
            g.players[0].pos = line.world(run.x, line.ground(run.x, side), side);
            let mut scene = Vec::new();
            blocks(&g, 0, &mut scene);
            assert!(
                scene
                    .iter()
                    .any(|b| b.color == line.color() && b.size.x.max(b.size.z) == 28.)
            );
            assert!(
                scene
                    .iter()
                    .any(|b| b.pos.dist(run.pos()) < 0.01 && b.size.x.max(b.size.z) == 18.)
            );
            assert!(use_door(&mut g));
            assert_eq!(g.players[0].train, Some(line.first()));
            assert!(use_door(&mut g));
            assert!(
                train_pos(g.tick + LEG - 1, line.first())
                    .dist(train_pos(g.tick + LEG, line.first()))
                    < 0.05
            );
        }
    }
}

#[test]
fn switchback_forecast_uses_approach_walk_and_real_capacity() {
    let mut g = Game {
        players: vec![Player {
            pos: Line::Ridge.platform(0., -1.),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(use_door(&mut g));
    g.tick = LEG - 5 * HZ;
    let hint = prompt(&g, 0).unwrap();
    assert!(
        hint.contains("Arriving: Switchback in 5s") && hint.contains("S Missed · ~65s"),
        "{hint}"
    );
    let (south, _, _) = forecast(&g, Line::North, 32., -1., 2 * LEG, None).unwrap();
    g.players.extend(vec![
        Player {
            train: Some(south.id),
            ..Default::default()
        };
        CAPACITY
    ]);
    assert!(prompt(&g, 0).unwrap().contains("S Full · ~125s"));
    g.tick = LEG;
    assert!(use_door(&mut g));
    assert!(g.players[0].msg.contains("S Full · ~120s"));
    walk_to(&mut g, -474., 32.);
    g.tick = 2 * LEG;
    assert!(!use_door(&mut g));
    g.tick = 3 * LEG;
    assert!(use_door(&mut g));
    assert_ne!(g.players[0].train, Some(south.id));
}

#[test]
fn platform_closure_blocks_only_new_boardings_on_its_own_level_and_side() {
    let mut g = Game {
        players: vec![
            Player {
                pos: Line::Ridge.platform(0., 1.),
                ..Default::default()
            };
            2
        ],
        ..Default::default()
    };
    assert!(use_door(&mut g));
    let cut = "service/street/closure/0/0/60";
    g.changes.insert(cut.into(), 90);
    assert!(prompt(&g, 0).unwrap().contains("exit only"));
    assert!(use_door(&mut g));
    assert!(!use_door(&mut g));
    assert!(prompt(&g, 0).unwrap().contains("Boarding suspended"));
    #[cfg(feature = "client")]
    assert!(planner::rides(&g, 0, Some(21), 1).is_empty());
    g.players[1].pos = Line::Ridge.platform(0., -1.);
    assert!(ride(
        &mut g,
        1,
        Input {
            action: 'e',
            ..Default::default()
        }
    ));
    g.changes.remove(cut);
    g.changes
        .insert("service/street/closure/0/40/60".into(), 90);
    assert!(use_door(&mut g));
}
