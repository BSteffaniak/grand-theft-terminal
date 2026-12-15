//! One clock, one player. The return uses the Ridge connection at Switchback,
//! not a new game at a platform or the map's fast-travel controls.
use super::*;
use crate::districts;

const LEG: u64 = 930;
const HEADWAY: u64 = 3 * LEG;

// Jade has two coaches half a circuit apart. Use the service clock, not
// the HUD, to catch the correct side of the street at Lantern.
fn jade(t: &mut Trip, from: u64, legs: u64, next: &str, exit: &str, full: bool) {
    let cue = |t: &Trip| buses::prompt(&t.game, 0).unwrap_or_default();
    let board = format!("E board Jade 1 → {next}");
    let leave = format!("E leave · {exit}");
    let phase = t.game.tick % (1440 * 450) % HEADWAY;
    let wait = (from * LEG + HEADWAY - phase) % HEADWAY;
    if (2..=HEADWAY - 150).contains(&wait) {
        assert!(cue(t).starts_with("E queue Jade 1"), "{}", cue(t));
        t.interact();
        assert!(cue(t).starts_with("Queued"));
        t.idle(wait - 1);
    } else {
        t.idle(wait);
    }
    if full {
        let curb = t.game.players[0].pos;
        assert!(cue(t).starts_with("Full"), "{}", cue(t));
        t.interact();
        assert!(!t.game.changes.contains_key("places:0:jade"));
        t.idle(HEADWAY - 1);
        assert_eq!(t.game.players[0].pos, curb);
        assert!(!t.game.changes.contains_key("places:0:jade"));
    }
    assert!(cue(t).starts_with(&board), "{} {}", t.game.tick, cue(t));
    t.interact();
    let coach = t.game.changes["places:0:jade"];
    t.idle(400);
    t.game = round_trip(&t.game);
    t.interact();
    assert_eq!(t.game.changes["places:0:jade"], coach);
    t.idle(legs * LEG - 402);
    assert_eq!(cue(t), leave);
    t.interact();
    assert!(!t.game.changes.contains_key("places:0:jade"));
    eprintln!("{exit} {} {:?}", t.game.tick, t.game.players[0].pos);
}

#[test]
fn apartment_bus_tea_market_rail_home() {
    let mut initial = fresh(2);
    initial.tick = 6200; // before the day's wholesale delivery
    corridor(initial, false, false);
}

fn switchback_bay() -> Pos {
    // Third leg ends at the Jade terminus, not the nearby Works bay.
    buses::switchback_bay()
}

#[test]
fn full_jade_then_next_coach_tea_rail_home() {
    // Twelve real boardings on the opposite terminus. They stay aboard:
    // the same full vehicle comes round again during the tea stop.
    let mut initial = fresh(13);
    initial.tick = 2 * HEADWAY - 1;
    for rider in &mut initial.players[1..] {
        rider.pos = switchback_bay();
    }
    let mut inputs = [Input::default(); 13];
    for input in &mut inputs[1..] {
        input.action = 'e';
    }
    advance(&mut initial, &inputs);
    for i in 1..=12 {
        assert_eq!(
            buses::prompt(&initial, i).as_deref(),
            Some("E leave · Switchback North")
        );
    }
    corridor(initial, false, true);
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
    corridor(initial, true, false);
}

fn corridor(initial: Game, night: bool, full: bool) {
    let mut t = descend(initial.clone());
    to_jade(&mut t);
    jade(&mut t, 0, 1, "Lantern Court", "Lantern Court", full);
    tea(&mut t, night);
    jade(&mut t, 1, 2, "Chinatown Gate", "Switchback North", full);
    for (x, z) in [(-472., 72.), (-472., 45.), (-472., 15.), (-480., 6.)] {
        t.walk_to(x, z);
    }
    // These three eastbound slots have the ordinary eight-second dwell.
    // Keep the original closed-door input without polling a HUD cue.
    let boarding = t.game.tick.div_ceil(transit::LEG) * transit::LEG;
    t.idle(boarding - t.game.tick);
    t.interact();
    let train = t.game.players[0].train.expect("Switchback boarding");
    t.idle(boarding + 210 - t.game.tick);
    assert!(transit::prompt(&t.game, 0).unwrap().contains("Closed"));
    t.interact();
    assert_eq!(t.game.players[0].train, Some(train));
    // Cross a save boundary during the rail leg as well as on the bus.
    t.game = round_trip(&t.game);
    assert_eq!(t.game.players[0].train, Some(train));
    t.idle(boarding + transit::LEG - t.game.tick);
    assert_eq!(transit::station(t.game.players[0].pos.x), "Salt Exchange");
    t.interact();
    let p = &t.game.players[0];
    assert_eq!(p.train, None);
    assert_eq!(transit::station(p.pos.x), "Salt Exchange");
    t.walk_to(0., 15.);
    t.walk_to(24., 15.);
    t.walk_to(24., 27.);
    finish(t, initial);
}

fn tea(t: &mut Trip, night: bool) {
    let curb = t.game.players[0].pos;
    let cue = |t: &Trip| districts::prompt(&t.game, 0).unwrap_or_default();
    // Eastbound Jade drops us across the street from the market.
    if curb.z < 80. {
        t.walk_to(-135., 87.6);
    }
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
        assert!(cue(t).contains("night tea market"), "{}", cue(t));
    } else {
        assert!(cue(t).starts_with("tea wholesale"), "{}", cue(t));
    }
    t.idle(72);
    let task = if night { "share tea" } else { "stack tea" };
    assert!(cue(t).contains(task), "{}", cue(t));
    t.game = round_trip(&t.game);
    if night {
        t.walk_to(-88., 154.55);
    } else {
        t.walk_to(-88.9, 153.65);
    }
    t.idle(132);
    assert!(cue(t).contains("done today"), "{}", cue(t));
    assert_eq!(t.game.players[0].score, score + 1);
    assert_eq!(t.game.players[0].cash, before + if night { 0 } else { 6 });
    if night {
        t.walk_to(-94., 153.5);
        let cart = |t: &Trip| crate::people::prompt(&t.game, 0).unwrap_or_default();
        assert!(cart(t).contains("night noodles"), "{}", cart(t));
        let closing = 2 * 1440 * 450 + (1360 - 350) * 450;
        assert!(t.game.tick < closing);
        t.idle(closing - t.game.tick);
        assert_eq!(env::clock(t.game.tick), "22:40");
        assert!(cart(t).contains("closed"), "{}", cart(t));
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
}

#[test]
fn missed_westbound_ridge_then_switchback_tea_jade_home() {
    let mut initial = fresh(2);
    initial.tick = 6200;
    let mut t = descend(initial.clone());
    t.walk_to(24., 15.);
    t.walk_to(0., 15.);
    t.walk_to(0., -6.);
    let platform = t.game.players[0].pos;
    // At Salt the westbound 9000 slot has an eight-second dwell. E is
    // processed one tick later, as the last second of locked doors begins.
    let missed = 5 * transit::LEG;
    t.idle(missed + 209 - t.game.tick);
    assert!(transit::prompt(&t.game, 0).unwrap().contains("E board"));
    t.interact();
    assert_eq!(t.game.players[0].train, None);
    assert!(
        transit::prompt(&t.game, 0)
            .unwrap()
            .contains("Doors closed")
    );
    t.idle(missed + transit::LEG - t.game.tick);
    assert_eq!(t.game.players[0].pos, platform);
    assert_eq!(t.game.players[0].train, None);
    t.interact();
    let id = t.game.players[0].train.expect("next westbound Ridge");
    t.idle(900);
    t.game = round_trip(&t.game);
    assert_eq!(t.game.players[0].train, Some(id));
    t.idle(missed + 2 * transit::LEG - t.game.tick);
    t.interact();
    let p = &t.game.players[0];
    assert_eq!(p.train, None);
    assert_eq!(transit::station(p.pos.x), "Switchback");
    let bay = switchback_bay();
    for (x, z) in [
        (-480., 6.),
        (-472., 15.),
        (-472., 45.),
        (-472., 72.),
        (bay.x, bay.z),
    ] {
        t.walk_to(x, z);
    }
    jade(&mut t, 0, 2, "Chinatown Gate", "Lantern Court", false);
    tea(&mut t, false);
    jade(
        &mut t,
        2,
        1,
        "Salt Exchange North",
        "Salt Exchange North",
        false,
    );
    for (x, z) in [(7.6, 87.6), (7.6, 75.), (7.6, 45.), (7.6, 15.), (24., 15.)] {
        t.walk_to(x, z);
    }
    finish(t, initial);
}

// The same passenger stays aboard through all five intermediate stops.
fn ridge_six_stops(t: &mut Trip, destination: &str) {
    let slot = t.game.tick.div_ceil(transit::LEG) * transit::LEG;
    t.idle(slot - t.game.tick);
    t.interact();
    let train = t.game.players[0].train.expect("Ridge boarding");
    for leg in 1..=6 {
        t.idle(slot + leg * transit::LEG - t.game.tick);
        assert_eq!(t.game.players[0].train, Some(train));
    }
    t.interact();
    let p = &t.game.players[0];
    assert_eq!(p.train, None);
    assert_eq!(transit::station(p.pos.x), destination);
}

#[test]
fn first_rise_to_boxcar_row_and_home() {
    // Leave the apartment at 07:34. The 07:38 westbound reaches Tideworks
    // at 08:02, after receiving opens and the local shower passes.
    let mut initial = fresh(2);
    initial.tick = 26 * transit::LEG;
    let mut t = descend(initial.clone());
    t.walk_to(24., 21.);
    t.idle(90);
    let baker = &t.game.players[0];
    assert!(baker.visited.iter().any(|v| v == "First Rise Bakery"));
    assert_eq!(baker.cash, initial.players[0].cash + 15);
    t.walk_to(24., 15.);
    t.walk_to(0., 15.);
    t.walk_to(0., -6.);
    ridge_six_stops(&mut t, "Tideworks");
    super::frontages::boxcar_receiving(&mut t);
    ridge_six_stops(&mut t, "Salt Exchange");
    t.walk_to(0., 15.);
    t.walk_to(24., 15.);
    upstairs(&mut t);
    assert_eq!(t.game.players[0].cash, initial.players[0].cash + 19);
    t.replay(initial);
}

fn finish(mut t: Trip, initial: Game) {
    upstairs(&mut t);
    let returns = usize::from(t.game.players[0].pos.dist(world::spawn()) < 0.05);
    let completed = t.game.players[0].score - initial.players[0].score;
    assert_eq!(completed, 1);
    assert!(t.game.players[0].train.is_none());
    assert!(!t.game.changes.contains_key("places:0:jade"));
    t.replay(initial);
    println!("K01 tea completions: {completed}, apartment returns: {returns}/1");
}
