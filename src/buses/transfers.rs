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
fn record(g: &mut Game, start: u64, state: i32) {
    g.changes.insert(format!("{PREFIX}{start}"), state);
}
fn walk_time(r: &Route) -> u64 {
    (r.distance(0) * 30. / 1.65) as u64
}
const HOME: u64 = 160;
fn walk_start(r: &Route, start: u64) -> u64 {
    let walk = walk_time(r);
    APPROACH
        + if r.arrivals(0, start + APPROACH)[0] > walk {
            0
        } else {
            walk
        }
}

// Both the fallback and alighting path end at the same address, eight
// metres beyond Lantern Court, at the same speed on the final approach.
fn home(r: &Route, elapsed: u64) -> (Pos, f32, bool) {
    let (p, yaw) = r.curb(1, elapsed.min(HOME) as f32 / 20.);
    (p, yaw, elapsed < HOME)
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
                    && load(g, id) < CAPACITY
                    && !(0..g.players.len()).any(|i| waiting(g, i, r, 0) && queue_age(g, i) >= wait)
                {
                    record(g, start, id as i32);
                }
            }
            id if id >= 0 => {
                if r.call(id as usize, t).is_none_or(|c| c.k != 0) {
                    // Store elapsed time to alighting, not the latest arrival
                    // at this platform (which would send walkers back to it).
                    record(g, start, ALIGHT - age as i32);
                }
            }
            n if n <= ALIGHT && age >= (ALIGHT - n) as u64 + HOME + 20 => {
                g.changes.remove(&format!("{PREFIX}{start}"));
            }
            WALK_HOME if age >= walk_start(r, start) + walk_time(r) + HOME + 20 => {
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
                let z = (10. + u * 94.).min(s.p.z);
                let x = 7.6 + (10. + u * 94. - z).max(0.).min(s.p.x - 7.6);
                (Pos::new(x, 0., z), if z < s.p.z { 0. } else { 1.57 }, true)
            }
            WAIT => {
                queue += 1;
                (
                    offset(s.p, s.yaw, 0., -0.72 * queue as f32),
                    s.yaw - 1.57,
                    false,
                )
            }
            WALK_HOME => {
                let elapsed = age.saturating_sub(walk_start(r, start));
                let walk = walk_time(r);
                if elapsed >= walk {
                    home(r, elapsed - walk)
                } else {
                    let (p, yaw) = r.curb(0, r.distance(0) * elapsed as f32 / walk as f32);
                    (p, yaw, true)
                }
            }
            n if n <= ALIGHT => {
                let arrival = (ALIGHT - n) as u64;
                home(r, age.saturating_sub(arrival))
            }
            n if n >= 0 => {
                if let Some(c) = r.call(n as usize, g.tick) {
                    let b = r.pose(r.live(g, n as usize, c), g.tick % DAY);
                    let p = b.local(-0.75, 0.47, -2. + (id % 4) as f32);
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
fn day_replay_rail_to_jade_and_missed_connection() {
    fn replay(render: bool) -> (usize, usize, u64) {
        let mut g = Game {
            players: vec![Player::default()],
            ..Default::default()
        };
        let mut boarded = 0;
        let mut walked = 0;
        let mut hash = 0u64;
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
                if previous.insert(start, state) != Some(state) {
                    boarded += usize::from(state >= 0);
                    walked += usize::from(state == WALK_HOME);
                    hash = hash.rotate_left(7) ^ tick ^ start ^ (state as u64);
                }
            }
        }
        assert!(boarded > 0 && walked > 0);
        (boarded, walked, hash)
    }
    let result = replay(false);
    eprintln!("Jade day: {} boarded, {} walked", result.0, result.1);
    assert_eq!(result, replay(true));
}
