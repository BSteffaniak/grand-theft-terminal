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
fn expired_invitation_and_decline_never_form_a_pair() {
    let mut g = crate::fresh(2);
    for _ in 0..6 {
        crate::advance(&mut g, &[press('j'); 2]);
    }
    crate::advance(&mut g, &[press('k')]);
    assert_eq!(g.changes["jobs:0:invite"], 1);
    for _ in 1..450 {
        crate::advance(&mut g, &[]);
    }
    crate::advance(&mut g, &[Input::default(), press('k')]);
    assert_eq!(g.changes["jobs:1:invite"], 0);
    crate::advance(&mut g, &[press('x')]);
    g = round_trip(&g);
    assert!(
        !g.changes
            .keys()
            .any(|k| k.ends_with(":invite") || k.ends_with(":partner"))
    );
}

#[test]
fn paired_relay_excludes_public_runner_after_restart() {
    // Seat two (index 1) is also a public escort and reaches both gates.
    let mut g = Game {
        players: (0..3).map(crate::new_player).collect(),
        ..Default::default()
    };
    for (p, x) in g.players.iter_mut().zip([0., 2., 0.5]) {
        p.pos = street(x, 0.);
        p.yaw = 0.;
    }
    for _ in 0..6 {
        crate::advance(&mut g, &[press('j'); 3]);
    }
    let idle = Input::default();
    crate::advance(&mut g, &[press('k')]);
    assert!(!g.changes.contains_key("jobs:0:partner"));
    crate::advance(&mut g, &[idle, idle, press('k')]);
    assert_eq!(g.changes["jobs:0:partner"], 2);
    for _ in 0..2 {
        crate::advance(&mut g, &[press('j')]);
    }
    crate::advance(&mut g, &[press('f')]);
    for (runner, stage) in [(0, "Exchange"), (2, "Anchor")] {
        assert_eq!(g.players[runner].job, stage);
        let goal = g.players[runner].goal.unwrap();
        assert_eq!(g.players[2 - runner].goal, Some(goal));
        assert_eq!(g.players[1].goal, None);
        g = round_trip(&g);
        for _ in 0..600 {
            if g.players.iter().all(|p| p.pos.dist(goal) < 4.) {
                break;
            }
            let controls: Vec<_> = g
                .players
                .iter()
                .map(|p| Input {
                    strafe: goal.x - p.pos.x,
                    forward: goal.z - p.pos.z,
                    run: true,
                    ..idle
                })
                .collect();
            crate::advance(&mut g, &controls);
        }
        assert!(
            g.players.iter().all(|p| p.pos.dist(goal) < 4.),
            "{:?} → {goal:?}",
            g.players[runner].pos
        );
        let mut keys = [idle; 3];
        keys[runner] = press('f');
        crate::advance(&mut g, &keys);
    }
    g = round_trip(&g);
    crate::advance(&mut g, &[press('f'); 3]);
    assert_eq!(
        g.players.iter().map(|p| p.cash).collect::<Vec<_>>(),
        [530, 350, 750]
    );
    assert!(g.players.iter().all(|p| p.goal.is_none()));
    crate::advance(&mut g, &[press('x')]);
    assert!(!g.changes.keys().any(|k| k.ends_with(":partner")));
}

#[test]
fn brine_share_pays_on_a_different_shift_only() {
    let mut t = Trip {
        game: Game {
            players: vec![crate::new_player(0)],
            ..Game::default()
        },
        script: Vec::new(),
    };
    t.game.players[0].pos = street(-450., 14.);
    for _ in 0..3 {
        t.step(press('l'));
    }
    t.walk_to(-450., 16.);
    t.step(press('f'));
    assert_eq!(t.game.players[0].cash, 350);
    for _ in 0..90 {
        t.step(Input::default());
    }
    let balance = t.game.players[0].cash;
    assert!(crate::jobs::prompt(&t.game, 0).contains("share $80"));
    t.step(press('f'));
    t.game = round_trip(&t.game);
    t.step(press('f'));
    assert_eq!(t.game.players[0].cash, balance - 80);
    t.step(press('l'));
    t.walk_to(-450., 6.);
    for j in 1..=16 {
        t.walk_to(-450. - 30. * j as f32, 6.);
    }
    t.walk_to(-930., 16.);
    for _ in 0..90 {
        t.step(Input::default());
    }
    let paid = t.game.players[0].cash;
    assert!((35..=41).contains(&(paid - (balance - 80))));
    t.game = round_trip(&t.game);
    for _ in 0..90 {
        t.step(Input::default());
    }
    assert_eq!(t.game.players[0].cash, paid);
}

#[test]
fn rail_mail_on_foot() {
    let mut trip = pickup();
    // The Ridge viaduct bends north across the old straight approach.
    // Cross at the flush station aprons and use the south side between them.
    trip.walk_to(0., -7.);
    for x in (30..=480).step_by(30) {
        trip.walk_to(x as f32, -7.);
        let p = &trip.game.players[0];
        assert!(p.car.is_none() && p.train.is_none());
    }
    trip.walk_to(480., 6.);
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
        // Cross the tracks on the level aprons, before the rising deck and
        // after its descent. Follow the south lane clear of the curved piers.
        let (x, z) = if car.pos.x < 48. {
            (48., -7.)
        } else if car.pos.x < 428. {
            (car.pos.x + 12., -7.)
        } else {
            (470., 8.)
        };
        let heading = (x - car.pos.x).max(12.).atan2(z - car.pos.z);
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
