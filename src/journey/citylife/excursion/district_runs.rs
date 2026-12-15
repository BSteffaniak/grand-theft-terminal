//! The evening oven, last papers and the dawn shipment are playable, not just scene changes.
use super::*;

fn start_at(tick: u64, x: f32, z: f32) -> Game {
    let mut g = fresh(2);
    g.tick = tick;
    g.players[0].pos = Pos::new(x, world::height(x, z), z);
    g
}

fn walk(g: &Game) -> Trip {
    Trip {
        game: g.clone(),
        script: vec![],
    }
}

#[test]
fn last_bundle_needs_real_boarding_at_salt_exchange() {
    let arrival = (1430 - 350) * 450;
    let g = start_at(arrival - 312, 27.2, 14.35);
    for board in [false, true] {
        let mut t = walk(&g);
        t.idle(12);
        assert!(t.game.players[0].msg.contains("late edition"));
        t.idle(60);
        t.walk_to(0., 14.35);
        t.walk_to(0., 6.);
        t.game = round_trip(&t.game);
        t.interact(); // too early
        assert!(t.game.players[0].train.is_none());
        assert_eq!(t.game.players[0].score, 0);
        t.idle(arrival + 12 - t.game.tick);
        if board {
            t.interact();
            assert!(t.game.players[0].train.is_some());
            t.idle(12);
            t.interact();
        } else {
            t.idle(900);
        }
        t.walk_to(0., 14.35);
        t.walk_to(27.2, 14.35);
        assert_eq!(t.game.players[0].score, u32::from(board));
        assert_eq!(
            t.game.players[0].cash,
            g.players[0].cash + if board { 8 } else { 0 }
        );
        t.replay(g.clone());
    }
}

#[test]
fn practice_turnaround_into_night_study() {
    let opening = (1140 - 350) * 450;
    for finish in [false, true] {
        let g = start_at(opening - 396, 773.32, 240.91);
        let mut t = walk(&g);
        t.idle(72);
        t.walk_to(772.86, 254.70);
        t.idle(12);
        assert!(
            crate::districts::prompt(&t.game, 0)
                .unwrap()
                .contains("back to amber")
        );
        assert_eq!(t.game.players[0].score, 0);
        t.game = round_trip(&t.game);
        if finish {
            t.walk_to(773.32, 240.91);
        }
        t.idle(opening - t.game.tick);
        assert_eq!(t.game.players[0].score, u32::from(finish));
        t.walk_to(771.94, 244.47);
        t.idle(72);
        t.walk_to(771.72, 251.06);
        t.idle(252);
        assert_eq!(t.game.players[0].score, u32::from(finish) + 1);
        t.walk_to(773.32, 240.91);
        t.replay(g);
    }
}

#[test]
fn hot_cart_uses_the_last_oven_loaf_once() {
    let mut initial = start_at((1080 - 350) * 450, 27.2, 14.35);
    initial.players[0].hp = 40;
    for stocked in [false, true] {
        initial
            .changes
            .insert(places::STOCK.into(), i32::from(stocked));
        let mut t = walk(&initial);
        t.idle(12);
        assert_eq!(t.game.players[0].msg.contains("hot cart"), stocked);
        for _ in 0..2 {
            t.idle(72);
            t.walk_to(20.8, 14.35);
            t.idle(140);
            t.walk_to(27.2, 14.35);
            t.game = round_trip(&t.game);
        }
        assert_eq!(t.game.changes[places::STOCK], 0);
        assert_eq!(t.game.players[0].score, u32::from(stocked));
        assert_eq!(t.game.players[0].cash, initial.players[0].cash);
        t.replay(initial.clone());
    }
}

#[test]
fn lantern_unload_opens_the_same_cart_after_reload() {
    let mut initial = start_at(13 * 450, -94.1, 154.07);
    initial.players[0].hp = 30;
    for blocked in [true, false] {
        let mut g = initial.clone();
        if blocked {
            g.cars[0].pos = g.players[0].pos;
        }
        let mut t = walk(&g);
        t.idle(72);
        t.walk_to(-88.95, 153.68);
        t.idle(140);
        assert_eq!(t.game.players[0].score, u32::from(!blocked));
        t.game = round_trip(&t.game);
        t.walk_to(-94., 153.5);
        t.interact(); // not open yet
        let cash = g.players[0].cash + if blocked { 0 } else { 5 };
        assert_eq!(t.game.players[0].cash, cash);
        t.idle(15 * 450 - t.game.tick);
        t.interact();
        assert_eq!(t.game.players[0].cash, cash - if blocked { 0 } else { 2 });
        t.replay(g);
    }
}
