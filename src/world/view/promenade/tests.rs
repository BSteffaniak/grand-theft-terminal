use super::*;
use crate::model::{Input, Player};

const MIDNIGHT: u64 = (1440 - 350) * 450;
const NOON: u64 = (720 - 350) * 450;

fn at(x: f32, z: f32) -> Game {
    Game {
        tick: MIDNIGHT,
        players: vec![Player {
            pos: Pos::new(x, height(x, z), z),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn fair_fixed_lenses_match_scoring_at_each_phase() {
    for phase in 0..4 {
        let mut g = at(8.5, 37.);
        g.tick = NOON + phase * 45;
        g.players[0].cash = 1;
        let press = |g: &mut Game| {
            crate::city::street_ride(
                g,
                0,
                Input {
                    action: 'e',
                    ..Default::default()
                },
            )
        };
        assert!(press(&mut g));
        let mut detail = Vec::new();
        emit(g.players[0].pos, g.tick, &mut detail);
        let lenses: Vec<_> = detail
            .iter()
            .filter(|b| b.size == Pos::new(0.23, 0.12, 0.23))
            .collect();
        assert_eq!(lenses.len(), 3);
        for z in [55.25, 56., 56.75] {
            let lens = lenses.iter().find(|b| b.pos.z == z).unwrap();
            let mut attempt = g.clone();
            let before = attempt.players[0].score;
            attempt.players[0].pos = Pos::new(8.5, height(8.5, z), z);
            assert!(press(&mut attempt));
            assert_eq!(
                attempt.players[0].score,
                if lens.color == 0x43ff95 {
                    before + 1
                } else {
                    before
                }
            );
        }
        assert_eq!(lenses.iter().filter(|b| b.color == 0x43ff95).count(), 1);
    }
}

#[test]
fn bench_has_one_seat_and_an_open_exit() {
    let mut g = at(8.5, 48.);
    let press = |g: &mut Game| {
        crate::city::street_ride(
            g,
            0,
            Input {
                action: 'e',
                ..Default::default()
            },
        )
    };
    assert!(press(&mut g));
    let p = g.players[0].pos;
    assert!((p.y - height(p.x, p.z) - 0.44).abs() < 0.001);
    let mut scene = Vec::new();
    super::super::blocks(&g, 0, &mut scene);
    crate::city::blocks(&g, 0, &mut scene);
    assert!(
        scene
            .iter()
            .any(|b| b.pos.dist(p) < 0.01 && b.color == 0xb87942)
    );
    assert!(
        !scene
            .iter()
            .any(|b| b.pos.dist(p) < 0.5 && b.color == 0xa37853)
    );
    for z in [47., 49.] {
        let arm = Pos::new(9.56, 0., z);
        assert!(
            scene
                .iter()
                .any(|b| b.pos.dist(arm) < 0.01 && b.color == IRON)
        );
    }
    assert!(press(&mut g));
    assert!(g.players[0].pos.dist(Pos::new(8.5, 0., 48.)) < 0.01);
}

#[test]
fn lamps_only_cast_at_night_and_touch_their_hoods() {
    let g = at(-6.3, 44.);
    let eye = g.players[0].pos;
    let mut city = Vec::new();
    crate::city::blocks(&g, 0, &mut city);
    let mut detail = Vec::new();
    emit(eye, NOON, &mut detail);
    assert!(detail.iter().all(|b| b.color != LIGHT));
    let day = detail.len();
    detail.clear();
    emit(eye, MIDNIGHT, &mut detail);
    assert_eq!(detail.len(), day + 3);
    for z in [26., 44., 62.] {
        let lamp = detail
            .iter()
            .find(|b| b.color == LIGHT && b.pos.z == z)
            .unwrap();
        assert!((lamp.pos.y - eye.y).abs() < 5.);
        assert!(city.iter().any(|hood| {
            hood.color == 0xffe3a0
                && hood.pos.dist(lamp.pos) < 0.01
                && (hood.pos.y - lamp.pos.y).abs() <= (hood.size.y + lamp.size.y) * 0.5
        }));
    }
}

#[test]
fn finishes_stay_on_existing_fixtures_and_clear_the_walk() {
    let mut detail = Vec::new();
    let mut bodies = Vec::new();
    crate::city::blocks(&at(8., 47.), 0, &mut bodies);
    for (x, z, color) in [
        (-6.55, 33., SLOT),
        (-6.48, 54., SLOT),
        (-5.8, 44., SLOT),
        (6.65, 56., BRASS),
        (9.155, 29., SLOT),
        (9.4, 34., BRASS),
        (9.4, 61., BRASS),
        (34., 70.6, BRASS),
    ] {
        detail.clear();
        let eye = Pos::new(x, height(x, z), z);
        emit(eye, MIDNIGHT, &mut detail);
        let finish = detail
            .iter()
            .find(|b| b.pos.dist(eye) < 0.01 && b.color == color)
            .unwrap();
        // Catch drift if a city fixture moves without its world finish.
        assert!(
            bodies.iter().any(|body| {
                let touches =
                    |a: f32, b: f32, w: f32, d: f32| (a - b).abs() <= (w + d) * 0.5 + 0.001;
                let (a, b) = (finish.pos, body.pos);
                let (w, d) = (finish.size, body.size);
                touches(a.x, b.x, w.x, d.x)
                    && touches(a.y, b.y, w.y, d.y)
                    && touches(a.z, b.z, w.z, d.z)
            }),
            "detached at {eye:?}"
        );
        assert!(detail.len() <= 32);
        for b in &detail {
            let x = b.pos.x.abs();
            let half = b.size.x * 0.5;
            assert!(x + half < 7. || x - half > 9.);
            assert!(x + half < 10. || x - half > 12.);
        }
    }
    detail.clear();
    emit(Pos::new(480., 0., 120.), MIDNIGHT, &mut detail);
    assert!(detail.is_empty());
}
