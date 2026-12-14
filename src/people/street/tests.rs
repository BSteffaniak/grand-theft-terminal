use super::*;
use crate::model::{Car, Input, Player, Shape};

fn at(d: u64, m: u64) -> u64 {
    (d * 1440 + m - u64::from(env::minutes(0))) * 450
}
fn scene(p: Pos, tick: u64) -> Game {
    Game {
        tick,
        players: vec![
            Player {
                pos: p,
                hp: 15,
                cash: 100,
                ..Default::default()
            };
            2
        ],
        ..Default::default()
    }
}
fn draw(g: &Game, i: usize) -> Vec<Block> {
    let mut v = Vec::new();
    blocks(g, i, &mut v);
    v
}

#[test]
fn cart_requires_a_delivery_and_open_hours_and_shares_the_last_serving() {
    let mut g = scene(front(3).point(8.35, 3.), at(0, 365));
    assert!(interact(&mut g, 0));
    assert_eq!(g.players[0].cash, 100);
    districts::advance(&mut g);
    assert_eq!(portions(&g), 6);
    let full = draw(&g, 0).len();
    g.players[1].cash = 0;
    assert!(interact(&mut g, 1));
    assert_eq!(portions(&g), 6);
    g.players[1].cash = 100;
    for _ in 0..5 {
        assert!(interact(&mut g, 0));
    }
    assert_eq!(draw(&g, 1).len() + 5, full);
    g.tick = at(0, 840);
    assert!(interact(&mut g, 0));
    assert_eq!(portions(&g), 1);
    g.tick = at(0, 1021);
    assert!(prompt(&g, 1).unwrap().contains("noodles"));
    assert!(interact(&mut g, 1));
    assert!(interact(&mut g, 0));
    assert_eq!(
        (g.players[0].cash, g.players[1].cash, g.players[1].hp),
        (90, 96, 35)
    );
    g.tick = at(1, 365);
    assert_eq!(portions(&g), 0);
    districts::advance(&mut g);
    assert_eq!(portions(&g), 6);
    g.players[0].pos.y += 4.;
    assert!(!interact(&mut g, 0));
}

#[test]
fn cart_uses_normal_action_and_service_tick() {
    let mut g = scene(front(3).point(8.35, 3.), at(0, 365) - 1);
    g.players.truncate(1);
    crate::advance(
        &mut g,
        &[Input {
            action: 'e',
            ..Default::default()
        }],
    );
    assert_eq!(portions(&g), 5);
    // The delivery minute also lands on the authority's +2 HP recovery tick.
    assert_eq!((g.players[0].cash, g.players[0].hp), (98, 15 + 10 + 2));
}

#[test]
fn fair_permit_cleanup_collection_and_retry() {
    let f = front(2);
    let bay = f.point(8.35, 4.);
    let outside = f.point(8.35, 4.6);
    let mut g = scene(outside, at(5, 569));
    assert!(!blocked(&g, outside, bay));
    for m in [570, 660, 960, 989] {
        g.tick = at(5, m);
        districts::advance(&mut g);
        assert!(!done(&g, COLLECTION));
        assert!(blocked(&g, outside, bay));
        assert!(!blocked(&g, bay, outside));
        assert!(!blocked(&g, f.point(0., 4.), f.point(0., 3.9)));
        assert_eq!(draw(&g, 0).iter().any(|b| b.color == GOLD), m == 660);
    }
    g.tick = at(5, 990);
    g.cars.push(Car {
        pos: bay,
        ..Default::default()
    });
    districts::advance(&mut g);
    assert!(!blocked(&g, outside, bay));
    assert!(!done(&g, COLLECTION));
    let crew = |g: &Game| draw(g, 0).iter().filter(|b| b.shape == Shape::Face).count();
    assert_eq!(crew(&g), 2);
    g.cars.clear();
    g.tick += 450;
    districts::advance(&mut g);
    assert!(done(&g, COLLECTION));
    assert_eq!(crew(&g), 2);
    g.tick = at(5, 999) + 250;
    assert_eq!(crew(&g), 0);
    g.tick = at(6, 570);
    assert!(!done(&g, COLLECTION));
}

#[test]
fn delivery_moves_with_stage_and_pays_once_even_after_reload() {
    let mut g = scene(delivery_point(0), at(0, 480));
    while env::rain_at(g.tick, SHOP.x, SHOP.z) {
        g.tick += 450;
    }
    for phase in 0..3 {
        g.changes.insert(PROJECT.into(), phase);
        for p in &mut g.players {
            p.pos = delivery_point(phase);
        }
        assert!(matches!(delivery(&g, 0), Some(Ok(_))));
        assert!(interact(&mut g, 0));
        g = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert!(interact(&mut g, 1));
        assert_eq!(
            (g.players[0].cash, g.players[1].cash),
            (104 + 4 * phase, 100)
        );
    }
    g.changes.insert(PROJECT.into(), 3);
    assert!(!interact(&mut g, 0));
}

#[test]
fn scaffold_changes_the_clearance_not_the_public_door() {
    let mut g = scene(SHOP.point(0., 4.), at(0, 560));
    for n in 0..4 {
        g.changes.insert(PROJECT.into(), 4 + n);
        let state: Game = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert_eq!(stage(&state), n);
        for (d, expected) in [(2.2, n == 2), (1.78, n == 1 || n == 2), (1.39, n != 3)] {
            let a = SHOP.point(4.85, d + 0.2);
            let b = SHOP.point(4.85, d);
            assert_eq!(blocked(&state, a, b), expected, "{n} {d}");
            assert!(!blocked(&state, b, a));
            assert!(!blocked(&state, SHOP.point(0., d + 0.2), SHOP.point(0., d)));
        }
        assert!(!draw(&state, 0).is_empty());
    }
}

#[test]
fn paired_door_and_weather_samples_do_not_depend_on_view_order() {
    let mut g = scene(SCHOOL.point(0., 3.), at(0, 730));
    let faces = |g: &Game, i| {
        draw(g, i)
            .into_iter()
            .filter(|b| b.shape == Shape::Face)
            .map(|b| b.pos)
            .collect::<Vec<_>>()
    };
    let a = faces(&g, 0);
    assert_eq!(a.len(), 2);
    assert_ne!(a[0], a[1]);
    g.players[1].pos = SCHOOL.point(80., 0.);
    assert!(faces(&g, 1).is_empty());
    g.players[1].pos = g.players[0].pos;
    assert_eq!(faces(&g, 1), a);
    assert_eq!(faces(&g, 0), a);
    assert!(g.changes.is_empty());
}

#[test]
fn crane_cue_reverses_and_bells_pulse_only_near_their_source() {
    let mut g = scene(front(1).point(0., 3.), at(0, 480));
    let lights = |g: &Game| {
        draw(g, 0)
            .into_iter()
            .filter(|b| b.color == GOLD)
            .map(|b| b.pos)
            .collect::<Vec<_>>()
    };
    let low = lights(&g);
    assert_eq!(low.len(), 2);
    g.tick += 450;
    assert!(lights(&g)[0].y > low[0].y);
    g.players[0].pos = front(2).point(0., 3.);
    g.tick = at(0, 480) + 15;
    assert_eq!(lights(&g).len(), 2);
    g.tick += 15;
    assert!(lights(&g).is_empty());
    g.tick = at(0, 487) + 15;
    assert!(draw(&g, 0).is_empty());
}
