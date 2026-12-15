//! Station-row households, distinct from reserved rail passengers. Each wave
//! shares a timetable across seven rows. Only expand a pair into bodies at the
//! observer's row; neither expansion nor room occlusion changes occupancy.
use super::{Block, Pos, WALK_TICKS, Walker, ground, trip};
use crate::{env, places};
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
    Sweep,
}
use Activity::*;
use Pair::*;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
struct Group {
    pair: Pair,
    activity: Activity,
    // Route progress in ticks from home, and whether facing homeward.
    street: Option<(u32, bool)>,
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
        street: None,
    };
    let outside = |activity, at, back| Group {
        pair,
        activity,
        street: Some((at, back)),
    };
    // A round trip, including the dwell, occupies [start, end). Reverse the
    // same path so neither the doorway nor the turn loses a simulation tick.
    let outing = |start, end, activity| {
        let elapsed = now - start;
        let left = end - now;
        if elapsed < COURT {
            outside(Walk, elapsed, false)
        } else if left <= COURT {
            outside(Walk, left, true)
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
            outside(activity, COURT, false)
        }
    };
    if pair == Cleaners {
        return if (1260 * MINUTE..1380 * MINUTE).contains(&now) {
            outing(1260 * MINUTE, 1380 * MINUTE, Sweep)
        } else {
            inside(Home)
        };
    }
    if weekend {
        let start = if pair == Students { 840 } else { 1080 } * MINUTE;
        let end = start + 45 * MINUTE;
        return if (start..end).contains(&now) {
            outing(start, end, Leisure)
        } else {
            inside(Home)
        };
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
            outside(Lunch, COURT, false)
        }
    } else {
        inside(destination)
    }
}

fn region(tick: u64) -> impl Iterator<Item = (i32, Group)> {
    let now = env::minutes(tick) * MINUTE + (tick % 450) as u32;
    let weekend = places::day(tick) % 7 >= 5;
    (0..3).flat_map(move |wave| {
        let local = now.saturating_sub(wave as u32 * 2 * MINUTE);
        [Students, Staff, Cleaners].map(|pair| (wave, schedule(pair, local, weekend)))
    })
}

fn local(tick: u64, eye: Pos, mut visit: impl FnMut(u32, Activity, Walker, Pos, bool)) {
    // settlement::compile preserves a north frontage at each of these rows.
    let row = (eye.x / 480.).round() as i32;
    let x = row as f32 * 480.;
    if !(-10..=10).contains(&row) || (eye.x - x).abs() > 116. {
        return;
    }
    for (wave, group) in region(tick) {
        if wave != row.rem_euclid(3) {
            continue;
        }
        let Some((progress, back)) = group.street else {
            continue;
        };
        // Match people::street::household::transfers on both sides of the
        // corner. A change of route owner must not change the viewer's LOD.
        let transfer =
            matches!((row, group.pair), (1, Students) | (-1, Staff)) && places::day(tick) % 7 < 5;
        let (range, detail) = if transfer { (60., 22.) } else { (90., 38.) };
        for (slot, id) in group.ids(row).into_iter().enumerate() {
            let side = if slot == 0 { -0.55 } else { 0.55 };
            let door = x + 24. + side;
            let lane = 10. - side;
            let path = [(door, 20.), (door, lane), (x + 8., lane)];
            let mut w = trip(&path, progress as f32 / STEP as f32).unwrap();
            if matches!(group.activity, Lunch | Leisure) {
                w.walking = false;
                // At equal progress along the bend, x offsets double.
                w.yaw = (-2. * side).atan2(side);
            } else if back {
                w.yaw += PI;
            }
            let p = ground(w.x, w.z);
            let distance = eye.dist(p);
            let height = (eye.y - p.y).abs();
            if distance <= range && (height < 12. || (transfer && height == 12.)) {
                visit(id, group.activity, w, p, distance < detail);
            }
        }
    }
}

pub(super) fn blocks(tick: u64, eye: Pos, out: &mut Vec<Block>) {
    local(tick, eye, |id, activity, w, p, near| {
        if p.z > 15.5 {
            let door = ground((p.x / 480.).round() * 480. + 24., 18.);
            if !crate::districts::approach(out, eye, door, p) {
                return;
            }
        }
        super::super::draw_person(out, p, w, id, tick, p.z < 18., near);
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
            Sweep => {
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

    #[test]
    fn split_crossings_conserve_each_tick_of_release_lunch_and_night() {
        // Swap split observers every second, including across each
        // materialization/despawn tick of the three waves.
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
                let snapshot = |split: bool| {
                    let mut bodies = BTreeMap::new();
                    for (row, &eye) in eyes.iter().enumerate() {
                        let far = Pos::new(eye.x - 120., eye.y, eye.z);
                        let mut views = [eye, far];
                        if split && (tick / 30 + row as u64) % 2 == 1 {
                            views.reverse();
                        }
                        for view in views {
                            local(tick, view, |id, activity, w, p, _| {
                                assert_eq!(view, eye);
                                let pose = [p.x, p.y, p.z, w.yaw].map(f32::to_bits);
                                assert!(bodies.insert(id, (activity, pose, w.walking)).is_none());
                            });
                        }
                    }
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
                        blocks(tick, eye, &mut out);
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
            (1024, 14, Walk),
            (1300, 42, Sweep),
            (1390, 0, Home),
        ] {
            let tick = at(minute);
            let before = census(tick);
            assert_eq!(before.0, expected);
            let mut ids = BTreeMap::new();
            for row in -10..=10 {
                let eye = ground(row as f32 * 480. + 20., 14.);
                local(tick, eye, |id, state, w, _, _| {
                    assert_eq!(state, activity);
                    assert!(ids.insert(id, w).is_none());
                });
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
    fn split_lod_replays_the_same_pair_and_default_path_serves_lunch() {
        let mut g = crate::model::Game {
            tick: at(730),
            ..Default::default()
        };
        let near = ground(17., 10.);
        let sample = |tick, eye| {
            let mut people = vec![];
            local(tick, eye, |id, _, w, _, _| people.push((id, w)));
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
