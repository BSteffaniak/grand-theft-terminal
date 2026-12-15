//! V4/G4: carry the same Rail mail contract from Salt Exchange to High Lantern.
use super::{Input, Trip, round_trip, world};
use crate::model::{Car, Game, Pos};
use std::f32::consts::FRAC_PI_2;

fn street(x: f32, z: f32) -> Pos {
    Pos::new(x, world::height(x, z), z)
}

fn press(action: char) -> Input {
    Input {
        action,
        ..Default::default()
    }
}

fn pickup() -> Trip {
    // One parked loaner outside the station's E prompt. From here on only
    // host inputs and a checked save/load round trip change the game.
    let mut player = crate::new_player(0);
    player.pos = street(0., 6.);
    let mut trip = Trip {
        game: Game {
            players: vec![player],
            cars: vec![Car {
                pos: street(20., 9.),
                yaw: FRAC_PI_2,
                ..Default::default()
            }],
            ..Default::default()
        },
        script: Vec::new(),
    };
    for _ in 0..5 {
        trip.step(press('j'));
    }
    let p = &trip.game.players[0];
    assert_eq!(p.job, "Rail mail");
    assert_eq!(p.goal, Some(street(0., 8.)));
    trip.step(press('f'));
    let p = &trip.game.players[0];
    assert_eq!(p.job, "Express");
    assert_eq!(p.goal, Some(street(480., 8.)));
    trip
}

fn deliver(mut trip: Trip) {
    let p = &trip.game.players[0];
    assert_eq!(p.job, "Express");
    assert!(p.pos.dist(street(480., 8.)) <= 8., "arrival: {:?}", p.pos);
    assert_eq!((p.cash, p.score), (350, 0));
    for attempt in 0..3 {
        if attempt == 2 {
            trip.game = round_trip(&trip.game);
        }
        trip.step(press('f'));
        let p = &trip.game.players[0];
        assert_eq!((p.cash, p.score), (350 + 315, 1));
        assert!(p.job.is_empty() && p.goal.is_none());
    }
}

#[test]
fn simultaneous_purchase_has_one_owner_and_one_debit_after_restart() {
    let mut g = Game {
        players: (0..2).map(crate::new_player).collect(),
        cars: vec![Car {
            pos: street(20., 9.),
            ..Default::default()
        }],
        ..Default::default()
    };
    g.players[0].pos = street(18., 9.);
    g.players[1].pos = street(22., 9.);
    for _ in 0..2 {
        crate::advance(&mut g, &[press('b'); 2]);
        g = round_trip(&g);
        assert_eq!(g.cars.len(), 1);
        assert_eq!(g.players[0].owned, [0]);
        assert_eq!(g.players[0].cash, 0);
        assert!(g.players[1].owned.is_empty());
        assert_eq!(g.players[1].cash, 350);
    }
    crate::advance(&mut g, &[Input::default(), press('e')]);
    assert_eq!(g.players[1].car, None);
    crate::advance(&mut g, &[press('e')]);
    assert_eq!(g.players[0].car, Some(0));
}

#[test]
fn rail_mail_on_foot() {
    let mut trip = pickup();
    for x in (30..=480).step_by(30) {
        trip.walk_to(x as f32, 6.);
        let p = &trip.game.players[0];
        assert!(p.car.is_none() && p.train.is_none());
    }
    deliver(trip);
}

#[test]
fn rail_mail_by_car() {
    let mut trip = pickup();
    trip.walk_to(18., 6.);
    trip.interact();
    assert_eq!(trip.game.players[0].car, Some(0));
    for _ in 0..1800 {
        let car = &trip.game.cars[0];
        if car.pos.x >= 478. {
            break;
        }
        // Look ahead along the flat station approach to correct tyre drift.
        let heading = 12_f32.atan2(9. - car.pos.z);
        trip.step(Input {
            forward: if car.speed < 14. { 1. } else { 0. },
            turn: (heading - car.yaw).clamp(-1., 1.),
            ..Default::default()
        });
    }
    let p = &trip.game.players[0];
    assert_eq!(p.car, Some(0));
    assert_eq!(p.pos, trip.game.cars[0].pos);
    deliver(trip);
}

#[test]
fn rail_mail_by_train() {
    let mut trip = pickup();
    trip.wait_for("E board");
    trip.interact();
    let train = trip.game.players[0].train.expect("eastbound Ridge");
    trip.wait_for("Closed");
    trip.wait_for("E exit");
    assert_eq!(trip.game.players[0].train, Some(train));
    // Even at the destination the handoff must wait for the platform.
    trip.step(press('f'));
    trip.interact();
    assert_eq!(trip.game.players[0].train, None);
    deliver(trip);
}
