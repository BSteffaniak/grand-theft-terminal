use super::*;
use crate::model::Player;
fn game(pos: Pos) -> Game {
    Game {
        players: vec![Player {
            pos,
            ..Default::default()
        }],
        ..Default::default()
    }
}
fn go(p: &mut Pos, x: f32, z: f32) {
    *p = walk(*p, x - p.x, z - p.z, 0);
    assert!(p.dist(Pos::new(x, 0., z)) < 0.01, "{p:?} expected {x},{z}")
}
#[test]
fn sixth_floor_to_station_and_back() {
    let mut p = spawn();
    go(&mut p, 24., 27.);
    for f in (0..5).rev() {
        go(&mut p, 18., 27.);
        go(&mut p, 18., 34.);
        go(&mut p, 14., 34.);
        go(&mut p, 14., 20.);
        go(&mut p, 18., 20.);
        go(&mut p, 18., 27.);
        assert!((p.y - f as f32 * STOREY).abs() < 0.01);
    }
    go(&mut p, 24., 27.);
    go(&mut p, 24., 0.);
    go(&mut p, 0., 0.);
    assert!(!inside(p));
    go(&mut p, 24., 0.);
    go(&mut p, 24., 27.);
    for _ in 0..5 {
        go(&mut p, 18., 27.);
        go(&mut p, 18., 20.);
        go(&mut p, 14., 20.);
        go(&mut p, 14., 34.);
        go(&mut p, 18., 34.);
        go(&mut p, 18., 27.);
    }
    go(&mut p, 24., 27.);
    go(&mut p, 24., 33.);
    assert!((p.y - spawn().y).abs() < 0.01);
}
#[test]
fn lift_interlocked_and_idle() {
    let mut g = game(Pos::new(33., 0., 23.));
    assert!(interact(&mut g, 0));
    for t in 1..=LEG {
        g.tick = t;
        g.players[0].pos = walk(g.players[0].pos, 0., 0., t);
        if t == 100 {
            let p = g.players[0].pos;
            assert!(p.y > 0. && p.y < STOREY);
            assert!(walk(p, 0., -6., t).z > 24.);
        }
    }
    assert!(interact(&mut g, 0));
    assert_eq!(g.players[0].pos, Pos::new(33., STOREY, 23.));
    assert!(walk(Pos::new(33., 0., 23.), 0., 4., LEG).z < 24.);
}
#[test]
fn room_is_persistent_and_walls_stop_motion() {
    let mut g = game(spawn());
    assert!(interact(&mut g, 0));
    assert!(inside(walk(spawn(), 0., -60., 0)));
    let saved = serde_json::to_vec(&g).unwrap();
    let mut restored: Game = serde_json::from_slice(&saved).unwrap();
    assert!(interact(&mut restored, 0));
    assert_eq!(restored.changes.values().copied().next(), Some(0));
}
#[test]
fn over_and_under() {
    let mut high = Pos::new(-32., height(-32., 120.), 120.);
    let mut low = Pos::new(0., height(0., 110.), 110.);
    go(&mut high, 0., 120.);
    go(&mut low, 0., 120.);
    assert!((high.y - low.y - 5.).abs() < 0.01);
    go(&mut high, 32., 120.);
    go(&mut low, 0., 130.);
}
#[test]
fn parcels_and_stream_budget() {
    validate().unwrap();
    for i in -10..=10 {
        let x = i as f32 * 480.;
        assert_eq!(height(x, -16.), 0.);
        assert_eq!(height(x, 16.), 0.);
    }
    for p in [spawn(), Pos::default(), Pos::new(480., 0., 120.)] {
        let mut b = vec![];
        blocks(&game(p), 0, &mut b);
        assert!(!b.is_empty() && b.len() < 2000, "{}", b.len());
        assert!(b.iter().all(|v| v.pos.dist(p) < 180.));
    }
}
