//! End-to-end trip through the same input path as the host. Seat 1 stays home.
use crate::{
    advance, env, fresh,
    model::{Game, Input},
    scene, store, transit, world,
};
use std::{fs, path::PathBuf, time::SystemTime};

mod city_surveys;
mod citylife;
mod day;
mod delivery;
mod production;
mod release;

struct SaveDir(PathBuf);

impl Drop for SaveDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn round_trip(game: &Game) -> Game {
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("gtt-journey-{}-{nonce}", std::process::id()));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&path).unwrap();
    let dir = SaveDir(path);
    store::save(&dir.0, game).unwrap();
    let restored = store::load(&dir.0).unwrap().expect("saved journey");
    assert_eq!(crate::hash(&restored), crate::hash(game));
    restored
}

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

    fn ride_lift(&mut self) {
        let roof = world::roof(self.game.players[0].pos).expect("market building");
        for _ in 0..4000 {
            if world::prompt(&self.game, 0).is_some_and(|s| s.contains("E Board lift")) {
                self.interact();
                break;
            }
            self.step(Input::default());
        }
        assert_eq!(self.game.players[0].pos.z, 26., "not in lift");
        let mut moving = false;
        for _ in 0..2000 {
            let y = self.game.players[0].pos.y;
            moving |= y > 0. && y < 3.6;
            if (roof - y - 3.6).abs() < 0.01
                && world::prompt(&self.game, 0).is_some_and(|s| s.contains("E Exit lift"))
            {
                assert!(moving, "missed lift motion");
                self.interact();
                assert_eq!(self.game.players[0].pos.z, 23.);
                return;
            }
            self.step(Input::default());
        }
        panic!("never reached top landing: {:?}", self.game.players[0].pos);
    }

    fn wait_for(&mut self, cue: &str) {
        // Allow two one-minute service slots and the full door cycle.
        for _ in 0..(30 * 135) {
            // An onward connection can say “via E exit” while doors are
            // closed. Match the train's own action field, not wayfinding.
            if transit::prompt(&self.game, 0).is_some_and(|s| {
                s.split(" | ")
                    .nth(1)
                    .and_then(|status| status.split(" · ").next())
                    == Some(cue)
            }) {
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
fn drive_across_grass_with_a_parked_save() {
    use crate::model::Pos;
    let ground = |x, z| Pos::new(x, world::height(x, z), z);
    let surface = |p: Pos| world::surface(p.x, p.z);
    let asphalt = (1., 0.14);
    let grass = (0.51, 1.05);

    // Start beside a parked fleet car, facing +Z down the gap between parcels.
    // From here on, only host ticks and the save round trip change state.
    let mut g = fresh(1);
    g.players[0].pos = ground(38., 6.);
    g.cars[0].pos = ground(40., 6.);
    g.cars[0].yaw = 0.;
    let enter_exit = Input {
        action: 'e',
        ..Default::default()
    };
    advance(&mut g, &[enter_exit]);
    assert_eq!(g.players[0].car, Some(0));
    assert_eq!(surface(g.cars[0].pos), asphalt);

    let drive = |g: &mut Game, forward| {
        let prev = g.cars[0].pos;
        advance(
            g,
            &[Input {
                forward,
                ..Default::default()
            }],
        );
        let c = &g.cars[0];
        assert_eq!(g.players[0].car, Some(0));
        assert_eq!(g.players[0].pos, c.pos);
        assert!(
            c.speed >= 0. && c.pos.z >= prev.z,
            "unexpected reversal at tick {}: {c:?}",
            g.tick
        );
        assert!(
            prev.dist(c.pos) < 1. && (prev.y - c.pos.y).abs() < 0.25,
            "snap from {prev:?} to {:?}",
            c.pos
        );
    };
    for _ in 0..300 {
        drive(&mut g, 1.);
        if g.cars[0].pos.z >= 24. {
            break;
        }
    }
    assert!(g.cars[0].pos.z >= 24. && g.cars[0].speed > 4.);
    // Opposite throttle brakes until stopped, then commands reverse. Release
    // it while still rolling slowly enough for the normal exit action to park.
    for _ in 0..180 {
        if g.cars[0].speed < 0.8 {
            break;
        }
        drive(&mut g, -1.);
    }
    let parked = g.cars[0].pos;
    assert_eq!(surface(parked), grass);
    advance(&mut g, &[enter_exit]);
    assert_eq!(g.players[0].car, None);
    assert_eq!(surface(g.players[0].pos), grass);
    assert_eq!(g.cars[0].speed, 0.);
    for _ in 0..30 {
        advance(&mut g, &[Input::default()]);
    }
    g = round_trip(&g);
    assert_eq!(g.cars[0].pos, parked);
    advance(&mut g, &[enter_exit]);
    assert_eq!(g.players[0].car, Some(0));
    assert!(g.cars[0].pos.dist(parked) < 0.01);
    for _ in 0..450 {
        drive(&mut g, 1.);
        if g.cars[0].pos.z >= 78. {
            break;
        }
    }
    let end = g.cars[0].pos;
    assert!(
        end.z >= 78. && (end.x - 40.).abs() < 2.,
        "missed next road: {end:?}"
    );
    assert_eq!(surface(end), asphalt);
}

fn downstairs(start: u64) -> Trip {
    let mut game = fresh(2);
    game.tick = start;
    descend(game)
}

fn descend(game: Game) -> Trip {
    let mut trip = Trip {
        game,
        script: Vec::new(),
    };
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
    trip
}

#[test]
fn sixth_floor_to_rooftop_market_after_missing_a_train() {
    let mut trip = descend(fresh(2));
    let home = fresh(2).players[1].pos;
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
    trip.game = round_trip(&trip.game);
    assert_eq!(trip.game.players[0].train, Some(id));
    trip.step(Input::default());
    assert_eq!(
        trip.game.players[0].pos,
        transit::train_pos(trip.game.tick, id)
    );
    // Walk three metres along the moving carriage, not along the track.
    for _ in 0..30 {
        trip.step(Input {
            strafe: -1.,
            ..Input::default()
        });
    }
    let centre = transit::train_pos(trip.game.tick, id);
    assert!(trip.game.players[0].pos.x > centre.x + 2.5);
    trip.wait_for("E exit");
    trip.interact();
    let rider = &trip.game.players[0];
    assert_eq!(rider.train, None);
    assert_ne!(transit::station(rider.pos.x), origin);
    assert!(transit::prompt(&trip.game, 0).is_some());
    assert_eq!(rider.pos.y, world::height(rider.pos.x, rider.pos.z));
    assert_eq!(transit::station(rider.pos.x), "High Lantern");
    let cash = rider.cash;
    trip.walk_to(480., 15.);
    trip.walk_to(504., 15.);
    trip.walk_to(504., 27.);
    trip.walk_to(510., 27.);
    trip.walk_to(510., 23.);
    trip.walk_to(513., 23.);
    trip.ride_lift();
    trip.walk_to(510., 23.);
    trip.walk_to(510., 27.);
    trip.walk_to(498., 27.);
    trip.walk_to(498., 21.);
    trip.walk_to(494., 21.);
    trip.walk_to(494., 33.);
    trip.walk_to(504., 33.);
    trip.walk_to(504., 21.);
    let market = &trip.game.players[0];
    assert_eq!(world::roof(market.pos), Some(market.pos.y));
    assert!(market.visited.iter().any(|v| v == "Rooftop Market"));
    assert_eq!(market.cash, cash);
    // The approach already spent a few ticks within range of the counter.
    for _ in 0..90 {
        trip.step(Input::default());
        if trip.game.players[0].cash != cash {
            break;
        }
    }
    let tick = trip.game.tick;
    let pay = if env::rain_at(tick, 504., 27.) {
        16
    } else if (360..1140).contains(&env::minutes(tick)) {
        10
    } else {
        14
    };
    assert_eq!(trip.game.players[0].cash, cash + pay);
    // A second full shift on the same day must not pay again.
    for _ in 0..90 {
        trip.step(Input::default());
    }
    assert_eq!(trip.game.players[0].cash, cash + pay);
    assert_eq!(trip.game.players[1].pos, home);

    // Replay identical commands, this time sampling both views throughout.
    production::replay_commute(trip);
}
