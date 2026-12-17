use super::*;
use alignment::{GAUGE, RADIUS};

#[test]
fn switchback_crossing_is_clear_for_both_delay_patterns() {
    // The two pairs of tracks intersect at grade. Check the swept horizontal
    // boxes on both approaches, including the 3 s signal hold.
    for arrive in [true, false] {
        for a in [0, 3 * HZ] {
            for b in [0, 3 * HZ] {
                for tick in 0..LEG {
                    let ridge = Run {
                        line: Line::Ridge,
                        id: 0,
                        x: if arrive { -960. } else { -480. },
                        dir: 1.,
                        hold: a,
                        elapsed: tick,
                    };
                    let dir = if arrive { 1. } else { -1. };
                    let x = if arrive { -448. } else { 32. };
                    let north = Run {
                        line: Line::North,
                        id: 20,
                        x,
                        dir,
                        hold: signal_hold(Line::North, x, dir, b > 0),
                        elapsed: tick,
                    };
                    assert!(
                        (ridge.along() + 480.).abs() > 13.1 || north.along().abs() > 13.1,
                        "arrive={arrive} a={a} b={b} tick={tick}"
                    );
                }
            }
        }
    }
}

#[test]
fn moving_snapshot_and_turnback_preserve_floor_offset() {
    use crate::model::Player;
    let mut g = Game {
        tick: 9 * LEG,
        players: vec![Player {
            train: Some(0),
            pos: passenger(9 * LEG, 0, 5., 0.75),
            yaw: 0.9,
            ..Player::default()
        }],
        ..Game::default()
    };
    // Traverse a turnout, reverse, and continue over a graded leg. A new
    // snapshot consumer needs no preceding poses beyond the saved tick.
    for tick in 9 * LEG + 1..=12 * LEG {
        g.tick = tick;
        assert!(ride(&mut g, 0, Input::default()));
        if tick == 10 * LEG + 600 || tick == 11 * LEG + 760 {
            g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        }
        let local = Run::at(tick, 0).body().0.local(g.players[0].pos);
        assert!(
            (local.z - 5.).abs() < 0.025 && (local.x + 0.75).abs() < 0.025 && local.y.abs() < 0.001,
            "tick {tick}, {local:?}"
        );
        assert_eq!(g.players[0].yaw, 0.9);
    }
}

#[test]
fn survey_and_service_limits() {
    let mut grade = 0f32;
    let mut clearance = f32::MAX;
    for line in LINES {
        for n in 0..line.legs() {
            let x = line.start() + n as f32 * SPACING;
            for i in 0..480 {
                let a = x + i as f32;
                let slope = line.head(a + 1.) - line.head(a);
                grade = grade.max(slope.abs());
                if !(16..464).contains(&i) {
                    assert!(slope.abs() < 0.0001);
                }
            }
            if line != Line::Ridge || !track::covered(x + SPACING / 2.) {
                continue;
            }
            // Sweep the exterior vault (including overhang on the approach),
            // not the rail height underneath the middle of a level carriage.
            let mut parts = Vec::new();
            for dir in [-1., 1.] {
                for elapsed in DWELL..LEG {
                    let run = Run {
                        line,
                        id: 0,
                        x: if dir > 0. { x } else { x + SPACING },
                        dir,
                        elapsed,
                        hold: 0,
                    };
                    parts.clear();
                    carriage(&mut parts, run, false);
                    let roof = parts
                        .iter()
                        .find(|b| matches!(b.shape, crate::model::Shape::Vault))
                        .unwrap();
                    for dz in -9..=9 {
                        let offset = Pos::new(0., roof.size.y / 2., dz as f32 * roof.size.z / 18.)
                            .rotated(roof.yaw, roof.pitch, roof.roll);
                        if track::covered(roof.pos.x + offset.x) {
                            clearance = clearance.min(-0.5 - (roof.pos.y + offset.y));
                        }
                    }
                }
            }
        }
    }
    println!("max grade={grade:.5}, swept roof clearance={clearance:.3} m");
    assert!(grade <= 0.04 && clearance > 0.2 && clearance < f32::MAX);
}

#[test]
fn wheel_treads_meet_rendered_rails_and_pivots_fit() {
    let mut error = 0f32;
    let mut wheels = Vec::new();
    let mut spans = Vec::new();
    for line in LINES {
        for id in line.ids() {
            for tick in (0..LEG).step_by(43) {
                let r = Run::at(tick, id);
                let (body, pivots) = r.body();
                for (x, z) in pivots.into_iter().zip([-6.5, 6.5]) {
                    let pivot = body.world(Pos::new(0., -FLOOR, z));
                    assert!(pivot.dist(line.world(x, line.head(x), r.dir * line.track(x))) < 0.001);
                }
                wheels.clear();
                track::bogies(&mut wheels, r, pivots);
                assert_eq!(wheels.iter().filter(|w| w.wheel).count(), 8);
                for wheel in wheels.iter().filter(|w| w.wheel) {
                    let foot = Block::part(
                        wheel.pos,
                        Pos::new(0., -RADIUS, 0.),
                        Pos::default(),
                        0,
                        wheel.yaw,
                        wheel.pitch,
                        0.,
                    )
                    .pos;
                    let along = line.local(foot).0;
                    let start = (along / 4.).floor() * 4.;
                    spans.clear();
                    track::span(line, start, start + 4., &mut spans);
                    let gap = spans
                        .iter()
                        .filter(|b| b.size.x < GAUGE)
                        .map(|b| {
                            let delta =
                                Pos::new(foot.x - b.pos.x, foot.y - b.pos.y, foot.z - b.pos.z)
                                    .unrotated(b.yaw, b.pitch, b.roll);
                            (delta.y - b.size.y / 2.)
                                .abs()
                                .hypot((delta.x.abs() - b.size.x / 2.).max(0.))
                                .hypot((delta.z.abs() - b.size.z / 2.).max(0.))
                        })
                        .fold(f32::MAX, f32::min);
                    error = error.max(gap);
                }
            }
        }
    }
    println!("max sampled tread/rail error={error:.6} m");
    assert!(error <= 0.01);
}

#[test]
fn every_leg_bends_and_round_trips_to_the_station_tangent() {
    for line in LINES {
        for n in 0..line.legs() {
            let start = line.start() + n as f32 * SPACING;
            for x in [start, start + 18., start + SPACING - 18., start + SPACING] {
                assert_eq!(line.world(x, 0., 6.), line.straight(x, 0., 6.));
            }
            let x = start + 240.;
            assert!(line.world(x, 0., 0.).dist(line.straight(x, 0., 0.)) >= 3.);
            for i in 0..=120 {
                let x = start + 4. * i as f32;
                for side in [-8., -TRACK, 0., TRACK, 8.] {
                    let (u, v) = line.local(line.world(x, 0., side));
                    assert!(
                        (u - x).abs() < 0.001 && (v - side).abs() < 0.001,
                        "{x} {side}: {u} {v}"
                    );
                }
            }
        }
    }
}

#[test]
fn straight_snapshot_recovers_offset_on_new_viaduct() {
    let tick = (LEG + DWELL) / 2;
    let r = Run::at(tick, 0);
    let feet = Pos::new(244., HEAD + 6.4 + FLOOR, TRACK + 0.8);
    let q = r.cabin_local(r.body().0, feet);
    assert!(
        (q.x + 0.8).abs() < 0.001 && (q.z - 4.).abs() < 0.001,
        "{q:?}"
    );
}
