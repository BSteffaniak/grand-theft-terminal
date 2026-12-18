//! Local ground routing. The lattice proposes edges, never grants passage.
//! In particular, neither an atlas colour nor a clear endpoint implies that
//! the player can traverse the intervening ground.
use super::*;
use std::{cmp::Reverse, collections::BinaryHeap};

const GRID: f32 = 0.5;
const HALF: f32 = 0.9 - R;
const EPS: f32 = 0.002;

pub(super) fn obstruction(plot: &Plot) -> Option<(f32, f32)> {
    let h = plot.house;
    let mut first = f32::INFINITY;
    let mut last = 0_f32;
    for side in [0., -HALF, HALF] {
        let mut prev = h.point(plot.entry + side, h.c.y, -h.d() * 0.5);
        for i in 1..=(plot.run / GRID).ceil() as usize {
            let d = i as f32 * GRID;
            let mut p = h.point(plot.entry + side, h.c.y, -h.d() * 0.5 - d);
            if road_distance(p.x, p.z) < 7. {
                break;
            }
            p.y = height(p.x, p.z);
            if !gentle(prev, p) || contact(p, 0).is_none() {
                first = first.min(d);
                last = last.max(d);
            }
            prev = p;
        }
    }
    first.is_finite().then_some((first - 4., last + 4.))
}

pub(super) fn surface_point(x: f32, z: f32) -> Pos {
    Pos::new(x, height(x, z), z)
}

fn public(p: Pos) -> bool {
    match ground(p.x, p.z).usage {
        Use::Sidewalk
        | Use::Drop
        | Use::Crossing
        | Use::Shoulder
        | Use::Threshold
        | Use::Approach
        | Use::Forecourt
        | Use::Passage => true,
        // The exact door plane belongs to the building polygon. Accept only
        // the opening on that plane, not interior points or the rear wall.
        Use::Building => nearby(p).is_some_and(|h| {
            let (u, v) = h.metric(p);
            let entry = if h.modern() { h.layout().entry } else { 0. };
            (v + h.d() * 0.5).abs() <= EPS && (u - entry).abs() < 0.88
        }),
        _ => false,
    }
}

fn supported(p: Pos) -> bool {
    p.x.is_finite()
        && p.z.is_finite()
        && p.y.is_finite()
        && public(p)
        && (height(p.x, p.z) - p.y).abs() <= EPS
        && contact(p, 0).is_some_and(|y| (y - p.y).abs() <= EPS)
}

fn reaches(a: Pos, b: Pos) -> bool {
    let q = walk(a, b.x - a.x, b.z - a.z, 0);
    q.dist(b) <= EPS && (q.y - b.y).abs() <= EPS
}

fn gentle(a: Pos, b: Pos) -> bool {
    (a.y - b.y).abs() <= a.dist(b) / 12. + 0.0001
}

// Check the two wheel lines as well as feet. Player contact adds R to
// collision bounds, including at turns. Check both orders because walk
// splits motion on X then Z and can slide along obstructions.
fn clear(a: Pos, b: Pos) -> bool {
    let length = a.dist(b);
    if length <= EPS {
        return supported(a) && supported(b) && gentle(a, b);
    }
    let (dx, dz) = ((b.x - a.x) / length, (b.z - a.z) / length);
    let n = (length / 0.25).ceil() as usize;
    // Body contact expands hard obstacles by R, but it does not know
    // about legal boundaries. Keep the full width off unmarked traffic.
    for side in [-0.9, 0.9] {
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let x = a.x + (b.x - a.x) * t + dz * side;
            let z = a.z + (b.z - a.z) * t - dx * side;
            if matches!(
                ground(x, z).usage,
                Use::Road | Use::Gutter | Use::Curb | Use::ChannelBed | Use::RailCut
            ) {
                return false;
            }
        }
    }
    for side in [0., -HALF, HALF] {
        let mut prev = surface_point(a.x + dz * side, a.z - dx * side);
        if !supported(prev) {
            return false;
        }
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let p = surface_point(
                a.x + (b.x - a.x) * t + dz * side,
                a.z + (b.z - a.z) * t - dx * side,
            );
            if !gentle(prev, p) || !public(p) || !reaches(prev, p) || !reaches(p, prev) {
                return false;
            }
            prev = p;
        }
    }
    true
}

// Limit the length of a single walk command (and floating-point drift).
pub(super) fn line(a: Pos, b: Pos) -> Option<Vec<Pos>> {
    let n = (a.dist(b) / GRID).ceil().max(1.) as usize;
    let mut path = vec![a];
    let mut prev = a;
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let p = if i == n {
            b
        } else {
            surface_point(a.x + (b.x - a.x) * t, a.z + (b.z - a.z) * t)
        };
        if !clear(prev, p) || !reaches(prev, p) || !reaches(p, prev) {
            return None;
        }
        path.push(p);
        prev = p;
    }
    Some(path)
}

// Validate on removal, not insertion: if the cheapest incoming diagonal
// clips a corner, the other directions are still in the queue. Stable tie
// breaks and a finite search budget keep failed player requests bounded.
fn search(
    from: Pos,
    axes: (f32, f32),
    estimate: impl Fn(Pos) -> f32,
    finish: impl Fn(Pos) -> Option<Vec<Pos>>,
    limit: usize,
) -> Option<Vec<Pos>> {
    let mut queue = BinaryHeap::new();
    let mut candidates = BTreeMap::new();
    let mut parents = BTreeMap::new();
    let origin = (0_i32, 0_i32);
    let (s, c) = axes;
    let horizontal = |(i, j): Bin| {
        let (u, v) = (i as f32 * GRID, j as f32 * GRID);
        Pos::new(from.x + (u * c + v * s), 0., from.z + (v * c - u * s))
    };
    let point = |key| {
        if key == origin {
            from
        } else {
            let p = horizontal(key);
            surface_point(p.x, p.z)
        }
    };
    queue.push(Reverse((0, 0, origin, origin)));
    while let Some(Reverse((_, cost, node, parent))) = queue.pop() {
        if parents.contains_key(&node) {
            continue;
        }
        let p = point(node);
        if node != origin {
            let a = point(parent);
            if !gentle(a, p) || !clear(a, p) || !reaches(a, p) || !reaches(p, a) {
                continue;
            }
        }
        parents.insert(node, parent);
        if let Some(mut path) = finish(p) {
            path.reverse();
            let mut key = node;
            while key != origin {
                key = parents[&key];
                path.push(point(key));
            }
            path.reverse();
            return Some(path);
        }
        if parents.len() >= limit {
            break;
        }
        for i in -1..=1 {
            for j in -1..=1 {
                let next = (node.0 + i, node.1 + j);
                if parents.contains_key(&next) {
                    continue;
                }
                let priority = candidates.entry(next).or_insert_with(|| {
                    let q = horizontal(next);
                    public(q).then(|| (estimate(q) * 125.) as i32)
                });
                if let Some(h) = *priority {
                    let g = cost + if i * j == 0 { 50 } else { 71 };
                    queue.push(Reverse((g + h, g, next, node)));
                }
            }
        }
    }
    None
}

// Leave the door perpendicular to the wall before turning onto the grid.
// Otherwise even a small rotation puts one wheel inside the facade.
fn lead(p: Pos) -> Option<Vec<Pos>> {
    if let Some(h) = nearby(p) {
        let (u, v) = h.metric(p);
        let entry = if h.modern() { h.layout().entry } else { 0. };
        if (v + h.d() * 0.5).abs() < 0.6 && (u - entry).abs() < 0.88 {
            let q = h.point(u, p.y, -h.d() * 0.5 - 1.);
            return line(p, surface_point(q.x, q.z));
        }
    }
    Some(vec![p])
}

// Follow a bending rural shoulder in short sections. Project proposals
// onto its centre using the local distance gradient, never by snapping feet.
// A fork, a cut, or a change to the opposite verge may invalidate the chain.
fn shoulder(a: Pos, b: Pos) -> Option<Vec<Pos>> {
    let road = |p: Pos| ground(p.x, p.z).usage == Use::Shoulder;
    if !road(a) || !road(b) {
        return None;
    }
    let mut path = vec![a];
    let mut p = a;
    for _ in 0..64 {
        let d = p.dist(b);
        if d <= 5. {
            path.extend(line(p, b)?.into_iter().skip(1));
            return Some(path);
        }
        let (x, z) = (p.x + 4. * (b.x - p.x) / d, p.z + 4. * (b.z - p.z) / d);
        let offset = 7. - road_distance(x, z);
        if offset.abs() > 2.5 {
            return None;
        }
        let dx = road_distance(x + 0.2, z) - road_distance(x - 0.2, z);
        let dz = road_distance(x, z + 0.2) - road_distance(x, z - 0.2);
        let norm = dx.hypot(dz);
        if norm < 0.2 {
            return None;
        }
        let q = surface_point(x + offset * dx / norm, z + offset * dz / norm);
        if !road(q) || q.dist(b) > d - 1. {
            return None;
        }
        path.extend(line(p, q)?.into_iter().skip(1));
        p = q;
    }
    None
}

// Nearby landings propose a surveyed path, never a snap. Validate both
// connecting legs as well as every segment of the cut-through.
fn cut_through(a: Pos, b: Pos) -> Option<Vec<Pos>> {
    for path in footways::PATHS {
        let near = |p: Pos, (x, z): (f32, f32)| (p.x - x).hypot(p.z - z) < 7.;
        let start = path[0];
        let end = *path.last()?;
        let reverse = near(a, end) && near(b, start);
        if !(reverse || near(a, start) && near(b, end)) {
            continue;
        }
        let mut out = vec![a];
        for i in 0..=path.len() {
            let to = if i == path.len() {
                b
            } else {
                let (x, z) = path[if reverse { path.len() - 1 - i } else { i }];
                surface_point(x, z)
            };
            if *out.last()? != to {
                let from = *out.last()?;
                // A new drop can shift the first usable three-metre run
                // around a bend. Follow the verge to the surveyed mouth.
                let leg = line(from, to).or_else(|| {
                    if i != 0 && i != path.len() {
                        return None;
                    }
                    detours::route(from, to).or_else(|| {
                        search(
                            from,
                            (0., 1.),
                            |p| p.dist(to),
                            |p| (p.dist(to) <= 1.).then(|| line(p, to)).flatten(),
                            500,
                        )
                    })
                })?;
                out.extend(leg.into_iter().skip(1));
            }
        }
        return Some(out);
    }
    None
}

fn link(a: Pos, b: Pos) -> Option<Vec<Pos>> {
    if let Some(path) = cut_through(a, b) {
        return Some(path);
    }
    if let Some(path) = line(a, b) {
        return Some(path);
    }
    let d = a.dist(b);
    if !(2. ..=240.).contains(&d) {
        return None;
    }
    if let Some(path) = shoulder(a, b) {
        return Some(path);
    }
    // The first turn can be tight at only one end. Every line is swept
    // in both directions, so the reverse proposal is safe to replay.
    if let Some(mut path) = shoulder(b, a) {
        path.reverse();
        return Some(path);
    }
    if d > 150. {
        return None;
    }
    let (nx, nz) = ((b.z - a.z) / d, (a.x - b.x) / d);
    let bend = |x, z| {
        let p = surface_point(x, z);
        if !supported(p) {
            return None;
        }
        let mut first = line(a, p)?;
        first.extend(line(p, b)?.into_iter().skip(1));
        Some(first)
    };
    bend(a.x, b.z).or_else(|| bend(b.x, a.z)).or_else(|| {
        [1., -1., 2., -2., 4., -4., 8., -8.]
            .into_iter()
            .find_map(|offset| {
                bend(
                    (a.x + b.x) * 0.5 + nx * offset,
                    (a.z + b.z) * 0.5 + nz * offset,
                )
            })
    })
}

pub(super) fn route(from: Pos, to: Pos) -> Option<Vec<Pos>> {
    if !supported(from) || !supported(to) {
        return None;
    }
    if let Some(path) = link(from, to) {
        return Some(path);
    }
    if from.dist(to) <= 200.
        && road_distance(from.x, from.z) < 9.
        && road_distance(to.x, to.z) < 9.
        && let Some(path) = detours::route(from, to)
    {
        return Some(path);
    }
    let mut path = lead(from)?;
    let mut tail = lead(to)?;
    let goal = tail.pop()?;
    let start = path.pop()?;
    let find = |axes| {
        search(
            start,
            axes,
            |p| p.dist(goal),
            |p| (p.dist(goal) <= 1.).then(|| line(p, goal)).flatten(),
            12_000,
        )
    };
    let middle = find((0., 1.)).or_else(|| {
        let h = nearby(from).or_else(|| nearby(to))?;
        (h.yaw != 0.).then(|| find(h.yaw.sin_cos())).flatten()
    })?;
    path.extend(middle);
    path.extend(tail.into_iter().rev());
    Some(path)
}

#[cfg(any(test, feature = "client"))]
fn verge(p: Pos) -> bool {
    matches!(ground(p.x, p.z).usage, Use::Sidewalk | Use::Shoulder)
}

// Require an actual turn and at least three metres of onward travel on
// the same verge. A single sidewalk-coloured pixel is not a destination.
#[cfg(any(test, feature = "client"))]
fn onward(p: Pos) -> Option<Vec<Pos>> {
    if !verge(p) {
        return None;
    }
    let dx = road_distance(p.x + 0.2, p.z) - road_distance(p.x - 0.2, p.z);
    let dz = road_distance(p.x, p.z + 0.2) - road_distance(p.x, p.z - 0.2);
    let angle = dx.atan2(-dz);
    for turn in [0., 0.12, -0.12, 0.25, -0.25] {
        let (s, c) = (angle + turn).sin_cos();
        for d in [3., -3.] {
            let end = surface_point(p.x + d * c, p.z + d * s);
            if verge(end)
                && let Some(path) = line(p, end)
                && path.iter().copied().all(verge)
            {
                return Some(path);
            }
        }
    }
    None
}

#[cfg(any(test, feature = "client"))]
pub(super) fn connection(plot: &Plot) -> Option<Vec<Pos>> {
    let h = plot.house;
    let door = h.point(plot.entry, h.c.y, -h.d() * 0.5);
    if !supported(door) {
        return None;
    }
    // Where the nearest street is across an open cut, follow the public
    // collector to the next junction instead. Check each segment with the
    // normal full-width movement sweep, including the turn onto the verge.
    if !h.modern() && door.z == 18. && matches!(door.x, -376. | -136. | -56. | 584.) {
        let (turn, end) = match door.x {
            -376. => (-477., 13.),
            584. => (565., 92.),
            _ => (-8., 13.),
        };
        let mut path = vec![door];
        for (x, z) in [(door.x, 13.), (turn, 13.), (turn, end)] {
            let start = *path.last()?;
            let next = surface_point(x, z);
            let n = (start.dist(next) * 2.).ceil() as usize;
            for i in 1..=n {
                let t = i as f32 / n as f32;
                let p = surface_point(start.x + (x - start.x) * t, start.z + (z - start.z) * t);
                let Some(seg) = line(*path.last()?, p) else {
                    break;
                };
                path.extend(seg.into_iter().skip(1));
                if let Some(rest) = onward(p) {
                    path.extend(rest.into_iter().skip(1));
                    return Some(path);
                }
            }
            if path.last()?.dist(next) > EPS {
                break;
            }
        }
    }
    // Most lots face the road. Prefer the exact survey normal, particularly
    // on rotated narrow thresholds, before searching for a detour.
    for i in 1..=96 {
        let d = i as f32 * GRID;
        let p = surface_point(door.x - d * plot.sin, door.z - d * plot.cos);
        if !public(p) {
            break;
        }
        if verge(p) && road_distance(p.x, p.z) <= 7.75 {
            if let Some(mut path) = line(door, p)
                && let Some(next) = onward(p)
            {
                path.pop();
                path.extend(next);
                return Some(path);
            }
            break;
        }
    }
    let mut path = lead(door)?;
    // Use the same edge checks as player navigation for every detour.
    let start = path.pop()?;
    let find = |axes| {
        search(
            start,
            axes,
            |p| (road_distance(p.x, p.z) - 8.).max(0.),
            onward,
            2_000,
        )
    };
    // Keep the original grid too: an oblique contour may be easier to
    // traverse in world coordinates. Neither basis changes the sweep.
    let detour = find((plot.sin, plot.cos))
        .or_else(|| if plot.sin == 0. { None } else { find((0., 1.)) })?;
    path.extend(detour);
    Some(path)
}

#[cfg(test)]
mod destinations {
    use super::*;
    use crate::world::tests::survey_ordered;

    // Replay the proposed chain, not just the two endpoints. A dropped
    // sample must not become a long walk command across an obstruction.
    fn legal(path: &[Pos]) -> bool {
        let Some(&start) = path.first() else {
            return false;
        };
        let mut p = start;
        supported(p)
            && path[1..].iter().all(|&q| {
                let run = p.dist(q);
                if run > 0.72 || (q.y - p.y).abs() > run / 12. + 0.001 || !supported(q) {
                    return false;
                }
                p = walk(p, q.x - p.x, q.z - p.z, 0);
                p.dist(q) <= EPS && (p.y - q.y).abs() <= EPS
            })
    }

    #[test]
    fn ridge_destinations_reject_shortcuts_and_stair_landings() {
        let home = surface_point(24., 18.);
        let other = surface_point(184., 18.);
        let mut trip = accessible_walk(home, other).expect("second Ridge entrance");
        assert_eq!((trip[0], *trip.last().unwrap()), (home, other));
        assert!(legal(&trip));
        trip.reverse();
        assert!(legal(&trip));
        let mut crossing = accessible_walk(surface_point(7.7, 71.), surface_point(-7.7, 71.))
            .expect("Meridian drop");
        assert!(legal(&crossing));
        let middle = crossing.len() / 2;
        crossing.drain(middle - 2..middle + 2);
        assert!(!legal(&crossing));
        // An actual supported point on the apartment stair is not a public
        // destination. At the same XZ, neither is the ground below it.
        let stair = walk(surface_point(14., 22.), 0., 0.5, 0);
        assert!(stair.y > 0.1 && contact(stair, 0).is_some());
        for bad in [
            stair,
            surface_point(14., 22.5),
            surface_point(24., 27.),
            surface_point(-360., 0.),
            Pos {
                y: home.y + 5.,
                ..home
            },
        ] {
            assert!(accessible_walk(home, bad).is_none(), "{bad:?}");
            assert!(accessible_walk(bad, home).is_none(), "{bad:?}");
        }
        // Two legal sidewalks don't license a mid-block street crossing.
        let (a, b) = (surface_point(-7.7, 40.), surface_point(7.7, 40.));
        assert!(supported(a) && supported(b));
        assert!(line(a, b).is_none());
    }

    // Ground paint cannot grant a transfer onto a deck. Follow the actual
    // support of each span, including its approaches, in both directions.
    #[test]
    fn landing_sweeps_keep_separate_levels() {
        let mut bridges = 0;
        for (name, road) in road_routes().filter(|(name, _)| name.ends_with(" Bridge")) {
            bridges += 1;
            for reverse in [false, true] {
                let at = |i: usize| road[if reverse { road.len() - 1 - i } else { i }];
                let mut p = surface_point(at(0).x, at(0).z);
                for i in 1..road.len() {
                    // Keep each walk command short enough for the same EPS
                    // as a ground crossing, even at large world coordinates.
                    let a = at(i - 1);
                    let b = at(i);
                    let n = (a.dist(b) / GRID).ceil() as usize;
                    for j in 1..=n {
                        let t = j as f32 / n as f32;
                        let x = a.x + t * (b.x - a.x);
                        let z = a.z + t * (b.z - a.z);
                        let q = Pos::new(x, drive_height(x, z, p.y), z);
                        assert!(gentle(p, q) && reaches(p, q), "{name}: {p:?} -> {q:?}");
                        p = q;
                    }
                }
            }
            let mid = road[road.len() / 2];
            let bed = surface_point(mid.x, mid.z);
            let deck = Pos {
                y: drive_height(mid.x, mid.z, f32::MAX),
                ..bed
            };
            assert!(deck.y > bed.y + 9., "{name}");
            assert!(route(bed, deck).is_none() && route(deck, bed).is_none());
        }
        assert_eq!(bridges, 9);
        for name in ["Assay Flyover", "Gilders Flyover"] {
            let (_, road) = port_routes().find(|r| r.0 == name).unwrap();
            let deck = road[road.len() / 2];
            let lower = surface_point(deck.x, deck.z);
            assert!(deck.y > lower.y + 5.);
            for p in [lower, deck] {
                assert_eq!(contact(p, 0), Some(p.y), "{name}: {p:?}");
            }
            assert!(route(lower, deck).is_none() && route(deck, lower).is_none());
        }
    }

    #[test]
    fn suburban_forks_join_real_shoulders() {
        let paths = &*footways::FORKS;
        eprintln!(
            "B04 suburban marked arms={}/{}",
            paths.len(),
            terrain::junction_arms(true).len()
        );
        assert_eq!(
            (paths.len(), terrain::junction_arms(true).len()),
            (812, 909)
        );
        let mut rejected = 0;
        eprintln!(
            "B04 outer marked arms={}/{}",
            footways::OUTER.len(),
            terrain::junction_arms(false).len()
        );
        assert_eq!(
            (footways::OUTER.len(), terrain::junction_arms(false).len()),
            (3344, 3410)
        );
        let mut bad = 0;
        for &[(x, z), (u, v)] in paths.iter().chain(footways::OUTER.iter()) {
            let a = surface_point(x, z);
            let b = surface_point(u, v);
            assert_eq!(ground((x + u) * 0.5, (z + v) * 0.5).usage, Use::Crossing);
            let Some(mut path) = line(a, b) else {
                bad += 1;
                eprintln!("fork {a:?} -> {b:?}");
                continue;
            };
            // Prefer both 4 m controls. At a taper or neighbouring table,
            // walk farther along the approach to find unpainted asphalt.
            let mut checked = false;
            for offset in [-4_f32, 4.] {
                let (dx, dz) = ((v - z) * offset / 14., (x - u) * offset / 14.);
                let p = surface_point(x + dx, z + dz);
                let q = surface_point(u + dx, v + dz);
                if supported(p)
                    && supported(q)
                    && ground((x + u) * 0.5 + dx, (z + v) * 0.5 + dz).usage == Use::Road
                {
                    assert!(line(p, q).is_none() && line(q, p).is_none());
                    checked = true;
                }
            }
            // On a bend, translating the original normal can put an
            // endpoint in the lane. Follow that same road's chords instead.
            if !checked {
                let mid = Pos::new((x + u) * 0.5, 0., (z + v) * 0.5);
                let road = road_routes()
                    .map(|(_, road)| road)
                    .find(|road| {
                        road.windows(2).any(|w| {
                            Pos::new((w[0].x + w[1].x) * 0.5, 0., (w[0].z + w[1].z) * 0.5).dist(mid)
                                < EPS
                        })
                    })
                    .expect("marked chord");
                checked = road.windows(2).any(|w| {
                    let (a, b) = (w[0], w[1]);
                    let c = Pos::new((a.x + b.x) * 0.5, 0., (a.z + b.z) * 0.5);
                    if !(2. ..=32.).contains(&mid.dist(c)) || ground(c.x, c.z).usage != Use::Road {
                        return false;
                    }
                    let [p, q] = [-7., 7.].map(|d| {
                        surface_point(
                            c.x + d * (b.z - a.z) / a.dist(b),
                            c.z - d * (b.x - a.x) / a.dist(b),
                        )
                    });
                    if !supported(p) || !supported(q) {
                        return false;
                    }
                    assert!(line(p, q).is_none() && line(q, p).is_none());
                    true
                });
            }
            assert!(checked, "no adjacent control: {a:?} -> {b:?}");
            rejected += usize::from(checked);
            assert!(legal(&path));
            path.reverse();
            assert!(legal(&path));
        }
        eprintln!("B04 adjacent unmarked refusals={rejected}");
        assert_eq!(bad, 0);
        assert_eq!(rejected, paths.len() + footways::OUTER.len());
    }

    #[test]
    fn east_market_taper_does_not_sever_the_back_court_landing() {
        let a = surface_point(470.5, 54.);
        let b = surface_point(467.5, 54.);
        assert!(line(a, b).is_some() && line(b, a).is_some());
        assert!(line(a, Pos { y: b.y + 4., ..b }).is_none());
    }

    #[test]
    #[ignore = "full regional centre-line sweep"]
    fn surveyed_footways_are_walkable() {
        let paths: Vec<_> = footways::PATHS.iter().enumerate().collect();
        survey_ordered(&paths, |&(i, path)| {
            for w in path.windows(2) {
                let at = |(x, z)| surface_point(x, z);
                assert!(line(at(w[0]), at(w[1])).is_some(), "footway {i} {w:?}");
            }
        });
    }

    #[test]
    #[ignore = "regional door pairs; run serially with --nocapture"]
    fn regional_legal_destinations() {
        let exits = survey_ordered(&LAND.plots, |plot| {
            let path = connection(plot).unwrap_or_else(|| panic!("{:08x}", plot.house.seed));
            (plot.house.seed, *path.last().unwrap(), path)
        });
        assert_eq!(exits.len(), 1601);
        let mut linked = vec![false; exits.len()];
        let mut candidates = 0;
        let mut pairs = 0;
        let mut rejected = 0;
        let mut metres = 0.;
        // Only the origin is skipped when linked; destination eligibility
        // never changes. Propose first links in parallel, then commit them
        // in the original greedy order, dropping newly linked origins.
        let proposals = survey_ordered(&exits, |(id, a, _)| {
            // Bound the local search. A short chord is only a proposal:
            // line checks both wheels, public use and support at every step.
            let mut nearby: Vec<_> = exits
                .iter()
                .enumerate()
                .filter(|(_, (other, b, _))| other != id && a.dist(*b) <= 520.)
                .collect();
            nearby.sort_by(|(_, x), (_, y)| a.dist(x.1).total_cmp(&a.dist(y.1)));
            let total = nearby.len();
            for (misses, (j, (_, b, _))) in nearby.into_iter().enumerate() {
                if let Some(join) = link(*a, *b) {
                    return (misses, Some((j, join)));
                }
            }
            (total, None)
        });
        for (i, (misses, proposal)) in proposals.into_iter().enumerate() {
            if linked[i] {
                continue;
            }
            rejected += misses;
            candidates += usize::from(misses > 0 || proposal.is_some());
            if let Some((j, join)) = proposal {
                let (id, _, out) = &exits[i];
                let (other, _, back) = &exits[j];
                let mut path = out.clone();
                path.extend(join.into_iter().skip(1));
                path.extend(back.iter().rev().skip(1).copied());
                assert_eq!(path[0], out[0]);
                assert_eq!(path.last(), back.first());
                assert!(legal(&path), "{id:08x} to {other:08x}");
                path.reverse();
                assert!(legal(&path), "{other:08x} to {id:08x}");
                metres += path.windows(2).map(|w| w[0].dist(w[1])).sum::<f32>();
                linked[i] = true;
                linked[j] = true;
                pairs += 1;
            }
        }
        let reached = linked.iter().filter(|&&ok| ok).count();
        let unresolved: Vec<_> = exits
            .iter()
            .zip(linked)
            .filter_map(|((id, _, _), ok)| (!ok).then_some(*id))
            .collect();
        eprintln!(
            "B08 distinct doors linked={reached}/{} pairs={pairs}/{candidates} local searches, \
             rejected links={rejected}, one-way={metres:.1}m unresolved={} first={:08x?}",
            exits.len(),
            unresolved.len(),
            &unresolved[..unresolved.len().min(12)]
        );
        assert!(reached == 1601 && reached + unresolved.len() == exits.len());
    }
}

#[test]
fn milliners_landing_turns_into_the_garden_walk() {
    let plot = LAND
        .plots
        .iter()
        .find(|p| p.house.seed == 0xfc5930a5)
        .unwrap();
    let a = *connection(plot).unwrap().last().unwrap();
    let b = surface_point(-595.92505, 205.33134);
    assert!(link(a, b).is_some() && link(b, a).is_some(), "{a:?}");
}
