//! The same small roster is used at all camera distances. Each record is a
//! rail arrival (absolute slot), then a vehicle id, then a walk home. No pose
//! writes to the save and no reroll when a viewport appears.
use super::*;
use crate::transit::{LEG as RAIL, TRAIN_COUNT, ridge_event};

const PREFIX: &str = "service/bus/rail/";
const WALK: i32 = -1;
const WAIT: i32 = -2;
const WALK_HOME: i32 = -3;
// Lower negative values encode the trip age at which the rider got off.
const ALIGHT: i32 = -4;
const APPROACH: u64 = 1350;

fn roster(g: &Game) -> impl Iterator<Item = (u64, i32)> + '_ {
    g.changes
        .range(PREFIX.to_owned()..)
        .take_while(|(k, _)| k.starts_with(PREFIX))
        .filter_map(|(k, &state)| Some((k[PREFIX.len()..].parse().ok()?, state)))
}
pub(super) fn count(g: &Game, id: usize) -> usize {
    roster(g).filter(|&(_, s)| s == id as i32).count()
}
// Public roster slots let an observer draw the same starting seats without
// access to another player's private ticket. Old saves lack slot records.
fn slot(start: u64) -> String {
    format!("service/bus/slot/{start}")
}
pub(super) fn occupied(g: &Game, id: usize, n: usize) -> bool {
    roster(g).any(|(start, s)| s == id as i32 && g.changes.get(&slot(start)) == Some(&(n as i32)))
}
fn record(g: &mut Game, start: u64, state: i32) {
    g.changes.insert(format!("{PREFIX}{start}"), state);
}
fn walk_time(r: &Route) -> u64 {
    (r.distance(0) * 30. / 1.65) as u64
}
// Jade eastbound on foot, across to the gap between the Station Row
// frontages, then turn into Gallery tenement's centre door at (-56, 18).
// Both arrival modes use the same clock and finish two metres indoors.
const HOME: u64 = 2880;
const ENTRY: u64 = HOME - 120;
fn walk_start(r: &Route, start: u64) -> u64 {
    let walk = walk_time(r);
    APPROACH
        + if r.arrivals(0, start + APPROACH)[0] > walk {
            0
        } else {
            walk
        }
}

fn home(r: &Route, elapsed: u64) -> (Pos, f32, bool) {
    let start = r.stops[1].p;
    // The centre of the gap at x=-80 is blocked near z=66. Use its east edge.
    let crossing = -75.;
    let east = std::f32::consts::FRAC_PI_2;
    let (x, z, yaw) = if elapsed < 1000 {
        let u = elapsed as f32 / 1000.;
        (start.x + (crossing - start.x) * u, start.z, east)
    } else if elapsed < 2320 {
        let u = (elapsed - 1000) as f32 / 1320.;
        (
            crossing,
            start.z + (14. - start.z) * u,
            std::f32::consts::PI,
        )
    } else if elapsed < ENTRY {
        let u = (elapsed - 2320) as f32 / (ENTRY - 2320) as f32;
        (crossing + (-56. - crossing) * u, 14., east)
    } else {
        (-56., 14. + (elapsed.min(HOME) - ENTRY) as f32 / 20., 0.)
    };
    (Pos::new(x, 0., z), yaw, elapsed < HOME)
}

// Age, not viewport or current service availability, determines the
// handoff at Lantern. Reopening a save cannot restart the final walk.
fn lantern_age(r: &Route, start: u64, state: i32) -> u64 {
    if state == WALK_HOME {
        walk_start(r, start) + walk_time(r)
    } else {
        (ALIGHT - state) as u64
    }
}

pub(super) fn step(g: &mut Game) {
    let t = g.tick;
    if t >= RAIL
        && t.is_multiple_of(RAIL)
        && (0..TRAIN_COUNT).any(|id| {
            ridge_event(t - RAIL, id).is_some_and(|(_, _, to, arrival)| to == 0. && arrival == t)
        })
    {
        record(g, t, WALK);
    }
    let mut events: Vec<_> = roster(g).collect();
    if events.is_empty() {
        return;
    }
    let r = &ROUTES[0];
    events.sort_unstable();
    for (start, state) in events {
        let age = t.saturating_sub(start);
        let wait = age.saturating_sub(APPROACH);
        match state {
            WALK if age >= APPROACH => {
                record(
                    g,
                    start,
                    if r.arrivals(0, t)[0] > walk_time(r) {
                        WALK_HOME
                    } else {
                        WAIT
                    },
                );
            }
            WAIT if wait >= walk_time(r) => record(g, start, WALK_HOME),
            WAIT => {
                if let Some((id, _)) = r.doors(0, t)
                    && !closed(g, r.stops[0].p)
                    && load(g, id) < CAPACITY
                    && !(0..g.players.len()).any(|i| waiting(g, i, r, 0) && queue_age(g, i) >= wait)
                {
                    let seat = (0..CAPACITY).rev().find(|&n| {
                        !occupied(g, id, n)
                            && !(0..g.players.len()).any(|i| {
                                g.changes.get(&key(i)) == Some(&(id as i32))
                                    && read(g, i, "seat") == n as i32
                            })
                    });
                    if let Some(n) = seat {
                        g.changes.insert(slot(start), n as i32);
                        record(g, start, id as i32);
                    }
                }
            }
            id if id >= 0 => {
                if r.call(id as usize, t).is_none_or(|c| c.k != 0) {
                    // Store elapsed time to alighting, not the latest arrival
                    // at this platform (which would send walkers back to it).
                    g.changes.remove(&slot(start));
                    record(g, start, ALIGHT - age as i32);
                }
            }
            n if n <= WALK_HOME && age >= lantern_age(r, start, n) + HOME + 20 => {
                g.changes.remove(&format!("{PREFIX}{start}"));
            }
            _ => {}
        }
    }
}

pub(super) fn draw(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    let r = &ROUTES[0];
    let s = &r.stops[0];
    let mut queue = 0;
    let mut entries: Vec<_> = roster(g).collect();
    entries.sort_unstable();
    for (start, state) in entries {
        let age = g.tick.saturating_sub(start);
        let id = 32000 + (start / RAIL % 10000) as u32;
        let (mut p, yaw, moving) = match state {
            WALK => {
                let u = (age as f32 / APPROACH as f32).min(1.);
                // Salt Exchange east sidewalk, then the Jade curb.
                // End the approach at the actual flag even if the survey
                // shifted the boarding point to clear a foundation.
                let along = u * (s.p.z - 6. + s.p.x);
                let z = (6. + (along - 7.6).max(0.)).min(s.p.z);
                let x = along.min(7.6) + (along - 7.6 - (s.p.z - 6.)).max(0.);
                (
                    Pos::new(x, 0., z),
                    if along >= 7.6 && z < s.p.z { 0. } else { 1.57 },
                    true,
                )
            }
            WAIT => {
                queue += 1;
                (
                    offset(s.p, s.yaw, 0., -0.72 * queue as f32),
                    s.yaw - 1.57,
                    false,
                )
            }
            n if n <= WALK_HOME => {
                let arrival = lantern_age(r, start, n);
                if age >= arrival {
                    home(r, age - arrival)
                } else {
                    let walk = walk_time(r);
                    let elapsed = age.saturating_sub(arrival.saturating_sub(walk));
                    let (p, yaw) = r.curb(0, r.distance(0) * elapsed as f32 / walk as f32);
                    (p, yaw, true)
                }
            }
            n if n >= 0 => {
                if let Some(c) = r.call(n as usize, g.tick) {
                    let b = r.pose(r.live(g, n as usize, c), g.tick % DAY);
                    let seat = g.changes.get(&slot(start)).copied().unwrap_or(11);
                    let p = b.local(
                        if seat % 2 == 0 { -0.52 } else { 0.52 },
                        0.47,
                        3.1 - (seat / 2) as f32 * 1.3,
                    );
                    if eye.dist(p) < 45. {
                        crate::people::person(out, p, b.yaw, id, 0., false, true);
                    }
                }
                continue;
            }
            _ => continue,
        };
        if eye.dist(p) < 100. {
            p.y = world::height(p.x, p.z);
            crate::people::person(
                out,
                p,
                yaw,
                id,
                age as f32 * 0.12,
                moving,
                eye.dist(p) < 25.,
            );
        }
    }
}

#[test]
fn every_metre_to_gallery() {
    let r = &ROUTES[0];
    let mut p = r.stops[0].p;
    let walk = walk_time(r);
    for t in 1..=walk + HOME {
        let q = if t <= walk {
            r.curb(0, r.distance(0) * t as f32 / walk as f32).0
        } else {
            home(r, t - walk).0
        };
        p = world::walk(p, q.x - p.x, q.z - p.z, t);
        assert!(p.dist(q) < 0.005, "{t}: {p:?} to {q:?}");
    }
    assert!(world::inside(p));
}

#[test]
fn gallery_entry_uses_the_walkable_door_not_the_wall() {
    let r = &ROUTES[0];
    let (mut p, _, _) = home(r, ENTRY);
    p.y = world::height(p.x, p.z);
    assert!(!world::inside(p));
    let wall = world::walk(Pos::new(p.x + 5., p.y, p.z), 0., 6., ENTRY);
    assert!(!world::inside(wall));
    for t in ENTRY + 1..=HOME {
        let (target, _, _) = home(r, t);
        p = world::walk(p, 0., target.z - p.z, t);
        assert!((target.z - p.z).abs() < 0.01, "blocked at {t}");
    }
    assert!(world::inside(p));
}

#[test]
fn day_replay_rail_to_jade_and_missed_connection() {
    fn replay(render: bool) -> (usize, usize, u64) {
        let mut g = Game {
            players: vec![Player::default()],
            ..Default::default()
        };
        let mut boarded = 0;
        let mut walked = 0;
        let mut hash = 0u64;
        let mut indoors = [false; 2];
        let mut previous = std::collections::BTreeMap::new();
        for tick in 1..=DAY {
            g.tick = tick;
            step(&mut g);
            if render && tick % 3000 == 0 {
                let mut blocks = Vec::new();
                draw(&g, ROUTES[0].stops[0].p, &mut blocks);
                draw(&g, Pos::new(2000., 0., 2000.), &mut blocks);
            }
            for (start, state) in roster(&g) {
                assert!(tick - start < 12000, "stuck trip {start}");
                if state <= WALK_HOME {
                    let r = &ROUTES[0];
                    let lantern = start + lantern_age(r, start, state);
                    if tick == lantern + HOME {
                        let (mut p, _, moving) = home(r, tick - lantern);
                        p.y = world::height(p.x, p.z);
                        assert!(!moving && world::inside(p));
                        #[cfg(feature = "client")]
                        assert_eq!(world::purpose(p), Some("Gallery tenement"));
                        indoors[usize::from(state == WALK_HOME)] = true;
                    }
                }
                if previous.insert(start, state) != Some(state) {
                    boarded += usize::from(state >= 0);
                    walked += usize::from(state == WALK_HOME);
                    hash = hash.rotate_left(7) ^ tick ^ start ^ (state as u64);
                }
            }
        }
        assert_eq!(indoors, [true, true]);
        assert!(boarded > 0 && walked > 0);
        (boarded, walked, hash)
    }
    let result = replay(false);
    eprintln!("Jade day: {} boarded, {} walked", result.0, result.1);
    assert_eq!(result, replay(true));
}
