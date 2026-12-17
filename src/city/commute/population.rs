//! Station-row households, distinct from reserved rail passengers. Each wave
//! shares a timetable across seven rows. Expand only nearby walks and occupied
//! rooms; neither expansion nor room occlusion changes the roster.
mod destinations;

use super::{Block, Pos, WALK_TICKS, Walker, ground, trip};
use crate::{env, model::Game, places};
use std::cell::Cell;
use std::f32::consts::PI;

const MINUTE: u32 = 450;
const STEP: u32 = WALK_TICKS as u32;
// From the lobby to the corner where onward trips leave the local model.
const CORNER: u32 = 24 * STEP;
const COURT: u32 = 17 * STEP;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Pair {
    Students,
    Staff,
    Cleaners,
}
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Activity {
    Home,
    Class,
    Office,
    Walk,
    Lunch,
    Leisure,
    Errand,
    Carry,
    Sweep,
}
use Activity::*;
use Pair::*;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
struct Group {
    pair: Pair,
    activity: Activity,
    // Home-based outings never switch to the school/work route owner.
    outing: bool,
    // Route progress in ticks from home, and whether facing homeward.
    street: Option<(u32, bool)>,
    // Ticks from/to the corner for the two destination sessions.
    session: Option<(u32, u32)>,
    // Elapsed and remaining ticks at the court, excluding approach walks.
    dwell: Option<(u32, u32)>,
}

impl Group {
    fn ids(self, row: i32) -> [u32; 2] {
        let first = 321_000 + (row + 10) as u32 * 6 + self.pair as u32 * 2;
        [first, first + 1]
    }
}

fn schedule(pair: Pair, now: u32, weekend: bool) -> Group {
    let inside = |activity| Group {
        pair,
        activity,
        outing: false,
        street: None,
        session: None,
        dwell: None,
    };
    let outside = |activity, at, back| Group {
        pair,
        activity,
        outing: false,
        street: Some((at, back)),
        session: None,
        dwell: None,
    };
    let court = |activity, elapsed, left, walk| Group {
        dwell: Some((elapsed - walk, left - walk)),
        ..outside(activity, COURT, false)
    };
    // A round trip, including the dwell, occupies [start, end). Reverse the
    // same path so neither the doorway nor the turn loses a simulation tick.
    let outing = |start, end, activity| {
        let elapsed = now - start;
        let left = end - now;
        if elapsed < COURT {
            outside(Walk, elapsed, false)
        } else if left <= COURT {
            let returning = if activity == Errand { Carry } else { Walk };
            outside(returning, left, true)
        } else if activity == Sweep {
            // Out and back over six metres; truncate to whole passes so the
            // crew is at the court again when it's time to head home.
            let pass = 6 * STEP;
            let phase = (elapsed - COURT) % (2 * pass);
            if phase + left - COURT < 2 * pass {
                outside(Sweep, COURT, true)
            } else {
                outside(Sweep, COURT + phase.min(2 * pass - phase), phase >= pass)
            }
        } else {
            court(activity, elapsed, left, COURT)
        }
    };
    // Home-based trips never use the corner. Reserve the two court places
    // separately from lunch, one pair at a time.
    let (start, end, activity) = match (pair, weekend) {
        (Cleaners, _) => (1260, 1380, Sweep),
        (Students, true) => (840, 885, Leisure),
        (Staff, true) => (1080, 1125, Leisure),
        (Students, false) => (960, 990, Leisure),
        (Staff, false) => (1080, 1100, Errand),
    };
    let (start, end) = (start * MINUTE, end * MINUTE);
    if (start..end).contains(&now) {
        return Group {
            outing: true,
            ..outing(start, end, activity)
        };
    }
    if weekend || pair == Cleaners {
        return inside(Home);
    }
    let (depart, lunch, release, destination) = match pair {
        Students => (465, 690, 900, Class),
        Staff => (510, 720, 1020, Office),
        Cleaners => unreachable!(),
    };
    let start = depart * MINUTE;
    let finish = release * MINUTE;
    if now < start || now >= finish + CORNER {
        inside(Home)
    } else if now < start + CORNER {
        outside(Walk, now - start, false)
    } else if now >= finish {
        outside(Walk, CORNER - (now - finish), true)
    } else if (lunch * MINUTE..(lunch + 25) * MINUTE).contains(&now) {
        let elapsed = now - lunch * MINUTE;
        let left = 25 * MINUTE - elapsed;
        if elapsed < CORNER - COURT {
            outside(Walk, CORNER - elapsed, true)
        } else if left <= CORNER - COURT {
            outside(Walk, CORNER - left, false)
        } else {
            court(Lunch, elapsed, left, CORNER - COURT)
        }
    } else {
        let (from, to) = if now < lunch * MINUTE {
            (start + CORNER, lunch * MINUTE)
        } else {
            ((lunch + 25) * MINUTE, finish)
        };
        Group {
            session: Some((now - from, to - now)),
            ..inside(destination)
        }
    }
}

fn wave(tick: u64, index: i32) -> [Group; 3] {
    let now = env::minutes(tick) * MINUTE + (tick % u64::from(MINUTE)) as u32;
    let local = now.saturating_sub(index as u32 * 2 * MINUTE);
    let weekend = places::day(tick) % 7 >= 5;
    [Students, Staff, Cleaners].map(|pair| schedule(pair, local, weekend))
}

#[cfg(test)]
fn region(tick: u64) -> impl Iterator<Item = (i32, Group)> {
    (0..3).flat_map(move |i| wave(tick, i).map(|group| (i, group)))
}

#[derive(Clone, Copy)]
struct Promotion {
    ids: [u32; 2],
    activity: Activity,
    transfer: bool,
    poses: [(Walker, Pos); 2],
}

// Walk back from the exposed court to the two lobby places. The roster
// never schedules overlapping lunches or outings at the same door. Limit
// the excursion by time to BOTH handoffs so even a late alarm cannot snap
// someone from the lobby to a corner transfer. No viewer-owned history.
const RETREAT: u32 = COURT - STEP;
fn retreat(tick: u64, x: f32, cut: u32, elapsed: u32, left: u32) -> (u32, bool, bool) {
    let span = u64::from(RETREAT);
    let edge = tick / span * span;
    let wet = |t| env::rain_at(t, x + 17., 10.);
    let before = wet(edge.saturating_sub(span));
    let after = wet(edge);
    let offset = (tick - edge) as u32;
    let amount = |phase: u32, remaining: i32, since: u32, until: u32| {
        let rain = match (before, after) {
            (false, false) => 0,
            (true, true) => RETREAT,
            (false, true) => phase,
            (true, false) => RETREAT - phase,
        };
        // The warning and cleanup are part of the same 630 tick receipt.
        let diversion = remaining.min(630 - remaining).max(0) as u32;
        rain.max(diversion).min(since).min(until)
    };
    let now = amount(offset, cut as i32, elapsed, left);
    let next = amount(offset + 1, cut as i32 - 1, elapsed + 1, left - 1);
    (COURT - now, next > now, next != now)
}

// Read the public decimetre receipt emitted by life::response::incident.
// Unlike the bus's yes/no test, the retreat needs the remaining clock as
// well as the cut's position. Never combine cuts on different decks.
fn court_cut(g: &Game, row: i32) -> u32 {
    let x = row as f32 * 480. + 17.;
    crate::buses::regional_closures(g)
        .filter_map(|(p, left)| {
            if (p.x - x).abs() >= 8. {
                return None;
            }
            let court = ground(x, 10.);
            (p.dist(court) < 8. && (p.y - court.y).abs() < 1.8).then_some(left)
        })
        .max_by_key(|&left| left.min(630 - left))
        .unwrap_or(0) as u32
}

// Share poses, never viewer detail or open leaves. Rewinds and a different
// closure snapshot at the very same tick must both miss the cache.
type Row = [Option<Promotion>; 3];
type Cached = Option<(u64, u32, Row)>;
thread_local! {
    static ROWS: [Cell<Cached>; 21] = const { [const { Cell::new(None) }; 21] };
    #[cfg(test)]
    static EXPANSIONS: Cell<usize> = const { Cell::new(0) };
}

// Sweepers can be six metres beyond the court. Move a limit along the
// same path at walking speed; intersecting it with the regular pass keeps
// the return continuous even if the shower ends mid-pass.
fn sweep(tick: u64, x: f32, progress: u32, back: bool) -> (u32, bool, bool) {
    const END: u32 = COURT + 6 * STEP;
    const SPAN: u64 = (END - STEP) as u64;
    let edge = tick / SPAN * SPAN;
    let wet = |t| env::rain_at(t, x + 17., 10.);
    let phase = (tick - edge) as u32;
    let (limit, inward, moving) = match (wet(edge.saturating_sub(SPAN)), wet(edge)) {
        (false, false) => return (progress, back, true),
        (true, true) => (STEP, false, false),
        (false, true) => (END - phase, true, true),
        (true, false) => (STEP + phase, false, true),
    };
    if progress < limit {
        (progress, back, true)
    } else {
        (limit, inward, moving)
    }
}

fn promote(tick: u64, row: i32, cut: u32) -> Row {
    let x = row as f32 * 480.;
    wave(tick, row.rem_euclid(3)).map(|group| {
        let (progress, back) = group.street?;
        let (progress, back, moving) = match group.dwell {
            Some((elapsed, left)) => retreat(tick, x, cut, elapsed, left),
            None if group.pair == Cleaners => sweep(tick, x, progress, back),
            None => (progress, back, true),
        };
        #[cfg(test)]
        EXPANSIONS.set(EXPANSIONS.get() + 1);
        // Match people::street::household::transfers on both sides of the
        // corner. A change of route owner must not change the viewer's LOD.
        let transfer = !group.outing && destinations::household(row, group.pair);
        let poses = [-0.55, 0.55].map(|side| {
            let door = x + 24. + side;
            let lane = 10. - side;
            let path = [(door, 20.), (door, lane), (x + 8., lane)];
            let mut w = trip(&path, progress as f32 / STEP as f32).unwrap();
            if !moving {
                w.walking = false;
                // At equal progress along the bend, x offsets double.
                w.yaw = if progress < 9 * STEP {
                    -side.signum() * PI / 2.
                } else {
                    (-2. * side).atan2(side)
                };
            } else if back {
                w.yaw += PI;
            }
            (w, ground(w.x, w.z))
        });
        Some(Promotion {
            ids: group.ids(row),
            activity: group.activity,
            transfer,
            poses,
        })
    })
}

fn local(g: &Game, eye: Pos, mut visit: impl FnMut(u32, Activity, Walker, Pos, bool, bool)) {
    // settlement::compile preserves a north frontage at each of these rows.
    let row = (eye.x / 480.).round() as i32;
    if !(-10..=10).contains(&row) || (eye.x - row as f32 * 480.).abs() > 116. {
        return;
    }
    let tick = g.tick;
    let cut = if g.changes.is_empty() {
        0
    } else {
        court_cut(g, row)
    };
    let groups = ROWS.with(|rows| {
        let entry = &rows[(row + 10) as usize];
        if let Some((at, closure, groups)) = entry.get()
            && at == tick
            && closure == cut
        {
            return groups;
        }
        let groups = promote(tick, row, cut);
        entry.set(Some((tick, cut, groups)));
        groups
    });
    for group in groups.into_iter().flatten() {
        let (range, detail) = if group.transfer {
            (60., 22.)
        } else {
            (90., 38.)
        };
        for (id, (w, p)) in group.ids.into_iter().zip(group.poses) {
            let distance = eye.dist(p);
            let height = (eye.y - p.y).abs();
            if distance <= range && (height < 12. || (group.transfer && height == 12.)) {
                // The same tick may be rendered with different fleet snapshots.
                // React after reading the cached timetable, not inside it.
                let mut w = w;
                if p.z < 18.
                    && let Some(yaw) = crate::districts::look(g, p)
                {
                    w.yaw = yaw;
                }
                visit(id, group.activity, w, p, distance < detail, group.transfer);
            }
        }
    }
}

pub(super) fn blocks(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    let tick = g.tick;
    destinations::blocks(tick, eye, out);
    local(g, eye, |id, activity, w, p, near, transfer| {
        if p.z > 15.5 {
            let door = ground((p.x / 480.).round() * 480. + 24., 18.);
            if !crate::districts::approach(out, eye, door, p) {
                return;
            }
        }
        // The onward household route uses shelter diversion, not an umbrella.
        // Keep its walkers dressed consistently across all four corner switches.
        let umbrella = p.z < 18. && !transfer;
        super::super::draw_person(out, p, w, id, tick, umbrella, near);
        if !near {
            return;
        }
        match activity {
            Lunch => out.push(Block::part(
                p,
                Pos::new(0., 1., 0.35),
                Pos::new(0.34, 0.12, 0.22),
                0xf5b852,
                w.yaw,
                0.,
                0.,
            )),
            Carry => out.push(Block::part(
                p,
                Pos::new(0.33, 0.62, 0.1),
                Pos::new(0.22, 0.38, 0.3),
                0xc69963,
                w.yaw,
                0.,
                0.,
            )),
            Sweep if p.z < 18. => {
                let swing = (tick % 60) as f32 * PI / 30.;
                let yaw = w.yaw + swing.sin() * 0.5;
                out.push(Block::part(
                    p,
                    Pos::new(0.29, 0.69, 0.4),
                    Pos::new(0.05, 1.32, 0.05),
                    0xbc8249,
                    yaw,
                    0.,
                    0.,
                ));
                out.push(Block::part(
                    p,
                    Pos::new(0.29, 0.065, 0.4),
                    Pos::new(0.39, 0.13, 0.14),
                    0xe9ba5b,
                    yaw,
                    0.,
                    0.,
                ));
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, hash_map::DefaultHasher};
    use std::hash::{Hash, Hasher};

    fn at(minute: u64) -> u64 {
        (minute - 350) * 450
    }

    fn census(tick: u64) -> (usize, u64) {
        let mut hash = DefaultHasher::new();
        let mut ledger = BTreeMap::new();
        for (wave, group) in region(tick) {
            for row in -10_i32..=10 {
                if row.rem_euclid(3) == wave {
                    for id in group.ids(row) {
                        assert!(ledger.insert(id, group).is_none());
                    }
                }
            }
        }
        assert!(ledger.keys().copied().eq(321_000..321_126));
        ledger.hash(&mut hash);
        let street = ledger.values().filter(|g| g.street.is_some()).count();
        (street, hash.finish())
    }

    fn lunch_pair(g: &Game) -> [(u32, Pos); 2] {
        let mut seen = vec![];
        local(g, ground(20., 14.), |id, activity, _, p, _, _| {
            assert_eq!(activity, Lunch);
            seen.push((id, p));
        });
        seen.try_into().unwrap()
    }

    #[test]
    fn cleaners_shelter_and_rejoin_the_same_pass_without_jumps() {
        let mut previous = None;
        let mut indoors = false;
        let mut resumed = false;
        for t in at(1260)..at(1380) {
            let group = promote(t, 0, 0)[2].unwrap();
            let (w, p) = group.poses[0];
            if let Some(q) = previous {
                assert!(p.dist(q) < 0.047);
            }
            previous = Some(p);
            indoors |= !w.walking && p.z >= 19. && env::rain_at(t, 17., 10.);
            resumed |= indoors && p.z < 11. && group.activity == Sweep;
        }
        assert!(resumed);
    }

    #[test]
    fn court_alarm_replays_in_both_views_and_expires_without_stale_poses() {
        let mut g = Game {
            tick: at(700),
            ..Default::default()
        };
        let original = lunch_pair(&g);
        let key = "service/street/closure/170/0/40";
        let mut previous = original;
        for left in (0..=630).rev() {
            g.changes.insert(key.into(), left);
            let pair = lunch_pair(&g);
            for ((id, p), (last, q)) in pair.into_iter().zip(previous) {
                assert_eq!(id, last);
                assert!(p.dist(q) < 0.047);
            }
            if left == 315 {
                assert!(pair.iter().all(|(_, p)| p.z > 17.));
                // Render the actual city callback, not just the schedule.
                for x in [20., 70., 20.] {
                    let mut out = vec![];
                    super::super::blocks(&g, ground(x, 14.), &mut out);
                    assert_eq!(
                        out.iter().filter(|b| b.color == 0xf5b852).count(),
                        if x == 20. { 2 } else { 0 }
                    );
                }
                let mut alternate = g.clone();
                alternate.changes.clear();
                for invalid in [
                    "service/street/closure/170/80/40",
                    "service/street/closure/4970/0/40",
                    "service/street/closure/170/0/40/bad",
                ] {
                    alternate.changes.insert(invalid.into(), left);
                }
                assert_eq!(lunch_pair(&alternate), original);
                assert_eq!(lunch_pair(&g), pair);
            }
            previous = pair;
            g.tick += 1;
        }
        assert_eq!(previous, original);
    }

    #[test]
    fn shower_moves_two_staff_inside_and_back_before_release() {
        let mut g = Game {
            tick: at(730),
            ..Default::default()
        };
        let original = lunch_pair(&g);
        let mut previous = original;
        let mut sheltered = false;
        while g.tick < at(744) {
            let pair = lunch_pair(&g);
            for ((id, p), (last, q)) in pair.into_iter().zip(previous) {
                assert_eq!(id, last);
                assert!(p.dist(q) < 0.047);
            }
            if env::rain_at(g.tick, 17., 10.) && pair.iter().all(|(_, p)| p.z >= 19.) {
                assert!(pair[0].1.dist(pair[1].1) > 1.);
                assert!(pair.iter().all(|(_, p)| crate::world::inside(*p)));
                sheltered = true;
            }
            previous = pair;
            g.tick += 1;
        }
        assert!(sheltered);
        assert_eq!(previous, original);
    }

    #[test]
    fn local_outings_keep_the_pair_through_showers_and_both_door_crossings() {
        // Use the two rows that normally hand these IDs to the onward route.
        // Each interval includes a shower and enough time to return to court.
        for (day, row, pair, from, to, stop, homeward) in [
            (0, 1, Students, 962, 992, Leisure, Walk),
            (2, -1, Staff, 1084, 1104, Errand, Carry),
            (5, 1, Students, 842, 887, Leisure, Walk),
            (6, -1, Staff, 1084, 1129, Leisure, Walk),
        ] {
            let start = day * super::super::DAY + at(from);
            let end = day * super::super::DAY + at(to);
            let walk = u64::from(COURT);
            let x = row as f32 * 480.;
            let door = [-0.55, 0.55].map(|side| ground(x + 24. + side, 20.));
            let ids = schedule(pair, 0, false).ids(row);
            let mut previous = door;
            let mut sheltered = false;
            let mut resumed = false;
            for tick in [start - 1, end] {
                assert!(promote(tick, row, 0).iter().all(Option::is_none));
            }
            for tick in start..end {
                let mut groups = promote(tick, row, 0).into_iter().flatten();
                let group = groups.next().unwrap();
                assert!(groups.next().is_none());
                assert!(!group.transfer);
                assert_eq!(group.ids, ids);
                let expected = if tick < start + walk {
                    Walk
                } else if tick >= end - walk {
                    homeward
                } else {
                    stop
                };
                assert_eq!(group.activity, expected);
                let current = group.poses.map(|(_, p)| p);
                for (p, q) in current.into_iter().zip(previous) {
                    assert!(p.dist(q) < 0.047, "row {row} tick {tick}");
                }
                if expected == stop {
                    sheltered |=
                        env::rain_at(tick, x + 17., 10.) && current.iter().all(|p| p.z >= 19.);
                    resumed |= sheltered && current.iter().all(|p| p.z < 11.);
                }
                previous = current;
            }
            assert!(resumed);
            for (p, q) in previous.into_iter().zip(door) {
                assert!(p.dist(q) < 0.047);
            }
        }
    }

    #[test]
    fn weekend_outing_clears_during_an_active_alarm_without_extra_guests() {
        let mut g = Game::default();
        let end = 5 * super::super::DAY + at(885);
        let eye = ground(20., 14.);
        let mut last: Option<[Pos; 2]> = None;
        for dt in (0..=629).rev() {
            g.tick = end - dt;
            g.changes
                .insert("service/street/closure/170/0/40".into(), dt as i32 + 1);
            let mut pair = vec![];
            local(&g, eye, |id, activity, _, p, _, _| {
                assert_eq!(id, 321_060 + pair.len() as u32);
                assert!(matches!(activity, Leisure | Walk));
                pair.push(p);
            });
            if dt == 0 {
                assert!(pair.is_empty());
                assert!(last.unwrap().iter().all(|p| p.z > 19.9));
            } else {
                let current: [Pos; 2] = pair.try_into().unwrap();
                if let Some(prev) = last {
                    for (p, q) in current.into_iter().zip(prev) {
                        assert!(p.dist(q) < 0.047);
                    }
                }
                last = Some(current);
            }
        }
    }

    #[test]
    fn split_crossings_conserve_each_tick_of_release_lunch_and_night() {
        // Compare cold single-seat promotion to two overlapping seats and a
        // culled observer, reversing who requests detail first every second.
        let eyes = (-10..=10)
            .map(|row| ground(row as f32 * 480. + 20., 14.))
            .collect::<Vec<_>>();
        let mut seen = [false; 126];
        for (day, minute) in [(0, 465), (0, 690), (0, 1020), (0, 1260), (5, 840)] {
            let start = day * super::super::DAY + at(minute);
            for tick in start - 30..=start + 4 * 450 + u64::from(CORNER) + 30 {
                let mut expected = BTreeMap::new();
                for (wave, group) in region(tick) {
                    if group.street.is_some() {
                        for row in -10_i32..=10 {
                            if row.rem_euclid(3) == wave {
                                for id in group.ids(row) {
                                    assert!(expected.insert(id, group.activity).is_none());
                                }
                            }
                        }
                    }
                }
                let g = Game {
                    tick,
                    ..Default::default()
                };
                let snapshot = |split: bool| {
                    ROWS.with(|rows| rows.iter().for_each(|entry| entry.set(None)));
                    EXPANSIONS.set(0);
                    let mut bodies = BTreeMap::new();
                    let mut visits = 0;
                    for (row, &eye) in eyes.iter().enumerate() {
                        let medium = Pos::new(eye.x, eye.y, eye.z - 46.);
                        let far = Pos::new(eye.x, eye.y, eye.z - 100.);
                        let mut views = [eye, medium, far];
                        if split && (tick / 30 + row as u64) % 2 == 1 {
                            views.reverse();
                        }
                        for &view in &views[..if split { 3 } else { 1 }] {
                            local(&g, view, |id, activity, w, p, near, _| {
                                assert_ne!(view, far);
                                assert_eq!(near, view == eye);
                                visits += 1;
                                let pose = [p.x, p.y, p.z, w.yaw].map(f32::to_bits);
                                let state = (activity, pose, w.walking);
                                assert_eq!(*bodies.entry(id).or_insert(state), state);
                            });
                        }
                    }
                    assert_eq!(visits, expected.len() * if split { 2 } else { 1 });
                    assert_eq!(EXPANSIONS.get() * 2, expected.len());
                    let mut hash = DefaultHasher::new();
                    tick.hash(&mut hash);
                    bodies.hash(&mut hash);
                    (bodies, hash.finish())
                };
                let reference = snapshot(false);
                assert_eq!(snapshot(true), reference, "split at {tick}");
                assert_eq!(reference.0.len(), expected.len());
                for (&id, &(activity, _, _)) in &reference.0 {
                    assert_eq!(expected[&id], activity);
                    seen[(id - 321_000) as usize] = true;
                }
            }
        }
        assert!(seen.into_iter().all(|v| v));
    }

    #[test]
    fn transfer_home_leaves_open_once_in_both_directions() {
        use crate::model::{Game, Player, Shape};

        for (x, leave, finish) in [(504., at(467), at(902)), (-456., at(514), at(1024))] {
            let eye = ground(x, 13.);
            let mut g = Game {
                players: vec![Player {
                    pos: eye,
                    ..Default::default()
                }],
                ..Default::default()
            };
            let home = finish + u64::from(CORNER);
            for (tick, crossing) in [
                (leave - 1, false),
                (leave + 2 * WALK_TICKS, true),
                (home - 2 * WALK_TICKS, true),
                (home, false),
            ] {
                g.tick = tick;
                let mut out = Vec::new();
                crate::world::blocks(&g, 0, &mut out);
                let leaf = |b: &Block| {
                    b.color == 0x405064
                        && b.size == Pos::new(3., 2.7, 0.1)
                        && b.pos.dist(ground(x, 18.)) < 0.01
                };
                let index = out.iter().position(leaf).expect("closed home leaf");
                let first = out.len();
                super::super::blocks(&g, eye, &mut out);
                assert_eq!(out[index].pos.x, if crossing { x + 3. } else { x });
                let roots = out[first..]
                    .iter()
                    .filter(|b| b.shape == Shape::Trousers && b.pos.dist(ground(x, 18.)) < 0.6);
                assert_eq!(roots.count(), if crossing { 2 } else { 0 });
            }
        }
    }

    #[test]
    fn rainy_corner_keeps_the_same_gear_across_route_owners() {
        use crate::model::{Game, Player, Shape};

        let mut g = Game {
            players: vec![Player::default()],
            ..Default::default()
        };
        let canopy = Pos::new(1.12, 0.13, 1.12);
        for (x, boundary, wet, umbrellas) in [
            (490., at(467) + u64::from(CORNER), true, 0),
            (490., at(692), false, 0),
            // The ordinary student pair still carries rain gear on the apron.
            (10., at(465) + u64::from(CORNER) - 2, true, 2),
        ] {
            let eye = ground(x, 10.);
            g.players[0].pos = eye;
            for tick in [boundary - 1, boundary] {
                assert_eq!(env::rain_at(tick, x, 10.), wet);
                g.tick = tick;
                let mut out = Vec::new();
                crate::people::blocks(&g, 0, &mut out);
                blocks(&g, eye, &mut out);
                out.retain(|b| b.pos.dist(eye) < 2.);
                assert_eq!(out.iter().filter(|b| b.shape == Shape::Trousers).count(), 2);
                assert_eq!(out.iter().filter(|b| b.size == canopy).count(), umbrellas);
            }
        }
    }

    #[test]
    fn corner_handoffs_keep_both_residents_across_detail_and_visibility_edges() {
        use crate::model::{Game, Player, Shape};

        let mut g = Game {
            players: vec![Player::default()],
            ..Default::default()
        };
        // Absolute weekday minutes, including each station's wave offset.
        for (x, times) in [(490., [467, 692, 717, 902]), (-470., [514, 724, 749, 1024])] {
            let corner = ground(x, 10.);
            let [start, lunch, resume, finish] = times.map(at);
            for boundary in [start + u64::from(CORNER), lunch, resume, finish] {
                let mut previous: Option<Vec<(Pos, u32, Pos)>> = None;
                for tick in boundary - 3..=boundary + 3 {
                    g.tick = tick;
                    let before = census(tick);
                    let mut reference = None;
                    for distance in [18., 26., 58., 63., 58., 26., 18.] {
                        let eye = Pos::new(x, corner.y, corner.z - distance);
                        g.players[0].pos = eye;
                        let mut out = Vec::new();
                        crate::people::blocks(&g, 0, &mut out);
                        blocks(&g, eye, &mut out);
                        // Trousers are centred on the root at both detail levels.
                        out.retain(|b| b.pos.dist(corner) < 2.);
                        let roots: Vec<_> = out
                            .iter()
                            .filter(|b| b.shape == Shape::Trousers)
                            .map(|b| (b.pos, b.color, b.size))
                            .collect();
                        let soles = out
                            .iter()
                            .filter(|b| b.shape == Shape::Sole && b.color == 0xd9d3bf)
                            .count();
                        assert_eq!(soles, if distance < 22. { 4 } else { 0 });
                        if distance > 60. {
                            assert!(roots.is_empty());
                            continue;
                        }
                        assert_eq!(roots.len(), 2, "{x} at {tick}, eye {distance}");
                        assert_eq!(reference.get_or_insert_with(|| roots.clone()), &roots);
                    }
                    let current = reference.unwrap();
                    if let Some(last) = previous {
                        for ((p, color, size), &(q, next_color, next_size)) in
                            last.into_iter().zip(&current)
                        {
                            assert!(q.dist(p) < 0.047);
                            assert_eq!((color, size), (next_color, next_size));
                        }
                    }
                    previous = Some(current);
                    assert_eq!(census(tick), before);
                }
            }
        }
    }

    #[test]
    fn regional_counts_match_unique_local_ids_through_release_and_night() {
        for (minute, expected, activity) in [
            (465, 14, Walk),
            (540, 0, Home),
            (700, 42, Lunch),
            (730, 42, Lunch),
            (902, 14, Walk),
            (970, 42, Leisure),
            (1000, 0, Home),
            (1024, 14, Walk),
            (1090, 42, Errand),
            (1110, 0, Home),
            (1300, 42, Sweep),
            (1390, 0, Home),
        ] {
            let tick = at(minute);
            let before = census(tick);
            assert_eq!(before.0, expected);
            let mut ids = BTreeMap::new();
            for row in -10..=10 {
                let eye = ground(row as f32 * 480. + 20., 14.);
                local(
                    &Game {
                        tick,
                        ..Default::default()
                    },
                    eye,
                    |id, state, w, _, _, _| {
                        assert_eq!(state, activity);
                        assert!(ids.insert(id, w).is_none());
                    },
                );
            }
            assert_eq!(ids.len(), expected);
            assert_eq!(census(tick), before);
        }
        let saturday = 5 * super::super::DAY;
        assert_eq!(census(saturday + at(465)).0, 0);
        assert_eq!(census(saturday + at(850)).0, 42);
        assert_eq!(census(at(850)).0, 0);
    }

    #[test]
    fn overlapping_views_share_promotions_not_doors_detail_or_stale_ticks() {
        use crate::model::{Game, Shape};

        let mut g = Game::default();
        let mut out = Vec::new();
        let mut sample = |tick, eye| {
            g.tick = tick;
            out.clear();
            super::super::blocks(&g, eye, &mut out);
            let roots = out
                .iter()
                // The bakery clerk stays at z=21 behind the lobby.
                .filter(|b| {
                    b.shape == Shape::Trousers && (8.0..26.).contains(&b.pos.x) && b.pos.z <= 20.
                })
                .map(|b| (b.pos, b.color, b.size))
                .collect::<Vec<_>>();
            let meals = out.iter().filter(|b| b.color == 0xf5b852).count();
            (roots, meals)
        };
        let near = ground(20., 14.);
        let medium = ground(70., 10.);
        let far = ground(115., 10.);
        let leave = at(465);
        let lunch = at(700);
        ROWS.with(|rows| rows[10].set(None));
        EXPANSIONS.set(0);
        // Sealed proxy hides the lobby, not the pair in the other view.
        assert!(sample(leave, medium).0.is_empty());
        assert_eq!(sample(leave, near).0.len(), 2);
        assert_eq!(EXPANSIONS.get(), 1);
        let (roots, meals) = sample(lunch, medium);
        assert_eq!((roots.len(), meals), (2, 0));
        for _ in 0..25 {
            for eye in [near, medium, far, medium] {
                let (visible, meals) = sample(lunch, eye);
                if eye == far {
                    assert!(visible.is_empty());
                } else {
                    assert_eq!(visible, roots);
                }
                assert_eq!(meals, if eye == near { 2 } else { 0 });
            }
        }
        assert_eq!(EXPANSIONS.get(), 2);
        // A loaded weekend at the same minute must not replay weekday lunch.
        assert!(sample(lunch + 5 * super::super::DAY, near).0.is_empty());
        assert_eq!(sample(lunch, near), (roots, 2));
        assert_eq!(EXPANSIONS.get(), 3);
    }

    #[test]
    fn split_lod_replays_the_same_pair_and_default_path_serves_lunch() {
        let mut g = crate::model::Game {
            tick: at(730),
            ..Default::default()
        };
        let near = ground(17., 10.);
        let sample = |tick, eye| {
            let mut people = vec![];
            local(
                &Game {
                    tick,
                    ..Default::default()
                },
                eye,
                |id, _, w, _, _, _| people.push((id, w)),
            );
            people
        };
        let pair = sample(g.tick, near);
        assert_eq!(pair.len(), 2);
        let before = census(g.tick);
        for _ in 0..3 {
            for (x, meals) in [(17., 2), (70., 0), (110., 0), (17., 2)] {
                let eye = ground(x, 10.);
                let mut out = vec![];
                super::super::blocks(&g, eye, &mut out);
                assert_eq!(out.iter().filter(|b| b.color == 0xf5b852).count(), meals);
                if x < 100. {
                    assert_eq!(sample(g.tick, eye), pair);
                } else {
                    assert!(sample(g.tick, eye).is_empty());
                }
            }
            assert_eq!(census(g.tick), before);
        }
        g.tick = at(1020);
        let release = sample(g.tick, near);
        assert_eq!(release.len(), 2);
        for i in 0..2 {
            assert_eq!(release[i].0, pair[i].0);
            assert!(release[i].1.walking && !pair[i].1.walking);
        }
        assert!(sample(g.tick + u64::from(CORNER), near).is_empty());
    }
}
