use super::*;

#[test]
fn pass_parked_van_and_return_to_lane() {
    let mut g = course(ground(2.2, 90.), 0., 10., 0);
    let mut van = Car {
        pos: ground(2.2, 118.),
        ..Default::default()
    };
    settle(&mut van, 1);
    let parked = van.pos;
    g.cars.push(van);

    for _ in 0..210 {
        let c = &g.cars[0];
        let lane = if c.pos.z < parked.z + 6. { -2.2 } else { 2.2 };
        let aim = (lane - c.pos.x).atan2(9.);
        let cmd = Input {
            turn: (1.8 * (aim - c.yaw).sin()).clamp(-1., 1.),
            forward: (10. - c.speed).clamp(0., 1.),
            ..Default::default()
        };
        drive(&mut g, cmd);
        let c = &g.cars[0];
        assert_eq!(g.cars[1].pos, parked);
        assert!(c.pos.x.abs() < 4.5 && c.speed > 7., "{c:?}");
        if (c.pos.z - parked.z).abs() < 5. {
            assert!(parked.x - c.pos.x > 2.5, "{c:?}");
        }
    }
    let c = &g.cars[0];
    assert!(c.pos.z > parked.z + 30., "{c:?}");
    assert!(
        (c.pos.x - parked.x).abs() < 0.6 && c.yaw.cos() > 0.99,
        "{c:?}"
    );
}
