//! Public-edge walks across scheduled changes. Start outside before the
//! opening, stay on foot, claim an actual errand and return via the aisle.
use super::*;
use crate::districts;

mod outer;

type Point = (f32, f32);

fn shift(minute: u64, path: [Point; 3], before: &str, offer: &str, pay: i32) {
    let [(x, z), amber, mint] = path;
    let mut initial = fresh(2);
    initial.tick = (minute - 350) * 450 - 120;
    initial.players[0].pos = Pos::new(x, world::height(x, z), z);
    let mut t = Trip {
        game: initial.clone(),
        script: vec![],
    };
    let cue = |t: &Trip| districts::prompt(&t.game, 0).unwrap_or_default();
    t.walk_to(amber.0, amber.1);
    let closed = cue(&t);
    assert!(
        closed.contains(before) && !closed.contains(offer),
        "{closed}"
    );
    if minute == 1140 {
        assert!(closed.contains("team practice"), "{closed}");
    } else if before != "hoist" {
        assert!(closed.contains("closed · 0 outside"), "{closed}");
    }
    let cash = t.game.players[0].cash;
    let score = t.game.players[0].score;
    t.idle(initial.tick + 119 - t.game.tick);
    assert_eq!(t.game.players[0].score, score);
    assert!(!cue(&t).contains(offer));
    t.idle(72);
    let active = cue(&t);
    assert!(
        active.contains(offer) && active.contains("mint"),
        "{active}"
    );
    assert!(t.game.players[0].msg.contains("mint"));
    t.walk_to(mint.0, mint.1);
    if before == "hoist" {
        assert!(!world::inside(t.game.players[0].pos));
    }
    t.idle(252);
    assert!(cue(&t).contains("done today"), "{}", cue(&t));
    assert_eq!(t.game.players[0].cash, cash + pay);
    assert_eq!(t.game.players[0].score, score + 1);
    t.walk_to(amber.0, amber.1);
    t.idle(72);
    assert!(cue(&t).contains("done today"));
    assert_eq!(t.game.players[0].score, score + 1);
    t.walk_to(x, z);
    assert!(t.game.players[0].pos.dist(initial.players[0].pos) < 0.05);
    assert!(!world::inside(t.game.players[0].pos));
    eprintln!("{closed} -> {active}");
    t.replay(initial);
}

#[test]
fn overlook_lodge_bags_and_quarry_samples() {
    let path = [(2388.94, 3235.41), (2386.17, 3233.52), (2382.57, 3238.81)];
    shift(540, path, "Overlook Hotel", "lodge porter", 6);
    shift(960, path, "Overlook Hotel", "quarry samples", 6);
}

#[test]
fn first_rise_paper_round_needs_flour() {
    for flour in [false, true] {
        let mut g = fresh(2);
        // Start after the independent Ridge courier's 4458 drop, with the
        // oven empty. Only this van can restock during the following walk.
        g.tick = 4464;
        g.players[0].pos = Pos::new(24., 0., 12.);
        if !flour {
            g.cars.push(crate::model::Car {
                pos: Pos::new(4.7, world::height(4.7, 24.), 24.),
                ..Default::default()
            });
        }
        let mut t = Trip {
            game: g.clone(),
            script: vec![],
        };
        t.walk_to(27.2, 14.35);
        t.idle(g.tick + 120 - t.game.tick);
        assert!(
            !districts::prompt(&t.game, 0)
                .unwrap()
                .contains("paper round")
        );
        t.idle(240);
        assert_eq!(
            t.game
                .changes
                .get(crate::places::STOCK)
                .copied()
                .unwrap_or_default(),
            if flour { 4 } else { 0 }
        );
        assert_eq!(
            districts::prompt(&t.game, 0)
                .unwrap()
                .contains("paper round"),
            flour
        );
        t.walk_to(20.8, 14.35);
        t.idle(108);
        t.walk_to(24., 12.);
        assert_eq!(t.game.players[0].score, u32::from(flour));
        assert_eq!(
            t.game.players[0].cash,
            g.players[0].cash + if flour { 4 } else { 0 }
        );
        t.replay(g);
    }
}

#[test]
fn northlight_public_gate_to_shift_handoff() {
    shift(
        830,
        [(-807.05, -144.79), (-810.02, -146.34), (-812.98, -140.66)],
        "hoist",
        "gate ledger",
        6,
    );
}

#[test]
fn guild_square_on_the_hour() {
    shift(
        540,
        [(131., -95.39), (131.76, -98.65), (125.53, -100.11)],
        "Tide Guildhall",
        "bell procession",
        3,
    );
}

#[test]
fn office_mail_and_after_hours_cleanup() {
    let path = [(436.72, -94.95), (436.05, -91.66), (442.32, -90.39)];
    shift(495, path, "Tidal Crown", "office mail", 5);
    shift(1020, path, "Tidal Crown", "office mail", 5);
    shift(1220, path, "Tidal Crown", "cleanup", 6);
}

#[test]
fn campus_class_change_and_night_study() {
    let approach = (777.09, 244.74);
    shift(
        480,
        [approach, (773.74, 244.63), (773.52, 251.02)],
        "Estuary Conservatory",
        "class change",
        3,
    );
    shift(
        1140,
        [approach, (771.94, 244.47), (771.72, 251.06)],
        "Estuary Conservatory",
        "library book",
        0,
    );
}

#[test]
fn school_release_to_crossing_duty() {
    shift(
        900,
        [(580.8, 11.), (580.8, 14.35), (587.2, 14.35)],
        "School Row",
        "school crossing",
        4,
    );
}

#[test]
fn marble_arch_lunch() {
    shift(
        690,
        [(639.48, -259.1), (642.09, -260.58), (639.87, -264.49)],
        "Marble Arch",
        "cafe tray",
        0,
    );
}

#[test]
fn family_supper() {
    shift(
        1030,
        [(82.87, 370.5), (80.23, 371.94), (82.39, 375.89)],
        "Little Italy",
        "family table",
        0,
    );
}

#[test]
fn garden_belt_release() {
    shift(
        900,
        [(-956.22, 550.68), (-954.06, 548.6), (-958.5, 543.99)],
        "Garden Belt",
        "school crossing",
        4,
    );
}

#[test]
fn garden_market_delivery() {
    shift(
        420,
        [(-956.22, 550.68), (-954.06, 548.6), (-958.5, 543.99)],
        "Garden Belt",
        "farm delivery",
        5,
    );
}

// Walk from the westbound platform to the public apron, not through the
// work face. Return to the opposite platform on the same save.
pub(super) fn boxcar_receiving(t: &mut Trip) {
    t.walk_to(-2880., 12.);
    t.walk_to(-2860.85, 12.);
    t.walk_to(-2860.85, 15.75);
    assert!(!world::inside(t.game.players[0].pos));
    let cue = |t: &Trip| crate::people::prompt(&t.game, 0).unwrap_or_default();
    assert_eq!(cue(t), "E unload fence panels · $4");
    let cash = t.game.players[0].cash;
    t.interact();
    assert_eq!(t.game.players[0].cash, cash + 4);
    t.game = round_trip(&t.game);
    assert_eq!(cue(t), "Boxcar Row · delivery received");
    t.interact();
    assert_eq!(t.game.players[0].cash, cash + 4);
    t.walk_to(-2860.85, 12.);
    t.walk_to(-2880., 12.);
    t.walk_to(-2880., 6.);
}

#[test]
fn campus_weekend_game_and_return() {
    let mut initial = fresh(2);
    initial.tick = (5 * 1440 + 840 - 350) * 450 - 120;
    let (x, z) = (777.09, 244.74);
    initial.players[0].pos = Pos::new(x, world::height(x, z), z);
    let mut t = Trip {
        game: initial.clone(),
        script: vec![],
    };
    // Same spine as the weekday class entrance, then across the court.
    t.walk_to(773.32, 240.91);
    assert!(
        !districts::prompt(&t.game, 0)
            .unwrap()
            .contains("shuttle run")
    );
    t.idle(initial.tick + 191 - t.game.tick);
    let cue = districts::prompt(&t.game, 0).unwrap();
    assert!(cue.contains("tag goal"), "{cue}");
    t.game = round_trip(&t.game);
    t.walk_to(772.86, 254.70);
    t.idle(42);
    assert_eq!(t.game.players[0].cash, initial.players[0].cash + 5);
    t.walk_to(x, z);
    t.replay(initial);
}
