//! Planar subdivision of the ground survey. Keep the curve vertices between
//! junctions. A dead end is traversed in both directions in the same ring.
use super::*;
use std::collections::BTreeSet;

type Key = (i32, i32);
fn key(p: Pos) -> Key {
    ((p.x * 100.).round() as i32, (p.z * 100.).round() as i32)
}

#[derive(Default)]
pub(super) struct Blocks {
    rings: Vec<Vec<Pos>>,
    cells: BTreeMap<Bin, Vec<usize>>,
    pub nodes: Vec<Pos>,
    #[cfg(test)]
    slivers: Vec<Vec<Pos>>,
    #[cfg(test)]
    exterior: Vec<Vec<Pos>>,
}
impl Blocks {
    /// Test the union of bounded faces. Negative
    /// rings bound the exterior of each component, not another area claim.
    pub fn contains(&self, x: f32, z: f32) -> bool {
        self.cells.get(&bin(x, z)).is_some_and(|ids| {
            ids.iter().any(|&i| {
                let mut inside = false;
                for edge in self.rings[i].windows(2) {
                    let (a, b) = (edge[0], edge[1]);
                    if (a.z > z) != (b.z > z) && x < a.x + (z - a.z) * (b.x - a.x) / (b.z - a.z) {
                        inside = !inside;
                    }
                }
                inside
            })
        })
    }
    fn add(&mut self, ring: Vec<Pos>) {
        let origin = ring[0];
        let area = ring
            .windows(2)
            .map(|e| {
                (e[0].x - origin.x) * (e[1].z - origin.z)
                    - (e[0].z - origin.z) * (e[1].x - origin.x)
            })
            .sum::<f32>();
        if area < 2. {
            #[cfg(test)]
            {
                // Exact signed area on the graph's centimetre keys avoids
                // classifying cancellation on a retraced tree as a sliver.
                let signed = ring
                    .windows(2)
                    .map(|e| {
                        let (x, z) = key(e[0]);
                        let (u, v) = key(e[1]);
                        i64::from(x) * i64::from(v) - i64::from(z) * i64::from(u)
                    })
                    .sum::<i64>();
                if signed > 0 {
                    self.slivers.push(ring);
                } else if signed < 0 {
                    self.exterior.push(ring);
                }
            }
            return;
        }
        let (mut x0, mut z0) = bin(origin.x, origin.z);
        let (mut x1, mut z1) = (x0, z0);
        for p in &ring {
            let (i, j) = bin(p.x, p.z);
            x0 = x0.min(i);
            z0 = z0.min(j);
            x1 = x1.max(i);
            z1 = z1.max(j);
        }
        for i in x0..=x1 {
            for j in z0..=z1 {
                self.cells.entry((i, j)).or_default().push(self.rings.len());
            }
        }
        self.rings.push(ring);
    }
}

#[derive(Default)]
pub(super) struct Graph {
    points: BTreeMap<Key, Pos>,
    edges: BTreeMap<Key, Vec<Key>>,
}
impl Graph {
    pub fn link(&mut self, a: Pos, b: Pos) {
        // The ground graph is keyed only by X/Z. Reject deck chords before
        // interning their shared stakes, not after constructing turns.
        if a.y != 0. || b.y != 0. {
            return;
        }
        let (i, j) = (key(a), key(b));
        if i == j {
            return;
        }
        self.points.insert(i, a);
        self.points.insert(j, b);
        self.edges.entry(i).or_default().push(j);
        self.edges.entry(j).or_default().push(i);
    }
    pub fn trace(mut self) -> Blocks {
        let mut blocks = Blocks::default();
        for (k, adj) in &mut self.edges {
            let a = self.points[k];
            let angle = |b: &Key| {
                let p = self.points[b];
                (p.z - a.z).atan2(p.x - a.x)
            };
            adj.sort_by(|i, j| angle(i).total_cmp(&angle(j)).then(i.cmp(j)));
            adj.dedup();
            if adj.len() >= 3 {
                blocks.nodes.push(a);
            }
        }
        let mut used = BTreeSet::new();
        for (&start, adj) in &self.edges {
            for &next in adj {
                if used.contains(&(start, next)) {
                    continue;
                }
                let mut ring = vec![self.points[&start]];
                let (mut a, mut b) = (start, next);
                while used.insert((a, b)) {
                    ring.push(self.points[&b]);
                    let choices = &self.edges[&b];
                    let incoming = choices.iter().position(|&k| k == a).unwrap();
                    (a, b) = (b, choices[(incoming + choices.len() - 1) % choices.len()]);
                }
                debug_assert_eq!((a, b), (start, next));
                blocks.add(ring);
            }
        }
        blocks
    }
}

#[test]
fn spur_does_not_close_a_second_face() {
    let mut g = Graph::default();
    let p = |x, z| Pos::new(x, 0., z);
    for edge in [
        p(0., 0.),
        p(5., 0.),
        p(10., 0.),
        p(10., 10.),
        p(0., 10.),
        p(0., 0.),
    ]
    .windows(2)
    {
        g.link(edge[0], edge[1]);
    }
    g.link(p(5., 0.), p(5., 4.));
    let blocks = g.trace();
    assert_eq!(blocks.nodes.len(), 1);
    assert_eq!(blocks.rings.len(), 1);
    assert!(blocks.contains(6., 3.) && blocks.contains(4., 3.));
    assert!(!blocks.contains(11., 5.));
}

#[cfg(test)]
mod census {
    use super::*;

    // Split between survey stakes too. Bucket short chords, not entire
    // routes; retain every intervening curve vertex in the traced graph.
    fn subdivision<'a>(routes: impl Iterator<Item = &'a [Pos]>) -> Graph {
        let mut chords = Vec::<(Pos, Pos)>::new();
        let mut cuts = Vec::<Vec<Pos>>::new();
        let mut index = BTreeMap::<Bin, Vec<usize>>::new();
        for edge in routes.flat_map(|r| r.windows(2)) {
            let (a, b) = (edge[0], edge[1]);
            if a.y != 0. || b.y != 0. || key(a) == key(b) {
                continue;
            }
            let (dx, dz) = (b.x - a.x, b.z - a.z);
            let mut points = vec![a, b];
            let (i, j) = bin(a.x, a.z);
            let (k, l) = bin(b.x, b.z);
            for x in i.min(k)..=i.max(k) {
                for z in j.min(l)..=j.max(l) {
                    let ids = index.entry((x, z)).or_default();
                    for &id in ids.iter() {
                        let (c, d) = chords[id];
                        let (u, v) = (d.x - c.x, d.z - c.z);
                        let det = dx * v - dz * u;
                        if det == 0. {
                            continue;
                        }
                        let (r, s) = (c.x - a.x, c.z - a.z);
                        let t = (r * v - s * u) / det;
                        let q = (r * dz - s * dx) / det;
                        if (0.0..=1.).contains(&t) && (0.0..=1.).contains(&q) {
                            let p = Pos::new(a.x + dx * t, 0., a.z + dz * t);
                            points.push(p);
                            cuts[id].push(p);
                        }
                    }
                    ids.push(chords.len());
                }
            }
            chords.push((a, b));
            cuts.push(points);
        }
        let mut graph = Graph::default();
        for mut points in cuts {
            let a = points[0];
            points.sort_by(|p, q| a.dist(*p).total_cmp(&a.dist(*q)));
            for pair in points.windows(2) {
                graph.link(pair[0], pair[1]);
            }
        }
        graph
    }

    // Cut the walk at repeated vertices. A retraced spur encloses zero;
    // a clockwise loop reached via a bridge is a hole in this face.
    fn holes(ring: &[Pos]) -> usize {
        let mut stack = Vec::new();
        let mut at = BTreeMap::new();
        let mut count = 0;
        for p in ring {
            let k = key(*p);
            if let Some(&start) = at.get(&k) {
                let mut end = k;
                let mut area = 0_i64;
                while stack.len() > start {
                    let a: Key = stack.pop().unwrap();
                    at.remove(&a);
                    area += i64::from(a.0) * i64::from(end.1) - i64::from(a.1) * i64::from(end.0);
                    end = a;
                }
                count += usize::from(area < 0);
            }
            at.insert(k, stack.len());
            stack.push(k);
        }
        count
    }

    // Half-open scanlines at metre centres. Independent of Blocks::contains:
    // unlike a union query, two owners of the same metre remain visible.
    type Rows = BTreeMap<i32, Vec<(i32, i32)>>;

    fn spans(rings: &[Vec<Pos>]) -> Rows {
        let mut rows = Rows::new();
        let first = |v: f32| (v - 0.5).ceil() as i32;
        for ring in rings {
            assert_eq!(ring.first(), ring.last());
            let mut crossings = BTreeMap::<i32, Vec<i32>>::new();
            for pair in ring.windows(2) {
                let (mut a, mut b) = (pair[0], pair[1]);
                if a.z > b.z {
                    std::mem::swap(&mut a, &mut b);
                }
                for z in first(a.z)..first(b.z) {
                    let x = a.x + (z as f32 + 0.5 - a.z) * (b.x - a.x) / (b.z - a.z);
                    crossings.entry(z).or_default().push(first(x));
                }
            }
            for (z, mut xs) in crossings {
                xs.sort_unstable();
                let (pairs, remainder) = xs.as_chunks::<2>();
                assert!(remainder.is_empty());
                for &[left, right] in pairs {
                    if left < right {
                        rows.entry(z).or_default().push((left, right));
                    }
                }
            }
        }
        rows
    }

    // Compare the bounded faces against the independently traced outer
    // walks. Endpoint deltas catch even equal-size gaps and double claims.
    fn mismatch(blocks: &Blocks) -> Option<(i32, i32)> {
        let mut delta = BTreeMap::<_, i32>::new();
        for (rings, sign) in [(&blocks.exterior, -1), (&blocks.rings, 1)] {
            for (z, row) in spans(rings) {
                for (left, right) in row {
                    *delta.entry((left, z)).or_default() += sign;
                    *delta.entry((right, z)).or_default() -= sign;
                }
            }
        }
        delta.into_iter().find_map(|(p, n)| (n != 0).then_some(p))
    }

    fn balance(blocks: &Blocks) -> (usize, usize, BTreeMap<Use, usize>) {
        let mut uses = BTreeMap::new();
        let (mut area, mut overlap) = (0, 0);
        for (z, mut row) in spans(&blocks.rings) {
            row.sort_unstable();
            let mut end = i32::MIN;
            for (left, right) in row {
                let start = left.max(end).min(right);
                if start > left && overlap == 0 {
                    eprintln!("first overlapping face at ({left},{z})");
                }
                overlap += (start - left) as usize;
                area += (right - left) as usize;
                for x in start..right {
                    let g = ground(x as f32 + 0.5, z as f32 + 0.5);
                    *uses.entry(g.usage).or_default() += 1;
                }
                end = end.max(right);
            }
        }
        (area, overlap, uses)
    }

    // Near-tangent survey chords can enclose a lens inside the carriageway.
    // Cover its entire bounding box, even when no metre centre hits the ring.
    // Distance to the nearest chord is 1-Lipschitz: the half-diagonal bounds
    // the increase anywhere in each tile. Fail closed at the lane edge.
    fn within_lanes(ring: &[Pos]) -> bool {
        let (mut lo, mut hi) = (ring[0], ring[0]);
        for p in ring {
            lo.x = lo.x.min(p.x);
            lo.z = lo.z.min(p.z);
            hi.x = hi.x.max(p.x);
            hi.z = hi.z.max(p.z);
        }
        let radius = 0.5_f32.hypot(0.5);
        for i in lo.x.floor() as i32..hi.x.ceil() as i32 {
            for j in lo.z.floor() as i32..hi.z.ceil() as i32 {
                let (x, z) = (i as f32 + 0.5, j as f32 + 0.5);
                if road_distance(x, z) + radius > streets::LANE_EDGE
                    || !matches!(ground(x, z).usage, Use::Road | Use::Crossing)
                {
                    return false;
                }
            }
        }
        true
    }

    #[test]
    fn parcel_hole_sliver_and_overlap_controls() {
        let p = |x, z| Pos::new(x, 0., z);
        let mut graph = Graph::default();
        for (a, b) in [(0., 10.), (3., 7.), (12., 12.5)] {
            for e in [p(a, a), p(b, a), p(b, b), p(a, b), p(a, a)].windows(2) {
                graph.link(e[0], e[1]);
            }
        }
        graph.link(p(0., 0.), p(3., 3.));
        let mut blocks = graph.trace();
        assert_eq!(blocks.slivers.len(), 1);
        assert!(!within_lanes(&blocks.slivers[0]));
        let lane: Vec<_> = blocks.slivers[0]
            .iter()
            .map(|v| p(v.x - 12., v.z + 28.))
            .collect();
        assert!(within_lanes(&lane));
        assert_eq!(blocks.rings.iter().map(|r| holes(r)).sum::<usize>(), 1);
        assert_eq!(mismatch(&blocks), None);
        let removed = blocks.rings.pop().unwrap();
        assert!(mismatch(&blocks).is_some());
        blocks.rings.push(removed);
        let (area, overlap, uses) = balance(&blocks);
        assert_eq!((area, overlap, uses.values().sum::<usize>()), (100, 0, 100));
        blocks.add(vec![p(2., 2.), p(4., 2.), p(4., 4.), p(2., 4.), p(2., 2.)]);
        assert_eq!(balance(&blocks).1, 4);
    }

    #[test]
    fn ground_chords_split_between_stakes() {
        let p = |x, z| Pos::new(x, 0., z);
        let across = [p(-2., 0.), p(2., 0.)];
        let along = [p(0., -2.), p(0., 2.)];
        let graph = subdivision([across.as_slice(), along.as_slice()].into_iter());
        assert_eq!(graph.edges[&(0, 0)].len(), 4);
        assert_eq!(graph.trace().nodes, [Pos::new(0., 0., 0.)]);
    }

    #[test]
    fn quay_viaduct_cannot_turn_or_close_a_face() {
        let route = |name: &str| port_routes().find(|r| r.0 == name).unwrap().1;
        let bypass = route("Quay bypass");
        let service = route("Quay service");
        let deck = bypass[bypass.len() / 2];
        assert!(deck.y > 5. && service.iter().any(|p| key(*p) == key(deck) && p.y == 0.));
        for flat in [false, true] {
            let mut graph = Graph::default();
            for edge in service.windows(2).chain(bypass.windows(2)) {
                let project = |p: Pos| if flat { Pos { y: 0., ..p } } else { p };
                graph.link(project(edge[0]), project(edge[1]));
            }
            // A return road makes a phantom turn observable as a new block.
            graph.link(service[0], bypass[0]);
            let blocks = graph.trace();
            assert_eq!(blocks.nodes.iter().any(|p| key(*p) == key(deck)), flat);
            assert_eq!(blocks.rings.len(), usize::from(flat));
        }
    }

    #[test]
    #[ignore = "all surveyed ground roads and bounded metres; serial --nocapture"]
    fn regional_parcel_census() {
        let graph = subdivision(road_routes().map(|(_, route)| route));
        let ends: Vec<_> = graph
            .edges
            .iter()
            .filter_map(|(k, adj)| adj.iter().all(|v| *v == adj[0]).then_some(*k))
            .collect();
        let blocks = graph.trace();
        let mut curved = 0;
        let mut voids = 0;
        for ring in &blocks.rings {
            let n = holes(ring);
            voids += n;
            let bend = ring.windows(3).any(|w| {
                let (a, b, c) = (w[0], w[1], w[2]);
                let cross = (b.x - a.x) * (c.z - b.z) - (b.z - a.z) * (c.x - b.x);
                (0.001..0.15).contains(&(cross.abs() / (a.dist(b) * b.dist(c))))
            });
            curved += usize::from(bend);
            eprintln!(
                "face {:?} edges={} curved={bend} holes={n}",
                ring[0],
                ring.len() - 1
            );
        }
        let (area, overlap, uses) = balance(&blocks);
        eprintln!(
            "{} rings, {curved} curved, {voids} holes, {} dead ends (cm) {ends:?}",
            blocks.rings.len(),
            ends.len()
        );
        let mut unclaimed = 0;
        for ring in &blocks.slivers {
            let lane = within_lanes(ring);
            eprintln!("sub-m² ring {:?} entirely in lanes={lane}", ring[0]);
            unclaimed += usize::from(!lane);
        }
        eprintln!(
            "{area} m² {uses:?}; overlap={overlap} m²; slivers={} outside lanes={unclaimed}",
            blocks.slivers.len()
        );
        assert!(curved > 0 && !ends.is_empty() && uses.contains_key(&Use::Building));
        assert_eq!(mismatch(&blocks), None, "unbalanced exterior at metre");
        assert_eq!(area, uses.values().sum::<usize>());
        assert_eq!(overlap, 0);
        assert_eq!(unclaimed, 0, "sub-m² face not covered by carriageway");
    }
}
