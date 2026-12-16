//! Scripted evidence of an optional branch, not a human free-roam session.
//! The script chooses Meridian; live street prompts decide where to stop.
use super::super::*;
use std::f32::consts::PI;

const MERIDIAN_X: f32 = 8.5;

fn to_fork() -> Trip {
    let mut t = descend(fresh(1));
    t.walk_to(24., 15.);
    t.walk_to(MERIDIAN_X, 15.);
    t
}

fn station(t: &mut Trip) {
    t.walk_to(0., 15.);
    t.walk_to(0., 6.);
    let board = transit::prompt(&t.game, 0).expect("platform board");
    assert!(board.starts_with("Salt Exchange"), "{board}");
}

fn follow_street(t: &mut Trip, cue: &str) {
    for _ in 0..240 {
        if crate::prompt(&t.game, 0).starts_with(cue) {
            return;
        }
        t.step(Input {
            forward: 1.,
            ..Input::default()
        });
    }
    panic!(
        "missed {cue} at {:?}: {}",
        t.game.players[0].pos,
        crate::prompt(&t.game, 0)
    );
}

#[test]
fn optional_meridian_bike_detour_and_return_to_salt_exchange() {
    // Control: the platform is reachable without taking the side street.
    let mut direct = to_fork();
    let fork = direct.game.players[0].pos;
    station(&mut direct);

    let mut t = to_fork();
    assert_eq!(t.game.players[0].pos, fork);
    let cash = t.game.players[0].cash;
    t.step(Input {
        look_yaw: PI,
        ..Input::default()
    });
    follow_street(&mut t, "E read the Meridian Post");
    t.interact();
    assert!(t.game.players[0].msg.contains("Morning edition"));

    // Take the first rental offered, then pass the original rack before
    // looking for a return prompt. No destination marker or job selection.
    follow_street(&mut t, "E rent bike");
    let start = t.game.players[0].pos;
    t.interact();
    assert_eq!(t.game.players[0].cash, cash - 2);
    follow_street(&mut t, "Cycle ·");
    // The bike needs more clearance than a pedestrian past the parked car.
    // Steer out between the racks, then line up with the promenade again.
    for (z, angle) in [(42., PI / 4.), (52., -PI / 4.)] {
        for _ in 0..60 {
            if t.game.players[0].pos.z >= z {
                break;
            }
            t.step(Input {
                forward: 1.,
                ..Input::default()
            });
        }
        for look_yaw in [angle, 0., 0., -angle] {
            t.step(Input {
                forward: 1.,
                look_yaw,
                ..Input::default()
            });
        }
    }
    follow_street(&mut t, "E lock and return bike");
    let end = t.game.players[0].pos;
    assert!(end.z - start.z > 25.);
    t.interact();
    assert!(crate::prompt(&t.game, 0).starts_with("E rent bike"));
    t.step(Input {
        look_yaw: PI,
        ..Input::default()
    });
    t.walk_to(MERIDIAN_X, 34.);
    t.walk_to(MERIDIAN_X, 15.);
    assert!(t.game.players[0].pos.dist(fork) < 0.1);
    station(&mut t);
    assert!(t.game.players[0].pos.dist(direct.game.players[0].pos) < 0.1);
    assert_eq!(t.game.players[0].cash, cash - 2);
    assert!(t.game.tick > direct.game.tick);
    assert_eq!(t.game.changes["service/street/dock/0"], 1);
    assert_eq!(t.game.changes["service/street/dock/1"], 3);

    // Audit every tick, including stairs, interactions and the ride, from
    // an untouched spawn. Even E must not relocate the rider on this route.
    let mut replay = fresh(1);
    let mut metres = 0.;
    for (i, input) in t.script.iter().enumerate() {
        let from = replay.players[0].pos;
        advance(&mut replay, &[*input]);
        assert_eq!(replay.tick, i as u64 + 1);
        let p = &replay.players[0];
        assert!(p.job.is_empty() && p.goal.is_none());
        assert!(p.car.is_none() && p.train.is_none());
        let step = from.dist(p.pos).hypot(p.pos.y - from.y);
        assert!(
            step < 0.5,
            "snap at {}: {from:?} → {:?}",
            replay.tick,
            p.pos
        );
        metres += step;
    }
    assert_eq!(crate::hash(&replay), crate::hash(&t.game));
    println!(
        "scripted Meridian detour: {metres:.1} m total, {:.1} m cycling, {} ticks vs {} direct",
        start.dist(end),
        replay.tick,
        direct.game.tick
    );
}
