//! Survey platform exits as well as the public footway. Platform surfaces
//! aren't ordinary sidewalk tiles, so follow the actual walk controller on
//! both wheel tracks rather than snapping the origin to the nearest pavement.
use super::*;

fn ground(x: f32, z: f32) -> Pos {
    Pos::new(x, world::height(x, z), z)
}

pub(super) fn clear(a: Pos, b: Pos) -> bool {
    // dist is horizontal: even a zero-length join must stay on this deck.
    if ![a, b].into_iter().all(|p| {
        p.x.is_finite() && p.z.is_finite() && (p.y - world::height(p.x, p.z)).abs() <= 0.002
    }) {
        return false;
    }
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

// Search budgets are directional, but each accepted edge is swept both ways.
fn link(p: Pos, q: Pos) -> Option<Vec<Pos>> {
    world::urban::accessible_walk(p, q).or_else(|| {
        let mut path = world::urban::accessible_walk(q, p)?;
        path.reverse();
        Some(path)
    })
}

// Opposite flags at junctions can exhaust a single local search, particularly
// around a bend. Split at a surveyed curb, never at a coach centreline. Both
// halves must pass the normal full-width router before publishing the join.
pub(crate) fn between(a: Pos, b: Pos) -> Option<Vec<Pos>> {
    let (r, k) = nearby(a)?;
    if r.stops[k].p != a || r.stops[r.next(k)].p != b {
        return None;
    }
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
        let mut path = vec![rail];
        for (px, pz) in ridge_path(x, rail.z, bay).into_iter().skip(1) {
            let q = ground(px, pz);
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
            for z in [-6., 6.] {
                let p = ground(x, z);
                let path = platform(p, s.p).expect("full-width station walk");
                let metres = spacing::walked(p, s.p, path).expect("continuous return walk");
                let actual = (metres * 10.).ceil() as u64;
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

#[cfg(test)]
mod spacing;

#[test]
#[ignore = "walk the town network; run serially with --nocapture"]
fn town_spacing_along_walked_curbs() {
    spacing::survey();
}
