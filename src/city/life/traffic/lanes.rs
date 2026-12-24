//! Junction overlay on drive's two-way survey lanes. A directed arm is one
//! side of a junction; its inbound and outbound lanes have opposite offsets.
//! Reconstruct the movement from fleet handle + pose, including after reload.
use super::*;
use std::collections::HashMap;
use std::sync::OnceLock;

struct Street<'a> {
    points: &'a [Pos],
    metres: Vec<f32>,
}

impl Street<'_> {
    fn at(&self, s: f32) -> Pos {
        let i = self
            .metres
            .partition_point(|&m| m < s)
            .clamp(1, self.points.len() - 1);
        let t = (s - self.metres[i - 1]) / (self.metres[i] - self.metres[i - 1]);
        mix(self.points[i - 1], self.points[i], t)
    }
}
fn mix(a: Pos, b: Pos, t: f32) -> Pos {
    Pos::new(
        a.x + (b.x - a.x) * t,
        a.y + (b.y - a.y) * t,
        a.z + (b.z - a.z) * t,
    )
}

// Never infer a connection from two near endpoints or matching tile IDs.
fn intersection(a: Pos, b: Pos, c: Pos, d: Pos) -> Option<(Pos, f32, f32)> {
    let (x, z) = (b.x - a.x, b.z - a.z);
    let (u, v) = (d.x - c.x, d.z - c.z);
    let det = x * v - z * u;
    let (dx, dz) = (c.x - a.x, c.z - a.z);
    let t = (dx * v - dz * u) / det;
    let q = (dx * z - dz * x) / det;
    if !(0.0..=1.).contains(&t) || !(0.0..=1.).contains(&q) {
        return None;
    }
    // Most chord pairs miss. Defer both hypots until the parameters fit.
    if det.abs() <= 0.72 * a.dist(b) * c.dist(d) {
        return None;
    }
    let p = mix(a, b, t);
    ((p.y - mix(c, d, q).y).abs() <= 0.65).then_some((p, t, q))
}

#[cfg(test)]
mod build_tests;
pub(super) use routing::plan;
mod routing;

struct Arm {
    road: usize,
    at: f32,
    sign: f32,
    // (next junction, inbound arm there), along this uninterrupted survey.
    next: Option<(usize, usize)>,
    exits: Vec<Movement>,
}
impl Arm {
    // The cubic and turn classification only use XZ. Drape stored samples,
    // not the intermediate handles or direction probes.
    fn offset(&self, roads: &[Street<'_>], d: f32, offset: f32) -> Pos {
        let r = &roads[self.road];
        let s = self.at + d * self.sign;
        let a = r.at(s - self.sign);
        let b = r.at(s + self.sign);
        drive::offset(r.at(s), a, b, offset, 0.)
    }

    fn lane(&self, roads: &[Street<'_>], d: f32, offset: f32) -> Pos {
        let p = self.offset(roads, d, offset);
        ground(p.x, p.z)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Right,
    Left,
    Through,
}

struct Movement {
    to: usize,
    class: Turn,
    path: Vec<Pos>,
}
impl Movement {
    fn build(
        roads: &[Street<'_>],
        from: &Arm,
        exit: &Arm,
        to: usize,
        receiving: &[Pos; 6],
    ) -> Self {
        let turn = from.road != exit.road;
        let start = from.offset(roads, 10., 0.);
        let end = exit.offset(roads, 10., 0.);
        let p = roads[from.road].at(from.at);
        let right = (p.z - start.z) * (end.x - p.x) > (p.x - start.x) * (end.z - p.z);
        // Fan out into the curb pocket for right turns, the median pocket
        // for left turns. Stay on our half even at the narrowest point.
        let pocket = if !turn {
            2.2
        } else if right {
            3.45
        } else {
            1.45
        };
        let mut path = Vec::with_capacity(32);
        for d in (5..=16).rev() {
            let side = 2.2 + (pocket - 2.2) * ((32. - 2. * d as f32) / 16.).min(1.);
            path.push(from.lane(roads, 2. * d as f32, -side));
        }
        // Cubic with tangent-aligned ends. Both turning and through traffic
        // feed the *same* receiving lane, not separate crossing circuits.
        // On shallow rights the curb-side corner can leave both streets
        // before the merge. Carry the pocket farther into the junction,
        // tapering back to the shorter handles for tight turns.
        let control = if turn && right {
            let dot = (p.x - start.x) * (end.x - p.x) + (p.z - start.z) * (end.z - p.z);
            let cosine = dot / (start.dist(p) * p.dist(end)).max(0.001);
            5. - 2. * (3. * cosine).clamp(0., 1.)
        } else {
            5.
        };
        let a = path[11];
        let b = from.offset(roads, control, -pocket);
        let c = exit.offset(roads, control, 2.2);
        let d = exit.offset(roads, 10., 2.2);
        for k in 1..=12 {
            let t = k as f32 / 12.;
            let mid = mix(b, c, t);
            let q = mix(mix(mix(a, b, t), mid, t), mix(mid, mix(c, d, t), t), t);
            path.push(ground(q.x, q.z));
        }
        path.extend_from_slice(receiving);
        let class = if !turn {
            Turn::Through
        } else if right {
            Turn::Right
        } else {
            Turn::Left
        };
        Self { to, class, path }
    }
}
struct Junction {
    center: Pos,
    signal: Option<Crossing>,
    arms: Vec<Arm>,
}
// Sample position, junction and exit arm for the incident lookup.
type OutboundSample = (Pos, usize, usize);
#[derive(Default)]
struct Graph {
    // Fleet roads are rail-safe fragments. Service posts use the original
    // survey and its unbroken metre scale, not fragment-local distances.
    fragments: Vec<(usize, usize, usize)>,
    outbound: HashMap<(i32, i32), Vec<OutboundSample>>,
    nodes: Vec<Junction>,
    nearby: HashMap<(i32, i32), Vec<usize>>,
    // Directed running lanes between exit tapers and downstream pockets.
    links: HashMap<(i32, i32), Vec<(Pos, Pos)>>,
}
fn bin(p: Pos) -> (i32, i32) {
    ((p.x / 36.).floor() as i32, (p.z / 36.).floor() as i32)
}
fn graph() -> &'static Graph {
    static GRAPH: OnceLock<Graph> = OnceLock::new();
    GRAPH.get_or_init(|| Graph::build(world::road_routes().map(|(_, r)| r)))
}
fn rail_buffer(p: &Pos) -> bool {
    p.z.abs() <= 12. || (p.z + 960.).abs() <= 12. || (p.x + 480.).abs() <= 12.
}

impl Graph {
    // Each node is registered in all nine cells within one bin of its
    // centre. Preserve the exact spacing test and first-survey priority.
    fn has_neighbor(&self, p: Pos) -> bool {
        self.nearby
            .get(&bin(p))
            .is_some_and(|ids| ids.iter().any(|&id| self.nodes[id].center.dist(p) < 36.))
    }

    fn build<'a>(survey: impl Iterator<Item = &'a [Pos]>) -> Self {
        let mut graph = Self::default();
        let mut roads = Vec::new();
        // Same cuts and minimum length as drive::lanes. Ordinary survey Y
        // is zero: drape on the bare street, never on an overhead span.
        for (survey_id, road) in survey.enumerate() {
            let mut start = 0;
            for points in road.split(rail_buffer) {
                if points.len() < 2 {
                    start += points.len() + 1;
                    continue;
                }
                let mut metres = Vec::with_capacity(points.len());
                metres.push(0.);
                for w in points.windows(2) {
                    metres.push(metres.last().unwrap() + w[0].dist(w[1]));
                }
                if *metres.last().unwrap() >= 110. {
                    graph
                        .fragments
                        .push((survey_id, start, start + points.len() - 1));
                    roads.push(Street { points, metres });
                }
                start += points.len() + 1;
            }
        }
        // Chords are <=5 m. Index their bounding cells, not all road pairs.
        let mut cells: HashMap<_, Vec<(usize, usize)>> = HashMap::new();
        let mut order = vec![Vec::new(); roads.len()];
        for (r, road) in roads.iter().enumerate() {
            for (i, w) in road.points.windows(2).enumerate() {
                let (a, b) = (w[0], w[1]);
                let (x, z) = bin(a);
                let (u, v) = bin(b);
                for col in x.min(u)..=x.max(u) {
                    for row in z.min(v)..=z.max(v) {
                        let cell = cells.entry((col, row)).or_default();
                        for &(s, k) in cell.iter() {
                            if s == r {
                                continue;
                            }
                            let other = &roads[s];
                            let (c, d) = (other.points[k], other.points[k + 1]);
                            let Some((p, t, q)) = intersection(a, b, c, d) else {
                                continue;
                            };
                            if graph.has_neighbor(p) {
                                continue;
                            }
                            let mut arms = Vec::new();
                            for (id, at) in [
                                (r, road.metres[i] + t * a.dist(b)),
                                (s, other.metres[k] + q * c.dist(d)),
                            ] {
                                let length = *roads[id].metres.last().unwrap();
                                for (sign, room) in [(-1., at), (1., length - at)] {
                                    if room >= 40. {
                                        arms.push(Arm {
                                            road: id,
                                            at,
                                            sign,
                                            next: None,
                                            exits: Vec::new(),
                                        });
                                    }
                                }
                            }
                            if arms.len() < 3 {
                                continue;
                            }
                            let center = ground(p.x, p.z);
                            let signal = streets()
                                .crossings
                                .iter()
                                .find(|j| (j.center.x - p.x).abs() < 1. && j.center.dist(p) < 1.)
                                .copied();
                            let id = graph.nodes.len();
                            for (n, arm) in arms.iter().enumerate() {
                                order[arm.road].push((arm.at, id, n));
                            }
                            let (x, z) = bin(p);
                            for i in x - 1..=x + 1 {
                                for j in z - 1..=z + 1 {
                                    graph.nearby.entry((i, j)).or_default().push(id);
                                }
                            }
                            graph.nodes.push(Junction {
                                center,
                                signal,
                                arms,
                            });
                        }
                        cell.push((r, i));
                    }
                }
            }
        }
        for list in &mut order {
            // At a shared station the minus arm precedes the plus arm.
            list.sort_by(|a, b| a.0.total_cmp(&b.0));
            for pair in list.windows(2) {
                let [(_, a, i), (_, b, j)] = [pair[0], pair[1]];
                if a != b && graph.nodes[a].arms[i].sign > 0. && graph.nodes[b].arms[j].sign < 0. {
                    graph.nodes[a].arms[i].next = Some((b, j));
                    graph.nodes[b].arms[j].next = Some((a, i));
                }
            }
        }
        let mut samples = Vec::new();
        for (node, j) in graph.nodes.iter().enumerate() {
            for (exit, arm) in j.arms.iter().enumerate() {
                let length = arm.next.map_or(40., |(next, inbound)| {
                    (graph.nodes[next].arms[inbound].at - arm.at).abs()
                });
                // Match reports to directed lanes along the survey, not to
                // chords between distant junction centres.
                samples.clear();
                for d in (4..length.ceil() as usize).step_by(3) {
                    let p = arm.lane(&roads, d as f32, 2.2);
                    samples.push(p);
                    graph
                        .outbound
                        .entry(bin(p))
                        .or_default()
                        .push((p, node, exit));
                }
                if arm.next.is_none() {
                    continue;
                }
                // Links start at outbound sample 4 (16 m) and aim two
                // samples ahead. Keep the original strict fractional cutoff.
                for (s, w) in (16..).step_by(3).zip(samples.windows(3).skip(4)) {
                    if s as f32 >= length - 26. {
                        break;
                    }
                    graph.links.entry(bin(w[0])).or_default().push((w[0], w[2]));
                }
            }
        }
        for j in &mut graph.nodes {
            // Every inbound movement to an exit shares its 12..22 m tail.
            let receiving: Vec<[Pos; 6]> = j
                .arms
                .iter()
                .map(|exit| std::array::from_fn(|k| exit.lane(&roads, 2. * (k + 6) as f32, 2.2)))
                .collect();
            for i in 0..j.arms.len() {
                j.arms[i].exits = j
                    .arms
                    .iter()
                    .enumerate()
                    .filter(|(n, _)| *n != i)
                    .map(|(n, exit)| Movement::build(&roads, &j.arms[i], exit, n, &receiving[n]))
                    .collect();
            }
        }
        graph
    }
}

// The pocket entrance is a fixed cross-street staging point. Return the
// receiving survey and its fragment bounds so departures cannot cross rail cuts.
pub(in crate::city::life) struct ServiceTurn {
    pub survey: (usize, usize, usize),
    pub at: f32,
    pub sign: f32,
    pub path: &'static [Pos],
    pub through: bool,
    pub inbound: (usize, usize),
    pub next: Option<((usize, usize), f32)>,
}
pub(in crate::city::life) fn service_turns() -> impl Iterator<Item = ServiceTurn> {
    let map = graph();
    map.nodes.iter().enumerate().flat_map(move |(node, j)| {
        j.arms.iter().enumerate().flat_map(move |(arm, a)| {
            a.exits.iter().map(move |m| {
                let exit = &j.arms[m.to];
                ServiceTurn {
                    through: m.class == Turn::Through,
                    survey: map.fragments[exit.road],
                    at: exit.at,
                    sign: exit.sign,
                    path: &m.path[..24],
                    inbound: (node, arm),
                    next: exit
                        .next
                        .map(|(n, i)| ((n, i), (map.nodes[n].arms[i].at - exit.at).abs())),
                }
            })
        })
    })
}

impl Junction {
    fn route(&self, from: usize, id: usize) -> &Movement {
        // Stable route classes: prefer a right, left or through movement.
        // Prefer continuing streets over turnarounds. A survey endpoint
        // without an opposite arm cannot supply a phantom straight exit.
        let preferred = [Turn::Right, Turn::Left, Turn::Through][id % 3];
        self.arms[from]
            .exits
            .iter()
            .min_by_key(|m| {
                (
                    self.arms[m.to].next.is_none(),
                    m.class != preferred,
                    m.class == Turn::Through,
                    m.to,
                )
            })
            .unwrap()
    }

    fn green(&self, g: &Game, yaw: f32) -> bool {
        self.signal.is_none_or(|j| {
            let align = j.headings.map(|h| (h - yaw).cos().abs());
            let axis = usize::from(align[1] > align[0]);
            override_light(g, j.center, j.light(g.tick, axis)) == Light::Green
        })
    }

    fn held(
        &self,
        g: &Game,
        id: usize,
        m: &Movement,
        choice: i32,
        district: &[Option<(Car, usize)>],
    ) -> bool {
        choice < 0 || !self.green(g, g.cars[id].yaw) || self.reserved(g, id, m, district)
    }

    fn reserved(
        &self,
        g: &Game,
        id: usize,
        m: &Movement,
        district: &[Option<(Car, usize)>],
    ) -> bool {
        let p = self.center;
        let radius = g.cars[id].pos.dist(p);
        // A committed body owns the box up to the tail clearance. Also
        // reserve a car length beyond the merge before crossing the line.
        // A queue on a steep exit can be a storey above the centre.
        // Keep the original horizontal footprint, but compare heights at
        // the nearest point on the receiving lane. The last two segments
        // supply grade beyond the merge without extending the reservation.
        let blocks = |b: &Car| {
            if (b.pos.y - p.y).abs() < 1.8 && b.pos.dist(p) < 9. {
                return true;
            }
            if !m.path[22..28].iter().any(|&q| b.pos.dist(q) < 2.8) {
                return false;
            }
            let mut nearest = m.path[22];
            for pair in m.path[22..].windows(2) {
                let (a, end) = (pair[0], pair[1]);
                let (x, z) = (end.x - a.x, end.z - a.z);
                let along = (b.pos.x - a.x) * x + (b.pos.z - a.z) * z;
                let t = (along / (x * x + z * z).max(0.0001)).clamp(0., 1.);
                let q = mix(a, end, t);
                if b.pos.dist(q) < b.pos.dist(nearest) {
                    nearest = q;
                }
            }
            (b.pos.y - nearest.y).abs() < 1.8
        };
        for (other, b) in g.cars.iter().enumerate() {
            if other == id || (b.pos.x - p.x).abs() > 23. || (b.pos.z - p.z).abs() > 23. {
                continue;
            }
            if blocks(b) {
                return true;
            }
            if (b.pos.y - p.y).abs() > 1.8 {
                continue;
            }
            // Nearest eligible nose wins, with a stable tie break. A red
            // approach cannot keep the green approach waiting forever.
            let r = b.pos.dist(p);
            if b.traffic && r < 18. && (r, other) < (radius, id) && self.green(g, b.yaw) {
                let (s, c) = b.yaw.sin_cos();
                if (p.x - b.pos.x) * s + (p.z - b.pos.z) * c > 0.87 * r {
                    return true;
                }
            }
        }
        district.iter().flatten().any(|(b, _)| blocks(b))
            || (jade(p) && vehicles(g).iter().flatten().any(|(b, _)| blocks(b)))
            || g.players
                .iter()
                .any(|u| u.car.is_none() && (u.pos.y - p.y).abs() < 1.8 && u.pos.dist(p) < 7.)
    }
}

impl Graph {
    fn running(&self, c: &Car) -> Option<Pos> {
        let mut best = 6.;
        let mut result = None;
        let (s, k) = c.yaw.sin_cos();
        let (x, z) = bin(Pos::new(c.pos.x - 3., 0., c.pos.z - 3.));
        let (u, v) = bin(Pos::new(c.pos.x + 3., 0., c.pos.z + 3.));
        for i in x..=u {
            for j in z..=v {
                let Some(samples) = self.links.get(&(i, j)) else {
                    continue;
                };
                for &(p, aim) in samples {
                    let d = (p.x - c.pos.x).powi(2) + (p.z - c.pos.z).powi(2);
                    if d < best
                        && (p.y - c.pos.y).abs() < 0.95
                        && (aim.x - p.x) * s + (aim.z - p.z) * k > 5.
                    {
                        result = Some(aim);
                        best = d;
                    }
                }
            }
        }
        result
    }
    #[cfg(test)]
    fn locate(&self, id: usize, c: &Car) -> Option<(&Junction, &Movement, usize)> {
        self.locate_with(id, c, 0)
    }
    fn locate_with(
        &self,
        id: usize,
        c: &Car,
        choice: i32,
    ) -> Option<(&Junction, &Movement, usize)> {
        let (s, k) = c.yaw.sin_cos();
        let mut best = 7.;
        let mut result = None;
        for &node in self.nearby.get(&bin(c.pos))? {
            let j = &self.nodes[node];
            if c.pos.dist(j.center) > 33. {
                continue;
            }
            for from in 0..j.arms.len() {
                let m = routing::chosen(j, node, from, choice).unwrap_or_else(|| j.route(from, id));
                for (i, w) in m.path.windows(2).take(27).enumerate() {
                    let dx = w[0].x - c.pos.x;
                    let dz = w[0].z - c.pos.z;
                    let d = dx * dx + dz * dz;
                    if d >= best || (w[0].y - c.pos.y).abs() > 0.95 {
                        continue;
                    }
                    let dot = ((w[1].x - w[0].x) * s + (w[1].z - w[0].z) * k)
                        / w[0].dist(w[1]).max(0.001);
                    let score = d + 9. * (1. - dot);
                    if dot > 0.65 && score < best {
                        best = score;
                        result = Some((j, m, i));
                    }
                }
            }
        }
        result
    }
}

pub(super) fn guide(g: &Game, id: usize, cmd: &mut Input, district: &[Option<(Car, usize)>]) {
    let c = &g.cars[id];
    let map = graph();
    let choice = routing::choice(g, id);
    let Some((j, m, i)) = map.locate_with(id, c, choice) else {
        if let Some(aim) = map.running(c) {
            let angle = (aim.x - c.pos.x).atan2(aim.z - c.pos.z) - c.yaw;
            cmd.turn = (angle.sin() * 3.4).clamp(-1., 1.);
        }
        return;
    };
    let mut n = i;
    let look = if m.class != Turn::Through { 3.6 } else { 5. };
    while n + 1 < m.path.len() && c.pos.dist(m.path[n]) < look {
        n += 1;
    }
    let aim = m.path[n];
    let angle = (aim.x - c.pos.x).atan2(aim.z - c.pos.z) - c.yaw;
    cmd.turn = (angle.sin() * 3.6).clamp(-1., 1.);
    let d = c.pos.dist(j.center);
    if m.class != Turn::Through {
        let cap = (3.6_f32.powi(2) + 5. * (d - 11.).max(0.)).sqrt();
        cmd.forward = cmd.forward.min(((cap - c.speed) * 0.8).clamp(-1., 1.));
    }
    // Do not recheck the light halfway through a turn. Keep the pilot's
    // upstream speed limits and the fleet governor's obstacle brakes.
    if i <= 12 && d >= 9. && j.held(g, id, m, choice, district) {
        brake(cmd, c, d - 11.);
    }
}

// Count ordered pairs of distinct arms, independently of generated paths.
#[cfg(test)]
fn expected_movements(map: &Graph) -> usize {
    assert!(!map.nodes.is_empty());
    map.nodes
        .iter()
        .map(|j| {
            let n = j.arms.len();
            assert!((3..=4).contains(&n));
            n * (n - 1)
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn north(z: f32) -> Car {
        Car {
            pos: ground(2.2, z),
            traffic: true,
            ..Default::default()
        }
    }

    // Revisit raw crossings before the compiler discards short fragments.
    // One centimetre key per site, not one rejection per chord/bin pair.
    fn exclusions(map: &Graph) {
        let key = |p: Pos| ((p.x * 100.).round() as i32, (p.z * 100.).round() as i32);
        let mut sites = BTreeMap::new();
        #[derive(Clone, Copy, Default)]
        struct Room {
            at: f32,
            length: f32,
        }
        impl Room {
            fn arms(self, delta: f32) -> usize {
                let at = self.at + delta;
                usize::from(at >= 40.) + usize::from(self.length - at >= 40.)
            }
        }
        type Candidate = (usize, Pos, Pos, Room);
        let mut cells: HashMap<_, Vec<Candidate>> = HashMap::new();
        for (id, (_, road)) in world::road_routes().enumerate() {
            let mut room = vec![Room::default(); road.len()];
            let mut start = 0;
            for run in road.split(rail_buffer) {
                let len: f32 = run.windows(2).map(|w| w[0].dist(w[1])).sum();
                let mut at = 0.;
                for (i, w) in run.windows(2).enumerate() {
                    room[start + i] = Room { at, length: len };
                    at += w[0].dist(w[1]);
                }
                start += run.len() + 1;
            }
            for (i, w) in road.windows(2).enumerate() {
                let (a, b) = (w[0], w[1]);
                let (x, z) = bin(a);
                let (u, v) = bin(b);
                for col in x.min(u)..=x.max(u) {
                    for row in z.min(v)..=z.max(v) {
                        let bucket = cells.entry((col, row)).or_default();
                        for &(other, c, d, status) in bucket.iter() {
                            if id != other
                                && let Some((p, t, q)) = intersection(a, b, c, d)
                            {
                                // Rank rail cuts and short fragments below
                                // all eligible fragments (2–4 usable arms).
                                let length = room[i].length.min(status.length);
                                let rank = if length < 110. {
                                    usize::from(length > 0.)
                                } else {
                                    room[i].arms(t * a.dist(b)) + status.arms(q * c.dist(d))
                                };
                                // Multiple surveys can meet at one stake. The
                                // first eligible pair owns the junction.
                                let entry = sites.entry(key(p)).or_insert((p, rank));
                                if entry.1 < 3 && rank > entry.1 {
                                    *entry = (p, rank);
                                }
                            }
                        }
                        bucket.push((id, a, b, room[i]));
                    }
                }
            }
        }
        let compiled: BTreeMap<_, _> = map.nodes.iter().map(|j| (key(j.center), j)).collect();
        let mut counts = BTreeMap::new();
        for (k, (p, rank)) in sites {
            let reason = if let Some(j) = compiled.get(&k) {
                assert_eq!(j.arms.len(), rank, "arms at {p:?}");
                "compiled"
            } else if rank == 0 {
                "rail buffer"
            } else if rank == 1 {
                "short fragment"
            } else if map.nodes.iter().any(|j| j.center.dist(p) < 36.) {
                "nearby node"
            } else {
                assert_eq!(rank, 2, "uncompiled eligible junction at {p:?}");
                "short arms"
            };
            *counts.entry(reason).or_insert(0) += 1;
        }
        eprintln!("distinct cross-route sites (angle/grade eligible): {counts:?}");
        assert_eq!(counts.get("compiled"), Some(&map.nodes.len()));
    }

    #[test]
    fn citywide_turn_coverage_and_clearance() {
        let map = graph();
        let mut turns = 0;
        let mut connected = 0;
        let mut worst = 0f32;
        let mut remote = 0;
        let mut stations = vec![Vec::new(); map.fragments.len()];
        for (id, j) in map.nodes.iter().enumerate() {
            assert!(
                map.nodes[..id]
                    .iter()
                    .all(|other| other.center.dist(j.center) >= 36.)
            );
            if j.center.dist(ground(0., 0.)) > 500. {
                remote += 1;
            }
            for (from, arm) in j.arms.iter().enumerate() {
                stations[arm.road].push((arm.at, arm.sign));
                assert!(
                    arm.exits
                        .iter()
                        .map(|m| m.to)
                        .eq((0..j.arms.len()).filter(|&to| to != from))
                );
                connected += usize::from(arm.next.is_some());
                for movement in &arm.exits {
                    assert_ne!(movement.path[0], movement.path[11]);
                    turns += 1;
                    for p in &movement.path {
                        worst = worst.max(world::road_distance(p.x, p.z));
                    }
                }
            }
        }
        println!(
            "{} junctions ({remote} beyond 500m), {connected} directed links, {turns} movements, max road offset {worst:.2}m",
            map.nodes.len()
        );
        assert!(remote > 0 && connected > 2 && worst < 5.5);
        // Each consecutive pair of facing arms on a fragment supplies
        // exactly two directed links, even when a street ends at a T.
        let mut links = 0;
        for road in &mut stations {
            road.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
            links += 2 * road
                .windows(2)
                .filter(|w| w[0].1 > 0. && w[1].1 < 0.)
                .count();
        }
        assert_eq!(connected, links);
        assert_eq!(turns, expected_movements(map));
        exclusions(map);
    }

    // drive::wall probes the fleet at 0.62 m above its origin. Rotate the
    // longest chassis between adjacent path tangents, bounding even the
    // corner travel (translation + angular arc) to 25 cm per sample.
    fn sweep(m: &Movement, mut probe: impl FnMut(Pos)) {
        let path = &m.path;
        let heading = |i: usize| {
            let a = path[i.saturating_sub(1)];
            let b = path[(i + 1).min(path.len() - 1)];
            (b.x - a.x).atan2(b.z - a.z)
        };
        for (i, w) in path.windows(2).enumerate() {
            let yaw = heading(i);
            let turn = heading(i + 1) - yaw;
            let arc = turn.sin().atan2(turn.cos());
            let n = ((w[0].dist(w[1]) + 2.66 * arc.abs()) * 4.).ceil().max(1.) as usize;
            for k in usize::from(i != 0)..=n {
                let t = k as f32 / n as f32;
                let p = mix(w[0], w[1], t);
                let (s, c) = (yaw + t * arc).sin_cos();
                for side in [-0.94, 0., 0.94] {
                    for along in [-2.48, -1.364, 0., 1.364, 2.48] {
                        probe(Pos::new(
                            p.x + c * side + s * along,
                            p.y + 0.62,
                            p.z - s * side + c * along,
                        ));
                    }
                }
            }
        }
    }

    fn check_movement(m: &Movement) -> (usize, Option<Pos>, f32) {
        let mut probes = 0;
        let mut hit = None;
        let mut offset = 0_f32;
        sweep(m, |p| {
            probes += 1;
            offset = offset.max(world::road_distance(p.x, p.z));
            // Keep the 40 m / 80 m safety margins at the expanded map edges.
            if p.x.abs() > 9960.
                || p.z.abs() > 8920.
                || world::solid(p)
                || crate::transit::trench(p.x, p.z)
            {
                hit.get_or_insert(p);
            }
        });
        (probes, hit, offset)
    }

    #[test]
    #[ignore = "regional chassis sweep; serial --nocapture"]
    fn citywide_swept_bodies() {
        // Sweep independent movements in parallel, but keep probe order within
        // each turn and reduce diagnostics in the original graph order.
        let mut jobs = Vec::new();
        for j in &graph().nodes {
            for (from, arm) in j.arms.iter().enumerate() {
                for m in &arm.exits {
                    jobs.push((j, from, m, (0, None, 0_f32)));
                }
            }
        }
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(6);
        let chunk = jobs.len().div_ceil(workers).max(1);
        std::thread::scope(|scope| {
            for batch in jobs.chunks_mut(chunk) {
                scope.spawn(move || {
                    for (_, _, m, result) in batch {
                        *result = check_movement(m);
                    }
                });
            }
        });

        let (mut turns, mut probes, mut blocked, mut overhang) = (0, 0, 0, 0);
        let mut worst = 0_f32;
        for (j, from, m, (count, hit, offset)) in jobs {
            turns += 1;
            probes += count;
            if let Some(p) = hit {
                blocked += 1;
                eprintln!("blocked {:?} {from}->{} at {p:?}", j.center, m.to);
            }
            if offset > world::urban::streets::LANE_EDGE {
                overhang += 1;
                eprintln!(
                    "overhang {:?} {from}->{} {:?}: {offset:.3}m",
                    j.center, m.to, m.class
                );
            }
            worst = worst.max(offset);
        }
        eprintln!(
            "{turns} turns, {probes} probes, {blocked} blocked, \
             {overhang} lane overhangs, max offset {worst:.3}m"
        );
        assert_eq!(
            (turns, blocked, overhang),
            (expected_movements(graph()), 0, 0)
        );
    }

    #[test]
    fn connected_streets_on_live_wheels() {
        let map = graph();
        let mut g = Game {
            cars: vec![north(51.)],
            ..Default::default()
        };
        g.cars[0].speed = 6.;
        drive::settle(&mut g.cars[0], 0);
        let (j, m, _) = map.locate(0, &g.cars[0]).unwrap();
        assert!(jade(j.center));
        let (next, inbound) = j.arms[m.to].next.unwrap();
        let library = &map.nodes[next];
        assert!(library.center.dist(ground(84., 80.)) < 1.);
        assert_eq!(m.class, Turn::Right);
        assert_eq!(library.route(inbound, 0).class, Turn::Left);
        let mut pocket = false;
        let mut merged = false;
        let mut linked = false;
        for tick in 1..=1800 {
            g.tick = tick;
            let prev = g.cars[0].pos;
            drive::step(&mut g, &[], &[]);
            let c = &g.cars[0];
            let p = c.pos;
            assert!(
                p.dist(prev) < 0.8 && world::road_distance(p.x, p.z) < 5.5,
                "tick {tick}: {c:?}"
            );
            pocket |= (62.0..71.).contains(&p.z) && p.x > 2.8;
            merged |= (15.0..30.).contains(&p.x) && (p.z - 77.8).abs() < 1. && c.yaw.sin() > 0.9;
            linked |= (32.0..48.).contains(&p.x) && map.running(c).is_some();
            if p.z > 94. && (p.x - 88.).abs() < 5. && c.yaw.cos() > 0.85 {
                assert!(pocket && merged && linked);
                return;
            }
        }
        panic!(
            "Meridian -> Jade -> Library Hill failed: {:?}, {pocket} {merged} {linked}",
            g.cars[0]
        );
    }

    #[test]
    fn reject_wrong_way_gaps_and_stacked_crossings() {
        let map = graph();
        let mut c = north(54.);
        assert!(map.locate(0, &c).is_some());
        c.yaw = PI;
        assert!(map.locate(0, &c).is_none());
        c.yaw = 0.;
        c.pos.y += 5.;
        assert!(map.locate(0, &c).is_none());
        let a = Pos::new(-2., 0., 80.);
        let b = Pos::new(2., 0., 80.);
        let vertical = |y, z| Pos::new(0., y, z);
        assert!(intersection(a, b, vertical(0., 78.), vertical(0., 82.)).is_some());
        assert!(intersection(a, b, vertical(0., 78.), vertical(0., 79.99)).is_none());
        assert!(intersection(a, b, vertical(5., 78.), vertical(5., 82.)).is_none());
        for (id, j) in map.nodes.iter().enumerate() {
            for (i, arm) in j.arms.iter().enumerate() {
                assert!(arm.exits.iter().all(|m| m.to != i));
                if let Some((n, k)) = arm.next {
                    let reverse = &map.nodes[n].arms[k];
                    assert_eq!(reverse.next, Some((id, i)));
                    assert_eq!(arm.road, reverse.road);
                    assert_eq!(arm.sign, -reverse.sign);
                }
            }
        }
    }

    #[test]
    fn jade_repeated_requests_leave_a_vehicle_phase_day_and_night() {
        let j = graph().nodes.iter().find(|j| jade(j.center)).unwrap();
        for minute in [720_u64, 1380] {
            let mut g = Game {
                tick: (minute - 350) * 450,
                ..Default::default()
            };
            let mut walk_ticks = 0;
            let mut greens = [0; 2];
            for _ in 0..945 {
                request(&mut g);
                let walk = walk_now(&g);
                walk_ticks += usize::from(walk);
                for (i, yaw) in junction().headings.into_iter().enumerate() {
                    let green = j.green(&g, yaw);
                    assert!(!(walk && green));
                    greens[i] += usize::from(green);
                }
                g.tick += 1;
                super::super::step(&mut g);
            }
            eprintln!("Jade minute={minute} walk ticks={walk_ticks}, green ticks={greens:?}");
            assert_eq!((walk_ticks, greens), (210, [234, 234]));
        }
    }

    #[test]
    fn blocked_receiving_lane_reserves_the_turn_until_clear() {
        let mut g = Game {
            cars: vec![north(70.)],
            ..Default::default()
        };
        for tick in 0..600 {
            g.tick = tick;
            if north_green(&g) {
                break;
            }
        }
        assert!(north_green(&g));
        let (_, m, _) = graph().locate(0, &g.cars[0]).unwrap();
        g.cars.push(Car {
            pos: m.path[25],
            ..Default::default()
        });
        let mut input = Input::default();
        guide(&g, 0, &mut input, &[]);
        assert!(input.handbrake);
        g.cars[1].pos.y += 5.;
        let mut clear = Input::default();
        guide(&g, 0, &mut clear, &[]);
        assert!(!clear.handbrake);

        // Opposite approaches aiming for the same eastbound lane. Equal
        // arrival distance: the lower handle owns the conflict area.
        g.cars[1] = Car {
            pos: ground(-2.2, 90.),
            yaw: PI,
            traffic: true,
            ..Default::default()
        };
        let mut winner = Input::default();
        let mut waiting = Input::default();
        guide(&g, 0, &mut winner, &[]);
        guide(&g, 1, &mut waiting, &[]);
        assert!(!winner.handbrake && waiting.handbrake);
    }
}
