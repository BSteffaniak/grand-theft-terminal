//! A driver leaving a car in a live lane can strand a following driver.
//! Keep a short authority-only watch after exit; never report the parked
//! seed fleet, an occupied car at a light, or an ordinary curbside stop.
use crate::model::{Car, Game};
use std::ops::Bound::{Included, Unbounded};

const WATCH: &str = "city/commute/exit/";
const GRACE: i32 = 90;

fn queued(car: &Car, follower: &Car) -> bool {
    if !follower.traffic || follower.speed.abs() > 2. || (car.pos.y - follower.pos.y).abs() >= 1.8 {
        return false;
    }
    let (x, z) = (car.pos.x - follower.pos.x, car.pos.z - follower.pos.z);
    if x.abs() > 14. || z.abs() > 14. {
        return false;
    }
    let (s, c) = follower.yaw.sin_cos();
    (3.5..14.).contains(&(x * s + z * c)) && (x * c - z * s).abs() < 1.8
}

pub(super) fn advance(g: &mut Game) {
    for p in &g.players {
        if let Some(id) = p.car.filter(|&id| id < g.cars.len()) {
            g.changes.insert(format!("{WATCH}{id}"), GRACE);
        }
    }
    let watches: Vec<_> = g
        .changes
        .range::<str, _>((Included(WATCH), Unbounded))
        .take_while(|(k, _)| k.starts_with(WATCH))
        .filter_map(|(k, &left)| Some((k[WATCH.len()..].parse::<usize>().ok()?, left)))
        .collect();
    for (id, left) in watches {
        if g.players.iter().any(|p| p.car == Some(id)) {
            continue;
        }
        let key = format!("{WATCH}{id}");
        if (2..=GRACE).contains(&left) {
            g.changes.insert(key, left - 1);
            continue;
        }
        g.changes.remove(&key);
        if left == 1
            && let Some(car) = g.cars.get(id)
            && !car.traffic
            && car.speed.abs() + car.lateral.abs() < 0.4
            && g.cars.iter().any(|other| queued(car, other))
            && crate::world::road_distance(car.pos.x, car.pos.z) < 3.8
        {
            // Go through the existing pileup guard, warning, diversion and
            // responder dispatch. Never refresh a cut merely because it persists.
            super::super::life::incident(&mut g.changes, g.tick, car.pos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::ground;

    #[test]
    fn abandonment_requires_a_real_queue_and_reports_only_once() {
        let mut g = Game {
            players: vec![crate::new_player(0)],
            cars: vec![
                Car {
                    pos: ground(2.9, 40.),
                    ..Default::default()
                },
                Car {
                    pos: ground(2.9, 32.),
                    traffic: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        for _ in 0..GRACE {
            advance(&mut g);
        }
        assert!(g.changes.is_empty());
        g.players[0].car = Some(0);
        advance(&mut g);
        g.players[0].car = None;
        for _ in 1..GRACE {
            advance(&mut g);
        }
        let mut upper = g.clone();
        upper.cars[1].pos.y += 6.;
        advance(&mut upper);
        assert!(upper.changes.is_empty());
        advance(&mut g);
        assert_eq!(g.changes["service/street/incident"], 630);
        g.changes.clear();
        for _ in 0..2 * GRACE {
            advance(&mut g);
        }
        assert!(g.changes.is_empty());
    }
}
