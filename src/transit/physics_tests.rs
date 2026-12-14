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
    let mut speed = 0f64;
    let mut accel = 0f64;
    let mut jerk = 0f64;
    let mut effort = 0f64;
    for line in LINES {
        for n in 0..line.legs() {
            let x = line.start() + n as f32 * SPACING;
            let mut length = 0f64;
            for i in 0..480 {
                let a = x + i as f32;
                let slope = line.head(a + 1.) - line.head(a);
                let bend = line.track(a + 1.) - line.track(a);
                length += (1. + f64::from(slope).powi(2) + f64::from(bend).powi(2)).sqrt();
                grade = grade.max(slope.abs());
                if !(16..464).contains(&i) {
                    assert!(slope.abs() < 0.0001);
                }
                if line == Line::Ridge && track::covered(a) {
                    clearance = clearance.min(-0.5 - (line.head(a) + FLOOR + 2.96));
                }
            }
            for seconds in [49, 52] {
                // Differentiate the analytic distance, not quantized world positions.
                let mut s = 0.;
                let mut v = 0.;
                let mut a = 0.;
                for tick in 1..=seconds * 30 {
                    let next = length * alignment::progress(tick as f64 / 30., seconds as f64);
                    let velocity = (next - s) * 30.;
                    let acceleration = (velocity - v) * 30.;
                    speed = speed.max(velocity);
                    accel = accel.max(acceleration.abs());
                    jerk = jerk.max((acceleration - a).abs() * 30.);
                    let at = x + (next / length) as f32 * SPACING;
                    let slope = (line.head(at + 0.5) - line.head(at - 0.5)).abs() as f64;
                    // Conservative uphill traction/downhill braking bound: gravity
                    // plus rolling and quadratic drag in m/s² per unit mass.
                    effort = effort.max(
                        acceleration.abs() + 9.81 * slope + 0.015 + 0.0002 * velocity * velocity,
                    );
                    (s, v, a) = (next, velocity, acceleration);
                }
                assert!((s - length).abs() < 1e-6 && v.abs() < 0.001);
            }
        }
    }
    println!(
        "max grade={grade:.5}, roof clearance={clearance:.3} m, v={speed:.3} m/s a={accel:.3} jerk={jerk:.3} effort={effort:.3}"
    );
    assert!(grade <= 0.04 && clearance > 0.2);
    assert!(speed <= 65. / 3.6 && accel < 1.2 && jerk < 0.4 && effort < 1.65);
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
