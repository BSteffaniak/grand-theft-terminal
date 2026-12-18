//! Exact nearest chord for both paint and collision. A bounding hierarchy
//! stays small in uninhabited valleys and needs no distance cut-off.
use super::{Pos, ROUTES, Station, smooth};
use std::sync::OnceLock;

type Point = (f32, f32);
const COUNTRY: &[(&str, &[Point])] = &include!("../../../data/terrain-country.in");
const TOWN: &[(&str, &[Point])] = &include!("../../../data/terrain-town.in");
const SUBURBS: &[(&str, &[Point])] = &include!("../../../data/terrain-suburbs.in");
#[derive(Clone, Copy)]
pub(super) struct Link {
    pub x: f32,
    pub z: f32,
    pub dx: f32,
    pub dz: f32,
    inv: f32,
}
impl Link {
    fn nearest(self, x: f32, z: f32) -> (f32, f32) {
        let (a, b) = (x - self.x, z - self.z);
        let t = ((a * self.dx + b * self.dz) * self.inv).clamp(0., 1.);
        // The clamped projection gives a radial distance at an end cap.
        // Zero cross product on the tangent extension must NOT imply zero distance.
        let d = (a - t * self.dx).powi(2) + (b - t * self.dz).powi(2);
        (d, if self.dz * a < self.dx * b { -1. } else { 1. })
    }
}
struct Node {
    lo: Point,
    hi: Point,
    kind: Kind,
}
#[derive(Clone, Copy)]
enum Kind {
    Leaf(usize, usize),
    Branch(usize),
}
impl Node {
    fn build(links: &mut [Link], start: usize, nodes: &mut Vec<Node>) -> Self {
        let mut lo = (f32::INFINITY, f32::INFINITY);
        let mut hi = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        for l in links.iter() {
            lo.0 = lo.0.min(l.x + l.dx.min(0.));
            lo.1 = lo.1.min(l.z + l.dz.min(0.));
            hi.0 = hi.0.max(l.x + l.dx.max(0.));
            hi.1 = hi.1.max(l.z + l.dz.max(0.));
        }
        let kind = if links.len() <= 8 {
            Kind::Leaf(start, start + links.len())
        } else {
            let axis = hi.0 - lo.0 > hi.1 - lo.1;
            let mid = links.len() / 2;
            let key = |l: &Link| {
                if axis {
                    l.x + l.dx * 0.5
                } else {
                    l.z + l.dz * 0.5
                }
            };
            links.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
            let (left, right) = links.split_at_mut(mid);
            let a = Self::build(left, start, nodes);
            let b = Self::build(right, start + mid, nodes);
            let first = nodes.len();
            nodes.extend([a, b]);
            Kind::Branch(first)
        };
        Self { lo, hi, kind }
    }
    fn bound(&self, x: f32, z: f32) -> f32 {
        (self.lo.0 - x).max(x - self.hi.0).max(0.).powi(2)
            + (self.lo.1 - z).max(z - self.hi.1).max(0.).powi(2)
    }
    // Lower bound for every point in a tile, with the same operations as bound.
    fn tile_bound(&self, x: f32, z: f32) -> f32 {
        (self.lo.0 - (x + TILE)).max(x - self.hi.0).max(0.).powi(2)
            + (self.lo.1 - (z + TILE)).max(z - self.hi.1).max(0.).powi(2)
    }

    #[cfg(test)]
    fn boxed(&self, nodes: &[Node]) -> Original {
        Original {
            lo: self.lo,
            hi: self.hi,
            children: match self.kind {
                Kind::Leaf(..) => None,
                Kind::Branch(i) => {
                    Some(Box::new([nodes[i].boxed(nodes), nodes[i + 1].boxed(nodes)]))
                }
            },
        }
    }
}

// Recreate the original boxed layout and traversal on the same median splits.
#[cfg(test)]
struct Original {
    lo: Point,
    hi: Point,
    children: Option<Box<[Original; 2]>>,
}
#[cfg(test)]
impl Original {
    fn bound(&self, x: f32, z: f32) -> f32 {
        (self.lo.0 - x).max(x - self.hi.0).max(0.).powi(2)
            + (self.lo.1 - z).max(z - self.hi.1).max(0.).powi(2)
    }
    fn search(&self, links: &[Link], x: f32, z: f32, best: &mut Point) {
        match &self.children {
            None => {
                for l in links {
                    let next = l.nearest(x, z);
                    if next.0 < best.0 {
                        *best = next
                    }
                }
            }
            Some(children) => {
                let bounds = [children[0].bound(x, z), children[1].bound(x, z)];
                let first = usize::from(bounds[1] < bounds[0]);
                let (a, b) = links.split_at(links.len() / 2);
                for i in [first, 1 - first] {
                    if bounds[i] < best.0 {
                        let links_for_child = if i == 0 { a } else { b };
                        children[i].search(links_for_child, x, z, best)
                    }
                }
            }
        }
    }
}

// Centred, length-limited tangents for country stakes. The city surveys
// instead have explicit derivatives and keep their checkpoint positions.
fn tangent(points: &[Point], i: usize) -> Station {
    let (x, z) = points[i];
    let (a, b) = points[i.saturating_sub(1)];
    let (c, d) = points[(i + 1).min(points.len() - 1)];
    let length = if i == 0 || i + 1 == points.len() {
        (c - a).hypot(d - b)
    } else {
        (x - a).hypot(z - b).min((c - x).hypot(d - z))
    };
    let scale = length / (c - a).hypot(d - b).max(0.01);
    (x, z, (c - a) * scale, (d - b) * scale)
}
// Record the exact index of each authored stake. An interpolated chord
// touching a junction on another street does not add an arm to that fork.
fn survey(stations: &[Station], stakes: &mut Vec<usize>) -> Vec<Pos> {
    let mut points = Vec::with_capacity(32 * (stations.len() - 1) + 1);
    for pair in stations.windows(2) {
        let (x, z, u, v) = pair[0];
        let (a, b, c, d) = pair[1];
        let pieces = 32.max(((a - x).hypot(b - z) / 3.).ceil() as u32);
        stakes.push(points.len());
        points.reserve(pieces as usize + 1);
        for n in 0..pieces {
            let t = n as f32 / pieces as f32;
            let s = 1. - t;
            let h = smooth(t);
            points.push(Pos::new(
                x + (a - x) * h + t * s * (s * u - t * c),
                0.,
                z + (b - z) * h + t * s * (s * v - t * d),
            ));
        }
    }
    let &(x, z, _, _) = stations.last().expect("empty road");
    stakes.push(points.len());
    points.push(Pos::new(x, 0., z));
    points
}
// A shortcut is only a starting subtree, never a guessed nearest link.
// outside is the minimum squared bound of every sibling we bypassed.
const TILE: f32 = 32.;
#[derive(Clone, Copy)]
struct Entry {
    node: u32,
    outside: f32,
}
struct Grid {
    origin: (i32, i32),
    width: usize,
    height: usize,
    entries: Vec<Entry>,
}
impl Grid {
    fn build(nodes: &[Node]) -> Self {
        let root = nodes.len() - 1;
        let area = &nodes[root];
        let origin = (
            (area.lo.0 / TILE).floor() as i32,
            (area.lo.1 / TILE).floor() as i32,
        );
        let width = ((area.hi.0 / TILE).floor() as i32 - origin.0 + 1) as usize;
        let height = ((area.hi.1 / TILE).floor() as i32 - origin.1 + 1) as usize;
        let mut entries = Vec::with_capacity(width * height);
        for j in 0..height {
            for i in 0..width {
                let x = (origin.0 + i as i32) as f32 * TILE;
                let z = (origin.1 + j as i32) as f32 * TILE;
                let mut node = root;
                let mut outside = f32::INFINITY;
                while let Kind::Branch(k) = nodes[node].kind {
                    let a = nodes[k].tile_bound(x, z);
                    let b = nodes[k + 1].tile_bound(x, z);
                    // Stop before the shortcut becomes too narrow to help.
                    // This margin affects hit rate only, never acceptance.
                    if a.max(b) <= a.min(b) + TILE * TILE {
                        break;
                    }
                    outside = outside.min(a.max(b));
                    node = k + usize::from(b < a);
                }
                entries.push(Entry {
                    node: u32::try_from(node).unwrap(),
                    outside,
                });
            }
        }
        Self {
            origin,
            width,
            height,
            entries,
        }
    }
    fn get(&self, x: f32, z: f32) -> Option<Entry> {
        let i = ((x / TILE).floor() as i32).wrapping_sub(self.origin.0) as usize;
        let j = ((z / TILE).floor() as i32).wrapping_sub(self.origin.1) as usize;
        if i >= self.width || j >= self.height {
            return None;
        }
        Some(self.entries[j * self.width + i])
    }
}

pub(super) struct Network {
    nodes: Vec<Node>,
    #[cfg(test)]
    original: Original,
    grid: Option<Grid>,
    links: Vec<Link>,
    routes: Vec<(&'static str, Vec<Pos>)>,
    stakes: Vec<Vec<usize>>,
}
// Both the lane survey and the junction census must see the same stakes.
// Keep town streets last so existing road and job handles remain stable.
fn ground_stakes() -> impl Iterator<Item = (&'static str, &'static [Point])> {
    COUNTRY.iter().chain(TOWN).chain(SUBURBS).copied().chain(
        crate::world::settlement::local_streets()
            .iter()
            .map(|(name, points)| (*name, points.as_slice())),
    )
}

fn network() -> &'static Network {
    static INDEX: OnceLock<Network> = OnceLock::new();
    INDEX.get_or_init(|| {
        let ground = ground_stakes();
        let mut routes = Vec::with_capacity(ROUTES.len() + ground.size_hint().0);
        let mut stakes = Vec::with_capacity(routes.capacity());
        let mut add = |name: &'static str, stations: &[Station]| {
            let mut indices = Vec::with_capacity(stations.len());
            routes.push((name, survey(stations, &mut indices)));
            stakes.push(indices);
        };
        for &(name, stations) in ROUTES {
            add(name, stations);
        }
        for (name, points) in ground {
            let stations: Vec<_> = (0..points.len()).map(|i| tangent(points, i)).collect();
            add(name, &stations);
        }
        Network::build(routes, stakes)
    })
}

impl Network {
    // The port owns the layered route list. Append the two regional spans
    // here, not to the ground index used for terrain cuts and parcels.
    pub(super) fn index(mut routes: Vec<(&'static str, Vec<Pos>)>) -> Self {
        routes.extend(super::structures::flyovers());
        Self::build(routes, Vec::new())
    }

    fn build(routes: Vec<(&'static str, Vec<Pos>)>, stakes: Vec<Vec<usize>>) -> Self {
        let count = routes.iter().map(|(_, points)| points.len() - 1).sum();
        let mut links = Vec::with_capacity(count);
        for (_, points) in &routes {
            for p in points.windows(2) {
                let (dx, dz) = (p[1].x - p[0].x, p[1].z - p[0].z);
                links.push(Link {
                    x: p[0].x,
                    z: p[0].z,
                    dx,
                    dz,
                    inv: 1. / (dx * dx + dz * dz),
                })
            }
        }
        let mut nodes = Vec::new();
        let root = Node::build(&mut links, 0, &mut nodes);
        nodes.push(root);
        // Only the ground survey has stakes. Elevated routes are sparse.
        let grid = (!stakes.is_empty()).then(|| Grid::build(&nodes));
        Network {
            #[cfg(test)]
            original: nodes.last().unwrap().boxed(&nodes),
            nodes,
            grid,
            links,
            routes,
            stakes,
        }
    }
    pub(super) fn routes(&self) -> impl Iterator<Item = (&'static str, &[Pos])> {
        self.routes
            .iter()
            .map(|(name, points)| (*name, points.as_slice()))
    }
    fn search(&self, mut node: usize, x: f32, z: f32, best: &mut Point) {
        // Tail-descend the common single-child case. Recheck the other
        // bound after the first child; equal bounds always go left first.
        loop {
            match self.nodes[node].kind {
                Kind::Leaf(start, end) => {
                    for link in &self.links[start..end] {
                        let next = link.nearest(x, z);
                        if next.0 < best.0 {
                            *best = next;
                        }
                    }
                    return;
                }
                Kind::Branch(k) => {
                    let a = self.nodes[k].bound(x, z);
                    let b = self.nodes[k + 1].bound(x, z);
                    let (near, far, lo, hi) = if b < a {
                        (k + 1, k, b, a)
                    } else {
                        (k, k + 1, a, b)
                    };
                    if hi < best.0 {
                        self.search(near, x, z, best);
                        if hi >= best.0 {
                            return;
                        }
                        node = far;
                    } else if lo < best.0 {
                        node = near;
                    } else {
                        return;
                    }
                }
            }
        }
    }
    fn nearest_squared(&self, x: f32, z: f32, limit2: f32) -> Point {
        let root = self.nodes.len() - 1;
        let mut best = (limit2, 1.);
        if let Some(entry) = self.grid.as_ref().and_then(|g| g.get(x, z)) {
            let node = entry.node as usize;
            // Nested boxes: all ancestors have bounds <= this one. If it
            // beats every skipped sibling, the original DFS enters here
            // first. Accept only if no sibling could subsequently improve it.
            let bound = self.nodes[node].bound(x, z);
            if bound >= limit2 && entry.outside >= limit2 {
                return best;
            }
            if bound < entry.outside && bound < limit2 {
                self.search(node, x, z, &mut best);
                if best.0 <= entry.outside {
                    return best;
                }
                best = (limit2, 1.);
            }
        }
        self.search(root, x, z, &mut best);
        best
    }
    #[cfg(test)]
    fn reference(&self, x: f32, z: f32, limit: f32) -> f32 {
        let mut best = (limit * limit, 1.);
        self.original.search(&self.links, x, z, &mut best);
        best.0.sqrt() * best.1
    }
    pub(super) fn nearest(&self, x: f32, z: f32, limit: f32) -> f32 {
        let best = self.nearest_squared(x, z, limit * limit);
        best.0.sqrt() * best.1
    }
}
/// Unrelated lists are never joined. X/Z in metres, Y=0; safe to use
/// when compiling parcels, before any elevation query is possible.
pub fn road_routes() -> impl Iterator<Item = (&'static str, &'static [Pos])> {
    network().routes()
}
/// Outgoing collector arms at shared survey stakes. A close pass of two
/// interpolated roads (or a different layer) is not a junction.
pub(in crate::world) fn junction_arms(suburban: bool) -> Vec<(&'static [Pos], usize, isize)> {
    let net = network();
    let mut degree = std::collections::BTreeMap::<_, usize>::new();
    let key = |p: Pos| ((p.x + 0.).to_bits(), (p.z + 0.).to_bits());
    let streets = net.routes().zip(&net.stakes);
    for ((_, route), indices) in streets {
        for &i in indices {
            *degree.entry(key(route[i])).or_default() +=
                usize::from(i > 0) + usize::from(i + 1 < route.len());
        }
    }
    let mut arms = Vec::new();
    let start = ROUTES.len() + COUNTRY.len() + TOWN.len();
    let collectors = start..start + SUBURBS.len();
    for (id, ((_, route), indices)) in net.routes().zip(&net.stakes).enumerate() {
        if collectors.contains(&id) != suburban {
            continue;
        }
        for &i in indices {
            let p = route[i];
            if degree[&key(p)] >= 3 && !super::downtown(p.x, p.z) {
                for step in [-1, 1] {
                    if i.checked_add_signed(step).is_some_and(|n| n < route.len()) {
                        arms.push((route, i, step));
                    }
                }
            }
        }
    }
    arms
}

// Grade, foundations and paint often query the same ground survey point
// with different caps. Keep the squared result: a rounded sqrt cannot tell
// a hit just inside the cap from a miss. Port decks use a separate index.
#[derive(Clone, Copy)]
struct Probe {
    key: (u32, u32),
    limit2: f32,
    best: Point,
}

pub(super) fn nearest(x: f32, z: f32, limit: f32) -> f32 {
    thread_local! {
        static LAST: std::cell::Cell<Option<Probe>> = const { std::cell::Cell::new(None) };
    }
    let key = (x.to_bits(), z.to_bits());
    let limit2 = limit * limit;
    if let Some(p) = LAST.get()
        && p.key == key
    {
        // Search only replaces a strictly worse candidate, so equality
        // retains the initial positive sign, even for a negative offset.
        if limit2 <= p.best.0 {
            return limit2.sqrt();
        }
        if p.best.0 < p.limit2 && p.best.0 < limit2 {
            return p.best.0.sqrt() * p.best.1;
        }
    }
    let best = network().nearest_squared(x, z, limit2);
    LAST.set(Some(Probe { key, limit2, best }));
    best.0.sqrt() * best.1
}
#[cfg(test)]
pub(super) fn brute(x: f32, z: f32) -> f32 {
    network()
        .links
        .iter()
        .map(|l| l.nearest(x, z).0)
        .fold(f32::INFINITY, f32::min)
        .sqrt()
}

#[test]
fn regional_arcs_keep_their_stakes_and_forks() {
    let net = network();
    let arms = junction_arms(true);
    let local = junction_arms(false);
    for (name, gate) in [
        ("Clockmarket Pike", (1743., -6500.)),
        ("Sunwake Highway", (4657., -6500.)),
        ("Sunhaven Highway", (3200., -5090.)),
        ("South Lantern Way", (3200., -7915.)),
        ("Sundown Freight Road", (-8656., 800.)),
        ("Redstone Highway", (-5744., 800.)),
        ("Lode Canyon", (-7200., 2256.)),
        ("Ore Highway", (-7200., -656.)),
    ] {
        let (_, route) = road_routes().find(|r| r.0 == name).unwrap();
        let end = if (route[0].x, route[0].z) == gate {
            0
        } else {
            route.len() - 1
        };
        assert_eq!((route[end].x, route[end].z), gate, "{name}");
        // A simple two-arm continuation (Headframe Avenue) isn't a fork.
        let fork = name != "Lode Canyon";
        assert_eq!(
            arms.iter()
                .any(|&(r, i, _)| std::ptr::eq(r, route) && i == end),
            fork,
            "{name}"
        );
        assert_eq!(
            local.iter().any(|&(r, i, _)| (r[i].x, r[i].z) == gate),
            fork,
            "{name}"
        );
        let (x, z) = (gate.0 + 11.25, gate.1 - 8.5);
        let d = brute(x, z);
        for limit in [3., 32., f32::INFINITY] {
            assert!(
                (net.nearest(x, z, limit).abs() - d.min(limit)).abs() < 0.002,
                "{name}"
            );
        }
    }
    assert_eq!(net.stakes.len(), net.routes.len());
    for ((name, path), ((_, route), indices)) in
        ground_stakes().zip(net.routes().zip(&net.stakes).skip(ROUTES.len()))
    {
        assert_eq!(path.len(), indices.len(), "{name}");
        for (&point, &i) in path.iter().zip(indices) {
            assert_eq!((route[i].x, route[i].z), point, "{name}");
        }
    }
}

#[test]
fn every_metre_of_deep_edge_blocks_entry_and_recovers_to_a_walkable_exit() {
    use super::{drive_height, height, port, solid};
    use crate::world::walk;
    // Trace all four neighbours of every metre cell, including the headwall,
    // widening returns and both sides and tips of the three pier cutouts.
    // The open sea at x=5000 is a map limit, not a walkable bank.
    let open = |x, z| port::deep(x, z) && port::landing(x, z).is_none();
    let mut edges = 0;
    for i in 4480..5000 {
        for j in 190..290 {
            let (x, z) = (i as f32 + 0.5, j as f32 + 0.5);
            if !open(x, z) {
                continue;
            }
            let y = height(x, z);
            assert_eq!(drive_height(x, z, y), y);
            assert!(solid(Pos::new(x, y + 0.62, z)), "wet tyre at {x},{z}");
            for (dx, dz) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                let (u, v) = (x + dx, z + dz);
                if u > 5000. || open(u, v) {
                    continue;
                }
                edges += 1;
                let h = port::landing(u, v).unwrap_or_else(|| height(u, v));
                let bank = Pos::new(u, h, v);
                assert_eq!(crate::world::contact(bank, 0), Some(h), "{bank:?}");
                let stop = walk(bank, -dx, -dz, 0);
                assert!(
                    !open(stop.x, stop.z) && stop.dist(bank) < 0.51,
                    "{bank:?} → {stop:?}"
                );
                let wet = Pos::new(x, y, z);
                let safe = port::rescue(wet).expect("immersed feet");
                assert_eq!(walk(wet, 0., 0., 0), safe, "{wet:?}");
                assert_eq!(port::stranded(safe), None);
                let sign = (safe.z - 240.).signum();
                let dry = walk(safe, 0., sign * 3., 0);
                assert!(
                    dry.y == 0. && dry.dist(safe) > 2.9,
                    "{wet:?} → {safe:?} → {dry:?}"
                );
            }
        }
    }
    // Two 516 m banks, 92 m of end/return walls, 2*(14+14+22) m pier sides.
    assert_eq!(edges, 1224);
}

#[test]
fn marina_to_pier_kitchen_and_basin_landing_after_dark() {
    use crate::world::{interact, prompt, walk};
    let mut g = crate::fresh(1);
    g.tick = 450 * 970;
    let landing = crate::ferry::landing();
    let west = Pos::new(4736., 0., 263.);
    let kitchen = Pos::new(4768., 0., 283.);
    let route = [
        west,
        Pos::new(west.x, 0., 282.),
        Pos::new(kitchen.x, 0., 282.),
        kitchen,
        Pos::new(kitchen.x, 0., 282.),
        Pos::new(landing.x, 0., 282.),
        landing,
    ];
    g.players[0].pos = west;
    g.players[0].hp = 85;
    let cash = g.players[0].cash;
    let mut scene = Vec::new();
    crate::world::blocks(&g, 0, &mut scene);
    let hulls = scene
        .iter()
        .filter(|b| b.color == 0x48718b && b.pos.dist(west) < 15.)
        .count();
    assert_eq!(hulls, 2);
    assert!(
        scene
            .iter()
            .any(|b| b.color == 0xffdf91 && b.pos.dist(kitchen) < 3.)
    );
    for &goal in route.iter().chain(route.iter().rev().skip(1)) {
        let p = g.players[0].pos;
        let q = walk(p, goal.x - p.x, goal.z - p.z, g.tick);
        assert!(
            q.dist(goal) < 0.05 && q.y == 0.,
            "{p:?} → {q:?}, wanted {goal:?}"
        );
        g.players[0].pos = q;
        g.tick += (p.dist(q) * 10.).ceil() as u64;
        assert!(crate::env::light(g.tick) < 0.2);
        if goal == kitchen {
            assert!(prompt(&g, 0).unwrap().contains("fish supper"));
            assert!(interact(&mut g, 0));
            assert_eq!((g.players[0].hp, g.players[0].cash), (100, cash - 6));
        } else if goal == landing || goal == west {
            assert!(crate::ferry::prompt(&g, 0).is_some());
        }
    }
    // Two dry exits from the public promenade, independent of the boats.
    for x in [west.x, landing.x] {
        let q = walk(Pos::new(x, 0., 282.), 0., 12., g.tick);
        assert!(q.z > 293.9 && q.y == 0.);
    }
}

#[test]
fn quay_jumps_recover_but_the_customs_fence_has_no_shortcut() {
    use crate::world::{motion, walk};
    for (x, z, sign) in [
        (4736., 262.2, -1.),
        (4780., 262.2, -1.),
        (4940., 264.2, -1.),
        (4772., 199.8, 1.),
    ] {
        let mut p = crate::model::Player {
            pos: Pos::new(x, 0., z),
            ..Default::default()
        };
        let mut crossed = false;
        for tick in 0..48 {
            motion(&mut p, 0., sign * 0.2, tick == 0, tick);
            crossed |= p.gait.airborne && (p.pos.z - z) * sign > 4.3;
            if crossed && !p.gait.airborne {
                break;
            }
        }
        assert!(crossed && !p.gait.airborne && !p.perched, "{:?}", p.pos);
        assert!(!super::port::deep(p.pos.x, p.pos.z));
        assert_eq!(p.msg, "Back on the quay • deep water");
        assert_eq!(walk(p.pos, 0., -sign * 3., 0).y, 0.);
    }
    for (x, z, dx, dz) in [
        (4756., 134., 0., 12.),
        (4768., 178., -12., 0.),
        (4760., 196., 0., -12.),
        (4699., 160., 12., 0.),
    ] {
        let start = Pos::new(x, 0., z);
        let stop = walk(start, dx, dz, 0);
        assert!(stop.dist(start) < 2., "{start:?} → {stop:?}");
        assert!(super::solid(Pos::new(x + dx / 6., 0.62, z + dz / 6.)));
    }
}

#[test]
fn repeated_caps_preserve_signed_chord_and_misses() {
    for i in -45..=45 {
        let x = i as f32 * 187.25;
        for z in [-6400., -960., -3., -0., 0., 3., 120., 7250.] {
            let full = network().nearest(x, z, f32::INFINITY).abs();
            for cap in [
                33.,
                450.,
                95.,
                f32::INFINITY,
                full,
                full.next_up(),
                0.,
                285.,
            ] {
                assert_eq!(
                    nearest(x, z, cap).to_bits(),
                    network().reference(x, z, cap).to_bits(),
                    "{x},{z} cap {cap}"
                );
            }
        }
    }
}

#[test]
fn opposite_sign_ties_and_tile_edges_match_original() {
    // Equal bounds on two parallel runs, with opposite signed offsets.
    let routes = [-4., 4.].map(|z| {
        (
            "parallel",
            (-80..=80).map(|i| Pos::new(i as f32 * 4., 0., z)).collect(),
        )
    });
    let net = Network::build(routes.into(), vec![vec![], vec![]]);
    for i in -11..=11 {
        let edge = i as f32 * TILE;
        for x in [edge.next_down(), edge, edge.next_up()] {
            for z in [-0., 0., 4., -4., 0.001, -0.001] {
                for cap in [4., 4_f32.next_up(), f32::INFINITY] {
                    assert_eq!(
                        net.nearest(x, z, cap).to_bits(),
                        net.reference(x, z, cap).to_bits()
                    );
                }
            }
        }
    }
}

#[test]
#[ignore = "release timing and exact full-survey comparison; run serially with --nocapture"]
fn survey_search_cost() {
    use std::{hint::black_box, time::Instant};
    let net = network();
    let mut verges = Vec::new();
    for (_, road) in net.routes() {
        for pair in road.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let len = a.dist(b);
            if len < 0.01 {
                continue;
            }
            let (dx, dz) = ((b.x - a.x) / len, (b.z - a.z) / len);
            for j in 0..len.ceil() as usize {
                let (x, z) = (a.x + j as f32 * dx, a.z + j as f32 * dz);
                let d = if super::downtown(x, z) { 7.55 } else { 7. };
                for side in [-1., 1.] {
                    verges.push((x + side * dz * d, z - side * dx * d, f32::INFINITY));
                }
            }
        }
    }
    let grid: Vec<_> = (-400..400)
        .flat_map(|j| {
            (-500..500).map(move |i| {
                let cap = [33., 450., f32::INFINITY][(i + 500) as usize % 3];
                (i as f32 * 20., j as f32 * 20., cap)
            })
        })
        .collect();
    for (name, points) in [("verges", verges), ("grid", grid)] {
        for &(x, z, cap) in &points {
            assert_eq!(
                net.nearest(x, z, cap).to_bits(),
                net.reference(x, z, cap).to_bits(),
                "{x},{z} cap {cap}"
            );
        }
        let mut times = [Vec::new(), Vec::new()];
        for round in 0..7 {
            for method in [round % 2, 1 - round % 2] {
                let start = Instant::now();
                if method == 0 {
                    for &(x, z, cap) in &points {
                        black_box(net.reference(x, z, cap));
                    }
                } else {
                    for &(x, z, cap) in &points {
                        black_box(net.nearest(x, z, cap));
                    }
                }
                times[method].push(start.elapsed());
            }
        }
        for (label, mut runs) in ["recursive", "indexed"].into_iter().zip(times) {
            runs.sort();
            eprintln!(
                "{name} {label}: {} queries median {:?} ({runs:?})",
                points.len(),
                runs[3]
            );
        }
    }
}
