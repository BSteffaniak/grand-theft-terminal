//! Owned rides stay driveable when worn, but need service for another shift.
use super::{Game, pilot_gate, reserved};

const REPAIR: i32 = 25;
const RELEASE: i32 = 50;
const PAINT: i32 = 45;

// Copper Quay's three ramp heads overlap in plan. Only the flat parking
// decks count, never the ramps, street approach or a car passing overhead.
fn booth(pos: super::Pos) -> Option<(&'static str, u32)> {
    if (pos.x + 84.).abs() > 10. || (pos.z + 36.).abs() > 5. {
        return None;
    }
    [
        (-4., "Teal", 0x129988),
        (0., "Coral", 0xf55d50),
        (4., "Indigo", 0x6054ca),
    ]
    .into_iter()
    .find(|(y, _, _)| (pos.y - y).abs() < 0.35)
    .map(|(_, name, color)| (name, color))
}

fn service_fee(pos: super::Pos) -> i32 {
    if booth(pos).is_some() { 0 } else { REPAIR }
}

fn wear_key(i: usize, n: usize) -> String {
    format!("jobs:{i}:wear:{n}")
}
fn damage_key(n: usize) -> String {
    format!("service/damage/{n}")
}

// Collision damage follows the car; shift wear belongs to its owner.
// A worn car from an older save still needs service even at zero damage.
fn service_damage(g: &Game, i: usize, n: usize) -> Option<i32> {
    let damage = g
        .changes
        .get(&damage_key(n))
        .copied()
        .unwrap_or(0)
        .clamp(0, 100);
    (damage > 0 || g.changes.contains_key(&wear_key(i, n))).then_some(damage)
}

fn hold_key(i: usize, n: usize) -> String {
    format!("jobs:{i}:impound:{n}")
}
fn owned_driver(g: &Game, i: usize) -> Option<usize> {
    let p = &g.players[i];
    p.car
        .filter(|&n| n < g.cars.len() && p.owned.contains(&n) && !reserved(g, i, n))
}

// Called before recovery takes the car. Put this ride first so K matches the notice.
pub(super) fn arrest(g: &mut Game, i: usize) -> bool {
    if g.players[i].heat == 0 {
        return false;
    }
    let Some(n) = owned_driver(g, i) else {
        return false;
    };
    g.changes.insert(hold_key(i, n), 1);
    let owned = &mut g.players[i].owned;
    if let Some(index) = owned.iter().position(|&id| id == n) {
        owned.rotate_left(index);
    }
    true
}

pub(super) fn held(g: &Game, i: usize, n: usize) -> bool {
    g.changes.contains_key(&hold_key(i, n))
}

// Finishing a fresh hand-carried delivery earns a release voucher for the
// first held car. No placement or garage rotation until a successful K.
pub(super) fn earn_release(g: &mut Game, i: usize) -> bool {
    let p = &g.players[i];
    let Some(&n) = p.owned.first() else {
        return false;
    };
    if p.car.is_some() || p.heat > 0 || g.changes.get(&hold_key(i, n)) != Some(&1) {
        return false;
    }
    g.changes.insert(hold_key(i, n), 2);
    true
}
fn release_fee(g: &Game, i: usize, n: usize) -> i32 {
    if g.changes.get(&hold_key(i, n)) == Some(&2) {
        0
    } else {
        RELEASE
    }
}

// Only call after delivery has found clear space, immediately before infallible placement.
pub(super) fn release(g: &mut Game, i: usize, n: usize) -> Result<String, String> {
    if !held(g, i, n) {
        return Ok(String::new());
    }
    let fee = release_fee(g, i, n);
    if g.players[i].cash < fee {
        return Err(format!("Impound ${fee} • fresh ice on foot earns release"));
    }
    g.players[i].cash -= fee;
    g.changes.remove(&hold_key(i, n));
    Ok(format!(" • impound -${fee}"))
}

// Inspect the terminal stage before pay clears it; optional car use isn't a drive job.
pub(super) fn haul(g: &mut Game, i: usize) {
    if let Some(n) = owned_driver(g, i) {
        g.changes.insert(wear_key(i, n), 1);
    }
}

pub(super) fn wear(g: &mut Game, i: usize) {
    let job = g.players[i].job.as_str();
    if matches!(job, "Fare" | "Finish") || pilot_gate(job).is_some() {
        haul(g, i);
    }
}

pub(super) fn worn(g: &Game, i: usize) -> Option<usize> {
    owned_driver(g, i).filter(|&n| service_damage(g, i, n).is_some())
}

const HIRE: i32 = 30;

#[derive(Clone, Copy)]
struct Package {
    name: &'static str,
    prefix: &'static str,
    value: i32,
    price: i32,
}
const fn stripe(name: &'static str, value: i32) -> Package {
    Package {
        name,
        prefix: "service/stripe/",
        value,
        price: if value == 0 { 0 } else { 20 },
    }
}
const fn tune(name: &'static str, value: i32) -> Package {
    Package {
        name,
        prefix: "service/tune/",
        value,
        price: if value == 0 { 0 } else { 75 },
    }
}
const PACKAGES: [Package; 6] = [
    stripe("Ivory twins", 1),
    stripe("Ink offset", 2),
    tune("Sprint +25% power −15% grip", 1),
    tune("Rally +18% grip −20% power", 2),
    stripe("Strip decals", 0),
    tune("Stock tune", 0),
];

fn stopped(c: &super::Car) -> bool {
    c.speed.hypot(c.lateral) <= 0.1 && c.vertical.abs() <= 0.1 && c.yaw_rate.abs() <= 0.1
}

// Use a parked fleet van, never a traffic car or a new permanent fleet slot.
// The driver gets exclusive use through the ordinary seat until dismount.
fn hire(g: &mut Game, i: usize) {
    if g.players[i].cash < HIRE {
        return g.players[i].say(g.tick, format!("Van hire costs ${HIRE}"));
    }
    let Some(n) = (1..g.cars.len()).step_by(3).rev().find(|&n| {
        let c = &g.cars[n];
        !c.traffic
            && stopped(c)
            && !reserved(g, i, n)
            && !g.players[i].owned.contains(&n)
            && g.players.iter().all(|p| p.pos.dist(c.pos) > 12.)
    }) else {
        return g.players[i].say(g.tick, "No hire vans available");
    };
    let Some((pos, yaw)) = super::delivery(g, i, Some(n)) else {
        return g.players[i].say(g.tick, "Clear space for the van first");
    };
    super::place(&mut g.cars[n], pos, yaw);
    let p = &mut g.players[i];
    p.cash -= HIRE;
    p.car = Some(n);
    p.pos = pos;
    p.yaw = yaw;
    p.say(g.tick, format!("Van #{} • -${HIRE} • E ends hire", n + 1));
}

fn choice(g: &Game, i: usize, index: usize) -> String {
    let p = &g.players[i];
    let item = if let Some(n) = p.car {
        let kit = PACKAGES[index];
        let installed = g
            .changes
            .get(&format!("{}{n}", kit.prefix))
            .copied()
            .unwrap_or(0)
            == kit.value;
        if installed {
            format!("{} fitted", kit.name)
        } else {
            format!("{} • B ${}", kit.name, kit.price)
        }
    } else if index == 0 {
        format!("Van until exit • B hire ${HIRE}")
    } else {
        let n = p.owned[index - 1];
        let model = ["Compact", "Van", "Coupe"][n % 3];
        let status = if held(g, i, n) {
            format!("release ${}", release_fee(g, i, n))
        } else if let Some(damage) = service_damage(g, i, n) {
            if damage > 0 {
                format!("damage {damage}%")
            } else {
                "worn".into()
            }
        } else {
            "ready".into()
        };
        format!(
            "{index}/{} {model} #{} {status} • B call",
            p.owned.len(),
            n + 1
        )
    };
    format!("{item} • K next • X close")
}

fn fit(g: &mut Game, i: usize, n: usize, kit: Package) {
    let key = format!("{}{n}", kit.prefix);
    let p = &mut g.players[i];
    if g.changes.get(&key).copied().unwrap_or(0) == kit.value {
        return p.say(g.tick, "Already fitted • K next");
    }
    if p.cash < kit.price {
        return p.say(g.tick, format!("Need ${} • K next", kit.price));
    }
    p.cash -= kit.price;
    if kit.value == 0 {
        g.changes.remove(&key);
    } else {
        g.changes.insert(key, kit.value);
    }
    p.say(g.tick, format!("{} • -${} • K next", kit.name, kit.price));
}

// Dispatch before ordinary job hotkeys, including idle ticks to close on departure.
pub(super) fn control(g: &mut Game, i: usize, action: char) -> bool {
    let p = &g.players[i];
    static SHOP: super::keys::SeatKeys<String> =
        super::keys::SeatKeys::new(|i| format!("jobs:{i}:shop"));
    let key = SHOP.get(i);
    let active = g.changes.get(key.as_str()).copied();
    if active.is_none() && action != 'k' {
        return false;
    }
    let eligible = p.hp > 0
        && p.heat == 0
        && p.job.is_empty()
        && p.train.is_none()
        && booth(p.pos).is_some()
        && !p.perched
        && p.vertical_speed.abs() <= 0.1
        && p.car.is_none_or(|n| {
            owned_driver(g, i) == Some(n) && stopped(&g.cars[n]) && worn(g, i).is_none()
        });
    if !eligible || !matches!(action, 'k' | 'b' | '\0') {
        g.changes.remove(key.as_str());
        return false;
    }
    let count = if p.car.is_some() {
        PACKAGES.len()
    } else {
        p.owned.len() + 1
    };
    if action == 'k' {
        let index = active.map_or(0, |v| (v as usize).wrapping_add(1) % count);
        g.changes.insert(key.into_owned(), index as i32);
        let text = choice(g, i, index);
        g.players[i].say(g.tick, text);
        return true;
    }
    if action != 'b' {
        return false;
    }
    let Some(index) = active.map(|v| v as usize).filter(|&v| v < count) else {
        return false;
    };
    if let Some(n) = p.car {
        fit(g, i, n, PACKAGES[index]);
    } else if index == 0 {
        hire(g, i);
        if g.players[i].car.is_some() {
            g.changes.remove(key.as_str());
        }
    } else {
        // Use normal release and placement checks; never rotate on a failed call.
        let n = p.owned[index - 1];
        if n >= g.cars.len() || reserved(g, i, n) {
            g.players[i].say(g.tick, "Ride unavailable");
        } else if let Some((pos, yaw)) = super::delivery(g, i, Some(n)) {
            match release(g, i, n) {
                Err(reason) => g.players[i].say(g.tick, reason),
                Ok(receipt) => {
                    super::place(&mut g.cars[n], pos, yaw);
                    g.players[i].say(
                        g.tick,
                        format!("Ride #{} delivered{receipt} • E enter", n + 1),
                    );
                    g.changes.remove(key.as_str());
                }
            }
        } else {
            g.players[i].say(g.tick, "No clear space for recall");
        }
    }
    true
}

pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    let p = &g.players[i];
    if booth(p.pos).is_some() && p.job.is_empty() {
        if let Some(&index) = g.changes.get(&format!("jobs:{i}:shop"))
            && (index as usize)
                < if p.car.is_some() {
                    PACKAGES.len()
                } else {
                    p.owned.len() + 1
                }
        {
            return Some(choice(g, i, index as usize));
        }
        if p.car.is_none() {
            return Some(format!(
                "Quay • K collection ({}) / hire van ${HIRE} • B buy",
                p.owned.len()
            ));
        }
    }
    if let Some(n) = owned_driver(g, i) {
        let c = &g.cars[n];
        if let Some(damage) = service_damage(g, i, n) {
            let fee = service_fee(c.pos);
            let condition = if damage > 0 {
                format!("Damage {damage}% • ")
            } else {
                String::new()
            };
            return Some(format!(
                "{condition}Stop • B repair ${fee} • free at Quay X−84 Z−36"
            ));
        }
        return Some(match booth(c.pos) {
            Some((name, color)) if color == c.color => {
                format!("{name} • K livery/tune • other decks change paint")
            }
            Some((name, _)) => format!("Stop • B paint {name} ${PAINT} • K livery/tune"),
            None => {
                "Quay X−84 Z−36 • B paint/repair • K tune/livery • exit for van hire".to_string()
            }
        });
    }
    if p.car.is_none()
        && let Some(&n) = p.owned.first()
        && held(g, i, n)
    {
        return Some(format!(
            "K impound ${} • fresh ice on foot earns release",
            release_fee(g, i, n)
        ));
    }
    None
}

pub(super) fn needs_service(g: &Game, i: usize) -> bool {
    matches!(
        g.players[i].job.as_str(),
        "Taxi" | "Circuit" | "Lantern Drive" | super::ice::PICKUP
    ) && worn(g, i).is_some()
}

// False leaves B to the usual purchase path, including its existing conflict checks.
pub(super) fn repair(g: &mut Game, i: usize) -> bool {
    let Some(n) = owned_driver(g, i) else {
        return false;
    };
    let c = &g.cars[n];
    let paint = if service_damage(g, i, n).is_some() {
        None
    } else if g.players[i].job.is_empty()
        && let Some(finish) = booth(c.pos)
    {
        Some(finish)
    } else {
        return false;
    };
    let fee = service_fee(c.pos);
    let stopped = stopped(c);
    let p = &mut g.players[i];
    if !stopped {
        p.say(g.tick, "Stop before service");
    } else if let Some((name, color)) = paint {
        if c.color == color {
            p.say(g.tick, "Already painted • K livery/tune");
        } else if p.cash < PAINT {
            p.say(g.tick, format!("Paint costs ${PAINT}"));
        } else {
            p.cash -= PAINT;
            g.cars[n].color = color;
            p.say(g.tick, format!("{name} • -${PAINT} • K livery/tune"));
        }
    } else if p.cash < fee {
        p.say(g.tick, format!("Repair ${fee} • free at Quay X−84 Z−36"));
    } else {
        p.cash -= fee;
        g.changes.remove(&wear_key(i, n));
        g.changes.remove(&damage_key(n));
        p.say(g.tick, format!("Repaired • -${fee} • ready for shifts"));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Car, Player};

    fn driving() -> Game {
        Game {
            players: vec![Player {
                owned: vec![0, 1],
                car: Some(1),
                cash: 100,
                job: "Fare".into(),
                ..Player::default()
            }],
            cars: vec![Car::default(), Car::default()],
            ..Game::default()
        }
    }

    #[test]
    fn drive_to_quay_for_free_service_and_deck_specific_paint() {
        use crate::model::{Input, Pos};
        let buy = Input {
            action: 'b',
            ..Input::default()
        };
        for (side, color) in [(-1., 0x129988), (0., 0xf55d50), (1., 0x6054ca)] {
            let mut g = driving();
            wear(&mut g, 0);
            let pos = Pos::new(-84. + side * 8., 0., -77.);
            g.cars[1].pos = pos;
            let p = &mut g.players[0];
            p.pos = pos;
            p.hp = 100;
            p.cash = 0;
            p.job.clear();
            crate::advance(&mut g, &[buy]);
            assert_eq!(worn(&g, 0), Some(1));
            for _ in 0..620 {
                let c = &g.cars[1];
                let reached = c.pos.z > -38.;
                if reached && c.speed.abs() < 0.05 {
                    break;
                }
                let drive = Input {
                    forward: if reached || c.speed.abs() > 5. {
                        0.
                    } else {
                        1.
                    },
                    handbrake: reached,
                    ..Input::default()
                };
                crate::advance(&mut g, &[drive]);
            }
            assert!(
                crate::jobs::prompt(&g, 0).contains("B repair $0"),
                "{side}: {:?} {}",
                g.cars[1],
                crate::jobs::prompt(&g, 0)
            );
            crate::advance(&mut g, &[buy]);
            assert_eq!(worn(&g, 0), None);
            crate::advance(&mut g, &[buy]);
            assert_eq!(g.cars[1].color, 0);
            g.players[0].cash = PAINT * 2;
            for _ in 0..2 {
                crate::advance(&mut g, &[buy]);
            }
            assert_eq!(g.cars[1].color, color);
            assert_eq!(g.players[0].cash, PAINT);
        }
    }

    #[test]
    fn stopped_repair_only_once_and_only_for_the_worn_ride() {
        let mut g = driving();
        wear(&mut g, 0);
        g.players[0].job = "Taxi".into();
        assert!(needs_service(&g, 0));
        g.players[0].car = Some(0);
        assert!(!repair(&mut g, 0));
        g.players[0].car = Some(1);
        g.cars[1].lateral = 2.;
        assert!(repair(&mut g, 0));
        assert_eq!(g.players[0].cash, 100);
        g.cars[1].lateral = 0.;
        g.players[0].cash = 0;
        assert!(repair(&mut g, 0));
        assert_eq!(g.players[0].cash, 0);
        assert!(needs_service(&g, 0));
        g.players[0].cash = REPAIR;
        assert!(repair(&mut g, 0));
        assert!(!repair(&mut g, 0));
        assert!(!needs_service(&g, 0));
        assert_eq!(g.players[0].cash, 0);
    }

    #[test]
    fn collision_only_service_precedes_quay_paint_and_tuning() {
        let mut g = at_shop();
        g.players[0].cash = 0;
        g.changes.insert("service/damage/1".into(), 37);
        assert!(!control(&mut g, 0, 'k'));
        let hint = prompt(&g, 0).unwrap();
        assert!(hint.contains("37%") && hint.contains("B repair $0"));
        assert!(repair(&mut g, 0));
        assert_eq!(g.cars[1].color, 0);
        assert!(!g.changes.contains_key("service/damage/1"));
        assert!(control(&mut g, 0, 'k'));
    }

    #[test]
    fn one_roadside_fee_clears_damage_and_shift_wear_only_on_success() {
        let mut g = driving();
        g.players[0].job = "Taxi".into();
        g.changes.insert("service/damage/1".into(), 0);
        assert!(!needs_service(&g, 0));
        g.changes.insert("service/damage/1".into(), 100);
        assert!(needs_service(&g, 0));
        haul(&mut g, 0);
        g.changes.insert("service/damage/0".into(), 15);
        g.players[0].cash = REPAIR - 1;
        assert!(repair(&mut g, 0));
        assert_eq!(g.changes["service/damage/1"], 100);
        assert!(g.changes.contains_key(&wear_key(0, 1)));
        g.players[0].cash = 100;
        assert!(repair(&mut g, 0));
        assert!(!repair(&mut g, 0));
        assert!(!needs_service(&g, 0));
        assert_eq!(g.players[0].cash, 100 - REPAIR);
        assert_eq!(g.changes["service/damage/0"], 15);
    }

    #[test]
    fn impound_survives_failed_recall_and_preserves_wear() {
        let mut g = driving();
        wear(&mut g, 0);
        assert!(!arrest(&mut g, 0));
        g.players[0].heat = 1;
        assert!(arrest(&mut g, 0));
        assert_eq!(g.players[0].owned[0], 1);
        assert_eq!(g.players[0].cash, 100);
        g.players[0].car = None;
        g.players[0].heat = 0;
        g.players[0].cash = RELEASE - 1;
        assert!(release(&mut g, 0, 1).is_err());
        assert!(held(&g, 0, 1));
        assert_eq!(g.players[0].cash, RELEASE - 1);
        g.players[0].cash = 100;
        assert!(!release(&mut g, 0, 1).unwrap().is_empty());
        assert!(release(&mut g, 0, 1).unwrap().is_empty());
        assert_eq!(g.players[0].cash, 100 - RELEASE);
        g.players[0].car = Some(1);
        assert_eq!(worn(&g, 0), Some(1));
    }

    #[test]
    fn optional_driving_and_loaners_do_not_create_bills() {
        let mut g = driving();
        g.players[0].job = "Cold drop".into();
        wear(&mut g, 0);
        assert!(!repair(&mut g, 0));
        g.players[0].owned.clear();
        g.players[0].job = "Finish".into();
        g.players[0].heat = 2;
        wear(&mut g, 0);
        assert!(!arrest(&mut g, 0));
        assert!(g.changes.is_empty());
    }

    fn at_shop() -> Game {
        let mut g = driving();
        let p = &mut g.players[0];
        p.hp = 100;
        p.job.clear();
        p.pos = super::super::Pos::new(-84., 0., -36.);
        g.cars[1].pos = p.pos;
        g
    }

    #[test]
    fn garage_packages_are_independent_idempotent_and_stopped_only() {
        let mut g = at_shop();
        g.cars[1].speed = 1.;
        assert!(!control(&mut g, 0, 'k'));
        g.cars[1].speed = 0.;
        assert!(control(&mut g, 0, 'k'));
        assert!(prompt(&g, 0).unwrap().contains("Ivory"));
        for _ in 0..2 {
            assert!(control(&mut g, 0, 'b'));
        }
        assert_eq!(g.players[0].cash, 80);
        for _ in 0..2 {
            control(&mut g, 0, 'k');
        }
        assert!(prompt(&g, 0).unwrap().contains("−15% grip"));
        control(&mut g, 0, 'b');
        control(&mut g, 0, 'k');
        control(&mut g, 0, 'b'); // can't afford rally
        assert_eq!(g.players[0].cash, 5);
        assert_eq!(g.changes["service/stripe/1"], 1);
        assert_eq!(g.changes["service/tune/1"], 1);
        assert!(!g.changes.contains_key("service/tune/0"));
        for _ in 0..2 {
            control(&mut g, 0, 'k');
            control(&mut g, 0, 'b');
        }
        assert!(!control(&mut g, 0, 'x'));
        assert!(g.changes.is_empty());
        g.players[0].owned.clear();
        assert!(!control(&mut g, 0, 'k'));
    }

    #[test]
    fn garage_van_dispatch_and_collection_call() {
        let mut g = at_shop();
        g.players[0].car = None;
        g.cars[1].pos = Default::default();
        assert!(control(&mut g, 0, 'k'));
        assert!(control(&mut g, 0, 'b')); // only van is private
        assert_eq!(g.players[0].cash, 100);
        g.players[0].owned.pop();
        control(&mut g, 0, 'k');
        assert!(prompt(&g, 0).unwrap().contains("Compact #1"));
        control(&mut g, 0, 'b');
        assert!(
            g.cars[0].pos.dist(g.players[0].pos) <= 5.1,
            "{}",
            g.players[0].msg
        );
        g.cars[0].pos = Default::default();
        control(&mut g, 0, 'k');
        control(&mut g, 0, 'b');
        assert_eq!(g.players[0].car, Some(1));
        assert_eq!(g.players[0].cash, 100 - HIRE);
        assert_eq!(g.players[0].owned, vec![0]);
        assert!(!g.cars[1].traffic);
        assert_eq!(g.players[0].pos.dist(g.cars[1].pos), 0.);
    }
}
