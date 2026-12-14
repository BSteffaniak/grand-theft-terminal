//! Read-only client projections. Keep route selection and the service clock in dispatch.
use super::*;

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
            works_hint(g, r, k)
        ));
    }
    prompt(g, seat).filter(|text| text.starts_with("Queue"))
}

// A selected bay is an index in stops(), not a nearest-stop query. In
// particular, two services can have adjacent flags with different clocks.
pub fn live_board(g: &Game, p: Pos, selected: Option<usize>) -> (Pos, String) {
    let selected = selected.and_then(|index| {
        ROUTES
            .iter()
            .flat_map(|r| (0..r.stops.len()).map(move |k| (r, k)))
            .nth(index)
    });
    let (r, k) = selected.unwrap_or_else(|| nearest(p));
    let stop = &r.stops[k];
    let distance = if selected.is_none() {
        format!(" {:.0}m", p.dist(stop.p))
    } else {
        String::new()
    };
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
        r.destination(k),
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
    let action = if g.tick % DAY < c.close {
        format!("E leave {}", r.stops[c.k].name)
    } else if read(g, seat, "bell") > 0 {
        "Requested · E at stop".into()
    } else {
        "E request".into()
    };
    let destination = if c.last { "Last stop" } else { next };
    Some(format!(
        "{action} → {destination} · {}/{} +{}s · {}{}",
        load(g, id),
        CAPACITY,
        c.delay / 30,
        r.name,
        movement_hint(r, c, g.tick)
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
