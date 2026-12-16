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
    owned_driver(g, i).filter(|&n| g.changes.contains_key(&wear_key(i, n)))
}

pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    let p = &g.players[i];
    if let Some(n) = owned_driver(g, i) {
        let c = &g.cars[n];
        if g.changes.contains_key(&wear_key(i, n)) {
            let fee = service_fee(c.pos);
            return Some(format!("Stop • B repair ${fee} • free at Quay X−84 Z−36"));
        }
        return Some(match booth(c.pos) {
            Some((name, color)) if color == c.color => {
                format!("{name} applied • change decks for another color")
            }
            Some((name, _)) => format!("Stop • B paint {name} ${PAINT} • color by deck"),
            None => format!("Quay X−84 Z−36 • paint ${PAINT} • free repair"),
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
    let key = wear_key(i, n);
    let paint = if g.changes.contains_key(&key) {
        None
    } else if g.players[i].job.is_empty()
        && let Some(finish) = booth(c.pos)
    {
        Some(finish)
    } else {
        return false;
    };
    let fee = service_fee(c.pos);
    let stopped =
        c.speed.hypot(c.lateral) <= 0.1 && c.vertical.abs() <= 0.1 && c.yaw_rate.abs() <= 0.1;
    let p = &mut g.players[i];
    if !stopped {
        p.say(g.tick, "Stop before service");
    } else if let Some((name, color)) = paint {
        if c.color == color {
            p.say(g.tick, "Already painted • change decks for another color");
        } else if p.cash < PAINT {
            p.say(g.tick, format!("Paint costs ${PAINT}"));
        } else {
            p.cash -= PAINT;
            g.cars[n].color = color;
            p.say(g.tick, format!("{name} • -${PAINT}"));
        }
    } else if p.cash < fee {
        p.say(g.tick, format!("Repair ${fee} • free at Quay X−84 Z−36"));
    } else {
        p.cash -= fee;
        g.changes.remove(&key);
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
