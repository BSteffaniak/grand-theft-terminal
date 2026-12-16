//! Client timetable edges. A stop index identifies a flag, not a shared name.
use super::*;
use crate::transit::planner::Ride;

#[cfg(test)]
mod tests;

pub(crate) fn stops() -> Vec<(&'static str, Pos)> {
    ROUTES
        .iter()
        .flat_map(|r| r.stops.iter().map(|s| (s.name, s.p)))
        .collect()
}

pub(super) fn boarding_window(
    g: &Game,
    seat: usize,
    r: &Route,
    k: usize,
    ready: u64,
) -> (u64, &'static str) {
    let next = g.tick + 1;
    let mut earliest = ready;
    let mut status = "";
    // A queued seat has first refusal, including on the opening tick.
    let open = next + r.arrivals(k, next)[0];
    if let Some((id, c)) = r.doors(k, open) {
        let close = open - open % DAY + c.close;
        if ready < close && open / DAY == ready / DAY {
            if open == next && load(g, id) >= CAPACITY {
                status = "Full · ";
                earliest = close;
            } else if !priority(g, seat, r, k) {
                status = "Queue ahead · ";
                earliest = close;
            }
        }
        if status.is_empty() && (ready >= close || (open > next && r.doors(k, g.tick).is_some())) {
            status = "Missed · ";
        }
    }
    (earliest, status)
}

pub(crate) fn rides(g: &Game, seat: usize, from: Option<usize>, ready: u64) -> Vec<Ride> {
    let Some(p) = g.players.get(seat) else {
        return vec![];
    };
    if ready <= g.tick || ready > u64::MAX - 3 * DAY {
        return vec![];
    }
    let Some(index) = from else {
        return aboard(g, seat, ready);
    };
    let Some((r, k)) = atlas::itinerary::selected(index) else {
        return vec![];
    };
    if closed(g, r.stops[k].p) {
        return vec![];
    }
    // Future transfer nodes describe the position *after* a walk or ride.
    // Only a next-input origin can be checked against the current player.
    if ready == g.tick + 1
        && (p.train.is_some()
            || p.car.is_some()
            || p.perched
            || p.gait.airborne
            || shift::active(g, seat)
            || g.changes.contains_key(&key(seat))
            || !nearby(p.pos).is_some_and(|(line, j)| line.first == r.first && j == k))
    {
        return vec![];
    }
    let mut day = ready - ready % DAY;
    let (mut earliest, status) = boarding_window(g, seat, r, k, ready);
    // There is no overnight service gap or final drop on the quay shuttle.
    if r.quay() {
        earliest += r.arrivals(k, earliest)[0];
        day = earliest - earliest % DAY;
    }
    // Only the current dwell has known occupancy. Take each coach's first
    // eligible departure and compare actual arrivals, including short turns.
    let n = r.stops.len();
    let mut best = vec![None; n];
    for (vehicle, calls) in r.calls.iter().enumerate() {
        let i = calls.partition_point(|c| c.close <= earliest - day);
        let Some(first) = calls.get(i) else { continue };
        let j = i + (k + n - first.k) % n;
        let Some(c) = calls.get(j) else { continue };
        let board = earliest.max(day + c.start);
        if r.doors(k, board)
            .is_none_or(|(id, _)| id != r.first + vehicle)
        {
            continue;
        }
        for (dest, arrive) in downstream(r, calls, j, day).skip(1).take(n - 1) {
            let candidate = (arrive, board);
            if best[dest.k].is_none_or(|old| candidate < old) {
                best[dest.k] = Some(candidate);
            }
        }
    }
    best.into_iter()
        .enumerate()
        .filter_map(|(j, times)| {
            let (arrive, board) = times?;
            let action = if board == ready {
                "E board".to_owned()
            } else {
                format!("Wait {}s · E board", (board - ready).div_ceil(30))
            };
            Some(Ride {
                end: index - k + j,
                board,
                arrive,
                line: format!("{} bay {}", r.name, bay(r, k)),
                cue: format!("{status}{action}"),
            })
        })
        .collect()
}

// Quay 6 alone runs continuously through midnight. Other coaches force
// everyone off at the last call, even if tomorrow's id is identical.
fn downstream<'a>(
    r: &Route,
    calls: &'a [Call],
    i: usize,
    day: u64,
) -> impl Iterator<Item = (Call, u64)> + 'a {
    let wrap = if r.quay() {
        &calls[..r.stops.len()]
    } else {
        &[]
    };
    calls[i..]
        .iter()
        .map(move |&c| (c, day + c.start))
        .chain(wrap.iter().map(move |&c| (c, day + DAY + c.start)))
}

fn aboard(g: &Game, seat: usize, ready: u64) -> Vec<Ride> {
    let Some(&id) = g.changes.get(&key(seat)) else {
        return vec![];
    };
    let id = id as usize;
    let Some(r) = route(id) else { return vec![] };
    let Some(c) = r.call(id, g.tick) else {
        return vec![];
    };
    let base: usize = ROUTES
        .iter()
        .take_while(|line| line.first != r.first)
        .map(|line| line.stops.len())
        .sum();
    let calls = &r.calls[id - r.first];
    let day = g.tick - g.tick % DAY;
    let i = calls.partition_point(|a| a.end <= c.start);
    let count = load(g, id);
    let movement = movement_hint(r, r.live(g, id, c), g.tick);
    downstream(r, calls, i, day)
        .filter(|(a, start)| {
            if a.last {
                *start >= ready
            } else {
                *start + (a.close - a.start) > ready
            }
        })
        .take(r.stops.len())
        .map(|(a, start)| {
            let action = if start <= ready {
                "E exit now"
            } else if start == day + c.end && day + c.close <= ready {
                if read(g, seat, "bell") > 0 {
                    "Requested · E exit at stop"
                } else {
                    "E request · E exit at stop"
                }
            } else {
                "Stay aboard · E exit at stop"
            };
            Ride {
                end: base + a.k,
                board: ready,
                arrive: start.max(ready),
                line: r.name.into(),
                cue: format!(
                    "{action} · {} · {}/{} +{}s{}",
                    r.stops[a.k].name,
                    count,
                    CAPACITY,
                    c.delay / 30,
                    movement
                ),
            }
        })
        .collect()
}
