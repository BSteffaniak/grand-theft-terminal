//! Survey points are steering targets only. From the parked loaner onward,
//! every movement, gate crossing and change of seat goes through host inputs.
use super::super::*;
use crate::model::{Car, Pos};

struct Drive {
    trip: Trip,
    road: &'static [Pos],
    cursor: usize,
}

impl Drive {
    fn start(name: &str) -> Self {
        let (_, road) = world::road_routes().find(|(n, _)| *n == name).unwrap();
        let (a, b) = (road[0], road[1]);
        let yaw = (b.x - a.x).atan2(b.z - a.z);
        let ground = |x, z| Pos::new(x, world::height(x, z), z);
        let mut player = crate::new_player(0);
        player.pos = ground(a.x - 2. * yaw.cos(), a.z + 2. * yaw.sin());
        let mut trip = Trip {
            game: Game {
                players: vec![player],
                cars: vec![Car {
                    pos: ground(a.x, a.z),
                    yaw,
                    ..Default::default()
                }],
                ..Default::default()
            },
            script: Vec::new(),
        };
        trip.interact();
        assert_eq!(
            trip.game.players[0].car,
            Some(0),
            "{name}: failed to enter loaner"
        );
        Self {
            trip,
            road,
            cursor: 0,
        }
    }

    fn step(&mut self) {
        let car = &self.trip.game.cars[0];
        let p = car.pos;
        // Only advance through adjacent samples. A nearby return leg must
        // never become a shortcut across the inside of a hairpin.
        while self.cursor + 1 < self.road.len()
            && p.dist(self.road[self.cursor + 1]) < p.dist(self.road[self.cursor])
        {
            self.cursor += 1;
        }
        let ahead = &self.road[self.cursor..];
        assert!(
            p.dist(ahead[0]) < 4.,
            "lost survey at {p:?}, next {:?}",
            ahead[0]
        );
        let finish = *ahead.last().unwrap();
        let bearing = |distance| {
            let target = ahead
                .iter()
                .copied()
                .find(|&q| p.dist(q) >= distance)
                .unwrap_or(finish);
            let error = (target.x - p.x).atan2(target.z - p.z) - car.yaw;
            error.sin().atan2(error.cos())
        };
        // Look farther ahead for braking than for steering. Allow 3 m/s²
        // for the final stop, then brake to walking speed for the E action.
        let cruise: f32 = if bearing(28.).abs() > 0.22 { 10. } else { 15. };
        let speed = cruise.min((6. * (p.dist(finish) - 2.).max(0.)).sqrt());
        let turn = if p.dist(finish) < 5. {
            0.
        } else {
            (2.4 * bearing(10.)).clamp(-1., 1.)
        };
        self.trip.step(Input {
            forward: (speed - car.speed).clamp(-1., 1.),
            turn,
            ..Default::default()
        });
        let g = &self.trip.game;
        let q = g.cars[0].pos;
        assert_eq!(g.players[0].car, Some(0));
        assert_eq!(g.players[0].pos, q);
        assert!(
            p.dist(q) < 1. && (p.y - q.y).abs() < 0.25,
            "snap at {}: {p:?} → {q:?}",
            g.tick
        );
        assert_eq!(world::surface(q.x, q.z), (1., 0.14), "off asphalt at {q:?}");
        assert!(
            (q.y - world::drive_height(q.x, q.z, p.y)).abs() < 0.25,
            "lost support at {q:?}"
        );
    }

    fn park(mut self, seconds: u64) -> Game {
        let finish = *self.road.last().unwrap();
        while self.trip.game.tick < seconds * 30 {
            let car = &self.trip.game.cars[0];
            if car.pos.dist(finish) < 3. && car.speed.abs() < 0.8 {
                self.trip.interact();
                let g = self.trip.game;
                assert_eq!(g.players[0].car, None);
                assert_eq!(g.cars[0].speed, 0.);
                assert!(g.players[0].pos.dist(finish) < 6.);
                return g;
            }
            self.step();
        }
        panic!("missed {finish:?}: {:?}", self.trip.game.cars[0]);
    }
}

#[test]
fn mountain_drive_from_lantern_ridge_to_high_divide() {
    let drive = Drive::start("Observatory Ascent");
    let start = drive.trip.game.cars[0].pos;
    let g = drive.park(300);
    let end = g.cars[0].pos;
    assert!(end.dist(Pos::new(965., 0., 2906.)) < 3.);
    assert!(
        end.y - start.y > 75.,
        "missing mountain climb: {start:?} → {end:?}"
    );
}

#[test]
fn lantern_drive_through_all_thirteen_gates() {
    let mut drive = Drive::start("Lantern Drive");
    let press = |action| Input {
        action,
        ..Default::default()
    };
    for _ in 0..9 {
        drive.trip.step(press('j'));
    }
    assert_eq!(drive.trip.game.players[0].job, "Lantern Drive");
    drive.trip.step(press('f'));
    let start = drive.trip.game.tick;
    let gates: &[(f32, f32, f32, f32)] = &include!("../../../data/terrain-lantern.in");
    assert_eq!(gates.len(), 14);
    let base = drive.trip.game.cars[0].pos.y;
    let mut summit = base;
    for (i, &(x, z, _, _)) in gates.iter().enumerate().skip(1) {
        let gate = format!("Lantern #{i}");
        let p = &drive.trip.game.players[0];
        assert_eq!(p.job, gate);
        assert_eq!(p.goal, Some(Pos::new(x, world::height(x, z), z)));
        assert_eq!((p.cash, p.score), (350, 0));
        // Jobs evaluate the driver's pose before this tick's physics step.
        while drive.trip.game.players[0].job == gate {
            let before = drive.trip.game.players[0].pos;
            assert!(
                drive.trip.game.tick - start < 180 * 30,
                "late at {gate}: {before:?}"
            );
            summit = summit.max(before.y);
            drive.step();
            if drive.trip.game.players[0].job != gate {
                assert!(
                    before.dist(Pos::new(x, 0., z)) <= 8.,
                    "missed {gate}: {before:?}"
                );
            }
        }
    }
    let g = drive.park(190);
    assert!(
        summit - base > 10. && summit - g.cars[0].pos.y > 10.,
        "missing ridge crossing: {summit}"
    );
    let p = &g.players[0];
    assert!(p.job.is_empty() && p.goal.is_none());
    assert_eq!((p.cash, p.score), (350 + 900, 1));
}
