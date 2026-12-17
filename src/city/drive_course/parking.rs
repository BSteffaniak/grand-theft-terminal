use super::*;

fn pedal(forward: f32) -> Input {
    Input {
        forward,
        ..Default::default()
    }
}

fn brake_to_rest(g: &mut Game, direction: f32) {
    for _ in 0..45 {
        drive(g, pedal(-direction));
        let speed = g.cars[0].speed;
        assert!(speed * direction >= 0., "skipped neutral: {speed}");
        if speed == 0. {
            return;
        }
    }
    panic!("failed to stop: {:?}", g.cars[0]);
}

#[test]
fn reverse_into_copper_quay_bay_and_hold() {
    // Ground deck, between the stripes 4.5 and 7.8 m east of the aisle.
    let mut g = course(Pos::new(-77.85, 0., -40.), PI, 0., 0);
    for _ in 0..210 {
        let c = &g.cars[0];
        if c.pos.z >= -32.3 {
            break;
        }
        let cmd = pedal(if c.speed > -1.8 { -0.6 } else { 0. });
        drive(&mut g, cmd);
    }
    assert!(g.cars[0].speed < -1.);
    brake_to_rest(&mut g, -1.);
    let parked = g.cars[0].pos;
    assert!(parked.dist(Pos::new(-77.85, 0., -32.)) < 0.5, "{parked:?}");
    assert!(parked.y.abs() < 0.1);
    for _ in 0..90 {
        let hold = Input {
            handbrake: true,
            ..Default::default()
        };
        drive(&mut g, hold);
        assert_eq!(g.cars[0].speed, 0.);
        assert!(g.cars[0].pos.dist(parked) < 0.02);
    }
}

#[test]
fn stop_and_go_along_the_lane() {
    let mut g = course(ground(2.2, 20.), 0., 0., 0);
    for _ in 0..4 {
        let start = g.cars[0].pos;
        for _ in 0..30 {
            drive(&mut g, pedal(1.));
        }
        let moving = &g.cars[0];
        assert!(moving.speed > 2. && moving.pos.z > start.z + 1.);
        let braking_z = moving.pos.z;
        brake_to_rest(&mut g, 1.);
        let stopped = g.cars[0].pos;
        assert!((0.1..4.).contains(&(stopped.z - braking_z)));
        assert!((stopped.x - 2.2).abs() < 0.3);
        for _ in 0..30 {
            drive(&mut g, Input::default());
        }
        assert!(g.cars[0].pos.dist(stopped) < 0.05);
    }
}
