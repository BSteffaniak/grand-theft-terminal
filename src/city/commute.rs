//! One clock-derived roster for reservations, street poses and deliveries.
//! A saved tick identifies the same run after load, without storing NPC poses.
use super::{Walker, ground, pedestrian, trip};
use crate::{
    model::{Block, Game, Input, Player, Pos},
    transit::{LEG, passenger, ridge_event},
};

mod obstructions;
mod population;

const DAY: u64 = 1440 * 450; // starts at 05:50, exactly 360 service slots
const RETURN: u64 = DAY / 3;
const WALK_TICKS: u64 = 22;
const TO_SHOP: u64 = (2 + 24 + 13) * WALK_TICKS;
pub(super) const STOCK: &str = "city/first-rise/stock";
const RECEIPT: &str = "city/first-rise/receipt";

// Two neighbours per station: the worker and the express courier.
// Home -1 is Bakery Row, serving First Rise in Switchback.
#[derive(Clone, Copy)]
struct Shift {
    home: i32,
    slot: u32,
}
#[derive(Clone, Copy, Debug)]
enum Location {
    Street(Walker),
    Carriage(usize),
    Home,
    Work,
    Waiting(Walker),
}
impl Shift {
    // Shift cohorts choose different calls. The same run lookup drives seats,
    // walking, and the first shop delivery; no departure is inferred from X.
    fn board(self, back: bool) -> u64 {
        // Stagger adjacent shifts by one call; a return is eight city hours later.
        let parity = self.home.rem_euclid(2) as u64;
        if back {
            RETURN + LEG * (1 - parity)
        } else {
            LEG * parity
        }
    }
    fn station(self, back: bool) -> f32 {
        (self.home + i32::from(back)) as f32 * 480.
    }
    fn approach_ticks(self, now: u64) -> Option<u64> {
        let left = (self.board(false) + DAY - now) % DAY;
        (1..TO_SHOP).contains(&left).then_some(left)
    }
    fn id(self) -> u32 {
        320_000 + (self.home + 9) as u32 * 2 + self.slot
    }
    // Home and work are the same kind of surveyed station frontage. Both
    // approaches terminate at the same indoor point, even across midnight.
    fn approach(self, work: bool, west: bool, ticks: u64, reverse: bool) -> Location {
        let x = self.station(work) + self.slot as f32 - 0.5;
        let side = if west { -1. } else { 1. };
        let path = [
            (x, 6. * side),
            (x, 8. * side),
            (x + 24., 8. * side),
            (x + 24., 21.),
        ];
        let Some(mut w) = trip(&path, ticks as f32 / WALK_TICKS as f32) else {
            return if work { Location::Work } else { Location::Home };
        };
        if reverse {
            w.yaw += std::f32::consts::PI;
        }
        Location::Street(w)
    }
    fn location(self, t: u64) -> Location {
        let now = t % DAY;
        let start = self.board(false);
        let end = self.board(true);
        if let Some(left) = self.approach_ticks(now) {
            return self.approach(false, false, left, true);
        }
        if now < start {
            return Location::Home;
        }
        // Resolve the outward leg first. A refused gate cannot create a
        // worker, a consignment or a return passenger at the next station.
        for back in [false, true] {
            let at = self.board(back);
            let Some(id) = self.service(t - now + at, back) else {
                return Location::Waiting(Walker {
                    x: self.station(back) + self.slot as f32 - 0.5,
                    z: if back { -6. } else { 6. },
                    yaw: 0.,
                    walking: false,
                });
            };
            if now < at + LEG {
                return Location::Carriage(id);
            }
            if back {
                if now >= at + LEG + 55 * WALK_TICKS {
                    return Location::Home;
                }
                return self.approach(false, true, now - at - LEG, false);
            }
            if now < end {
                if now > end - 55 * WALK_TICKS {
                    return self.approach(true, true, end - now, true);
                }
                if now >= start + LEG + TO_SHOP {
                    return Location::Work;
                }
                return self.approach(true, false, now - start - LEG, false);
            }
        }
        unreachable!()
    }
    // The reserved gate is immutable for a call. Share the probe between
    // the two slots and both cameras, not between service days or directions.
    fn service(self, at: u64, back: bool) -> Option<usize> {
        use std::cell::Cell;
        type Call = Option<(u64, Option<usize>)>;
        thread_local! {
            static CALLS: [Cell<Call>; 36] = const { [const { Cell::new(None) }; 36] };
        }
        CALLS.with(|calls| {
            let entry = &calls[(self.home + 9) as usize * 2 + usize::from(back)];
            if let Some((tick, result)) = entry.get()
                && tick == at
            {
                return result;
            }
            let result = self.probe(at, back);
            entry.set(Some((at, result)));
            result
        })
    }
    fn probe(self, at: u64, back: bool) -> Option<usize> {
        // Use the public boarding gate on an isolated passenger. No observer or
        // player claim can displace these reserved seats. passengers() only reads
        // the run event so the gate can safely call it without recursion.
        let pos = ground(self.station(back), if back { -6. } else { 6. });
        let mut probe = Game {
            tick: at,
            players: vec![Player {
                pos,
                ..Default::default()
            }],
            ..Default::default()
        };
        crate::transit::ride(
            &mut probe,
            0,
            Input {
                action: 'e',
                ..Default::default()
            },
        );
        probe.players[0].train.filter(|&id| {
            ridge_event(at, id)
                .is_some_and(|(start, _, to, _)| start == at && to == self.station(!back))
        })
    }
}
fn roster() -> impl Iterator<Item = Shift> {
    (-9..9).flat_map(|home| (0..2).map(move |slot| Shift { home, slot }))
}

pub fn passengers(tick: u64, train: usize) -> usize {
    let now = tick % DAY;
    if !(now < 2 * LEG || (RETURN..RETURN + 2 * LEG).contains(&now)) {
        return 0;
    }
    let Some((at, from, to, _)) = ridge_event(tick, train) else {
        return 0;
    };
    let back = now >= RETURN;
    roster()
        .filter(|s| s.board(back) == at % DAY && s.station(back) == from && s.station(!back) == to)
        .count()
}

// A consignment reaches the shelf only after the courier finishes the walk.
// Each morning customer collects one loaf on departure. The receipt high
// water mark makes repeated simulation of an event tick harmless.
pub(super) fn sale(id: u64) -> u64 {
    2 * LEG + TO_SHOP + 852 + id * 212
}
pub(super) fn trade(g: &mut Game) {
    obstructions::advance(g);
    let now = g.tick % DAY;
    const DROP: u64 = 2 * LEG + TO_SHOP;
    let delta = if now == DROP {
        let courier = Shift { home: -1, slot: 1 };
        if !matches!(courier.location(g.tick), Location::Work) {
            return;
        }
        8
    } else if (1..8).any(|id| now == sale(id)) {
        -1
    } else {
        return;
    };
    let event = ((g.tick / DAY) * 10 + if delta > 0 { 0 } else { (now - sale(0)) / 212 }) as i32;
    if g.changes.get(RECEIPT).is_some_and(|&last| last >= event) {
        return;
    }
    let stock = g.changes.entry(STOCK.into()).or_default();
    *stock = (*stock + delta).clamp(0, 16);
    g.changes.insert(RECEIPT.into(), event);
}

pub(super) fn blocks(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    if eye.z.abs() > 120. {
        return;
    }
    population::blocks(g, eye, out);
    for s in roster() {
        if eye.x < s.station(false) - 95. || eye.x > s.station(true) + 125. {
            continue;
        }
        let loc = s.location(g.tick);
        let (p, mut w) = match loc {
            Location::Home | Location::Work => {
                let work = matches!(loc, Location::Work);
                let p = ground(s.station(work) + 23.5 + s.slot as f32, 21.);
                // Keep the clerk at the counter; other idle occupants only
                // need bodies for an observer in their own room.
                if !(work && s.home == -1 && s.slot == 0)
                    && (eye.dist(p) > 12. || eye.z < 18. || !crate::world::inside(eye))
                {
                    continue;
                }
                (
                    p,
                    Walker {
                        x: p.x,
                        z: p.z,
                        yaw: std::f32::consts::PI,
                        walking: false,
                    },
                )
            }
            Location::Waiting(w) | Location::Street(w) => (ground(w.x, w.z), w),
            Location::Carriage(id) => {
                let p = passenger(g.tick, id, if s.slot == 0 { -2.6 } else { 2.6 }, 0.92);
                (
                    p,
                    Walker {
                        x: p.x,
                        z: p.z,
                        yaw: std::f32::consts::PI,
                        walking: false,
                    },
                )
            }
        };
        if eye.dist(p) > 90. || (eye.y - p.y).abs() > 12. {
            continue;
        }
        if !matches!(loc, Location::Carriage(_))
            && p.z > 15.5
            && !crate::districts::approach(
                out,
                eye,
                ground((p.x / 480.).round() * 480. + 24., 18.),
                p,
            )
        {
            continue;
        }
        let id = s.id();
        let outside = matches!(loc, Location::Street(_) | Location::Waiting(_)) && p.z.abs() < 18.;
        if outside && let Some(yaw) = crate::districts::look(g, p) {
            w.yaw = yaw;
        }
        pedestrian(out, p, w, id, g.tick, outside);
        let now = g.tick % DAY;
        if s.slot == 1
            && !matches!(loc, Location::Home)
            && (s.approach_ticks(now).is_some() || now < s.board(false) + LEG + TO_SHOP)
        {
            out.push(Block::new(
                Pos::new(p.x + 0.39, p.y + 0.85, p.z),
                0.44,
                0.48,
                0.5,
                0xc78440,
            ));
        }
    }
    if eye.dist(ground(24., 21.)) < 36. {
        for n in 0..g.changes.get(STOCK).copied().unwrap_or(0).clamp(0, 16) {
            out.push(Block::new(
                Pos::new(
                    26.05 + (n % 4) as f32 * 0.47,
                    1.13 + (n / 4) as f32 * 0.25,
                    21.08,
                ),
                0.42,
                0.23,
                0.33,
                0xf4b249,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clerk_trace_conserves_both_legs_and_four_thresholds_through_next_dawn() {
        let shift = Shift { home: -1, slot: 0 };
        let mut crossings = vec![];
        let mut rides = [0; 2];
        let mut last: Option<Pos> = None;
        let mut previous_room = true;
        for t in 0..=DAY {
            let p = match shift.location(t) {
                Location::Home => ground(-456.5, 21.),
                Location::Work => ground(23.5, 21.),
                Location::Street(w) => ground(w.x, w.z),
                Location::Carriage(id) => {
                    let back = t >= RETURN;
                    let (start, from, to, arrival) = ridge_event(t, id).unwrap();
                    assert_eq!(
                        (start, from, to),
                        (shift.board(back), shift.station(back), shift.station(!back))
                    );
                    assert!(t < arrival);
                    assert_eq!(passengers(t, id), 2);
                    rides[usize::from(back)] += 1;
                    last = None;
                    continue;
                }
                Location::Waiting(_) => panic!("stranded {} at {t}", shift.id()),
            };
            if let Some(q) = last {
                assert!(q.dist(p) < 0.047, "{} jumped at {t}", shift.id());
                if (p.z >= 18.) != previous_room {
                    let step = crate::world::walk(q, p.x - q.x, p.z - q.z, t);
                    assert!(step.dist(p) < 0.001);
                    crossings.push((p.x, p.z >= 18.));
                }
            }
            previous_room = p.z >= 18.;
            last = Some(p);
        }
        assert_eq!(
            crossings,
            [(-456.5, false), (23.5, true), (23.5, false), (-456.5, true)]
        );
        assert_eq!(rides, [LEG; 2]);
        assert!(matches!(shift.location(DAY), Location::Home));
        // A moving train is not a call, even after rewinding to the open gate.
        assert!(shift.service(LEG + 480, false).is_none());
        assert!(shift.service(LEG, false).is_some());
        assert!(shift.service(LEG + 480, false).is_none());
    }

    #[test]
    fn both_waves_walk_to_their_reserved_run_across_rollover() {
        for s in roster() {
            let at = DAY + s.board(false);
            let mut last = None;
            for tick in at - 29 * WALK_TICKS + 1..at {
                let Location::Street(w) = s.location(tick) else {
                    panic!("missing approach {}:{} at {tick}", s.home, s.slot);
                };
                let p = ground(w.x, w.z);
                if let Some(previous) = last {
                    assert!(p.dist(previous) < 0.05);
                }
                last = Some(p);
            }
            let mut g = crate::fresh(1);
            g.tick = at;
            g.players[0].pos = last.unwrap();
            assert!(crate::transit::ride(
                &mut g,
                0,
                Input {
                    action: 'e',
                    ..Default::default()
                }
            ));
            let Location::Carriage(id) = s.location(at) else {
                panic!("missed run")
            };
            assert_eq!(g.players[0].train, Some(id));
            assert_eq!(passengers(at, id), 2);
            assert!(matches!(s.location(at + LEG), Location::Street(_)));
        }
    }
    #[test]
    fn courier_keeps_one_parcel_across_first_call_rollover() {
        let courier = Shift { home: 0, slot: 1 };
        let mut g = Game::default();
        for tick in [
            DAY - 28 * WALK_TICKS,
            DAY - 1,
            DAY,
            DAY + LEG - 1,
            DAY + LEG,
        ] {
            g.tick = tick;
            let p = match courier.location(tick) {
                Location::Street(w) => ground(w.x, w.z),
                Location::Carriage(id) => passenger(tick, id, 2.6, 0.92),
                other => panic!("lost courier at {tick}: {other:?}"),
            };
            let mut out = Vec::new();
            blocks(&g, p, &mut out);
            let parcels = out
                .iter()
                .filter(|b| b.color == 0xc78440 && b.pos.dist(p) < 1.);
            assert_eq!(parcels.count(), 1, "at {tick}");
        }
        assert!(g.changes.is_empty());
    }

    #[test]
    fn reservations_match_actual_boardings_both_ways() {
        for day in [0, DAY, 2 * DAY] {
            for leg in [0, 1, 2, 120, 121, 122] {
                let t = day + leg * LEG + 410;
                let mut onboard = [0; crate::transit::TRAIN_COUNT];
                for s in roster() {
                    if let Location::Carriage(id) = s.location(t) {
                        onboard[id] += 1;
                    }
                }
                assert_eq!(
                    onboard.iter().sum::<usize>(),
                    if leg % 120 == 2 { 0 } else { 18 }
                );
                for (id, n) in onboard.into_iter().enumerate() {
                    assert_eq!(crate::city::passengers(t, id), n);
                }
                assert_eq!(passengers(t, 20), 0);
            }
        }
    }
    #[test]
    fn both_bakery_arrivals_fit_the_real_door_and_return() {
        use crate::world;
        for slot in 0..2 {
            let shift = Shift { home: -1, slot };
            let point = |tick| {
                let Location::Street(w) = shift.location(tick) else {
                    panic!("lost slot {slot} at {tick}");
                };
                ground(w.x, w.z)
            };
            let crossing = 2 * LEG + 36 * WALK_TICKS;
            let leaving = shift.board(true) - 52 * WALK_TICKS;
            for (tick, direction) in [(crossing, 1.), (leaving, -1.)] {
                let p = point(tick);
                assert_eq!(p.z, 18.);
                let outside = ground(p.x, 17.);
                assert!((world::walk(outside, 0., 2., tick).z - 19.).abs() < 0.001);
                for t in tick - 30..tick + 30 {
                    let a = point(t);
                    let b = point(t + 1);
                    assert!((b.z - a.z) * direction > 0.);
                    assert!(world::walk(a, b.x - a.x, b.z - a.z, t).dist(b) < 0.001);
                }
            }
        }
        // Old parcel offset was outside the jamb clearance.
        assert!(world::walk(ground(25.3, 17.), 0., 2., 0).z < 18.);
    }

    #[test]
    fn clerk_and_parcel_follow_train_then_stock_is_persistent() {
        let clerk = Shift { home: -1, slot: 0 };
        assert!(matches!(clerk.location(LEG - 1), Location::Street(_)));
        let Location::Carriage(id) = clerk.location(LEG + 480) else {
            panic!("missed bakery train")
        };
        let p = crate::transit::train_pos(LEG + 480, id);
        let mut g = Game {
            tick: LEG + 480,
            ..Default::default()
        };
        let mut out = vec![];
        blocks(&g, p, &mut out);
        for along in [-2.6, 2.6] {
            let feet = passenger(g.tick, id, along, 0.92);
            assert!(out.iter().any(|b| matches!(
                b.shape,
                crate::model::Shape::Coat | crate::model::Shape::Jacket
            ) && b.pos.dist(feet) < 0.09
                && (0.9..1.45).contains(&(b.pos.y - feet.y))));
        }
        assert!(matches!(clerk.location(2 * LEG), Location::Street(_)));
        g.tick = 2 * LEG + 39 * 22 - 1;
        trade(&mut g);
        assert!(g.changes.is_empty());
        g.tick += 1;
        trade(&mut g);
        assert_eq!(g.changes[STOCK], 8);
        let mut restored = g.clone();
        trade(&mut restored);
        assert_eq!(restored.changes, g.changes);
        for id in 1..8 {
            restored.tick = sale(id);
            trade(&mut restored);
            trade(&mut restored);
        }
        assert_eq!(restored.changes[STOCK], 1);
    }
}
