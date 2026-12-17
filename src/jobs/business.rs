//! Each seat can own a Lantern wholesale cart. The cart survives X; paid
//! cargo lives only in the contract stage. No shelf space is reserved.
use super::{Block, Game, HZ, Pos, cancel, ice, pay, rounds::at, stage};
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
const RACK: &str = "service/lantern/rolls";
const AWNING: u32 = 0xed5343;
const COOLER: u32 = 0x35b6d5;

fn trays(g: &Game) -> i32 {
    ice::supply(g, RACK, 8, 2)
}

fn fittings(i: usize) -> String {
    format!("jobs:{i}:cart:kit")
}

fn level(g: &Game, i: usize) -> i32 {
    g.changes
        .get(&fittings(i))
        .copied()
        .unwrap_or(0)
        .clamp(0, 2)
}

fn upgrade(g: &Game, i: usize) -> Option<(&'static str, i32)> {
    if g.players[i].job != OFFER || !owns(g, i) || !at(&g.players[i], places::bakery()) {
        return None;
    }
    match level(g, i) {
        0 => Some(("awning +60s", 120)),
        1 => Some(("cooler +$20/iced", 160)),
        _ => None,
    }
}

fn lifetime(g: &Game, i: usize) -> u64 {
    FRESH + if level(g, i) >= 1 { 60 * HZ } else { 0 }
}

fn revenue(g: &Game, i: usize, sold: i32, drinks: i32) -> i32 {
    let bonus = if level(g, i) == 2 { 20 } else { 0 };
    sold * SALE + drinks * (DRINK + bonus)
}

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
    let hint = prompt(g, i, buses::lantern());
    g.players[i].say(g.tick, hint);
}

pub(super) fn advance(g: &mut Game, i: usize) {
    let p = &g.players[i];
    if !matches!(p.job.as_str(), SMALL | BULK) {
        return;
    }
    let reason = if !owns(g, i) {
        "No cart deed • J retry"
    } else if g.tick.saturating_sub(p.job_start) >= lifetime(g, i) {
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
    if let Some((name, price)) = upgrade(g, i) {
        if p.cash < price {
            return g.players[i].say(t, format!("Need ${price} for {name} • Lantern for trays"));
        }
        let next = level(g, i) + 1;
        g.changes.insert(fittings(i), next);
        let p = &mut g.players[i];
        p.cash -= price;
        return p.say(t, format!("Installed {name} −${price} • Lantern for trays"));
    }
    let left = trays(g);
    let buying_cart = p.job == OFFER && !owns(g, i);
    let (cost, units) = match p.job.as_str() {
        OFFER if at(p, pickup) && room > 0 && left >= 2 => {
            if buying_cart {
                (CART, 0)
            } else {
                (2 * COST, 2)
            }
        }
        SMALL if at(p, pickup) && room > 2 && left >= 4 => (4 * COST, 4),
        SMALL | BULK if at(p, shop) && room > 0 => {
            let n = if p.job == SMALL { 2 } else { 6 };
            let sold = room.min(n);
            g.changes
                .insert(places::STOCK.into(), CAPACITY - room + sold);
            let drinks = ice::serve(g, shop, sold);
            let amount = revenue(g, i, sold, drinks);
            let reinvest = if level(g, i) < 2 {
                " • Market K here to upgrade"
            } else {
                ""
            };
            pay(g, i, amount);
            g.players[i]
                .msg
                .push_str(&format!(" • {sold}/{n} sold • {drinks} iced{reinvest}"));
            return;
        }
        _ => {
            let hint = prompt(g, i, if p.job == OFFER { pickup } else { shop });
            return g.players[i].say(t, hint);
        }
    };
    if p.cash < cost {
        return g.players[i].say(t, format!("Need ${cost} • X leave"));
    }
    if units > 0 {
        ice::record(g, RACK.into(), left - units);
    }
    let p = &mut g.players[i];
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
            let next = if room > 2 && left >= 6 {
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
    let available = trays(g);
    let cue = if let Some((name, price)) = upgrade(g, i) {
        format!("First Rise • F {name} ${price} or go to Lantern")
    } else if p.job == OFFER {
        if room == 0 {
            "First Rise full • wait for sale • J next".into()
        } else if available < 2 {
            format!("Lantern empty • +2 in {}s • J next", ice::refill_in(g))
        } else if !owns(g, i) {
            format!("Lantern • F own cart ${CART} • {available} trays ${COST}→${SALE}")
        } else {
            format!(
                "Lantern • F buy 2 ${} • {available} left • {room} spaces • {}s",
                2 * COST,
                lifetime(g, i) / HZ
            )
        }
    } else {
        let left = lifetime(g, i)
            .saturating_sub(g.tick.saturating_sub(p.job_start))
            .div_ceil(HZ);
        let n = if p.job == SMALL { 2 } else { 6 };
        if room == 0 {
            format!("First Rise full • wait for sale • {left}s")
        } else if n == 2 && room > 2 && at(p, buses::lantern()) {
            if available < 4 {
                format!(
                    "Only {available} left • +2 in {}s or go • {left}s",
                    ice::refill_in(g)
                )
            } else {
                format!(
                    "F +4 for ${} or go • {available} left • {room} spaces • {left}s",
                    4 * COST
                )
            }
        } else {
            let sold = room.min(n);
            let drinks = ice::drinks(g, a, sold);
            format!(
                "First Rise • F sell {sold}/{n} + {drinks} iced ${} • rest lost • {left}s",
                revenue(g, i, sold, drinks)
            )
        }
    };
    format!("{cue} • ΔX{:+.0} Z{:+.0}", a.x - p.pos.x, a.z - p.pos.z)
}

// Only draw the local seat's cart: the deed and fittings are private in net play.
pub(super) fn blocks(g: &Game, i: usize, out: &mut Vec<Block>) {
    let p = &g.players[i];
    if !active(&p.job) || p.train.is_some() || p.car.is_some() || !owns(g, i) {
        return;
    }
    let mut part = |x, y, z: f32, w, h, d, color| {
        out.push(Block::part(
            p.pos,
            Pos::new(x, y, z - 1.),
            Pos::new(w, h, d),
            color,
            p.yaw,
            0.,
            0.,
        ));
    };
    let kit = level(g, i);
    part(0., 0.49, 0., 0.92, 0.36, 0.72, 0x945533);
    for side in [-1., 1.] {
        part(side * 0.47, 0.2, 0., 0.09, 0.4, 0.4, 0x303541);
        part(side * 0.36, 0.55, 0.53, 0.05, 0.06, 0.52, 0xb27a44);
        if kit >= 1 {
            part(side * 0.43, 1.06, 0., 0.05, 0.8, 0.05, 0xfbe5bf);
        }
    }
    if kit >= 1 {
        part(0., 1.48, 0., 1.06, 0.09, 0.85, AWNING);
        part(0., 1.53, 0., 0.32, 0.03, 0.86, 0xffefd1);
    }
    if kit == 2 {
        part(0., 0.55, -0.48, 0.58, 0.38, 0.26, COOLER);
        part(0., 0.77, -0.48, 0.61, 0.06, 0.29, 0xe7ffff);
    }
    let rows = match p.job.as_str() {
        SMALL => 1,
        BULK => 3,
        _ => 0,
    };
    for row in 0..rows {
        for x in [-0.19, 0.19] {
            part(
                x,
                0.74,
                row as f32 * 0.22 - 0.22,
                0.33,
                0.14,
                0.19,
                0xffbe54,
            );
        }
    }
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
    fn lantern_rack_is_shared_and_refills_once_even_after_reload() {
        let mut g = game();
        start(&mut g, 1);
        for i in 0..2 {
            interact(&mut g, i);
            interact(&mut g, i);
        }
        interact(&mut g, 0);
        assert_eq!(trays(&g), 0);
        interact(&mut g, 1);
        assert_eq!(g.players[1].job, SMALL);
        assert_eq!(g.players[1].cash, 80);
        cancel(&mut g.players[0]);
        start(&mut g, 0);
        g.tick = 60 * HZ - 1;
        assert!(prompt(&g, 0, buses::lantern()).contains("+2 in 1s"));
        g.tick += 1;
        assert_eq!(trays(&g), 2);
        interact(&mut g, 0); // Only $20 left: no debit or withdrawal.
        assert_eq!(trays(&g), 2);
        g.players[0].cash = 30;
        interact(&mut g, 0);
        let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        assert_eq!(trays(&g), 0);
        g.tick += 600 * HZ;
        assert_eq!(trays(&g), 8);
    }

    #[test]
    fn upgrades_are_private_visible_and_only_pay_for_real_drinks() {
        let mut g = game();
        interact(&mut g, 0);
        g.players[0].pos = places::bakery();
        interact(&mut g, 0); // $110 cannot buy the awning.
        assert_eq!(level(&g, 0), 0);
        assert_eq!(g.players[0].cash, 110);
        g.players[0].cash = 310;
        for _ in 0..3 {
            interact(&mut g, 0);
        }
        assert_eq!(g.players[0].cash, 30);
        assert_eq!(level(&g, 1), 0);
        cancel(&mut g.players[0]);
        let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        start(&mut g, 0);
        g.players[0].pos = buses::lantern();
        interact(&mut g, 0);
        let mut parts = Vec::new();
        ice::blocks(&g, 0, &mut parts);
        for color in [AWNING, COOLER] {
            assert!(parts.iter().any(|part| part.color == color));
        }
        g.tick += FRESH;
        advance(&mut g, 0);
        assert_eq!(g.players[0].job, SMALL);
        let shop = places::bakery();
        g.players[0].pos = shop;
        g.changes.insert(
            format!("service/ice/market/{}", super::super::district(shop)),
            1,
        );
        assert!(prompt(&g, 0, shop).contains("1 iced $145"));
        interact(&mut g, 0);
        assert_eq!(g.players[0].cash, 145);
        assert_eq!(ice::drinks(&g, shop, 2), 0);
        assert_eq!(g.changes[places::STOCK], 2);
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
