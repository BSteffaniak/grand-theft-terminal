//! Survey platform exits as well as the public footway. Platform surfaces
//! aren't ordinary sidewalk tiles, so follow the actual walk controller on
//! both wheel tracks rather than snapping the origin to the nearest pavement.
use super::*;

fn ground(x: f32, z: f32) -> Pos {
    Pos::new(x, world::height(x, z), z)
}

pub(super) fn clear(a: Pos, b: Pos) -> bool {
    let length = a.dist(b);
    if length < 0.001 {
        return true;
    }
    let n = (length / 0.5).ceil() as usize;
    let dx = b.x - a.x;
    let dz = b.z - a.z;
    for side in [0., -0.6, 0.6] {
        let start = ground(a.x + side * dz / length, a.z - side * dx / length);
        let mut p = start;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let q = ground(start.x + dx * t, start.z + dz * t);
            if (q.y - p.y).abs() > p.dist(q) / 12. + 0.001 || world::inside(q) {
                return false;
            }
            for (from, to) in [(p, q), (q, p)] {
                let reached = world::walk(from, to.x - from.x, to.z - from.z, 0);
                if reached.dist(to) > 0.002 || (reached.y - to.y).abs() > 0.002 {
                    return false;
                }
            }
            p = q;
        }
    }
    true
}

// Opposite flags at junctions can exhaust a single local search, particularly
// around a bend. Split at a surveyed curb, never at a coach centreline. Both
// halves must pass the normal full-width router before publishing the join.
pub(crate) fn between(a: Pos, b: Pos) -> Option<Vec<Pos>> {
    let (r, k) = nearby(a)?;
    if r.stops[k].p != a || r.stops[r.next(k)].p != b {
        return None;
    }
    let link = |p, q| {
        world::urban::accessible_walk(p, q).or_else(|| {
            let mut path = world::urban::accessible_walk(q, p)?;
            path.reverse();
            Some(path)
        })
    };
    for fraction in [0.5, 0.25, 0.75] {
        let (m, yaw) = r.curb(k, r.distance(k) * fraction);
        for side in [0., -15.2] {
            let q = offset(m, yaw, side, 0.);
            let q = ground(q.x, q.z);
            if let Some(mut first) = link(a, q)
                && let Some(second) = link(q, b)
            {
                first.extend(second.into_iter().skip(1));
                return Some(first);
            }
        }
    }
    // The eastbound Observatory bend can leave the local grid on a
    // pinch point. Try the opposite flags, but only when both crossings
    // and the entire walk between them are independently traversable.
    let count = r.stops.len();
    if !r.circular && !r.turning(k) && !r.turning((k + count - 1) % count) {
        let x = r.stops[(count - k) % count].p;
        let y = r.stops[(count - r.next(k)) % count].p;
        if let Some(mut path) = link(a, x)
            && let Some(middle) = link(x, y)
            && let Some(tail) = link(y, b)
        {
            path.extend(middle.into_iter().skip(1));
            path.extend(tail.into_iter().skip(1));
            return Some(path);
        }
    }
    None
}

// Use the same full-width station doglegs as the live transfer boards.
#[cfg(feature = "client")]
pub(crate) fn platform(a: Pos, b: Pos) -> Option<Vec<Pos>> {
    for (bay, rail) in [(a, b), (b, a)] {
        let Some((r, k)) = nearby(bay) else { continue };
        if r.stops[k].p != bay {
            continue;
        }
        let Some((x, _)) = interchange(bay) else {
            continue;
        };
        if rail.z.abs() != 6. || rail != ground(x, rail.z) {
            continue;
        }
        let exit = x + (bay.x - x).signum() * 7.6;
        let turn = if x == 480. { 72.4 } else { bay.z };
        let mut path = vec![rail];
        for q in [
            ground(exit, rail.z),
            ground(exit, turn),
            ground(bay.x, turn),
            bay,
        ] {
            let p = *path.last()?;
            if !clear(p, q) {
                return None;
            }
            let n = (p.dist(q) * 2.).ceil() as usize;
            for i in 1..n {
                let t = i as f32 / n as f32;
                path.push(ground(p.x + (q.x - p.x) * t, p.z + (q.z - p.z) * t));
            }
            path.push(q);
        }
        if a == bay {
            path.reverse();
        }
        return Some(path);
    }
    None
}

#[test]
fn every_advertised_ridge_exit_supports_both_wheel_tracks() {
    let mut count = 0;
    for r in ROUTES.iter() {
        for s in &r.stops {
            assert!(routes::landing(s.p, s.yaw));
            let Some((x, walk)) = interchange(s.p) else {
                continue;
            };
            let exit = x + (s.p.x - x).signum() * 7.6;
            for z in [-6., 6.] {
                let p = ground(x, z);
                let a = ground(exit, z);
                let turn = if x == 480. { 72.4 } else { s.p.z };
                let b = ground(exit, turn);
                let c = ground(s.p.x, turn);
                assert!(
                    clear(p, a) && clear(a, b) && clear(b, c) && clear(c, s.p),
                    "{} {} {z}",
                    r.name,
                    s.name
                );
                let actual =
                    ((p.dist(a) + a.dist(b) + b.dist(c) + c.dist(s.p)) * 10.).ceil() as u64;
                let expected = if s.p.z * z > 0. { walk - 120 } else { walk };
                assert!(expected.abs_diff(actual) <= 1);
                count += 1;
            }
        }
    }
    assert_eq!(count, 30);
}

#[test]
fn every_bay_walks_from_shelter_to_kneeling_door_and_back() {
    let mut entries = 0;
    for r in ROUTES.iter() {
        for (k, stop) in r.stops.iter().enumerate() {
            let first = r.boards[k][0];
            let (_, call) = r.doors(k, first).unwrap();
            let bus = r.pose(call, first);
            let toe = offset(bus.p, bus.yaw, 3.3, 3.75);
            assert!(toe.dist(stop.p) < 0.002, "{} bay {k}", r.name);
            let sill = bus.local(1.2, 0.47, 3.75);
            assert!(sill.dist(stop.p) < 2.3 && (sill.y - stop.p.y).abs() < 0.75);
            // Reject a wrong deck at the same XZ as the door.
            // Follow each wheel track without snapping back to the survey.
            for side in [-0.6, 0., 0.6] {
                let at = |i: usize| {
                    let p = offset(stop.p, stop.yaw, side, -0.25 * i as f32);
                    ground(p.x, p.z)
                };
                let mut p = at(12);
                for i in (0..12).rev().chain(1..=12) {
                    let q = at(i);
                    let probe = Pos { y: q.y + 0.6, ..q };
                    assert!(!world::inside(q) && !world::solid(probe));
                    assert!((p.y - q.y).abs() <= 0.25 / 12. + 0.001);
                    p = world::walk(p, q.x - p.x, q.z - p.z, first);
                    assert!(
                        p.dist(q) < 0.002 && (p.y - q.y).abs() < 0.002,
                        "{} bay {k} offset {side} {p:?} != {q:?}",
                        r.name
                    );
                    if i == 0 {
                        let (line, bay) = nearby(p).expect("front door");
                        assert_eq!((line.first, bay), (r.first, k));
                        assert!(nearby(Pos { y: p.y + 5., ..p }).is_none());
                    }
                }
            }
            entries += 1;
        }
    }
    assert_eq!((ROUTES.len(), entries), (7, 46));
    eprintln!("F01 {entries} landings × three tracks × two directions");
}

#[test]
#[ignore = "survey all curb paths; run serially with --nocapture"]
fn town_spacing_along_walked_curbs() {
    let mut total = 0;
    let mut town = [0_usize; 4]; // short, in band, long, obstructed
    for r in ROUTES.iter() {
        for (k, stop) in r.stops.iter().enumerate() {
            let end = r.stops[r.next(k)].p;
            let urban = world::downtown(stop.p.x, stop.p.z) && world::downtown(end.x, end.z);
            let mut metres = 0.;
            let mut prev = stop.p;
            let mut blocked = None;
            // Follow the curb survey at half-metre chainages. A terminal's
            // opposite-side flag needs a separate crossing, not a U-turn
            // through the carriageway. Count an unwalkable link as such.
            let n = (r.distance(k) * 2.).ceil() as usize;
            for step in 1..=n + 1 {
                let q = if step > n {
                    end
                } else {
                    let p = r.curb(k, r.distance(k) * step as f32 / n as f32).0;
                    ground(p.x, p.z)
                };
                let traffic = |p: Pos| {
                    matches!(
                        world::urban::ground(p.x, p.z).usage,
                        world::urban::Use::Road | world::urban::Use::RailCut
                    )
                };
                if traffic(q) || !clear(prev, q) || (step > n && r.turning(k)) {
                    blocked = Some(q);
                    break;
                }
                metres += prev.dist(q);
                prev = q;
            }
            // An obstructed curb chord is not an unreachable bay. Try the
            // public walking network (including marked crossings) in both
            // directions before classifying the distance as unknown.
            if urban
                && blocked.is_some()
                && let Some(path) = world::urban::accessible_walk(stop.p, end)
                    .or_else(|| world::urban::accessible_walk(end, stop.p))
                    .or_else(|| between(stop.p, end))
            {
                metres = path.windows(2).map(|w| w[0].dist(w[1])).sum();
                blocked = None;
            }
            if urban {
                let bin = if blocked.is_some() {
                    3
                } else if metres < 250. {
                    0
                } else if metres <= 450. {
                    1
                } else {
                    2
                };
                town[bin] += 1;
            }
            eprintln!(
                "F01 {} bay {k} town={urban} walked={metres:.1}m survey={:.1}m blocked={blocked:?}",
                r.name,
                r.distance(k)
            );
            total += 1;
        }
    }
    eprintln!("F01 town <250 / 250–450 / >450 / incomplete: {town:?}");
    assert_eq!(total, 46);
    assert_eq!(town.iter().sum::<usize>(), 24);
    assert_eq!(town[3], 0, "incomplete town links: {town:?}");
}
