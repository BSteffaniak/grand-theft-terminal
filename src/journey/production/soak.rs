//! Two consecutive service days. No clock edits, subsystem-only ticks, fleet
//! resets or input history retained by the test. Carry live riders across dawn.
use super::super::*;
use crate::{places, transit::LEG};
use std::collections::BTreeMap;

const DAY: u64 = 1440 * 450;
const MAX_AGE: u64 = 30 * 450;
const RAIL: &str = "service/bus/rail/";
const SLOT: &str = "service/bus/slot/";

#[derive(Default, Debug)]
struct Service {
    arrivals: usize,
    boarded: usize,
    walked: usize,
    finished: usize,
    peak_queue: usize,
    longest_wait: u64,
    oldest: u64,
    peak_keys: usize,
}

impl Service {
    fn observe(&mut self, g: &Game, active: &mut BTreeMap<u64, i32>) {
        let mut seats = Vec::new();
        let mut queue = 0;
        let mut slots = 0;
        let mut now = BTreeMap::new();
        for (key, &state) in &g.changes {
            slots += usize::from(key.starts_with(SLOT));
            if key.starts_with("service/bench/") && key.ends_with("/supplies") {
                assert_eq!(state, 1, "duplicate freight {key} at {}", g.tick);
            }
            let Some(start) = key.strip_prefix(RAIL) else {
                continue;
            };
            let start = start.parse::<u64>().unwrap();
            let age = g.tick.checked_sub(start).unwrap();
            assert!(age <= MAX_AGE, "stranded transfer {start} at {}", g.tick);
            self.oldest = self.oldest.max(age);
            if state >= 0 {
                let seat = g.changes[&format!("{SLOT}{start}")];
                assert!((0..12).contains(&seat) && !seats.contains(&(state, seat)));
                seats.push((state, seat));
            }
            queue += usize::from(state == -2);
            assert!(now.insert(start, state).is_none());
            let previous = active.remove(&start);
            if previous == Some(state) {
                continue;
            }
            match (previous, state) {
                (None, -1) => {
                    assert_eq!(start, g.tick);
                    assert!(start.is_multiple_of(LEG));
                    self.arrivals += 1;
                }
                (Some(-1), -2) => assert_eq!(age, 1350),
                (Some(-2), 0..) => {
                    self.longest_wait = self.longest_wait.max(age - 1350);
                    self.boarded += 1;
                }
                (Some(-1 | -2), -3) => self.walked += 1,
                (Some(0..), ..=-4) => assert_eq!(-4 - state, age as i32),
                _ => panic!("transfer {start} at {}: {previous:?} → {state}", g.tick),
            }
        }
        assert_eq!(slots, seats.len(), "orphan seat at {}", g.tick);
        for (&start, &state) in active.iter() {
            assert!(
                state <= -3 && g.tick - start <= MAX_AGE,
                "lost {start} at {}",
                g.tick
            );
            self.finished += 1;
        }
        *active = now;
        self.peak_queue = self.peak_queue.max(queue);
        self.peak_keys = self.peak_keys.max(g.changes.len());
    }
}

#[test]
#[ignore = "full authority soak; run serially in release"]
fn consecutive_full_days_with_live_reload() {
    let mut g = fresh(2);
    let fleet = g.cars.len();
    let mut active = BTreeMap::new();
    let mut replay = None;
    let exits = |g: &Game| {
        [
            "service/street/completed",
            "service/street/court-done",
            "service/copper/done",
        ]
        .map(|k| g.changes.get(k).copied().unwrap_or_default())
    };
    for day in 0..2 {
        let start = day * DAY;
        let previous = exits(&g);
        let carried = active.len();
        let mut service = Service::default();
        let mut saved_aboard = false;
        let mut moving = 0;
        for tick in start + 1..=start + DAY {
            advance(&mut g, &[Input::default(); 2]);
            assert_eq!(g.tick, tick);
            assert_eq!(g.cars.len(), fleet);
            let mut traffic = false;
            for car in &g.cars {
                let p = car.pos;
                assert!(
                    p.x.is_finite() && p.y.is_finite() && p.z.is_finite() && car.speed.is_finite(),
                    "fleet at {tick}"
                );
                traffic |= car.traffic && car.speed.abs() > 0.01;
            }
            moving += u64::from(traffic);
            service.observe(&g, &mut active);
            // Compare resumed play with uninterrupted authority through real
            // boundaries. Keep the loaded branch, not the original, afterwards.
            if let Some((until, original)) = &mut replay {
                advance(original, &[Input::default(); 2]);
                if tick == *until {
                    assert_eq!(
                        crate::hash(&g),
                        crate::hash(original),
                        "reload drift at {tick}"
                    );
                    replay = None;
                }
            }
            let aboard = !saved_aboard && active.values().any(|&state| state >= 0);
            if aboard || tick - start == (1440 - 350) * 450 - 1 || tick - start == DAY - 90 {
                assert!(replay.is_none());
                saved_aboard |= aboard;
                let loaded = round_trip(&g);
                replay = Some((tick + 180, g));
                g = loaded;
            }
        }
        assert_eq!(env::clock(g.tick), "05:50");
        assert_eq!(places::day(g.tick), day as i32 + 1);
        // No player purchases: one delivery of eight and seven sales each day.
        assert_eq!(g.changes[places::STOCK], day as i32 + 1);
        assert!(saved_aboard && service.boarded > 0 && service.walked > 0);
        assert_eq!(service.arrivals, (DAY / LEG) as usize);
        assert_eq!(service.finished + active.len(), carried + service.arrivals);
        assert!(active.keys().all(|&id| id > start));
        assert!(
            exits(&g)
                .into_iter()
                .zip(previous)
                .all(|(now, old)| now > old)
        );
        assert!(moving > DAY - 9001);
        eprintln!(
            "day {}: {service:?}, moving={moving}, exits={:?}, hash={:016x}",
            day + 1,
            exits(&g),
            crate::hash(&g)
        );
    }
    // Finish the replay window across the second dawn as well.
    let (until, mut original) = replay.unwrap();
    while g.tick < until {
        advance(&mut g, &[]);
        advance(&mut original, &[]);
    }
    assert_eq!(crate::hash(&g), crate::hash(&original));
}
