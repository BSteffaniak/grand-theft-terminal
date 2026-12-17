//! Driver controls. The rack itself holds the history of a digital press.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Street,
    Sport,
    Drift,
    Simulation,
}

// Add cornering reserve progressively above parking speed. Let the driver
// break the rear loose with the handbrake, then catch it on release.
pub(super) fn cornering(s: Spec, speed: f32, handbrake: bool) -> f32 {
    if s.mode != Mode::Street || handbrake {
        return 1.;
    }
    1. + 0.28 * ((speed - 8.) / 19.).clamp(0., 1.)
}

pub(super) fn steer(c: &mut Car, s: Spec, input: Input, dt: f32) {
    let lock = s.lock_at(c.speed);
    let turn = (input.turn + input.strafe).clamp(-1., 1.);
    // Rates in fractions of the available rack per second. Keep the physical
    // stops for parking, but leave more countersteer in reserve for drifting.
    let (initial, extra_lock) = match s.mode {
        Mode::Street => (10., 1.),
        Mode::Sport => (12., 1.1),
        Mode::Drift => (14., 1.45),
        Mode::Simulation => {
            c.steer = approach(
                c.steer,
                lock * turn,
                dt * if turn == 0. { 5.2 } else { 3.6 },
            );
            return;
        }
    };
    let lock = (lock * extra_lock).min(s.lock);
    let target = lock * turn;
    // Unwind the old turn in at most one tick, then spend only the time
    // left on the new turn. A reversal shouldn't skip the fine centre range.
    let mut remaining = dt;
    if c.steer * target < 0. {
        remaining -= c.steer.abs() / 24.;
        c.steer = approach(c.steer, 0., dt * 24.);
        if remaining <= 0. {
            return;
        }
    }
    // A tap makes a small correction at speed; holding builds towards lock.
    // Limit rack speed for parking and unwind faster than turn-in.
    let rate = if target.abs() < c.steer.abs() {
        7.
    } else {
        (initial * lock + 10. * c.steer.abs()).min(4.8)
    };
    c.steer = approach(c.steer, target, remaining * rate);
}

pub(super) fn assist(c: &mut Car, s: Spec, input: Input, load: f32, dt: f32) {
    if load <= 0. || input.handbrake || c.speed <= 3. {
        return;
    }
    let (threshold, gain) = match s.mode {
        Mode::Street => (0.085, 1.),
        Mode::Sport => (0.14, 0.65),
        Mode::Drift => (0.32, 0.4),
        Mode::Simulation => return,
    };
    // Use rear patch slip, not body slip: turning about a planted rear axle
    // needs no help. With the tail out to the right, yaw right to catch it.
    // Leave translation to the tyres, including when the road is slippery.
    let rear = c.lateral - s.axle * c.yaw_rate;
    let slip = rear / c.speed;
    let excess = slip - slip.clamp(-threshold, threshold);
    let support = (load / G).min(1.) * ((c.speed - 3.) / 4.).min(1.);
    let correction = (12. * excess).clamp(-3., 3.);
    c.yaw_rate += dt * support * gain * correction;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn street_taps_build_and_reverse_without_a_dead_tick() {
        assert_eq!(Mode::default(), Mode::Street);
        let s = Spec {
            mode: Mode::Street,
            ..spec(0)
        };
        let mut c = Car {
            speed: 18.,
            ..Default::default()
        };
        let right = Input {
            turn: 1.,
            ..Default::default()
        };
        let left = Input {
            strafe: -1.,
            ..Default::default()
        };
        let lock = s.lock_at(c.speed);
        for _ in 0..4 {
            steer(&mut c, s, right, DT / 4.);
        }
        let tap = c.steer;
        assert!(tap > 0.2 * lock && tap < 0.4 * lock);
        for _ in 0..4 {
            steer(&mut c, s, right, DT / 4.);
        }
        assert!(c.steer > 2. * tap && c.steer < lock);
        for _ in 0..4 {
            steer(&mut c, s, right, DT / 4.);
        }
        assert_eq!(c.steer, lock);
        for _ in 0..4 {
            steer(&mut c, s, left, DT / 4.);
        }
        assert!(c.steer < 0. && c.steer > -tap);
        steer(&mut c, s, Input::default(), DT);
        assert_eq!(c.steer, 0.);
    }

    #[test]
    fn held_player_turn_beats_the_original_rack() {
        // Real seat selection, full digital throttle and steering, no speed
        // resets. Compare initial bite, sustained heading and actual path.
        for speed in [18., 25., 30.] {
            let run = |simulation: bool| {
                let mut game = Game::default();
                game.players.push(crate::model::Player {
                    car: Some(0),
                    ..Default::default()
                });
                game.cars.push(Car {
                    speed,
                    ..Default::default()
                });
                if simulation {
                    game.changes.insert("drive/mode/0".into(), 3);
                }
                let s = tuned(&game, 0);
                assert_eq!(
                    s.mode,
                    if simulation {
                        Mode::Simulation
                    } else {
                        Mode::Street
                    }
                );
                let c = &mut game.cars[0];
                let mut d = Dynamics::new(c);
                let input = Input {
                    forward: 1.,
                    turn: 1.,
                    ..Default::default()
                };
                let road = [Patch {
                    y: 0.,
                    mu: 1.,
                    drag: 0.14,
                }; 4];
                let mut bite = 0.;
                for tick in 1..=30 {
                    let n = substeps(c);
                    for _ in 0..n {
                        advance(c, &mut d, s, input, road, DT / n as f32);
                    }
                    if tick == 6 {
                        bite = c.yaw_rate;
                    }
                }
                [bite, c.yaw.to_degrees(), c.pos.x, c.speed, c.yaw_rate]
            };
            let old = run(true);
            let street = run(false);
            eprintln!(
                "W+D {speed} m/s [yaw rate at 200ms, heading deg, right m, speed, yaw rate at 1s] Simulation {old:.3?} Street {street:.3?}"
            );
            assert!(street[0] > 1.10 * old[0]);
            assert!(street[1] > 1.10 * old[1] && street[2] > 1.10 * old[2]);
            assert!(street[3] > 0.95 * old[3] && street[4] > 1.08 * old[4]);
        }
    }

    #[test]
    fn simulation_keeps_original_rack_and_yaw() {
        let s = Spec {
            mode: Mode::Simulation,
            ..spec(0)
        };
        let mut c = Car {
            speed: 12.,
            lateral: -5.,
            yaw_rate: 1.,
            ..Default::default()
        };
        let mut expected = 0.;
        for turn in [1., 1., -1., 0., -0.5, 0.] {
            let input = Input {
                turn,
                ..Default::default()
            };
            steer(&mut c, s, input, DT);
            assist(&mut c, s, input, G, DT);
            expected = approach(
                expected,
                s.lock_at(c.speed) * turn,
                DT * if turn == 0. { 5.2 } else { 3.6 },
            );
            assert_eq!(c.steer, expected);
            assert_eq!(c.yaw_rate, 1.);
        }
    }

    #[test]
    fn slide_catch_scales_with_contact_and_respects_handbrake() {
        let catch = |mode, load, handbrake| {
            let s = Spec { mode, ..spec(0) };
            let mut c = Car {
                speed: 15.,
                lateral: -3.,
                yaw_rate: 1.,
                ..Default::default()
            };
            assist(
                &mut c,
                s,
                Input {
                    handbrake,
                    ..Default::default()
                },
                load,
                DT,
            );
            1. - c.yaw_rate
        };
        let street = catch(Mode::Street, G, false);
        let sport = catch(Mode::Sport, G, false);
        assert!(street > sport && sport > 0.);
        assert!((catch(Mode::Street, G / 2., false) - street / 2.).abs() < 1e-6);
        assert_eq!(catch(Mode::Street, 0., false), 0.);
        assert_eq!(catch(Mode::Street, G, true), 0.);
        assert_eq!(catch(Mode::Drift, G, false), 0.);
    }
}
