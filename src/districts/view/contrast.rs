//! Compare actual scene geometry without prompts, paints, or crowd totals.
use super::*;
use crate::model::Player;

fn frame(kind: Kind, minute: u64, distance: f32) -> Vec<Block> {
    let site = *SITES.iter().find(|s| s.kind == kind).unwrap();
    let tick = |m: u64| (m - u64::from(env::minutes(0))) * 450;
    let mut g = Game {
        tick: tick(365),
        players: vec![Player {
            pos: site.point(0., distance),
            ..Default::default()
        }],
        ..Default::default()
    };
    if kind == Lantern {
        advance(&mut g);
    }
    g.tick = tick(minute);
    let mut scene = crate::scene::blocks(&g, 0);
    scene.retain(|b| b.pos.dist(site.door) < 17.);
    scene
}

fn count(scene: &[Block], size: Pos) -> usize {
    scene.iter().filter(|b| b.size == size).count()
}

#[test]
fn family_court_retracts_at_dawn_and_is_not_the_cafe_terrace() {
    let dawn = frame(Italy, 370, 6.);
    let supper = frame(Italy, 1110, 6.);
    let lunch = frame(Marble, 730, 6.);
    for (parts, folded, extended, long, small) in [
        (&dawn, 14, 0, 0, 0),
        (&supper, 0, 14, 2, 0),
        (&lunch, 0, 0, 0, 6),
    ] {
        assert_eq!(count(parts, Pos::new(0.8, 0.13, 0.63)), folded);
        assert_eq!(count(parts, Pos::new(0.8, 0.13, 2.5)), extended);
        assert_eq!(count(parts, Pos::new(5.1, 0.1, 0.82)), long);
        assert_eq!(count(parts, Pos::new(1.17, 0.1, 0.82)), small);
    }
}

#[test]
fn event_silhouettes_survive_the_furniture_cut_then_clear() {
    for (kind, active, idle, size, n) in [
        (Lantern, 1110, 450, Pos::new(0.37, 0.44, 0.37), 8),
        (Works, 355, 380, Pos::new(0.76, 0.68, 0.77), 2),
        (Exchange, 1025, 1045, Pos::new(0.87, 0.56, 0.14), 10),
        (School, 905, 926, Pos::new(0.78, 0.78, 0.19), 2),
        (Garden, 905, 926, Pos::new(0.78, 0.78, 0.19), 2),
    ] {
        assert_eq!(count(&frame(kind, active, 52.), size), n, "{kind:?}");
        assert_eq!(count(&frame(kind, idle, 52.), size), 0, "{kind:?}");
    }
}

#[test]
fn campus_changes_from_parked_cycles_to_reading_desks() {
    for (minute, wheels, desks) in [(543, 8, 0), (554, 0, 0), (1150, 0, 2)] {
        let scene = frame(Campus, minute, 5.);
        assert_eq!(
            scene
                .iter()
                .filter(|b| b.wheel && b.size == Pos::new(0.09, 0.66, 0.66))
                .count(),
            wheels
        );
        assert_eq!(count(&scene, Pos::new(4.8, 0.14, 0.78)), desks);
        assert_eq!(count(&scene, Pos::new(1.77, 0.14, 2.62)), 6);
    }
    assert_eq!(
        count(&frame(Garden, 543, 5.), Pos::new(1.77, 0.14, 2.62)),
        0
    );
}

#[test]
fn lodge_separates_morning_luggage_from_afternoon_samples() {
    for (minute, luggage, samples) in [(550, 2, 0), (720, 0, 0), (975, 0, 10)] {
        let scene = frame(Divide, minute, 6.);
        assert_eq!(count(&scene, Pos::new(2.23, 0.51, 0.79)), luggage);
        assert_eq!(
            scene
                .iter()
                .filter(|b| b.size.x == 0.31
                    && b.size.z == 0.53
                    && (0.18..0.48).contains(&b.size.y))
                .count(),
            samples
        );
    }
}

#[test]
fn clock_tracks_city_minutes_and_hoists_move_on_approach() {
    let hand = |m| {
        frame(Rise, m, 52.)
            .into_iter()
            .find(|b| b.size == Pos::new(0.09, 0.67, 0.05))
            .unwrap()
    };
    assert!((hand(375).pos.x - hand(360).pos.x - 0.335).abs() < 0.01);
    let load = |m| {
        frame(Works, m, 52.)
            .into_iter()
            .find(|b| b.size == Pos::new(2.2, 1.3, 1.4))
            .unwrap()
    };
    let (low, high) = (load(380), load(381));
    assert!(low.pos.dist(high.pos) < 0.01);
    assert!((high.pos.y - low.pos.y - 6.).abs() < 0.01);
}
