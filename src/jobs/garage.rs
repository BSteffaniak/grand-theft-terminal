//! Owned rides stay driveable when worn, but need service for another shift.
use super::{Game, pilot_gate, reserved};

const REPAIR: i32 = 25;
const RELEASE: i32 = 50;

fn wear_key(i: usize, n: usize) -> String {
    format!("jobs:{i}:wear:{n}")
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

// Only call after delivery has found clear space, immediately before infallible placement.
pub(super) fn release(g: &mut Game, i: usize, n: usize) -> Result<String, String> {
    if !held(g, i, n) {
        return Ok(String::new());
    }
    if g.players[i].cash < RELEASE {
        return Err(format!("Impound ${RELEASE} • walk or E loaner for free"));
    }
    g.players[i].cash -= RELEASE;
    g.changes.remove(&hold_key(i, n));
    Ok(format!(" • impound -${RELEASE}"))
}

// Inspect the terminal stage before pay clears it; optional car use isn't a drive job.
pub(super) fn wear(g: &mut Game, i: usize) {
    let job = g.players[i].job.as_str();
    if (matches!(job, "Fare" | "Finish") || pilot_gate(job).is_some())
        && let Some(n) = owned_driver(g, i)
    {
        g.changes.insert(wear_key(i, n), 1);
    }
}

fn worn(g: &Game, i: usize) -> Option<usize> {
    owned_driver(g, i).filter(|&n| g.changes.contains_key(&wear_key(i, n)))
}

pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    let p = &g.players[i];
    if worn(g, i).is_some() {
        return Some(format!(
            "Stop • B repair ${REPAIR} for shifts • free roam OK"
        ));
    }
    if p.car.is_none() && p.owned.first().is_some_and(|&n| held(g, i, n)) {
        return Some(format!("K impound ${RELEASE} • walk or E loaner for free"));
    }
    None
}

pub(super) fn needs_service(g: &Game, i: usize) -> bool {
    matches!(
        g.players[i].job.as_str(),
        "Taxi" | "Circuit" | "Lantern Drive"
    ) && worn(g, i).is_some()
}

// False leaves B to the usual purchase path, including its existing conflict checks.
pub(super) fn repair(g: &mut Game, i: usize) -> bool {
    let Some(n) = worn(g, i) else {
        return false;
    };
    let c = &g.cars[n];
    let stopped =
        c.speed.hypot(c.lateral) <= 0.1 && c.vertical.abs() <= 0.1 && c.yaw_rate.abs() <= 0.1;
    let p = &mut g.players[i];
    if !stopped {
        p.say(g.tick, "Stop before repairing");
    } else if p.cash < REPAIR {
        p.say(g.tick, format!("Repair ${REPAIR} • free roam or E loaner"));
    } else {
        p.cash -= REPAIR;
        g.changes.remove(&wear_key(i, n));
        p.say(g.tick, format!("Repaired • -${REPAIR} • ready for shifts"));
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
}
