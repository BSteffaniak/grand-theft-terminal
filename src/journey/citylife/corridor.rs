//! One clock, one player. The return uses the Ridge connection at Switchback,
//! not a new game at a platform or the map's fast-travel controls.
use super::*;
use crate::districts;

fn jade(t: &mut Trip, next: &str, exit: &str) {
    let cue = |t: &Trip| buses::prompt(&t.game, 0).unwrap_or_default();
    let board = format!("E board Jade 1 → {next}");
    let leave = format!("E leave · {exit}");
    assert!(
        cue(t).starts_with("E queue Jade 1"),
        "{} {}",
        t.game.tick,
        cue(t)
    );
    t.interact();
    assert!(cue(t).starts_with("Queued"));
    for _ in 0..2790 {
        if cue(t).starts_with(&board) {
            break;
        }
        t.idle(1);
    }
    assert!(cue(t).starts_with(&board), "{} {}", t.game.tick, cue(t));
    t.interact();
    assert!(t.game.changes.contains_key("places:0:jade"));
    t.idle(400);
    t.interact();
    assert!(t.game.changes.contains_key("places:0:jade"));
    for _ in 0..1860 {
        if cue(t) == leave {
            break;
        }
        t.idle(1);
    }
    assert_eq!(cue(t), leave);
    t.interact();
    assert!(!t.game.changes.contains_key("places:0:jade"));
    eprintln!("{exit} {} {:?}", t.game.tick, t.game.players[0].pos);
}

#[test]
fn apartment_bus_tea_market_rail_home() {
    let mut initial = fresh(2);
    initial.tick = 6200; // before the day's wholesale delivery
    corridor(initial, false);
}

#[test]
fn night_market_closes_then_rainy_return() {
    // Late-start fixture: dispatch the actual morning delivery, not a
    // hand-written stock receipt. The journey itself starts in the evening.
    let mut initial = fresh(2);
    let day = 2 * 1440 * 450;
    initial.tick = day + 15 * 450;
    districts::advance(&mut initial);
    initial.tick = day + 162 * 2790 - 2170;
    corridor(initial, true);
}

fn corridor(initial: Game, night: bool) {
    let mut t = descend(initial.clone());
    to_jade(&mut t);
    jade(&mut t, "Lantern Court", "Lantern Court");
    let curb = t.game.players[0].pos;
    let cue = |t: &Trip| districts::prompt(&t.game, 0).unwrap_or_default();
    // Follow the path around the west end of the tea court.
    for (x, z) in [
        (-135., 112.),
        (-135., 139.),
        (-133., 151.8),
        (-104., 151.8),
        (-104., 153.65),
        (-82.5, 153.65),
    ] {
        t.walk_to(x, z);
    }
    let before = t.game.players[0].cash;
    let score = t.game.players[0].score;
    if night {
        t.walk_to(-83.5, 154.55);
        assert!(cue(&t).contains("night tea market"), "{}", cue(&t));
    } else {
        assert!(cue(&t).starts_with("tea wholesale"), "{}", cue(&t));
    }
    t.idle(72);
    let task = if night { "share tea" } else { "stack tea" };
    assert!(cue(&t).contains(task), "{}", cue(&t));
    t.game = round_trip(&t.game);
    if night {
        t.walk_to(-88., 154.55);
    } else {
        t.walk_to(-88.9, 153.65);
    }
    t.idle(132);
    assert!(cue(&t).contains("done today"), "{}", cue(&t));
    assert_eq!(t.game.players[0].score, score + 1);
    assert_eq!(t.game.players[0].cash, before + if night { 0 } else { 6 });
    if night {
        t.walk_to(-94., 153.5);
        let cart = |t: &Trip| crate::people::prompt(&t.game, 0).unwrap_or_default();
        assert!(cart(&t).contains("night noodles"), "{}", cart(&t));
        let closing = 2 * 1440 * 450 + (1360 - 350) * 450;
        assert!(t.game.tick < closing);
        t.idle(closing - t.game.tick);
        assert_eq!(env::clock(t.game.tick), "22:40");
        assert!(cart(&t).contains("closed"), "{}", cart(&t));
        t.interact();
        assert_eq!(t.game.players[0].cash, before);
        assert!(!t.game.changes.contains_key("service/district/tea-portions"));
    }
    for (x, z) in [
        (-104., 153.65),
        (-104., 151.8),
        (-133., 151.8),
        (-133., 139.),
        (-135., 125.),
        (-135., 100.),
        (-135., curb.z),
        (curb.x, curb.z),
    ] {
        t.walk_to(x, z);
    }
    if night {
        assert!(
            env::rain_at(t.game.tick, curb.x, curb.z),
            "dry at {}",
            t.game.tick
        );
        assert!(env::light(t.game.tick) < 0.2);
    }
    jade(&mut t, "Chinatown Gate", "Switchback North");
    for (x, z) in [(-472., 72.), (-472., 45.), (-472., 15.), (-480., 6.)] {
        t.walk_to(x, z);
    }
    t.wait_for("E board");
    t.interact();
    let train = t.game.players[0].train.expect("Switchback boarding");
    t.wait_for("Closed");
    t.interact();
    assert_eq!(t.game.players[0].train, Some(train));
    t.wait_for("E exit");
    assert_eq!(transit::station(t.game.players[0].pos.x), "Salt Exchange");
    t.interact();
    let p = &t.game.players[0];
    assert_eq!(p.train, None);
    assert_eq!(transit::station(p.pos.x), "Salt Exchange");
    t.walk_to(0., 15.);
    t.walk_to(24., 15.);
    t.walk_to(24., 27.);
    upstairs(&mut t);
    t.replay(initial);
}
