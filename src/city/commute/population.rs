//! Station-row households, distinct from reserved rail passengers. Each wave
//! shares a timetable across seven rows. Only expand a pair into bodies at the
//! observer's row; neither expansion nor room occlusion changes occupancy.
use super::{Block, Pos, WALK_TICKS, Walker, ground, trip};
use crate::{env, places};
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

// Both split seats render on the same thread. Share only clock-derived poses,
// never a previous viewer's detail, room occlusion or open door. Each row
// retains at most one tick, including empty results; rewinds are cache misses.
type Row = [Option<Promotion>; 3];
thread_local! {
    static ROWS: [Cell<Option<(u64, Row)>>; 21] = const { [const { Cell::new(None) }; 21] };
    #[cfg(test)]
    static EXPANSIONS: Cell<usize> = const { Cell::new(0) };
}

fn promote(tick: u64, row: i32) -> Row {
    let x = row as f32 * 480.;
    wave(tick, row.rem_euclid(3)).map(|group| {
        let (progress, back) = group.street?;
        #[cfg(test)]
        EXPANSIONS.set(EXPANSIONS.get() + 1);
        // Match people::street::household::transfers on both sides of the
        // corner. A change of route owner must not change the viewer's LOD.
        let transfer =
            matches!((row, group.pair), (1, Students) | (-1, Staff)) && places::day(tick) % 7 < 5;
        let poses = [-0.55, 0.55].map(|side| {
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

fn local(tick: u64, eye: Pos, mut visit: impl FnMut(u32, Activity, Walker, Pos, bool, bool)) {
    // settlement::compile preserves a north frontage at each of these rows.
    let row = (eye.x / 480.).round() as i32;
    if !(-10..=10).contains(&row) || (eye.x - row as f32 * 480.).abs() > 116. {
        return;
    }
    let groups = ROWS.with(|rows| {
        let entry = &rows[(row + 10) as usize];
        if let Some((at, groups)) = entry.get() {
            if at == tick {
                return groups;
            }
        }
        let groups = promote(tick, row);
        entry.set(Some((tick, groups)));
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
                visit(id, group.activity, w, p, distance < detail, group.transfer);
            }
        }
    }
}

pub(super) fn blocks(tick: u64, eye: Pos, out: &mut Vec<Block>) {
    local(tick, eye, |id, activity, w, p, near, transfer| {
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
                            local(tick, view, |id, activity, w, p, near, _| {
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
                blocks(tick, eye, &mut out);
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
                local(tick, eye, |id, state, w, _, _, _| {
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
            local(tick, eye, |id, _, w, _, _, _| people.push((id, w)));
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
