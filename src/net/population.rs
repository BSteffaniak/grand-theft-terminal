use super::*;

pub(super) fn population(n: usize, dispersed: bool) -> Game {
    assert!((4..=100).contains(&n));
    let mut game = crate::fresh(0);
    for i in 0..n {
        let id = digest(&[i as u8; 32]);
        assert_eq!(assign(&mut game, &id, 1, n), Some(vec![i]));
    }

    // Keep a witness at Salt Exchange even when the storm doesn't cover
    // the whole map. The front stays over this platform for the full minute.
    game.tick = 488_160;
    let platform = Pos::new(0., crate::world::height(0., 6.), 6.);
    game.players[0].pos = platform;
    if dispersed {
        spread_drivers(&mut game);
    } else {
        // Fill the platform from the centre out, facing the tracks. Five
        // rows at 70 cm spacing leave clearance for the 32 cm body radius.
        for (i, p) in game.players.iter_mut().enumerate() {
            let column = i / 5;
            let x = column.div_ceil(2) as f32 * if column % 2 == 0 { 0.7 } else { -0.7 };
            let z = 6. + [0., 0.7, -0.7, 1.4, -1.4][i % 5];
            p.pos = Pos::new(x, crate::world::height(x, z), z);
        }
    }

    for tick in [game.tick, game.tick + 60 * 30] {
        assert!(crate::env::light(tick) < 0.1);
        assert!(crate::env::rain_at(tick, platform.x, platform.z));
    }
    for (i, p) in game.players.iter().enumerate() {
        assert!(p.pos.y.is_finite());
        assert!(game.players[..i].iter().all(|q| p.pos.dist(q.pos) > 0.64));
        if !dispersed {
            assert!(p.pos.dist(platform) < 8. && p.car.is_none());
            assert!(crate::transit::prompt(&game, i).is_some());
        }
    }
    if dispersed {
        assert!(game.players.iter().any(|p| p.pos.dist(platform) > 1000.));
        assert!(game.cars[game.players[1].car.unwrap()].speed >= 25.);
    }
    game
}

fn spread_drivers(game: &mut Game) {
    // Use the fleet's surveyed, settled poses. Pick the farthest remaining
    // car from any occupied site, starting with a moving lane even at n=4.
    let mut nearest = vec![f32::INFINITY; game.cars.len()];
    for i in 1..game.players.len() {
        let last = game.players[i - 1].pos;
        for (d, car) in nearest.iter_mut().zip(&game.cars) {
            *d = d.min(last.dist(car.pos));
        }
        let id = (0..game.cars.len())
            .filter(|&id| i != 1 || game.cars[id].traffic)
            .max_by(|&a, &b| nearest[a].total_cmp(&nearest[b]))
            .unwrap();
        let car = &mut game.cars[id];
        // Launch only in-lane cars; don't accelerate out of parked bays.
        // Turn-only controls let drivers coast down after the initial burst.
        if car.traffic {
            car.speed = 27.;
            car.traffic = false;
        }
        let p = &mut game.players[i];
        p.car = Some(id);
        p.pos = car.pos;
        p.yaw = car.yaw;
    }
}
