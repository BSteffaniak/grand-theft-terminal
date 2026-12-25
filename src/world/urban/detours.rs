//! Walk the perimeter of a junction, not the continuation of one road's
//! offset into another road. Keep crossing proposals separate from motion:
//! a legal landing is not evidence that a cart fits between two landings.
use super::*;
use std::collections::HashMap;

#[cfg(test)]
mod tests;

type Point = (f32, f32);

// The two surveys sample different points (mid-chord vs metre steps).
// Index short runs of consecutive chords, not rounded sample coordinates.
// Keep this scratch index local: TABLES need not imply a live verge graph.
struct Survey {
    chords: Vec<Chord>,
    cells: HashMap<Bin, Vec<Run>>,
}

struct Chord {
    x: f32,
    z: f32,
    dx: f32,
    dz: f32,
    inv: f32,
}

#[derive(Clone, Copy)]
struct Run {
    lo: Point,
    hi: Point,
    start: usize,
    end: usize,
}

impl Survey {
    fn new() -> Self {
        let mut chords = Vec::new();
        let mut cells = HashMap::<Bin, Vec<Run>>::new();
        for (_, road) in road_routes() {
            for start in (0..road.len().saturating_sub(1)).step_by(8) {
                let points = &road[start..(start + 9).min(road.len())];
                let mut lo = (points[0].x, points[0].z);
                let mut hi = lo;
                let first = chords.len();
                for pair in points.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    let (dx, dz) = (b.x - a.x, b.z - a.z);
                    chords.push(Chord {
                        x: a.x,
                        z: a.z,
                        dx,
                        dz,
                        inv: 1. / (dx * dx + dz * dz),
                    });
                    lo = (lo.0.min(b.x), lo.1.min(b.z));
                    hi = (hi.0.max(b.x), hi.1.max(b.z));
                }
                // 9 m leaves a metre of slack around the fast path, including
                // endpoint reconstruction and bin rounding at map scale.
                let lo = (lo.0 - 9., lo.1 - 9.);
                let hi = (hi.0 + 9., hi.1 + 9.);
                let run = Run {
                    lo,
                    hi,
                    start: first,
                    end: chords.len(),
                };
                let (i, j) = bin(lo.0, lo.1);
                let (u, v) = bin(hi.0, hi.1);
                for ix in i..=u {
                    for iz in j..=v {
                        cells.entry((ix, iz)).or_default().push(run);
                    }
                }
            }
        }
        Self { chords, cells }
    }

    fn distance(&self, x: f32, z: f32) -> f32 {
        let mut best = 64_f32;
        if let Some(runs) = self.cells.get(&bin(x, z)) {
            for r in runs {
                if x < r.lo.0 || z < r.lo.1 || x > r.hi.0 || z > r.hi.1 {
                    continue;
                }
                // Match terrain::network::Link::nearest, including its f32
                // operation order. Only the absolute distance is used here.
                for c in &self.chords[r.start..r.end] {
                    let (a, b) = (x - c.x, z - c.z);
                    let t = ((a * c.dx + b * c.dz) * c.inv).clamp(0., 1.);
                    let d = (a - t * c.dx).powi(2) + (b - t * c.dz).powi(2);
                    if d < best {
                        best = d;
                    }
                }
            }
        }
        // Transition bisections can leave the shoulder. Never return a cap.
        if best < 64. {
            best.sqrt()
        } else {
            road_distance(x, z)
        }
    }
}

fn offset(p: Pos, dx: f32, dz: f32, side: f32) -> Point {
    let d = if terrain::downtown(p.x, p.z) {
        7.55
    } else {
        7.
    };
    (p.x + side * dz * d, p.z - side * dx * d)
}

// Stop back from a merge or open cut until both verges are clear. A pair
// of crossings also serves as an opposite-side bypass at a pinched verge.
pub(super) static TABLES: LazyLock<Vec<[Point; 2]>> = LazyLock::new(|| {
    let roads = Survey::new();
    tables(|x, z| roads.distance(x, z))
});

fn tables(distance: impl Fn(f32, f32) -> f32) -> Vec<[Point; 2]> {
    // Site-specific crossings at the narrow ends of the common, the
    // Station Row cutting and the junction with Chinatown Gate.
    let mut out = vec![
        [(-90., -5.45), (-88., -20.3)],
        [(-135., 223.), (-133., 208.)],
        [(-81., 212.), (-85., 231.)],
        [(-48., 221.), (-52., 235.)],
        [(-204., 209.), (-200., 194.)],
    ];
    let mut centres = HashMap::<Bin, Vec<Pos>>::new();
    for &[(x, z), (u, v)] in footways::FORKS.iter().chain(&*footways::OUTER) {
        let c = Pos::new((x + u) * 0.5, 0., (z + v) * 0.5);
        centres.entry(bin(c.x, c.z)).or_default().push(c);
    }
    for (name, road) in road_routes() {
        let mut previous = None;
        for pair in road.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let len = a.dist(b);
            if len < 0.01 {
                continue;
            }
            let (dx, dz) = ((b.x - a.x) / len, (b.z - a.z) / len);
            let p = Pos::new((a.x + b.x) * 0.5, 0., (a.z + b.z) * 0.5);
            let ends = [-1., 1.].map(|side| offset(p, dx, dz, side));
            let free = ends
                .iter()
                .all(|&(x, z)| distance(x, z) >= if terrain::downtown(x, z) { 7.39 } else { 6.96 })
                && (-8..=8)
                    .all(|i| !crate::transit::trench(p.x + dz * i as f32, p.z - dx * i as f32));
            let here = free.then_some((p, ends));
            // Avoid the Station Row platform throat and Basalt saddle.
            if let Some(old) = previous
                && let (None, Some((q, line))) | (Some((q, line)), None) = (old, here)
                && q.dist(Pos::new(-16., 0., -10.)) > 4.
                && q.dist(Pos::new(-1185., 0., 1515.)) > 42.
                && bins(q.x, q.z, 7., 7.)
                    .filter_map(|b| centres.get(&b))
                    .flatten()
                    .all(|&c| c.dist(q) > 7.)
            {
                centres.entry(bin(q.x, q.z)).or_default().push(q);
                out.push(adjusted(name, road, q, line));
            }
            previous = Some(here);
        }
    }
    out
}

fn adjusted(name: &str, road: &[Pos], q: Pos, line: [Point; 2]) -> [Point; 2] {
    // Cross Ridge on the flat station apron or under the high
    // spans, not under the low ends of the viaduct. Move Kiln's
    // crossing north of the descending deck.
    if (q.x, q.z) == (71.25, 0.) {
        [(48., 7.55), (48., -7.55)]
    } else if (q.x, q.z) == (88.75, 0.) {
        [(134., 7.55), (134., -7.55)]
    } else if (q.x, q.z) == (375.125, 0.) {
        [(334., 7.55), (334., -7.55)]
    } else if q.dist(Pos::new(392., 0., 9.5)) < 1. {
        [(383.3, 22.), (398.4, 22.9)]
    } else if q.dist(Pos::new(-4950., 0., -3721.)) < 1. {
        let [(x, z), (u, v)] = line;
        let shift = |(a, b)| (a + (v - z) * 0.5, b + (x - u) * 0.5);
        [shift((x, z)), shift((u, v))]
    } else if name == "Petrel Garden Row" && q.x > 3700. {
        // The last block runs along the steep fairway wall.
        // Cross on the same approach, back where the bank is
        // wide enough for both shoulders, not down the wall.
        let pair = road.windows(2).find(|p| p[0].x >= 3628.).unwrap();
        let (a, b) = (pair[0], pair[1]);
        let p = Pos::new((a.x + b.x) * 0.5, 0., (a.z + b.z) * 0.5);
        [-1., 1.].map(|side| offset(p, (b.x - a.x) / a.dist(b), (b.z - a.z) / a.dist(b), side))
    } else {
        line
    }
}

// Index both shoulders and both ends of every marked arm. Chord midpoints
// leave holes right at acute corners, so also sample between the stakes.
#[derive(Default)]
struct Network {
    nodes: Vec<Pos>,
    index: HashMap<Bin, Vec<usize>>,
}
impl Network {
    fn insert(&mut self, (x, z): Point) {
        let ids = self.index.entry(bin(x, z)).or_default();
        let p = Pos::new(x, 0., z);
        if !ids.iter().any(|&i| {
            let q = self.nodes[i];
            (q.x - x).abs() < 0.45 && (q.z - z).abs() < 0.45 && q.dist(p) < 0.45
        }) {
            ids.push(self.nodes.len());
            self.nodes.push(p);
        }
    }
    fn near(&self, p: Pos, r: f32) -> impl Iterator<Item = usize> + '_ {
        bins(p.x, p.z, r, r)
            .filter_map(|b| self.index.get(&b))
            .flatten()
            .copied()
            .filter(move |&i| self.nodes[i].dist(p) <= r)
    }
}
static VERGES: LazyLock<Network> = LazyLock::new(|| {
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(6);
    survey_verges(workers)
});

fn survey_verges(workers: usize) -> Network {
    // Resolve crossing lazies and the road network on the initializing thread.
    // Workers only probe terrain and cuts, never walks, ground or VERGES.
    let tables = &*TABLES;
    let roads = Survey::new();
    verges(workers, tables, move |x, z| roads.distance(x, z))
}

fn verges(
    workers: usize,
    tables: &[[Point; 2]],
    distance: impl Fn(f32, f32) -> f32 + Sync,
) -> Network {
    let mut net = Network::default();
    proposals(workers, tables, distance, |p| net.insert(p));
    net
}

fn proposals(
    workers: usize,
    tables: &[[Point; 2]],
    distance: impl Fn(f32, f32) -> f32 + Sync,
    mut insert: impl FnMut(Point),
) {
    for &ends in tables
        .iter()
        .chain(&*footways::FORKS)
        .chain(&*footways::OUTER)
    {
        for p in ends {
            insert(p);
        }
    }
    if workers == 1 {
        for (_, road) in road_routes() {
            survey_road(road, &distance, &mut insert);
        }
        return;
    }

    // Roads vary in length. Claim a whole road (including both shoulders'
    // transition history) at a time; hold the lock only to take its slot.
    let mut roads: Vec<_> = road_routes().map(|(_, road)| (road, Vec::new())).collect();
    let jobs = std::sync::Mutex::new(roads.iter_mut());
    let work = || loop {
        let job = jobs.lock().unwrap().next();
        let Some((road, points)) = job else { break };
        survey_road(road, &distance, |point| points.push(point));
    };
    std::thread::scope(|scope| {
        for _ in 1..workers {
            // If a helper cannot start, the caller still drains the queue.
            if std::thread::Builder::new()
                .spawn_scoped(scope, work)
                .is_err()
            {
                break;
            }
        }
        work();
    });
    // Release the scratch road index before the permanent graph grows.
    drop(distance);
    // First point within 45 cm wins; node IDs also break route ties.
    for (_, points) in roads {
        for point in points {
            insert(point);
        }
    }
}

fn survey_road(road: &[Pos], probe: impl Fn(f32, f32) -> f32, mut emit: impl FnMut(Point)) {
    let mut last: [Option<(f32, f32, bool)>; 2] = [None; 2];
    for pair in road.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let len = a.dist(b);
        if len < 0.01 {
            continue;
        }
        let (dx, dz) = ((b.x - a.x) / len, (b.z - a.z) / len);
        for j in 0..len.ceil() as usize {
            let p = Pos::new(a.x + j as f32 * dx, 0., a.z + j as f32 * dz);
            for (old, side) in last.iter_mut().zip([-1., 1.]) {
                let (x, z) = offset(p, dx, dz, side);
                if terrain::park(x, z) && terrain::downtown(p.x, p.z) {
                    emit((p.x + side * dz * 7., p.z - side * dx * 7.));
                }
                let target = if terrain::downtown(x, z) { 7.55 } else { 7. };
                let distance = probe(x, z);
                let open = distance > target - 0.025;
                if let Some((u, v, other)) = *old
                    && other != open
                {
                    let mut a = 0.;
                    let mut b = 1.;
                    for _ in 0..9 {
                        let t = (a + b) * 0.5;
                        if (probe(x + t * (u - x), z + t * (v - z)) > target - 0.025) == open {
                            a = t;
                        } else {
                            b = t;
                        }
                    }
                    emit((x + a * (u - x), z + a * (v - z)));
                }
                *old = Some((x, z, open));
                if distance >= 6.9 && !crate::transit::trench(x, z) {
                    emit((x, z));
                }
            }
        }
    }
}

#[test]
fn parallel_verges_match_direct_insertion() {
    let serial = survey_verges(1);
    let parallel = survey_verges(3);
    assert_eq!(serial.nodes.len(), parallel.nodes.len());
    let bits = |p: &Pos| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
    for (i, (a, b)) in serial.nodes.iter().zip(&parallel.nodes).enumerate() {
        assert_eq!(bits(a), bits(b), "verge node {i}");
    }
    assert_eq!(serial.index, parallel.index);
}

// Cheap rejection only. The full sweep still checks every proposed leg.
fn plausible(a: Pos, b: Pos) -> bool {
    let len = a.dist(b);
    if len < 0.001 {
        return true;
    }
    let (dx, dz) = ((b.x - a.x) / len, (b.z - a.z) / len);
    let n = (len * 2.).ceil() as usize;
    (0..=n).all(|i| {
        let t = i as f32 / n as f32;
        let x = a.x + (b.x - a.x) * t;
        let z = a.z + (b.z - a.z) * t;
        let d = road_distance(x, z);
        if (6.92..=7.38).contains(&d) && !terrain::downtown(x, z) && !crate::transit::trench(x, z) {
            return true;
        }
        if (7.38..=7.82).contains(&d) && !crate::transit::trench(x, z) {
            return true;
        }
        [0., 0.9, -0.9].into_iter().all(|s| {
            let u = x + s * dz;
            let v = z - s * dx;
            !matches!(
                ground(u, v).usage,
                Use::Road | Use::Gutter | Use::Curb | Use::RailCut | Use::ChannelBed
            )
        })
    })
}
pub(super) fn route(from: Pos, to: Pos) -> Option<Vec<Pos>> {
    use std::{cmp::Reverse, collections::BinaryHeap};
    let net = &*VERGES;
    let start = net.nodes.len();
    let end = start + 1;
    let at = |i: usize| {
        if i == start {
            from
        } else if i == end {
            to
        } else {
            net.nodes[i]
        }
    };
    let mut queue = BinaryHeap::from([Reverse((0, 0, start, start))]);
    let mut parent = BTreeMap::new();
    let mut legs = BTreeMap::new();
    while let Some(Reverse((_, g, i, prev))) = queue.pop() {
        if parent.contains_key(&i) {
            continue;
        }
        let p = at(i);
        if i != start {
            if !plausible(at(prev), p) {
                continue;
            }
            let foot = |i| {
                let p = at(i);
                walks::surface_point(p.x, p.z)
            };
            let Some(leg) = walks::line(foot(prev), foot(i)) else {
                continue;
            };
            legs.insert(i, leg);
        }
        parent.insert(i, prev);
        if i == end {
            let mut chain = Vec::new();
            let mut j = end;
            while j != start {
                chain.push(j);
                j = parent[&j];
            }
            let mut path = vec![from];
            for k in chain.into_iter().rev() {
                path.extend_from_slice(&legs[&k][1..]);
            }
            return Some(path);
        }
        if parent.len() > 360 {
            break;
        }
        for j in net.near(p, 16.).chain([end]) {
            let q = at(j);
            let d = p.dist(q);
            if d > 16. || parent.contains_key(&j) {
                continue;
            }
            let cost = g + (d * 100.) as i32 + 120;
            queue.push(Reverse((cost + (q.dist(to) * 155.) as i32, cost, j, i)));
        }
    }
    None
}
#[test]
fn landing_sweeps() {
    let mut bad = 0;
    for &[(x, z), (u, v)] in TABLES.iter() {
        let (a, b) = (walks::surface_point(x, z), walks::surface_point(u, v));
        if walks::line(a, b).is_none() || walks::line(b, a).is_none() {
            bad += 1;
            eprintln!("table {x} {z} {u} {v}");
        }
    }
    eprintln!("tables {} bad {bad}", TABLES.len());
    assert_eq!(TABLES.len(), walks::survey::table_count());
    assert_eq!(bad, 0);
}

#[cfg(test)]
pub(super) fn verify(name: &str, road: &[Pos], side: f32, mut hits: &[usize]) -> usize {
    // Group adjoining misses, not unrelated forks. Seek a supported
    // approach on each side. At a road end continue to the nearest
    // intersecting verge in the outgoing direction, never onto the cut.
    let net = &*VERGES;
    let mut count = 0;
    while !hits.is_empty() {
        let n = hits
            .windows(2)
            .position(|p| road[p[0]].dist(road[p[1]]) > 14.)
            .map_or(hits.len(), |i| i + 1);
        let (run, rest) = hits.split_at(n);
        hits = rest;
        let landing = |i: usize, dir: isize| {
            let mut j = i;
            let mut travel = 0.;
            loop {
                let p = road[j];
                let next = j.checked_add_signed(dir).filter(|&k| k < road.len());
                let q = road[next.unwrap_or_else(|| j.checked_add_signed(-dir).unwrap())];
                let scale = dir as f32 * if next.is_some() { 1. } else { -1. } / p.dist(q);
                let (dx, dz) = ((q.x - p.x) * scale, (q.z - p.z) * scale);
                let (x, z) = offset(p, dx, dz, side);
                if travel >= 5.
                    && road_distance(x, z) >= if terrain::downtown(x, z) { 7.4 } else { 6.96 }
                    && !crate::transit::trench(x, z)
                {
                    return walks::surface_point(x, z);
                }
                if next.is_none() || travel > 24. {
                    let aim = Pos::new(x + dx * dir as f32 * 9., 0., z + dz * dir as f32 * 9.);
                    let best = net
                        .near(aim, 35.)
                        .map(|k| net.nodes[k])
                        .filter(|p| {
                            road_distance(p.x, p.z) >= 6.96
                                && !crate::transit::trench(p.x, p.z)
                                && matches!(ground(p.x, p.z).usage, Use::Sidewalk | Use::Shoulder)
                        })
                        .min_by(|a, b| a.dist(aim).total_cmp(&b.dist(aim)))
                        .unwrap();
                    return walks::surface_point(best.x, best.z);
                }
                travel += p.dist(q);
                j = next.unwrap();
            }
        };
        let a = landing(run[0], -1);
        let b = landing(run[n - 1], 1);
        assert!(a.dist(b) > 3.);
        let path = accessible_walk(a, b).unwrap_or_else(|| {
            panic!("no detour {name} side={side} {a:?} to {b:?} ({n} interruptions)")
        });
        assert_eq!(path.first(), Some(&a));
        assert_eq!(path.last(), Some(&b));
        for pair in path.windows(2) {
            for (p, q) in [(pair[0], pair[1]), (pair[1], pair[0])] {
                let arrived = walk(p, q.x - p.x, q.z - p.z, 0);
                assert!(
                    p.dist(q) <= 0.72
                        && arrived.dist(q) <= 0.002
                        && (arrived.y - q.y).abs() <= 0.002,
                    "{name} {p:?} to {q:?}"
                );
            }
        }
        count += 1;
    }
    count
}
