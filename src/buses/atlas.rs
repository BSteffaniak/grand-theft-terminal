//! Read-only client projections. Keep route selection and the service clock in dispatch.
use super::*;
pub(crate) mod itinerary;

// Extend a landing to a real stretch of public footway. A short segment
// through the shelter or a lone verge pixel cannot complete the transfer.
pub(crate) fn street(p: Pos) -> Option<Vec<Pos>> {
    let (r, k) = nearby(p)?;
    let s = &r.stops[k];
    if s.p != p {
        return None;
    }
    // This survey is immutable; live fences and cordons are checked by
    // the client after lookup. Build only the exit the rider needs.
    s.exit.get_or_init(|| survey(r, k)).clone()
}

fn survey(r: &Route, k: usize) -> Option<Vec<Pos>> {
    use world::urban::{self, Use};
    let s = &r.stops[k];
    let p = s.p;
    if r.circular {
        return routes::night_walk(p, s.yaw);
    }
    if r.quay() {
        // The port service road isn't in the town parcel index. Keep to
        // its actual shoulder, then the waterfront past both cranes.
        let gate = crate::ferry::crane_quay();
        let z = if k == 0 { gate.z } else { p.z + 18. };
        let mut path = vec![p];
        for b in [Pos::new(p.x, world::height(p.x, z), z)]
            .into_iter()
            .chain((k == 0).then_some(gate))
        {
            let a = *path.last()?;
            if !access::clear(a, b) {
                return None;
            }
            let n = (a.dist(b) * 2.).ceil() as usize;
            for i in 1..n {
                let u = i as f32 / n as f32;
                let x = a.x + (b.x - a.x) * u;
                let z = a.z + (b.z - a.z) * u;
                path.push(Pos::new(x, world::height(x, z), z));
            }
            path.push(b);
        }
        return Some(path);
    }
    for along in [18., -18., 12., -12., 8., -8.] {
        let (base, yaw) = r.curb(k, along);
        for side in [0., -0.5, 0.5, -1., 1.] {
            let mut q = offset(base, yaw, side, 0.);
            q.y = world::height(q.x, q.z);
            if q.dist(p) < 6.
                || !matches!(urban::ground(q.x, q.z).usage, Use::Shoulder | Use::Sidewalk)
            {
                continue;
            }
            if let Some(path) = urban::accessible_walk(p, q) {
                return Some(path);
            }
        }
    }
    None
}

#[test]
fn through_all_bays() {
    let mut failed = Vec::new();
    let mut count = 0;
    for (p, _) in stops(0) {
        let Some(mut path) = street(p) else {
            failed.push((p, world::urban::ground(p.x, p.z).usage));
            continue;
        };
        assert!(street(Pos { y: p.y + 4., ..p }).is_none());
        for _ in 0..2 {
            let mut feet = path[0];
            for &q in &path[1..] {
                feet = world::walk(feet, q.x - feet.x, q.z - feet.z, 0);
                assert!(feet.dist(q) < 0.002 && (feet.y - q.y).abs() < 0.002);
            }
            path.reverse();
        }
        count += 1;
    }
    assert_eq!(count, 46, "{failed:?}");
}

pub fn stop(p: Pos) -> Pos {
    let (r, k) = nearest(p);
    r.stops[k].p
}

pub fn stops(tick: u64) -> impl Iterator<Item = (Pos, bool)> {
    ROUTES.iter().flat_map(move |r| {
        r.stops
            .iter()
            .enumerate()
            .map(move |(k, s)| (s.p, r.doors(k, tick).is_some()))
    })
}

pub fn live_stops(g: &Game) -> impl Iterator<Item = (Pos, Option<bool>)> + '_ {
    ROUTES.iter().flat_map(move |r| {
        r.stops.iter().enumerate().map(move |(k, s)| {
            let space = view::dwell_load(g, r, k).map(|n| n < CAPACITY);
            (s.p, space)
        })
    })
}

fn next_wait(g: &Game, r: &Route, k: usize) -> u64 {
    (r.next_boarding(g, k, g.tick) - g.tick).div_ceil(30)
}

pub fn queue_board(g: &Game, seat: usize) -> Option<String> {
    let (r, k) = nearby(g.players.get(seat)?.pos)?;
    if view::dwell_load(g, r, k).is_some_and(|n| n >= CAPACITY) {
        let wait = next_wait(g, r, k);
        return Some(format!(
            "Full · E queue · next {wait}s · {} → {} · bay {} · {}{}",
            r.name,
            r.stops[r.next(k)].name,
            bay(r, k),
            times(r, k, g.tick),
            works_hint(g, seat, r, k)
        ));
    }
    prompt(g, seat).filter(|text| text.starts_with("Queue"))
}

// A selected bay is an index in stops(), not a nearest-stop query. In
// particular, two services can have adjacent flags with different clocks.
pub fn live_board(g: &Game, p: Pos, selected: Option<usize>) -> (Pos, String) {
    let selected = selected.and_then(itinerary::selected);
    let (r, k) = selected.unwrap_or_else(|| nearest(p));
    let stop = &r.stops[k];
    let distance = if selected.is_none() {
        format!(" {:.0}m", p.dist(stop.p))
    } else {
        String::new()
    };
    if closed(g, stop.p) {
        return (
            stop.p,
            format!(
                "Bay closed · {} · {} · bay {}",
                stop.name,
                r.name,
                bay(r, k)
            ),
        );
    }
    let capacity = match view::dwell_load(g, r, k) {
        Some(n) if n >= CAPACITY => {
            let next = next_wait(g, r, k);
            format!("Full {n}/{CAPACITY} · next {next}s · ")
        }
        Some(n) => format!("{n}/{CAPACITY} · "),
        None => String::new(),
    };
    let text = format!(
        "{capacity}{}{distance} · bay {} · {} → {} via {} · {}",
        stop.name,
        bay(r, k),
        r.name,
        r.destination_at(k, r.next_boarding(g, k, g.tick)),
        r.stops[r.next(k)].name,
        times(r, k, g.tick)
    );
    (stop.p, text)
}

pub fn vehicles(g: &Game) -> impl Iterator<Item = Pos> + '_ {
    ROUTES
        .iter()
        .flat_map(move |r| {
            (r.first..r.first + r.fleet).filter_map(move |id| {
                let call = r.live(g, id, r.call(id, g.tick)?);
                Some(r.horizontal(call, g.tick % DAY).0)
            })
        })
        .chain(shift::bus(g).map(|(_, b, _, _)| b.p))
}

pub fn onboard(g: &Game, seat: usize) -> Option<String> {
    let id = usize::try_from(*g.changes.get(&key(seat))?).ok()?;
    let r = route(id)?;
    let c = r.live(g, id, r.call(id, g.tick)?);
    let next = r.stops[r.next(c.k)].name;
    let t = g.tick % DAY;
    let action = if t < c.close {
        format!(
            "E leave {} · doors {}s",
            r.stops[c.k].name,
            (c.close - t).div_ceil(30)
        )
    } else if read(g, seat, "bell") > 0 {
        "Requested · E at stop".into()
    } else {
        "E request".into()
    };
    let destination = if c.last {
        "Last stop".to_owned()
    } else {
        format!("{next} in {}s", (c.end - t).div_ceil(30))
    };
    let warning = if exit_only(g, r, c) {
        " · Exit only · bay closed"
    } else {
        ""
    };
    Some(format!(
        "{action}{warning} → {destination}{} · {}/{} +{}s · {}",
        movement_hint(r, c, g.tick),
        load(g, id),
        CAPACITY,
        c.delay / 30,
        r.name
    ))
}

// Select actual boarding windows with measurable dispatch lateness for the
// client replay. Do not inject delays or change the service clock.
#[cfg(test)]
pub(crate) fn replay_call(late: bool) -> (usize, Pos, u64, u64, u64, u64) {
    for (index, (r, k)) in ROUTES
        .iter()
        .flat_map(|r| (0..r.stops.len()).map(move |k| (r, k)))
        .enumerate()
    {
        let p = r.stops[k].p;
        let (near, flag) = nearest(p);
        if near.first != r.first || flag != k {
            continue;
        }
        for &t in &r.boards[k] {
            let Some((_, c)) = r.doors(k, t) else {
                continue;
            };
            let matches = if late { c.delay >= 30 } else { c.delay == 0 };
            if c.start == t && matches {
                let next = r.boards[k]
                    .iter()
                    .copied()
                    .find(|&v| v > t)
                    .unwrap_or(DAY + r.boards[k][0]);
                return (index, p, t, c.close, c.delay, next - t);
            }
        }
    }
    panic!("no boarding window late={late}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatch_and_map_share_the_same_clock_and_bay() {
        let r = &ROUTES[0];
        let c = r.calls[0][0];
        let t = c.close + 1;
        let p = r.pose(c, t).p;
        let g = Game {
            tick: DAY + t,
            ..Default::default()
        };
        assert!(vehicles(&g).any(|q| q.dist(p) < 0.001));
        let bay = r.stops[c.k].p;
        assert!(stops(c.start).any(|(p, open)| open && p.dist(bay) < 0.01));
        assert!(stop(bay).dist(bay) < 0.01);
        assert!(board(t, bay).contains("last"));
    }

    #[test]
    fn last_boarding_then_drop_only_and_next_day() {
        let mut checked = 0;
        let mut index = 0;
        for r in ROUTES.iter() {
            for (k, departures) in r.boards.iter().enumerate() {
                let last = *departures.last().unwrap();
                let (_, call) = r.doors(k, last).unwrap();
                let mut g = Game {
                    tick: DAY + last,
                    ..Default::default()
                };
                let p = r.stops[k].p;
                let (_, text) = live_board(&g, p, Some(index));
                assert!(text.contains(&format!("last {}", crate::env::clock(last))));
                assert!(text.contains(&format!("bay {} ·", bay(r, k))));
                assert!(text.contains("0s /"));
                g.tick = DAY + call.close;
                let expected = DAY + departures[0] - call.close;
                assert_eq!(r.arrivals(k, g.tick)[0], expected, "{} {k}", r.name);
                assert_eq!(live_stops(&g).nth(index), Some((p, None)));
                let (_, text) = live_board(&g, p, Some(index));
                assert!(text.contains(&format!(" · {}s /", expected.div_ceil(30))));
                if !r.circular && expected > 3600 {
                    assert!(text.contains("Night 4"));
                }
                index += 1;
            }
            for (n, run) in r.calls.iter().enumerate() {
                let Some(c) = run.last().filter(|c| c.last) else {
                    continue;
                };
                let mut g = crate::fresh(1);
                g.tick = c.start;
                g.changes.insert(key(0), (r.first + n) as i32);
                assert!(onboard(&g, 0).unwrap().contains("Last stop"));
                assert!(ride(&mut g, 0, Input::default()));
                assert!(onboard(&g, 0).is_none());
                checked += 1;
            }
        }
        assert!(checked > 0);
        println!("last boarding bays={index} forced alights={checked}");
    }

    #[test]
    fn split_requests_do_not_leak() {
        let mut g = crate::fresh(2);
        let r = &ROUTES[0];
        let c = r.calls[0][0];
        g.tick = c.close;
        g.changes.insert(key(0), r.first as i32);
        g.changes.insert(key(1), r.first as i32);
        g.changes.insert(field(1, "bell"), 1);
        assert!(onboard(&g, 0).unwrap().contains("E request"));
        let cue = onboard(&g, 1).unwrap();
        assert!(cue.contains("Requested") && cue.contains(r.stops[r.next(c.k)].name));
        g.tick = c.end;
        assert!(onboard(&g, 1).unwrap().contains("E leave"));
    }
}
