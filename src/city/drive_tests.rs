use super::*;
use crate::model::Player;
use std::f32::consts::FRAC_PI_2;
const H: f32 = DT / 4.;
fn flat(mu: f32) -> [Patch; 4] {
    [Patch {
        y: 0.,
        mu,
        drag: 0.14,
    }; 4]
}
fn gas(forward: f32) -> Input {
    Input {
        forward,
        ..Default::default()
    }
}
#[test]
fn dynamics_checkpoint_and_public_wheels() {
    let c = Car {
        speed: 7.,
        ..Default::default()
    };
    let mut g = Game {
        cars: vec![c.clone(); 13],
        ..Default::default()
    };
    let mut d = Dynamics::new(&c);
    d.save(&mut g, 12, &c);
    d.pitch_rate = -0.5;
    d.roll_rate = 0.25;
    d.tread = [1., -2., 3., -4.];
    d.phase = [1., 258., 515., 772.].map(|n| n * (TAU / 65536.));
    d.save(&mut g, 12, &c);
    assert_eq!(g.changes.len(), 5);
    assert_eq!(g.changes["drive/body/12"], 0x0400_f800);
    assert_eq!(g.changes["drive/0/12"], 0xfe00_0100u32 as i32);
    assert_eq!(g.changes["drive/1/12"], 0xfc00_0300u32 as i32);
    assert_eq!(g.changes["drive/fraction/12"], 0x0403_0201);
    assert_eq!(g.changes["service/wheels/12"], 0x0302_0100);
    let restored = Dynamics::read(&g, 12);
    assert_eq!((restored.pitch_rate, restored.roll_rate), (-0.5, 0.25));
    assert_eq!(restored.tread, d.tread);
    let public = [0., 1., 2., 3.].map(|n| n * (TAU / 256.));
    for (i, angle) in public.iter().copied().enumerate() {
        assert_eq!(restored.phase[i], angle + (i + 1) as f32 * (TAU / 65536.));
    }
    g.changes.retain(|k, _| k.starts_with("service/"));
    assert_eq!(state::phases(&g, 12, &c), public);
    let fallback = Dynamics::read(&g, 12);
    assert_eq!(fallback.tread, [c.speed; 4]);
    assert_eq!(fallback.phase, [c.spin; 4]);
}

fn braking(id: usize, mu: f32) -> f32 {
    let mut c = Car {
        speed: 18.,
        ..Default::default()
    };
    let mut dyns = Dynamics::new(&c);
    for _ in 0..1500 {
        advance(&mut c, &mut dyns, spec(id), gas(-1.), flat(mu), H);
        assert!(c.speed >= 0., "skipped stop");
        if c.speed == 0. {
            return c.pos.z;
        }
    }
    panic!("no stop: {c:?}")
}
#[test]
fn braking_matrix_and_reverse() {
    for id in 0..3 {
        let dry = braking(id, 1.);
        let wet = braking(id, 0.64);
        let grass = braking(id, 0.51);
        eprintln!("18m/s class {id} stop: dry {dry:.2} wet {wet:.2} grass {grass:.2}");
        assert!(dry < wet && wet < grass);
        if id == 0 {
            assert!((12.0..14.5).contains(&dry) && (19.0..23.0).contains(&wet));
        }
    }
    let mut c = Car::default();
    let mut dyns = Dynamics::new(&c);
    for _ in 0..60 {
        advance(&mut c, &mut dyns, spec(0), gas(-1.), flat(1.), H);
    }
    assert!(c.speed < -0.5);
}
#[test]
fn brake_before_reverse_on_authority_ticks() {
    let mut g = Game {
        players: vec![Player {
            car: Some(0),
            ..Default::default()
        }],
        cars: vec![Car {
            pos: ground(40., 2.),
            speed: 0.025,
            ..Default::default()
        }],
        ..Default::default()
    };
    step(&mut g, &[gas(-1.)], &[]);
    assert_eq!(g.cars[0].speed, 0.);
    step(&mut g, &[gas(-1.)], &[]);
    assert!(g.cars[0].speed < -0.05);
}

#[test]
fn side_scrape_transfers_spin_without_a_normal_lever() {
    let mut a = Car {
        speed: 12.,
        lateral: 3.,
        ..Default::default()
    };
    let mut b = Car {
        pos: Pos::new(1.85, 0., 0.),
        ..Default::default()
    };
    let s = spec(0);
    let hit = contact(&a, s, &b, s).unwrap();
    collide(&mut a, s, &mut b, s, hit);
    assert!(a.speed > 11. && b.speed > 0.);
    assert!((a.speed + b.speed - 12.).abs() < 1e-5);
    assert!(a.yaw_rate > 0.1 && b.yaw_rate > 0.1);
    eprintln!(
        "side scrape: retained {:.3} m/s, spin {:.3} rad/s",
        a.speed, a.yaw_rate
    );
}

#[test]
fn steering_slip_and_recovery() {
    let mut c = Car::default();
    let mut dyns = Dynamics::new(&c);
    let turn = Input {
        turn: 1.,
        ..Default::default()
    };
    for _ in 0..120 {
        advance(&mut c, &mut dyns, spec(0), turn, flat(1.), H);
    }
    assert_eq!(c.yaw, 0.);
    assert!(c.steer > 0.5);
    c.speed = 12.;
    dyns = Dynamics::new(&c);
    for _ in 0..45 {
        advance(&mut c, &mut dyns, spec(0), turn, flat(1.), H);
    }
    assert!(c.yaw_rate > 0.1 && c.pos.x > 0.);
    let mut slide = c.clone();
    let mut slide_d = dyns;
    for _ in 0..40 {
        advance(&mut c, &mut dyns, spec(0), turn, flat(1.), H);
        advance(
            &mut slide,
            &mut slide_d,
            spec(0),
            Input {
                handbrake: true,
                ..turn
            },
            flat(1.),
            H,
        );
    }
    assert!(slide.lateral.abs() > c.lateral.abs());
    for _ in 0..600 {
        advance(&mut slide, &mut slide_d, spec(0), gas(0.), flat(1.), H);
    }
    assert_eq!(slide.steer, 0.);
    assert!(
        slide.lateral.abs() < 0.1 && slide.yaw_rate.abs() < 0.1,
        "{slide:?}"
    );
}
#[test]
fn offroad_driver_crosses_verge_and_reenters() {
    let mut g = Game {
        players: vec![Player {
            car: Some(0),
            ..Default::default()
        }],
        cars: vec![Car {
            pos: ground(40., 6.),
            speed: 6.,
            ..Default::default()
        }],
        ..Default::default()
    };
    for _ in 0..33 {
        tick(&mut g, &[gas(0.3)]);
    }
    let pos = g.cars[0].pos;
    assert!(world::road_distance(pos.x, pos.z) > 10., "{pos:?}");
    assert!(g.cars[0].speed > 4.);
    g.players[0].car = None;
    g.cars[0].speed = 0.;
    tick(&mut g, &[]);
    assert_eq!(g.cars[0].pos, pos);
    g.players[0].car = Some(0);
    for _ in 0..20 {
        tick(&mut g, &[gas(-1.)]);
    }
    assert!(g.cars[0].pos.z < pos.z);
}
#[test]
fn rolling_arc_catches_short_lip_in_both_directions() {
    let s = spec(0);
    for dir in [-1., 1.] {
        let cross = |speed: f32, rise: f32| {
            let mut c = Car {
                speed: dir * speed,
                ..Default::default()
            };
            let mut dyns = Dynamics::new(&c);
            // 10 cm lip between successive centres at 24 m/s. Only the
            // left wheel should strike it, never the axle travelling away.
            let height = |p: Pos| {
                if p.x < 0. && (dir * p.z - s.axle - 0.12).abs() < 0.05 {
                    rise
                } else {
                    0.
                }
            };
            let sample = |p| Patch {
                y: height(p),
                mu: 1.,
                drag: 0.14,
            };
            assert!(supports(&c, s, sample).iter().all(|q| q.y == 0.));
            let w = rolling_supports(&c, s, sample, height);
            advance(&mut c, &mut dyns, s, gas(0.), w, H);
            // Inertia delays the peak roll. Measure the first two substeps,
            // including the rebound after the leading edge has passed.
            let mut response = c.clone();
            advance(&mut response, &mut dyns, s, gas(0.), flat(1.), H);
            (c, response.roll)
        };
        let (fast, roll) = cross(24., 0.12);
        let (slow, _) = cross(0.3, 0.12);
        let (low, _) = cross(24., 0.04);
        let wheel = if dir > 0. { 0 } else { 2 };
        assert!(fast.suspension[wheel] > 0.10 && fast.suspension[wheel + 1] == 0.);
        assert!(fast.vertical > slow.vertical + 0.02 && fast.vertical > low.vertical + 0.015);
        assert!(
            fast.roll < 0. && roll < -0.002 && fast.speed * dir > 23.8,
            "{fast:?} {roll}"
        );
        for (control, _) in [cross(24., 0.), cross(24., 4.), cross(-24., 0.12)] {
            assert!(control.vertical.abs() < 1e-5 && control.roll.abs() < 1e-5);
        }
    }
}

#[test]
fn drooped_axle_does_not_pull_car_over_edge() {
    for y in [-5., f32::NAN] {
        let mut w = flat(1.);
        w[0].y = y;
        w[1].y = y;
        let mut c = Car::default();
        let mut dyns = Dynamics::new(&c);
        advance(&mut c, &mut dyns, spec(0), gas(0.), w, H);
        assert!(c.vertical < -0.03 && c.pitch < 0.);
        assert_eq!(c.speed, 0.);
    }
}

#[test]
fn driven_and_braked_slip_track_grip_in_both_directions() {
    for dir in [-1., 1.] {
        let run = |pedal: f32, mu: f32| {
            let mut c = Car {
                speed: dir * 6.,
                ..Default::default()
            };
            let mut dyns = Dynamics::new(&c);
            // Allow one authority tick for the tyre to wind up.
            for _ in 0..4 {
                advance(&mut c, &mut dyns, spec(0), gas(dir * pedal), flat(mu), H);
            }
            let tread = (dir * c.spin).rem_euclid(TAU) * R / DT;
            (dir * c.speed, tread)
        };
        let dry = run(1., 1.);
        let loose = run(1., 0.3);
        let stop = run(-1., 0.3);
        let coast = run(0., 1.);
        assert!(dry.0 > loose.0 + 0.01 && loose.0 > 6.);
        assert!(loose.1 > dry.1 + 0.2 && dry.1 > 6.);
        assert!(stop.0 < 6. && (5.1..5.5).contains(&stop.1));
        assert!((5.8..6.).contains(&coast.1));
    }
}

#[test]
fn in_air_then_landing() {
    let mut c = Car {
        pos: Pos::new(0., 2., 0.),
        ..Default::default()
    };
    let mut dyns = Dynamics::new(&c);
    for _ in 0..30 {
        advance(&mut c, &mut dyns, spec(0), gas(1.), flat(1.), H);
    }
    assert_eq!(c.speed, 0.);
    assert!(c.vertical < -2.);
    for _ in 0..500 {
        advance(&mut c, &mut dyns, spec(0), gas(0.), flat(1.), H);
        assert!(c.pos.y >= -0.25);
    }
    assert!(c.pos.y.abs() < 0.01 && c.vertical.abs() < 0.01, "{c:?}");
}
#[test]
fn graded_wheels_and_inverse_pose() {
    for yaw in [0., PI * 0.25, FRAC_PI_2, PI] {
        let mut c = Car {
            yaw,
            ..Default::default()
        };
        let mut dyns = Dynamics::new(&c);
        let s = spec(0);
        let surface = |p: Pos| Patch {
            y: p.z * 0.13,
            mu: 1.,
            drag: 0.14,
        };
        for _ in 0..360 {
            let w = supports(&c, s, surface);
            advance(
                &mut c,
                &mut dyns,
                s,
                Input {
                    handbrake: true,
                    ..Default::default()
                },
                w,
                H,
            );
        }
        let mut out = Vec::new();
        vehicle(&mut out, &c, 0, true);
        let tires: Vec<_> = out.iter().filter(|b| b.wheel && b.size.x > 0.2).collect();
        assert_eq!(tires.len(), 4);
        for (i, b) in tires.into_iter().enumerate() {
            let foot = b.pos.y - R;
            let error = (foot - surface(b.pos).y).abs();
            assert!(error < 0.02, "{error}: {c:?}");
            let local = Pos::new(b.pos.x - c.pos.x, b.pos.y - c.pos.y, b.pos.z - c.pos.z)
                .unrotated(c.yaw, c.pitch, c.roll);
            let (x, z) = s.arm(i);
            assert!((local.x - x).abs() < 0.001 && (local.z - z).abs() < 0.001);
        }
    }
}
#[test]
fn rack_centres_and_grade_release() {
    for id in 0..3 {
        let s = spec(id);
        for steer in [-s.lock, s.lock] {
            let c = Car {
                steer,
                ..Default::default()
            };
            let mut blocks = vec![];
            vehicle(&mut blocks, &c, id, true);
            let mut tyres = blocks.iter().filter(|b| b.wheel && b.size.x > 0.2);
            for _ in 0..2 {
                let wheel = tyres.next().unwrap();
                let centre = wheel.pos.x + 2. * s.axle / wheel.yaw.tan();
                assert!((centre - 2. * s.axle / steer.tan()).abs() < 0.001);
            }
        }
    }
    for (mu, release) in [(1., true), (0.02, false)] {
        let mut c = Car {
            pitch: (-0.08_f32).atan(),
            ..Default::default()
        };
        let mut dyns = Dynamics::new(&c);
        for i in 0..360 {
            let w = supports(&c, spec(0), |p| Patch {
                y: -0.08 * p.z,
                mu,
                drag: 0.14,
            });
            advance(
                &mut c,
                &mut dyns,
                spec(0),
                Input {
                    handbrake: i < 120 || !release,
                    ..Default::default()
                },
                w,
                H,
            );
            if i == 119 && release {
                assert_eq!(c.pos.z, 0.);
            }
        }
        eprintln!("8% descent mu={mu} release={release}: {:.3} m", c.pos.z);
        assert!(c.pos.z > 0.75);
    }
}

#[test]
fn verge_transition_and_surface_stops() {
    use crate::world::urban::Finish::{Asphalt, Grass, Gravel, Soil};
    let stops = [Asphalt, Gravel, Soil, Grass, Grass];
    let mut distances = [0.; 5];
    for (i, finish) in stops.into_iter().enumerate() {
        let (mu, drag) = finish.contact(if i == 4 { 1. } else { 0. });
        let mut c = Car {
            speed: 18.,
            ..Default::default()
        };
        let mut dyns = Dynamics::new(&c);
        let w = [Patch { y: 0., mu, drag }; 4];
        advance(&mut c, &mut dyns, spec(0), gas(0.), w, H);
        assert!(c.speed > 17.9 && c.speed < 18.);
        for _ in 0..1200 {
            advance(&mut c, &mut dyns, spec(0), gas(-1.), w, H);
            if c.speed == 0. {
                break;
            }
        }
        assert_eq!(c.speed, 0.);
        distances[i] = c.pos.z;
    }
    eprintln!("18 m/s asphalt/gravel/soil/grass/wet grass: {distances:.2?} m");
    assert!(distances.windows(2).all(|d| d[0] < d[1]));
}

#[test]
fn downhill_coasts_faster() {
    let mut distance = [0.; 2];
    for (i, d) in distance.iter_mut().enumerate() {
        let mut c = Car {
            speed: 8.,
            yaw: i as f32 * PI,
            ..Default::default()
        };
        let mut dyns = Dynamics::new(&c);
        for _ in 0..150 {
            let w = supports(&c, spec(0), |p| Patch {
                y: p.z * 0.12,
                mu: 1.,
                drag: 0.14,
            });
            advance(&mut c, &mut dyns, spec(0), gas(0.), w, H);
        }
        *d = c.pos.z.abs();
    }
    assert!(distance[1] > distance[0] + 1., "{distance:?}");
}
#[test]
fn glancing_hit_and_stacked_layers() {
    let mut a = Car {
        speed: 12.,
        lateral: 3.,
        ..Default::default()
    };
    let mut b = Car {
        pos: Pos::new(1.85, 0., 1.4),
        ..Default::default()
    };
    let s = spec(0);
    let hit = contact(&a, s, &b, s).unwrap();
    collide(&mut a, s, &mut b, s, hit);
    assert!(a.speed > 10. && b.lateral > 0. && a.yaw_rate.abs() > 0.1);
    b.pos = Pos::new(0., 5., 0.);
    assert!(contact(&a, s, &b, s).is_none());
}
// The Meridian Street / Jade Street crossing has a northbound approach.
fn meridian_red() -> u64 {
    let j = streets()
        .crossings
        .iter()
        .find(|j| j.center.dist(ground(0., 80.)) < 1.)
        .expect("Meridian crossing");
    let north = usize::from(j.headings[0].cos().abs() < 0.8);
    (900 - (j.phase + 300 * north as u64) % 600) % 600
}
#[test]
fn one_way_lane_rejects_wrong_heading_and_remote_queries() {
    let mut lanes = Lanes::default();
    lanes.index(vec![
        ground(0., 0.),
        ground(0., 10.),
        ground(0., 20.),
        ground(40., 20.),
        ground(40., 0.),
    ]);
    let mut c = Car {
        pos: ground(0., 10.),
        ..Default::default()
    };
    assert!(lanes.nearest(&c).is_some());
    c.yaw = PI;
    assert!(lanes.nearest(&c).is_none());
    c.pos = ground(300., 0.);
    assert!(lanes.nearest(&c).is_none());
}
#[test]
fn signal_holds_then_releases() {
    let c = Car {
        pos: ground(2.2, 70.5),
        traffic: true,
        ..Default::default()
    };
    let red = meridian_red();
    assert!(pilot(&c, red).handbrake);
    assert!(pilot(&c, red + 300).forward > 0.);
}
#[test]
#[ignore = "repeatable city-only timing; run with --ignored --nocapture"]
fn fleet_benchmark() {
    let mut g = Game {
        cars: cars(),
        players: vec![Player {
            car: Some(0),
            ..Default::default()
        }],
        ..Default::default()
    };
    let begin = std::time::Instant::now();
    for t in 0..1800 {
        g.tick = t;
        tick(
            &mut g,
            &[Input {
                forward: if t % 180 < 120 { 1. } else { -1. },
                turn: if t % 240 < 120 { 0.3 } else { -0.3 },
                ..Default::default()
            }],
        );
    }
    eprintln!(
        "{} cars / 1800 ticks: {:?} mean",
        g.cars.len(),
        begin.elapsed() / 1800
    );
    assert!(
        g.cars
            .iter()
            .all(|c| c.pos.x.is_finite() && c.pos.y.is_finite() && c.pos.z.is_finite())
    );
}

#[test]
fn high_speed_building_contact_preserves_street_side() {
    let mut g = Game {
        players: vec![Player {
            car: Some(0),
            ..Default::default()
        }],
        cars: vec![Car {
            pos: ground(24., 9.),
            speed: 38.,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(world::solid(Pos::new(24., 0.62, 19.)));
    for _ in 0..15 {
        tick(&mut g, &[]);
        assert!(g.cars[0].pos.z < 16.1, "{:?}", g.cars[0]);
    }
}
#[test]
fn approaching_red_brakes_before_stop_line() {
    let red = meridian_red();
    let mut c = Car {
        pos: ground(2.2, 55.),
        traffic: true,
        speed: 10.,
        ..Default::default()
    };
    let mut dyns = Dynamics::new(&c);
    for t in red..red + 300 {
        let cmd = pilot(&c, t);
        for _ in 0..4 {
            advance(&mut c, &mut dyns, spec(0), cmd, flat(0.64), H);
        }
        assert!(c.pos.z < 72., "{t}: {c:?}");
    }
    assert!(c.speed.abs() < 0.15, "{c:?}");
    for t in red + 300..red + 410 {
        let cmd = pilot(&c, t);
        for _ in 0..4 {
            advance(&mut c, &mut dyns, spec(0), cmd, flat(1.), H);
        }
    }
    assert!(c.pos.z > 80., "{c:?}");
}
#[test]
fn drive_crossing_preserves_support_layer() {
    for elevated in [false, true] {
        let mut car = Car {
            pos: ground(0., 120.),
            ..Default::default()
        };
        let mut dyns = Dynamics::new(&car);
        if elevated {
            car.pos.y += 5.;
            car.yaw = FRAC_PI_2;
        }
        settle(&mut car, 0);
        for _ in 0..120 {
            let w = supports(&car, spec(0), |p| patch(p, 0));
            advance(&mut car, &mut dyns, spec(0), gas(0.), w, H);
        }
        assert!(
            (car.pos.y - world::height(0., 120.) - if elevated { 5. } else { 0. }).abs() < 0.02
        );
    }
}

// Flat test strip, same 30 Hz control samples and adaptive substeps as step().
fn frame(c: &mut Car, dyns: &mut Dynamics, id: usize, input: Input, mu: f32) {
    let n = substeps(c);
    for _ in 0..n {
        advance(c, dyns, spec(id), input, flat(mu), DT / n as f32);
    }
}
#[test]
fn handling_trace() {
    for (label, speed, gas_on, mu, brake) in [
        ("dry", 18., 1., 1., false),
        ("wet", 18., 1., 0.64, false),
        ("coast", 18., 0., 1., false),
        ("launch", 0., 1., 1., false),
        ("drift", 14., 0., 1., true),
        ("slow", 4., 0., 1., false),
        ("fast", 30., 1., 1., false),
    ] {
        let mut c = Car {
            speed,
            ..Default::default()
        };
        let mut dyns = Dynamics::new(&c);
        let mut peak = 0f32;
        let mut heading = 0f32;
        let mut tail = 0f32;
        for t in 0..60 {
            let input = if t < 30 {
                Input {
                    turn: 1.,
                    forward: gas_on,
                    handbrake: brake && (16..25).contains(&t),
                    ..Default::default()
                }
            } else {
                Input::default()
            };
            frame(&mut c, &mut dyns, 0, input, mu);
            peak = peak.max(c.lateral.abs());
            if t == 29 {
                heading = c.yaw.to_degrees();
            }
            if t == 44 {
                tail = c.lateral.abs();
            }
        }
        assert!(heading > 15. && c.yaw_rate.abs() < 0.05, "{label}: {c:?}");
        if brake {
            assert!(peak > 2. && tail < 0.6 && c.speed > 4.);
        } else {
            assert!(peak < 2.5 && tail < 0.65, "{label}: {peak} {tail}");
            assert!((c.yaw.to_degrees() - heading).abs() < 6., "{label}");
        }
        if label == "dry" {
            assert!((25.0..34.0).contains(&heading) && c.speed > 15. && tail < 0.2);
        }
        if label == "wet" {
            assert!((16.0..25.0).contains(&heading) && c.speed > 13.);
        }
        eprintln!(
            "trace {label}: yaw@1 {heading:.2} peak {peak:.3} slip@1.5 {tail:.3} yaw@2 {:.2} rate {:.3} speed {:.2}",
            c.yaw.to_degrees(),
            c.yaw_rate,
            c.speed
        );
    }
    let mut c = Car {
        speed: 18.,
        ..Default::default()
    };
    let mut dyns = Dynamics::new(&c);
    for _ in 0..60 {
        frame(&mut c, &mut dyns, 0, gas(0.), 1.);
    }
    assert!((12.0..14.0).contains(&c.speed));
    eprintln!("coast 2s {:.2} m/s", c.speed);
}

#[test]
fn parking_tap_and_slalom_recover_across_classes() {
    for id in 0..3 {
        let mut c = Car {
            speed: 3.,
            ..Default::default()
        };
        let mut dyns = Dynamics::new(&c);
        frame(
            &mut c,
            &mut dyns,
            id,
            Input {
                turn: 1.,
                ..gas(0.4)
            },
            1.,
        );
        assert!(c.steer > 0.10 && c.yaw_rate > 0.035, "tap: {c:?}");
        frame(&mut c, &mut dyns, id, gas(0.4), 1.);
        assert!(c.steer.abs() < 0.001);
        for mu in [1., 0.64] {
            let mut c = Car {
                speed: 16.,
                ..Default::default()
            };
            let mut dyns = Dynamics::new(&c);
            for t in 0..90 {
                let cmd = if t < 60 {
                    Input {
                        turn: if t % 30 < 15 { 1. } else { -1. },
                        run: true,
                        ..gas(1.)
                    }
                } else {
                    Input::default()
                };
                frame(&mut c, &mut dyns, id, cmd, mu);
                assert!(c.lateral.abs() < 3., "class={id} mu={mu} t={t} {c:?}");
            }
            assert!(
                c.speed > 10. && c.lateral.abs() < 0.2 && c.yaw_rate.abs() < 0.02,
                "class={id} mu={mu} {c:?}"
            );
        }
    }
}

#[test]
fn route_fleet_has_real_support_and_moves() {
    let fleet = cars();
    let mut moving = 0;
    let mut rentals = 0;
    let mut worst = 0f32;
    let mut sectors = [false; 4];
    for (id, seed) in fleet.iter().enumerate() {
        if world::downtown(seed.pos.x, seed.pos.z) {
            continue;
        }
        assert!(
            world::road_distance(seed.pos.x, seed.pos.z) <= 6.01,
            "{seed:?}"
        );
        assert!(!blocked(point(seed, 0., 0.6, 0.)));
        if !seed.traffic {
            rentals += 1;
            continue;
        }
        moving += 1;
        sectors[usize::from(seed.pos.x > 0.) + 2 * usize::from(seed.pos.z > 0.)] = true;
        let mut c = seed.clone();
        let mut dyns = Dynamics::new(&c);
        // A returning car can finish near its starting point.
        let mut travelled = 0.;
        for t in 0..600 {
            let prev = c.pos;
            let cmd = pilot(&c, t);
            let w = supports(&c, spec(id), |p| patch(p, t));
            advance(&mut c, &mut dyns, spec(id), cmd, w, DT);
            travelled += prev.dist(c.pos);
            let offset = world::road_distance(c.pos.x, c.pos.z);
            assert!(offset < 9., "id={id} t={t} offset={offset} {c:?}");
            worst = worst.max(offset);
        }
        assert!(travelled > 85., "{id}: {travelled} m, {seed:?} -> {c:?}");
    }
    eprintln!(
        "routes: {} lanes, {moving} moving, {rentals} parked, max offset {worst}",
        lanes().loops.len()
    );
    assert!(sectors.into_iter().all(|populated| populated));
    assert!(moving >= 20 && rentals >= 20 && worst < 9.);
}
#[test]
fn cached_route_matches_uncached_commands_bit_for_bit() {
    fn uncached(c: &Car, lane: &[Pos], i: usize) -> Input {
        let mut length = 0.;
        let mut aim = None;
        let mut angle = 0f32;
        for n in 0..lane.len() {
            let a = lane[(i + n) % lane.len()];
            let b = lane[(i + n + 1) % lane.len()];
            length += a.dist(b);
            if length >= 5. && aim.is_none() {
                aim = Some(b);
            }
            if a.dist(b) > 0.01 {
                let yaw = (b.x - a.x).atan2(b.z - a.z);
                angle = angle.max(((yaw - c.yaw + PI).rem_euclid(TAU) - PI).abs());
            }
            if length > 18. {
                break;
            }
        }
        let p = aim.unwrap_or(lane[i]);
        let angle_to = (p.x - c.pos.x).atan2(p.z - c.pos.z);
        let turn = ((angle_to - c.yaw + PI).rem_euclid(TAU) - PI) * 3.4;
        let target = if angle > 0.65 { 3.1 } else { 12. - angle * 11. };
        Input {
            turn: turn.clamp(-1., 1.),
            forward: ((target - c.speed) * 0.8).clamp(-1., 1.),
            ..Default::default()
        }
    }

    let mut map = Lanes::default();
    let points = vec![
        Pos::new(0., 0., 0.),
        Pos::new(0., 0., 0.),
        Pos::new(0.01, 0., 0.),
        Pos::new(0.01, 0., 5.),
        Pos::new(0.01, 0., 18.),
        Pos::new(0.12, 0., 21.),
        Pos::new(-3., 0., 29.),
    ];
    map.index(points.clone());
    for (i, &pos) in points.iter().enumerate() {
        for yaw in [-PI, -0.65, 0., 0.12, 0.65, PI] {
            let c = Car {
                pos,
                yaw,
                speed: 10.5,
                ..Default::default()
            };
            let before = uncached(&c, &points, i);
            let after = follow(&c, &map.loops[0], i);
            assert_eq!(before.forward.to_bits(), after.forward.to_bits());
            assert_eq!(before.turn.to_bits(), after.turn.to_bits());
        }
    }
}
#[test]
fn open_route_returns_without_cross_map_chord() {
    let mut map = Lanes::default();
    let road: Vec<_> = (0..=100)
        .map(|i| Pos::new(1200., 0., 200. + 2. * i as f32))
        .collect();
    map.add(&road);
    let lane = &map.loops[0];
    let mut c = Car {
        pos: lane[80].pos,
        speed: 8.,
        ..Default::default()
    };
    let mut dyns = Dynamics::new(&c);
    for _ in 0..480 {
        let (route, i) = map.nearest(&c).unwrap();
        let cmd = follow(&c, route, i);
        frame(&mut c, &mut dyns, 0, cmd, 1.);
        assert!((c.pos.x - 1200.).abs() < 9. && c.pos.z < 401., "{c:?}");
    }
    assert!(c.yaw.cos() < -0.95 && c.pos.z < 340., "{c:?}");
}
#[test]
fn no_grid_furniture_or_walkers_in_backcountry() {
    let g = Game {
        players: vec![Player {
            pos: ground(2480., -1680.),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut out = vec![];
    blocks(&g, 0, &mut out);
    assert!(out.is_empty());
}

#[test]
fn opening_and_town_fleet_follow_the_survey() {
    let fleet = cars();
    assert_eq!(fleet.len(), 141);
    let mut town = 0;
    for (id, c) in fleet.iter().enumerate() {
        if id < 8 {
            let along = 16. + 16. * (id / 2) as f32;
            let p = if id % 2 == 0 {
                ground(along, 6.)
            } else {
                ground(6., along)
            };
            assert!(!c.traffic && c.pos.dist(p) < 4., "{id}: {c:?}");
        }
        if !world::downtown(c.pos.x, c.pos.z) {
            continue;
        }
        assert!(world::road_distance(c.pos.x, c.pos.z) <= 6.1);
        if c.traffic {
            town += 1;
            assert!(lanes().nearest(c).is_some());
        }
    }
    assert!(town >= 10);
    eprintln!(
        "{} signals, {town} urban drivers",
        streets().crossings.len()
    );
}
#[test]
fn commuter_uses_shared_character_at_carriage_feet() {
    let t = crate::transit::LEG + 480;
    let train = (0..crate::transit::TRAIN_COUNT)
        .find(|&n| passengers(t, n) > 0)
        .unwrap();
    let eye = crate::transit::train_pos(t, train);
    let mut out = Vec::new();
    commute::blocks(
        &Game {
            tick: t,
            ..Default::default()
        },
        eye,
        &mut out,
    );
    for along in [-2.6, 2.6] {
        let p = crate::transit::passenger(t, train, along, 0.92);
        assert!(
            out.iter()
                .filter(|b| b.pos.dist(p) < 0.6 && (b.pos.y - p.y).abs() < 2.)
                .count()
                >= 5
        );
    }
}

#[test]
fn parked_and_traffic_match_explicit_road_steps() {
    // One isolated car: compare the resolver with the pre-shortcut step policy.
    for distance in [114., 115., 500.] {
        for (traffic, speed, rebound) in [
            (false, 0., 0.),
            (false, 0., 0.1),
            (false, 7., 0.),
            (true, 0., 0.),
            (true, 7., 0.),
        ] {
            let mut car = Car {
                pos: ground(300., 0.),
                speed,
                traffic,
                ..Default::default()
            };
            let mut g = Game {
                cars: vec![car.clone()],
                players: vec![Player::default(); 100],
                ..Default::default()
            };
            g.players[99].pos = ground(car.pos.x + distance, 0.);
            if rebound != 0. {
                let mut d = Dynamics::new(&car);
                d.pitch_rate = rebound;
                d.save(&mut g, 0, &car);
            }
            let mut expected = g.clone();
            if traffic || speed != 0. || rebound != 0. {
                let mut d = Dynamics::read(&g, 0);
                let mut input = if traffic {
                    let rounds = life::curb::dispatch::round_bodies(&g);
                    life::govern_fleet(&g, 0, pilot(&car, g.tick), &rounds, 0..1)
                } else {
                    Input {
                        handbrake: true,
                        ..Default::default()
                    }
                };
                let full = distance < 115. || !traffic;
                let steps = if full { substeps(&car) } else { 1 };
                let road = RoadStep {
                    s: Spec {
                        mode: Mode::Simulation,
                        ..spec(0)
                    },
                    tick: g.tick,
                    dt: DT / steps as f32,
                    full,
                    stopping: input.forward * speed < 0.,
                    trains: &[],
                };
                for _ in 0..steps {
                    road.substep(&mut car, &mut d, &mut input);
                }
                d.save(&mut expected, 0, &car);
                expected.cars[0] = car;
            }
            resolve(&mut g, &[], &[], vec![]);
            assert!(
                serde_json::to_vec(&g).unwrap() == serde_json::to_vec(&expected).unwrap(),
                "distance={distance} traffic={traffic} speed={speed} rebound={rebound}"
            );
        }
    }
}

#[test]
fn indexed_fleet_matches_linear_every_tick() {
    let mut game = crate::fresh(3);
    // Straddle zero and both mask word boundaries. A correction can move
    // a later driver before it gets its own turn.
    for (seat, id) in [0, 64, 128].into_iter().enumerate() {
        game.players[seat].car = Some(id);
        game.cars[id].pos = ground(seat as f32 - 1.01, 40.);
        game.cars[id].yaw = FRAC_PI_2;
        game.cars[id].speed = 22. - 10. * seat as f32;
        game.players[seat].pos = game.cars[id].pos;
    }
    let mut reference = game.clone();
    for tick in 1..=32 {
        let inputs = [crate::script(tick, 0), gas(-1.), gas(1.)];
        game.tick = tick;
        reference.tick = tick;
        step(&mut game, &inputs, &[]);
        let inputs = controls::update(&mut reference, &inputs);
        let linear = fleet::Fleet::linear(&reference.cars);
        resolve_fleet(&mut reference, &inputs, &[], vec![], linear);
        assert!(
            serde_json::to_vec(&game).unwrap() == serde_json::to_vec(&reference).unwrap(),
            "tick {tick}"
        );
    }
}

#[test]
fn driver_paths_preserve_ordered_impacts() {
    let mut game = crate::fresh(16);
    for (i, p) in game.players.iter_mut().enumerate() {
        p.car = Some(i);
        p.pos = game.cars[i].pos;
    }
    // Force an early substep contact between two predicted cars, changing
    // both the current trajectory and a later driver's initial conditions.
    game.cars[1] = game.cars[0].clone();
    game.cars[1].pos.x += 1.;
    game.cars[0].speed = 22.;
    let mut serial = game.clone();
    let inputs = vec![gas(-1.); 16];
    for _ in 0..5 {
        let serial_inputs = controls::update(&mut serial, &inputs);
        resolve(&mut serial, &serial_inputs, &[], vec![]);
        step(&mut game, &inputs, &[]);
        assert_eq!(crate::hash(&game), crate::hash(&serial));
    }
}

#[test]
fn garage_tuning_trades_passing_speed_for_stopping_distance() {
    let mut g = Game::default();
    for id in 0..3 {
        let runs = [0, 1, 2].map(|kit| {
            g.changes.insert(format!("service/tune/{id}"), kit);
            let s = tuned(&g, id);
            let mut c = Car {
                speed: 24.,
                ..Default::default()
            };
            let mut d = Dynamics::new(&c);
            for _ in 0..120 {
                advance(&mut c, &mut d, s, gas(1.), flat(1.), H);
            }
            let pass = c.speed;
            let mut c = Car {
                speed: 18.,
                ..Default::default()
            };
            let mut d = Dynamics::new(&c);
            for _ in 0..1500 {
                advance(&mut c, &mut d, s, gas(-1.), flat(0.7), H);
                if c.speed == 0. {
                    break;
                }
            }
            assert_eq!(c.speed, 0.);
            (pass, c.pos.z)
        });
        let [stock, sprint, rally] = runs;
        assert!(sprint.0 > stock.0 && stock.0 > rally.0, "{id}: {runs:?}");
        assert!(sprint.1 > stock.1 && stock.1 > rally.1, "{id}: {runs:?}");
    }
}

#[test]
fn garage_livery_is_visible_at_both_detail_levels() {
    let mut g = Game {
        cars: vec![
            Car {
                color: 0x129988,
                ..Default::default()
            };
            3
        ],
        ..Default::default()
    };
    for id in 0..3 {
        for near in [false, true] {
            for (style, ink) in [(1, 0xfff1c4), (2, 0x181532)] {
                g.changes.insert(format!("service/stripe/{id}"), style);
                let mut blocks = vec![];
                fleet_vehicle(&mut blocks, &g, id, near);
                assert!(blocks.iter().any(|b| b.color == 0x129988));
                assert!(blocks.iter().any(|b| b.color == ink && b.pos.y > 1.3));
                assert!(blocks.iter().any(|b| b.color == ink && b.pos.z < -1.9));
            }
        }
    }
}
