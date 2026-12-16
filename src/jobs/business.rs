//! Each seat can own a Lantern wholesale cart. The cart survives X; paid
//! cargo lives only in the contract stage. No shelf space is reserved.
use super::{Game, HZ, Pos, cancel, pay, rounds::at, stage};
use crate::{buses, places};

pub(super) const OFFER: &str = "Roll cart";
const SMALL: &str = "Cart: 2 trays";
const BULK: &str = "Cart: 6 trays";
const CART: i32 = 240;
const COST: i32 = 15;
const SALE: i32 = 55;
const DRINK: i32 = 15;
const CAPACITY: i32 = 16; // Shared with the flour van and Night food.
const FRESH: u64 = 240 * HZ;

fn deed(i: usize) -> String {
    format!("jobs:{i}:cart")
}

fn owns(g: &Game, i: usize) -> bool {
    g.changes.get(&deed(i)) == Some(&1)
}

fn space(g: &Game) -> i32 {
    CAPACITY
        - g.changes
            .get(places::STOCK)
            .copied()
            .unwrap_or(0)
            .clamp(0, CAPACITY)
}

pub(super) fn active(job: &str) -> bool {
    matches!(job, OFFER | SMALL | BULK)
}

pub(super) fn start(g: &mut Game, i: usize) {
    let p = &mut g.players[i];
    p.job_start = g.tick;
    stage(p, OFFER, buses::lantern(), g.tick);
    p.say(
        g.tick,
        "Roll cart • Lantern → First Rise • J next • X cancel",
    );
}

pub(super) fn advance(g: &mut Game, i: usize) {
    let p = &g.players[i];
    if !matches!(p.job.as_str(), SMALL | BULK) {
        return;
    }
    let reason = if !owns(g, i) {
        "No cart deed • J retry"
    } else if g.tick.saturating_sub(p.job_start) >= FRESH {
        "Rolls stale • cargo lost • cart kept"
    } else {
        return;
    };
    cancel(&mut g.players[i]);
    g.players[i].say(g.tick, reason);
}

pub(super) fn interact(g: &mut Game, i: usize) {
    advance(g, i);
    let t = g.tick;
    let p = &g.players[i];
    if !active(&p.job) {
        return;
    }
    let room = space(g);
    let pickup = buses::lantern();
    let shop = places::bakery();
    let buying_cart = p.job == OFFER && !owns(g, i);
    let cost = match p.job.as_str() {
        OFFER if at(p, pickup) && room > 0 => {
            if buying_cart {
                CART
            } else {
                2 * COST
            }
        }
        SMALL if at(p, pickup) && room > 2 => 4 * COST,
        SMALL | BULK if at(p, shop) && room > 0 => {
            let n = if p.job == SMALL { 2 } else { 6 };
            let sold = room.min(n);
            g.changes
                .insert(places::STOCK.into(), CAPACITY - room + sold);
            let drinks = super::ice::serve(g, shop, sold);
            pay(g, i, sold * SALE + drinks * DRINK);
            g.players[i]
                .msg
                .push_str(&format!(" • {sold}/{n} sold • {drinks} iced"));
            return;
        }
        _ => {
            let hint = prompt(g, i, if p.job == OFFER { pickup } else { shop });
            return g.players[i].say(t, hint);
        }
    };
    let p = &mut g.players[i];
    if p.cash < cost {
        return p.say(t, format!("Need ${cost} • X leave"));
    }
    p.cash -= cost;
    match p.job.as_str() {
        OFFER if buying_cart => {
            g.changes.insert(deed(i), 1);
            p.say(
                t,
                format!("Cart owned −${CART} • F buy 2 trays ${}", 2 * COST),
            );
        }
        OFFER => {
            p.job_start = t;
            stage(p, SMALL, shop, t);
            let next = if room > 2 {
                "F +4 for $60 or go"
            } else {
                "X loses cargo"
            };
            p.say(t, format!("2 trays −${cost} • First Rise • {next}"));
        }
        _ => {
            // The original batch still sets the freshness deadline.
            stage(p, BULK, shop, t);
            p.say(t, format!("4 more −${cost} • unsold trays lost on sale"));
        }
    }
}

pub(super) fn prompt(g: &Game, i: usize, a: Pos) -> String {
    let p = &g.players[i];
    let room = space(g);
    let cue = if p.job == OFFER {
        if room == 0 {
            "First Rise full • wait for sale • J next".into()
        } else if !owns(g, i) {
            format!("Lantern • F own cart ${CART} • trays ${COST}→${SALE}")
        } else {
            format!("Lantern • F buy 2 ${} • {room} spaces • 240s", 2 * COST)
        }
    } else {
        let left = FRESH
            .saturating_sub(g.tick.saturating_sub(p.job_start))
            .div_ceil(HZ);
        let n = if p.job == SMALL { 2 } else { 6 };
        if room == 0 {
            format!("First Rise full • wait for sale • {left}s")
        } else if n == 2 && room > 2 && at(p, buses::lantern()) {
            format!("F +4 for ${} or go • {room} spaces • {left}s", 4 * COST)
        } else {
            let sold = room.min(n);
            let drinks = super::ice::drinks(g, a, sold);
            format!(
                "First Rise • F sell {sold}/{n} + {drinks} iced ${} • rest lost • {left}s",
                sold * SALE + drinks * DRINK
            )
        }
    };
    format!("{cue} • ΔX{:+.0} Z{:+.0}", a.x - p.pos.x, a.z - p.pos.z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Player;

    fn game() -> Game {
        let mut g = Game {
            players: vec![
                Player {
                    pos: buses::lantern(),
                    cash: 350,
                    hp: 75,
                    ..Default::default()
                };
                2
            ],
            ..Default::default()
        };
        start(&mut g, 0);
        g
    }

    #[test]
    fn purchase_requires_cash_and_ground_contact_and_survives_cancel() {
        let mut g = game();
        g.players[0].pos.y += 4.;
        interact(&mut g, 0);
        assert_eq!(g.players[0].cash, 350);
        g.players[0].pos = buses::lantern();
        g.players[0].cash = CART - 1;
        interact(&mut g, 0);
        assert!(!owns(&g, 0));
        g.players[0].cash = CART;
        interact(&mut g, 0);
        cancel(&mut g.players[0]);
        start(&mut g, 0);
        interact(&mut g, 0);
        assert!(owns(&g, 0) && !owns(&g, 1));
        assert_eq!(g.players[0].job, OFFER);
        assert_eq!(g.players[0].cash, 0);
    }

    #[test]
    fn competing_carts_sell_only_into_real_shelf_space() {
        let mut g = game();
        start(&mut g, 1);
        for i in 0..2 {
            interact(&mut g, i);
            interact(&mut g, i);
            assert_eq!(g.players[i].job, SMALL);
        }
        interact(&mut g, 0);
        assert_eq!(g.players[0].job, BULK);
        let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        g.changes.insert(places::STOCK.into(), 12);
        for i in 0..2 {
            g.players[i].pos = places::bakery();
            interact(&mut g, i);
        }
        assert_eq!(g.changes[places::STOCK], CAPACITY);
        assert_eq!(g.players[0].cash, 350 - CART - 6 * COST + 4 * SALE);
        assert_eq!(g.players[1].job, SMALL);
        assert_eq!(g.players[1].cash, 350 - CART - 2 * COST);
        assert!(places::buy_breakfast(&mut g, 0));
        assert_eq!(space(&g), 1);
        interact(&mut g, 1);
        interact(&mut g, 1);
        assert_eq!(space(&g), 0);
        assert_eq!(g.players[1].cash, 350 - CART - 2 * COST + SALE);
        assert_eq!(g.players[1].score, 1);
    }

    #[test]
    fn bulk_does_not_restart_clock_and_expiry_keeps_deed_only() {
        let mut g = game();
        interact(&mut g, 0);
        interact(&mut g, 0);
        g.tick = FRESH - 1;
        interact(&mut g, 0);
        g.tick += 1;
        advance(&mut g, 0);
        assert!(g.players[0].job.is_empty());
        assert!(owns(&g, 0));
        assert_eq!(g.players[0].cash, 350 - CART - 6 * COST);
        assert!(!g.changes.contains_key(places::STOCK));
    }
}
