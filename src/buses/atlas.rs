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
