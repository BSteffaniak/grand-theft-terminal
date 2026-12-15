//! One clock-derived roster for reservations, street poses and deliveries.
//! A saved tick identifies the same run after load, without storing NPC poses.
use super::{Walker, ground, pedestrian, trip};
use crate::{
    model::{Block, Game, Input, Player, Pos},
    transit::{LEG, passenger, ridge_event},
};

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
    Away,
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
        (1..29 * WALK_TICKS).contains(&left).then_some(left)
    }
    fn location(self, t: u64) -> Location {
        let now = t % DAY;
        let start = self.board(false);
        let end = self.board(true);
        // Keep both lanes inside the 3 m opening, including body clearance.
        // Offset the start too so the scheduled 39 m drop stays exact.
        let dx = self.slot as f32 - 0.5;
        let home = self.station(false);
        let work = self.station(true);
        let to_home = [(home + dx, -6.), (home + dx, -8.), (home + 27. + dx, -8.)];
        let to_job = [
            (work + dx, 6.),
            (work + dx, 8.),
            (work + 24. + dx, 8.),
            (work + 24. + dx, 21.),
        ];
        // Walker position is sampled from the same route in reverse on the way back.
        let walk = |path: &[(f32, f32)], ticks: u64, reverse: bool| {
            if let Some(mut w) = trip(path, ticks as f32 / WALK_TICKS as f32) {
                if reverse {
                    w.yaw += std::f32::consts::PI;
                }
                Location::Street(w)
            } else {
                Location::Away
            }
        };
        // The first wave boards at tick zero. Its approach belongs to the
        // previous service day; never materialize a pair straight in the car.
        if let Some(until_board) = self.approach_ticks(now) {
            return walk(
                &[(home + dx, 6.), (home + dx, 8.), (home + 27. + dx, 8.)],
                until_board,
                true,
            );
        }
        if now < start {
            return Location::Away;
        }
        if now >= end + LEG {
            return walk(&to_home, now - end - LEG, false);
        }
        if now >= start + LEG && now < end {
            if now <= start + LEG + TO_SHOP && self.service(t - now + start, false).is_none() {
                return Location::Away;
            }
            if now > end - 55 * WALK_TICKS {
                // Walk around the end of the platform to reach the westbound doors.
                return walk(
                    &[
                        (work + dx, -6.),
                        (work + dx, -8.),
                        (work + 24. + dx, -8.),
                        (work + 24. + dx, 21.),
                    ],
                    end - now,
                    true,
                );
            }
            let arriving = walk(&to_job, now - start - LEG, false);
            if matches!(arriving, Location::Away) && self.home == -1 && self.slot == 0 {
                return Location::Street(Walker {
                    x: work + 24. + dx,
                    z: 21.,
                    yaw: 0.,
                    walking: false,
                });
            }
            return arriving;
        }
        let back = now >= end;
        let at = t - now + self.board(back);
        // Only board at the start of an open dwell. Resolve both endpoints via
        // transit rather than duplicating run IDs, holds or the turnback formula.
        self.service(at, back)
            .map_or(Location::Away, Location::Carriage)
    }
    fn service(self, at: u64, back: bool) -> Option<usize> {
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
    let now = g.tick % DAY;
    const DROP: u64 = 2 * LEG + TO_SHOP;
    let delta = if now == DROP {
        let courier = Shift { home: -1, slot: 1 };
        if courier
            .service(g.tick - now + courier.board(false), false)
            .is_none()
        {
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
    population::blocks(g.tick, eye, out);
    for s in roster() {
        if eye.x < s.station(false) - 95. || eye.x > s.station(true) + 125. {
            continue;
        }
        let loc = s.location(g.tick);
        let (p, w) = match loc {
            Location::Away => continue,
            Location::Street(w) => (ground(w.x, w.z), w),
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
        if eye.dist(p) > 90. {
            continue;
        }
        if matches!(loc, Location::Street(_))
            && p.z > 15.5
            && !crate::districts::approach(out, eye, ground(s.station(true) + 24., 18.), p)
        {
            continue;
        }
        let id = 320_000 + (s.home + 9) as u32 * 2 + s.slot;
        pedestrian(
            out,
            p,
            w,
            id,
            g.tick,
            matches!(loc, Location::Street(_)) && p.z.abs() < 18.,
        );
        let now = g.tick % DAY;
        if s.slot == 1 && (s.approach_ticks(now).is_some() || now < s.board(false) + LEG + TO_SHOP)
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
                Location::Away => panic!("lost courier at {tick}"),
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
