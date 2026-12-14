//! End-to-end trip through the same input path as the host. Seat 1 stays home.
use crate::{
    advance, fresh,
    model::{Game, Input},
    scene, transit, world,
};

struct Trip {
    game: Game,
    script: Vec<Input>,
}

impl Trip {
    fn step(&mut self, input: Input) {
        self.script.push(input);
        advance(&mut self.game, &[input]);
    }

    fn interact(&mut self) {
        self.step(Input {
            action: 'e',
            ..Input::default()
        });
    }

    // Spawn faces -Z. Each leg is axis-aligned so we don't cut stair corners.
    fn walk_to(&mut self, x: f32, z: f32) {
        for _ in 0..200 {
            let p = self.game.players[0].pos;
            if (p.x - x).hypot(p.z - z) < 0.05 {
                return;
            }
            self.step(Input {
                forward: ((p.z - z) * 5.).clamp(-1., 1.),
                strafe: ((p.x - x) * 5.).clamp(-1., 1.),
                run: true,
                ..Input::default()
            });
        }
        panic!(
            "blocked heading to ({x}, {z}) at {:?}",
            self.game.players[0].pos
        );
    }

    fn wait_for(&mut self, cue: &str) {
        for _ in 0..1800 {
            if transit::prompt(&self.game, 0).is_some_and(|s| s.contains(cue)) {
                return;
            }
            self.step(Input::default());
        }
        panic!(
            "no {cue:?} at tick {}, last board: {:?}",
            self.game.tick,
            transit::prompt(&self.game, 0)
        );
    }
}

#[test]
fn sixth_floor_to_next_station_after_missing_a_train() {
    let mut trip = Trip {
        game: fresh(2),
        script: Vec::new(),
    };
    let home = trip.game.players[1].pos;
    let spawn = trip.game.players[0].pos;
    assert!(world::inside(spawn));
    assert!((spawn.y - 18.).abs() < 0.01);

    // Apartment door, west corridor, then five flights with a return aisle.
    trip.walk_to(24., 27.);
    trip.walk_to(18., 27.);
    for floor in (0..5).rev() {
        trip.walk_to(18., 33.);
        trip.walk_to(14., 33.);
        trip.walk_to(14., 21.);
        let landing = trip.game.players[0].pos;
        assert!(
            (landing.y - floor as f32 * 3.6).abs() < 0.01,
            "floor {floor}: {landing:?}"
        );
        trip.walk_to(18., 21.);
    }
    trip.walk_to(18., 27.);
    trip.walk_to(24., 27.);
    trip.walk_to(24., 15.);
    let street = trip.game.players[0].pos;
    assert!(!world::inside(street));
    assert_eq!(street.y, world::height(street.x, street.z));

    trip.walk_to(0., 15.);
    trip.walk_to(0., 6.);
    let platform = trip.game.players[0].pos;
    let origin = transit::station(platform.x);
    trip.wait_for("E board");
    trip.wait_for("Doors closed");
    trip.interact();
    assert_eq!(trip.game.players[0].train, None);
    trip.wait_for("Wait");
    trip.wait_for("E board");
    assert_eq!(trip.game.players[0].pos, platform);
    trip.interact();
    let id = trip.game.players[0]
        .train
        .expect("board the following train");
    // Leave the origin's exit window before looking for the next one.
    trip.wait_for("Closed");
    for _ in 0..300 {
        trip.step(Input::default());
        let rider = &trip.game.players[0];
        assert_eq!(rider.train, Some(id));
        assert_eq!(rider.pos, transit::train_pos(trip.game.tick, id));
    }
    assert!(trip.game.players[0].pos.x > platform.x + 10.);
    trip.wait_for("E exit");
    trip.interact();
    let rider = &trip.game.players[0];
    assert_eq!(rider.train, None);
    assert_ne!(transit::station(rider.pos.x), origin);
    assert!(transit::prompt(&trip.game, 0).is_some());
    assert_eq!(rider.pos.y, world::height(rider.pos.x, rider.pos.z));
    assert_eq!(trip.game.players[1].pos, home);

    // Replay identical commands, this time sampling both views throughout.
    let mut observed = fresh(2);
    for input in trip.script {
        advance(&mut observed, &[input]);
        if observed.tick % 30 == 0 {
            for seat in 0..2 {
                assert!(!scene::blocks(&observed, seat).is_empty());
            }
        }
    }
    assert_eq!(crate::hash(&observed), crate::hash(&trip.game));
}
