//! A destination flag is not necessarily a boarding opportunity. Follow the
//! actual vehicle's remaining calls, not a repeating line diagram.
use super::*;

pub(in crate::buses) fn selected(index: usize) -> Option<(&'static Route, usize)> {
    ROUTES
        .iter()
        .flat_map(|r| (0..r.stops.len()).map(move |k| (r, k)))
        .nth(index)
}

pub(crate) fn approach(p: Pos, index: usize) -> Option<Pos> {
    let (r, end) = selected(index)?;
    let q = r.stops[end].p;
    if p.dist(q) < 120. {
        return None;
    }
    r.stops
        .iter()
        // Only offer a ride inside this stop's catchment. Don't redirect a
        // selected platform-to-bay walk to a different flag across town.
        .filter(|s| s.p.dist(p) <= 30.)
        .min_by(|a, b| a.p.dist(p).total_cmp(&b.p.dist(p)))
        .map(|s| s.p)
}

pub(crate) fn departure(
    g: &Game,
    seat: usize,
    index: usize,
    origin: Pos,
    walk: f32,
) -> Option<String> {
    let (r, end) = selected(index)?;
    let k = r.stops.iter().position(|s| s.p == origin)?;
    let now = g.tick % DAY;
    // Input is applied after the clock advances, including the last tick of
    // a dwell. Walking time is an estimate, not permission to cross.
    let ready = now + (walk * 10.).ceil() as u64 + 1;
    let legs = (end + r.stops.len() - k) % r.stops.len();
    let mut full = false;
    let mut queue = false;
    let (board, arrive, delay) = r
        .calls
        .iter()
        .enumerate()
        .filter_map(|(n, calls)| {
            let id = r.first + n;
            let i = calls.partition_point(|c| c.close <= ready);
            let first = calls.get(i)?;
            let mut j = i + (k + r.stops.len() - first.k) % r.stops.len();
            let c = calls.get(j)?;
            if c.start <= now {
                full = load(g, id) >= CAPACITY;
                queue = !priority(g, seat, r, k);
                if full || queue {
                    j += r.stops.len();
                }
            }
            let start = calls.get(j)?;
            let finish = calls.get(j + legs)?;
            (start.k == k && !start.last && finish.k == end).then_some((
                start.start.max(ready),
                finish.start,
                start.delay,
            ))
        })
        .min()?;
    let status = if full {
        "Full · next "
    } else if queue {
        "Queue ahead · next "
    } else {
        ""
    };
    let action = if board == now + 1
        && walk < 0.15
        && !g.players[seat].gait.airborne
        && !g.players[seat].perched
    {
        "E board"
    } else {
        "E when open"
    };
    Some(format!(
        "{status}{} bay {} → {} · {action} ~{}s · arrive ~{}s · +{}s · via {} · {}",
        r.name,
        bay(r, k),
        r.stops[end].name,
        (board - now).div_ceil(30),
        (arrive - now).div_ceil(30),
        delay / 30,
        r.stops[r.next(k)].name,
        times(r, k, g.tick)
    ))
}

pub(crate) fn riding(g: &Game, seat: usize, index: usize) -> Option<String> {
    let (r, end) = selected(index)?;
    let id = usize::try_from(*g.changes.get(&key(seat))?).ok()?;
    let calls = r.calls.get(id.checked_sub(r.first)?)?;
    let now = g.tick % DAY;
    let i = calls.partition_point(|c| c.end <= now);
    let c = r.live(g, id, r.call(id, g.tick)?);
    let target = r.stops[end].name;
    let arrival = calls[i..].iter().find(|a| a.k == end && a.close > now + 1);
    let cue = match arrival {
        None => format!("No through run to {target} · replan"),
        Some(a) if a.start <= now => format!("E leave now · {target}"),
        Some(a) => {
            let action = if c.close <= now && a.start == c.end {
                if read(g, seat, "bell") > 0 {
                    "Requested · E at stop"
                } else {
                    "E request"
                }
            } else {
                "Stay aboard"
            };
            format!("{action} · {target} in {}s", (a.start - now).div_ceil(30))
        }
    };
    Some(format!(
        "{cue} · {} · next {} · {}/{} +{}s{}",
        r.name,
        r.stops[r.next(c.k)].name,
        load(g, id),
        CAPACITY,
        c.delay / 30,
        movement_hint(r, c, g.tick)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_vehicle_or_no_through_run() {
        let mut g = crate::fresh(1);
        let r = &ROUTES[0];
        let p = r.stops[0].p;
        g.players[0].pos = p;
        g.tick = 0;
        assert!(departure(&g, 0, 1, p, 0.).unwrap().contains("E board"));
        g.tick = DWELL - 1;
        assert!(!departure(&g, 0, 1, p, 0.).unwrap().contains("E board"));
        g.tick = 0;
        g.changes
            .insert("service/bus/0/load".into(), CAPACITY as i32);
        assert!(
            departure(&g, 0, 1, p, 0.)
                .unwrap()
                .starts_with("Full · next")
        );
        g.tick = r.calls[0]
            .last()
            .unwrap()
            .end
            .max(r.calls[1].last().unwrap().end);
        assert!(departure(&g, 0, 1, p, 0.).is_none());
    }
}
