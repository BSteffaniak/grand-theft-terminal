//! Input-path checks for the district economy. Only the initial street pose
//! is seeded for the walking journey; both collectors use host movement.
use super::*;
use crate::model::Input;

fn street_game(count: usize) -> Game {
    let mut g = Game::default();
    for i in 0..count {
        g.players.push(Player {
            hp: 100,
            pos: street(0., 0.),
            ..Default::default()
        });
        g.cars.push(Car {
            pos: street(0., 0.),
            ..Default::default()
        });
        g.players[i].owned.push(i);
    }
    g
}
fn select(g: &mut Game, i: usize, job: &str) {
    for _ in MENU {
        act(g, i, 'j');
        if g.players[i].job == job {
            return;
        }
    }
    panic!("unreachable offer {job}");
}
fn load(g: &mut Game, i: usize) -> Pos {
    select(g, i, ice::PICKUP);
    act(g, i, 'f');
    assert_eq!(g.players[i].job, ice::DROP);
    g.players[i].goal.unwrap()
}
fn reload(g: &Game) -> Game {
    serde_json::from_slice(&serde_json::to_vec(g).unwrap()).unwrap()
}
fn market(p: Pos) -> String {
    format!("service/ice/market/{}", district(p))
}

#[test]
fn competition_for_last_space_debits_actual_load_and_wears_owned_car() {
    let mut g = street_game(2);
    g.players[0].car = Some(0);
    g.players[1].car = Some(1);
    let b = load(&mut g, 0);
    assert_eq!(load(&mut g, 1), b);
    let mut g = reload(&g);
    assert_eq!(g.changes["service/ice/works/Switchback"], 0);
    for i in 0..2 {
        g.players[i].pos = b;
        g.cars[i].pos = b;
        act(&mut g, i, 'f');
        act(&mut g, i, 'f');
        assert!(prompt(&g, i).contains("repair"));
        assert_eq!(g.players[i].score, 1);
    }
    assert_eq!(g.changes[&market(b)], 4);
    assert_eq!(g.players[0].cash, 285);
    assert_eq!(g.players[1].cash, 145);
    assert!(!g.changes.keys().any(|k| k.contains(":ice:")));
}

#[test]
fn solo_late_salvage_melt_and_recovery_do_not_duplicate_stock() {
    for (seconds, amount, units) in [
        (24, 285, 3),
        (25, 240, 3),
        (55, 70, 2),
        (119, 70, 2),
        (120, 0, 0),
    ] {
        let mut g = street_game(1);
        g.players[0].car = Some(0);
        let b = load(&mut g, 0);
        g.tick = seconds * HZ;
        g.players[0].pos = b;
        g.cars[0].pos = b;
        let mut g = reload(&g);
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].cash, amount);
        assert_eq!(g.changes.get(&market(b)).copied().unwrap_or(0), units);
        assert!(g.players[0].job.is_empty());
    }
    for key in ['x', 'j', '\0'] {
        let mut g = street_game(1);
        let b = load(&mut g, 0);
        if key == '\0' {
            g.players[0].hp = 0;
        }
        act(&mut g, 0, key);
        assert_eq!(g.players[0].hp, 100);
        assert_eq!(g.players[0].cash, 0);
        assert_eq!(g.changes["service/ice/works/Switchback"], 6);
        assert!(!g.changes.contains_key(&market(b)));
        assert!(!g.changes.contains_key("jobs:0:ice:cases"));
    }
}

#[test]
fn paired_collection_requires_consent_and_two_real_walks() {
    let mut g = street_game(2);
    g.cars.clear();
    for p in &mut g.players {
        p.owned.clear();
    }
    let press = |action| Input {
        action,
        ..Default::default()
    };
    for _ in 0..6 {
        crate::advance(&mut g, &[press('j'); 2]);
    }
    crate::advance(&mut g, &[press('k')]);
    assert!(crew::partner(&g, 0).is_none());
    crate::advance(&mut g, &[Input::default(), press('k')]);
    assert_eq!(crew::partner(&g, 0), Some(1));
    for _ in MENU {
        crate::advance(&mut g, &[press('j')]);
        if g.players[0].job == ice::PICKUP {
            break;
        }
    }
    crate::advance(&mut g, &[press('f')]);
    let b = g.players[0].goal.unwrap();
    assert_eq!(g.players[1].job, "Crew");
    assert_eq!(g.changes["service/ice/works/Switchback"], 5);
    crate::advance(&mut g, &[Input::default(), press('k')]);
    assert_eq!(g.players[1].job, ice::DROP);
    assert_eq!(g.players[1].job_start, g.players[0].job_start);
    assert_eq!(g.changes["service/ice/works/Switchback"], 4);
    let mut g = reload(&g);
    for _ in 0..600 {
        if g.players.iter().all(|p| p.pos.dist(b) < 4.) {
            break;
        }
        let input: Vec<_> = g
            .players
            .iter()
            .map(|p| Input {
                strafe: b.x - p.pos.x,
                forward: b.z - p.pos.z,
                run: true,
                ..Default::default()
            })
            .collect();
        crate::advance(&mut g, &input);
    }
    crate::advance(&mut g, &[press('f'); 2]);
    assert_eq!(g.changes[&market(b)], 2);
    assert!(g.players.iter().all(|p| p.cash == 145 && p.score == 1));
}

fn split_order(driving: bool) -> (Game, Pos) {
    let mut g = street_game(2);
    for i in 0..2 {
        select(&mut g, i, "Crew");
    }
    act(&mut g, 0, 'k');
    act(&mut g, 1, 'k');
    assert_eq!(crew::partner(&g, 0), Some(1));
    if driving {
        for i in 0..2 {
            g.players[i].car = Some(i);
        }
    }
    let b = load(&mut g, 0);
    g.tick += 10 * HZ;
    act(&mut g, 1, 'k');
    assert_eq!(g.players[1].job, ice::DROP);
    assert_eq!(g.players[1].job_start, g.players[0].job_start);
    assert_eq!(
        g.changes["service/ice/works/Switchback"],
        if driving { 0 } else { 4 }
    );
    (reload(&g), b)
}

#[test]
fn simultaneous_crew_hauls_sell_only_the_four_cases_that_fit() {
    let (mut g, b) = split_order(true);
    for i in 0..2 {
        let mut at = b;
        at.x += if i == 0 { -3. } else { 3. };
        g.players[i].pos = at;
        g.cars[i].pos = at;
    }
    let sell = Input {
        action: 'f',
        ..Default::default()
    };
    crate::advance(&mut g, &[sell; 2]);
    assert!(g.players[1].msg.contains("Partial 1/3"));
    assert!(g.players.iter().all(|p| p.job.is_empty()));
    assert!(!g.changes.keys().any(|k| k.contains(":ice:")));
    for i in 0..2 {
        assert_eq!(garage::worn(&g, i), Some(i));
    }
    let mut g = reload(&g);
    crate::advance(&mut g, &[sell; 2]);
    assert_eq!(g.changes[&market(b)], 4);
    assert_eq!(g.players[0].cash, 285);
    assert_eq!(g.players[1].cash, 145);
    assert!(g.players.iter().all(|p| p.score == 1));
}

#[test]
fn neither_hauler_can_rejoin_as_escort_for_the_same_order() {
    for first in 0..2 {
        let (mut g, b) = split_order(false);
        for p in &mut g.players {
            p.pos = b;
        }
        act(&mut g, first, 'f');
        select(&mut g, first, "Crew");
        act(&mut g, first, 'k');
        assert_eq!(g.players[first].job, "Crew");
        assert_eq!(g.changes["service/ice/works/Switchback"], 4);
        let mut g = reload(&g);
        act(&mut g, 1 - first, 'f');
        assert_eq!(g.changes[&market(b)], 2);
        assert!(g.players.iter().all(|p| p.cash == 145 && p.score == 1));
    }
}

#[test]
fn leaving_a_split_order_returns_only_the_departing_seats_fresh_cases() {
    for (seconds, returned, paid) in [(54, 3, 240), (55, 0, 70)] {
        let (mut g, b) = split_order(true);
        g.tick = seconds * HZ;
        act(&mut g, 0, 'x');
        assert_eq!(crew::partner(&g, 1), None);
        assert_eq!(g.changes["service/ice/works/Switchback"], returned);
        assert_eq!(g.changes["jobs:1:ice:cases"], 3);
        let mut g = reload(&g);
        g.players[1].pos = b;
        g.cars[1].pos = b;
        act(&mut g, 1, 'f');
        assert_eq!(g.players[0].cash, 0);
        assert_eq!(g.players[1].cash, paid);
        assert_eq!(g.changes[&market(b)], if seconds == 54 { 3 } else { 2 });
        assert!(!g.changes.keys().any(|k| k.contains(":ice:")));
    }
}

#[test]
fn disconnected_collectors_load_expires_independently_after_partner_sells() {
    let (mut g, b) = split_order(false);
    g.cars.clear();
    for p in &mut g.players {
        p.owned.clear();
        p.pos = b;
    }
    // As on the host, the disconnected seat remains with neutral input.
    let sell = Input {
        action: 'f',
        ..Default::default()
    };
    crate::advance(&mut g, &[sell]);
    assert_eq!(g.changes[&market(b)], 1);
    assert_eq!(g.changes["jobs:1:ice:cases"], 1);
    let mut g = reload(&g);
    g.tick = 120 * HZ - 1;
    crate::advance(&mut g, &[Input::default()]);
    assert!(g.players[1].job.is_empty());
    assert!(!g.changes.keys().any(|k| k.contains(":ice:")));
    crate::advance(&mut g, &[Input::default(), sell]);
    assert_eq!((g.players[1].cash, g.players[1].score), (0, 0));
    assert_eq!((g.players[0].cash, g.players[0].score), (145, 1));
    assert_eq!(ice::drinks(&g, b, 4), 0);
}

#[test]
fn late_crew_cargo_thaws_once_even_when_market_is_full() {
    let (mut g, b) = split_order(true);
    g.tick = 55 * HZ - 1;
    for i in 0..2 {
        g.players[i].pos = b;
        g.cars[i].pos = b;
    }
    g.changes.insert(market(b), 1);
    act(&mut g, 0, 'f');
    assert_eq!(g.players[0].cash, 240);
    assert_eq!(g.changes[&market(b)], 4);
    g.tick += 1;
    act(&mut g, 1, 'f');
    assert_eq!(g.players[1].cash, 0);
    let mut g = reload(&g);
    assert!(prompt(&g, 1).contains("Ice ×2 late"));
    let mut blocks = Vec::new();
    ice::blocks(&g, 1, &mut blocks);
    assert_eq!(blocks.len(), 2);
    assert_eq!(ice::serve(&mut g, b, 2), 2);
    act(&mut g, 1, 'f');
    assert_eq!(g.players[1].cash, 70);
    assert_eq!(g.changes[&market(b)], 4);
    assert!(!g.changes.keys().any(|k| k.contains(":ice:")));
}

#[test]
fn guest_rest_ends_with_pair_without_transferring_property_or_public_consent() {
    let mut g = street_game(2);
    g.tick = 1;
    g.players[0].home = Some(g.players[0].pos);
    for i in 0..2 {
        select(&mut g, i, "Crew");
    }
    act(&mut g, 0, 'k');
    g.players[1].hp = 50;
    act(&mut g, 1, 'h');
    assert_eq!(g.players[1].hp, 50);
    act(&mut g, 1, 'k');
    act(&mut g, 1, 'h');
    assert_eq!(g.players[1].hp, 100);
    assert!(g.players[1].home.is_none());
    act(&mut g, 0, 'x');
    assert!(g.players[1].job.is_empty());
    g.players[1].hp = 50;
    act(&mut g, 1, 'h');
    assert_eq!(g.players[1].hp, 50);
}

#[test]
fn fresh_foot_order_earns_single_release_without_bypassing_impound() {
    let mut g = street_game(1);
    g.players[0].heat = 1;
    g.players[0].car = Some(0);
    g.players[0].hp = 0;
    act(&mut g, 0, '\0');
    assert!(garage::held(&g, 0, 0));
    g.players[0].pos = street(0., 0.);
    let b = load(&mut g, 0);
    g.players[0].pos = b;
    act(&mut g, 0, 'f');
    let mut g = reload(&g);
    assert!(garage::held(&g, 0, 0));
    assert!(prompt(&g, 0).contains("impound $0"));
    act(&mut g, 0, 'k');
    assert!(!garage::held(&g, 0, 0));
    assert_eq!(g.players[0].cash, 145);
}

#[test]
fn ice_order_feeds_cart_sales_once() {
    let mut g = street_game(1);
    let b = load(&mut g, 0);
    assert_eq!(district(b), district(crate::places::bakery()));
    g.players[0].pos = b;
    act(&mut g, 0, 'f');
    assert_eq!(g.changes[&market(b)], 1);
    g.players[0].cash = 350;
    select(&mut g, 0, rounds::MARKET);
    act(&mut g, 0, 'k');
    g.players[0].pos = crate::buses::lantern();
    act(&mut g, 0, 'f');
    act(&mut g, 0, 'f');
    let mut g = reload(&g);
    g.players[0].pos = crate::places::bakery();
    assert!(prompt(&g, 0).contains("1 iced"));
    act(&mut g, 0, 'f');
    assert_eq!(g.changes[&market(b)], 0);
    assert_eq!(g.changes[crate::places::STOCK], 2);
    assert_eq!(g.players[0].cash, 350 - 240 - 30 + 110 + 15);
}

#[test]
fn branches_reachable_with_public_menu_and_keys() {
    for (from, to) in [
        (rounds::MARKET, business::OFFER),
        (rounds::ROOF, explore::OFFER),
    ] {
        let mut g = street_game(1);
        select(&mut g, 0, from);
        assert!(prompt(&g, 0).contains("K "));
        act(&mut g, 0, 'k');
        assert_eq!(g.players[0].job, to);
        assert!(g.players[0].goal.is_some());
        act(&mut g, 0, 'x');
        assert!(g.players[0].job.is_empty());
    }
}

#[test]
fn customer_arrives_once_before_cart_sales_even_with_two_seats_and_reload() {
    let (mut g, b) = split_order(false);
    for i in 0..2 {
        g.players[i].pos = b;
        act(&mut g, i, 'f');
    }
    g.tick = 60 * HZ - 2;
    crate::advance(&mut g, &[]);
    let mut approach = Vec::new();
    ice::blocks(&g, 0, &mut approach);
    assert!(!approach.is_empty());
    assert_eq!(ice::drinks(&g, b, 2), 2);
    crate::advance(&mut g, &[]);
    assert_eq!(g.changes[&market(b)], 1);
    let mut g = reload(&g);
    act(&mut g, 0, '\0');
    let mut departure = Vec::new();
    ice::blocks(&g, 1, &mut departure);
    assert!(departure.iter().any(|block| block.color == 0x83e8ff));
    assert_eq!(ice::serve(&mut g, crate::places::bakery(), 2), 1);
    assert_eq!(g.changes[&market(b)], 0);
    g.tick = 120 * HZ - 1;
    crate::advance(&mut g, &[]);
    departure.clear();
    ice::blocks(&g, 0, &mut departure);
    assert!(!departure.is_empty());
    assert!(!departure.iter().any(|block| block.color == 0x83e8ff));
    assert!(g.players.iter().all(|p| p.cash == 145 && p.score == 1));
}

#[test]
fn local_heat_blocks_handoff_and_scared_customer_does_not_retry() {
    let mut g = street_game(2);
    let b = load(&mut g, 0);
    g.players[0].pos = b;
    g.players[0].heat = 1;
    act(&mut g, 0, 'f');
    assert_eq!(g.players[0].job, ice::DROP);
    assert_eq!(g.changes["jobs:0:ice:cases"], 1);
    assert_eq!(g.players[0].cash, 0);
    assert_eq!(ice::drinks(&g, b, 1), 0);
    g.players[0].heat = 0;
    act(&mut g, 0, 'f');
    g.players[1].pos = b;
    g.players[1].heat = 1;
    g.tick = 60 * HZ;
    act(&mut g, 0, '\0');
    let mut g = reload(&g);
    g.players[1].pos = street(0., 0.);
    act(&mut g, 0, '\0');
    assert_eq!(ice::drinks(&g, b, 1), 1);
    g.tick += 60 * HZ;
    act(&mut g, 0, '\0');
    assert_eq!(ice::drinks(&g, b, 1), 0);
    assert_eq!(g.players[0].cash, 145);
}

#[test]
fn arriving_customer_takes_last_drink_before_roll_cart_checkout() {
    let mut g = street_game(1);
    let b = load(&mut g, 0);
    g.players[0].pos = b;
    act(&mut g, 0, 'f');
    g.players[0].cash = 350;
    select(&mut g, 0, rounds::MARKET);
    act(&mut g, 0, 'k');
    g.players[0].pos = crate::buses::lantern();
    act(&mut g, 0, 'f');
    act(&mut g, 0, 'f');
    g.players[0].pos = crate::places::bakery();
    g.tick = 60 * HZ - 1;
    assert!(prompt(&g, 0).contains("1 iced"));
    g.tick += 1;
    act(&mut g, 0, 'f');
    assert!(g.players[0].msg.contains("0 iced"));
    assert_eq!(g.players[0].cash, 350 - 240 - 30 + 110);
    assert_eq!(g.changes[crate::places::STOCK], 2);
    assert_eq!(g.changes[&market(b)], 0);
}
