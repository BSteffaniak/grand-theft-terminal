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
enum Kind {
    Leaf,
    Branch(Box<[Node; 2]>),
}
impl Node {
    fn build(links: &mut [Link]) -> Self {
        let mut lo = (f32::INFINITY, f32::INFINITY);
        let mut hi = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        for l in links.iter() {
            lo.0 = lo.0.min(l.x + l.dx.min(0.));
            lo.1 = lo.1.min(l.z + l.dz.min(0.));
            hi.0 = hi.0.max(l.x + l.dx.max(0.));
            hi.1 = hi.1.max(l.z + l.dz.max(0.));
        }
        let kind = if links.len() <= 8 {
            Kind::Leaf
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
            Kind::Branch(Box::new([Self::build(left), Self::build(right)]))
        };
        Self { lo, hi, kind }
    }
    fn bound(&self, x: f32, z: f32) -> f32 {
        (self.lo.0 - x).max(x - self.hi.0).max(0.).powi(2)
            + (self.lo.1 - z).max(z - self.hi.1).max(0.).powi(2)
    }
    fn search(&self, links: &[Link], x: f32, z: f32, best: &mut Point) {
        match &self.kind {
            Kind::Leaf => {
                for l in links {
                    let next = l.nearest(x, z);
                    if next.0 < best.0 {
                        *best = next
                    }
                }
            }
            Kind::Branch(children) => {
                let bounds = [children[0].bound(x, z), children[1].bound(x, z)];
                let first = usize::from(bounds[1] < bounds[0]);
                let (a, b) = links.split_at(links.len() / 2);
                for i in [first, 1 - first] {
                    if bounds[i] < best.0 {
                        children[i].search(if i == 0 { a } else { b }, x, z, best)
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
fn survey(stations: &[Station]) -> Vec<Pos> {
    let mut points = Vec::new();
    for pair in stations.windows(2) {
        let (x, z, u, v) = pair[0];
        let (a, b, c, d) = pair[1];
        let pieces = 32.max(((a - x).hypot(b - z) / 3.).ceil() as u32);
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
    points.push(Pos::new(x, 0., z));
    points
}
pub(super) struct Network {
    root: Node,
    links: Vec<Link>,
    routes: Vec<(&'static str, Vec<Pos>)>,
}
fn network() -> &'static Network {
    static INDEX: OnceLock<Network> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut routes = Vec::new();
        for &(name, stations) in ROUTES {
            routes.push((name, survey(stations)))
        }
        // Append, never reorder the established road and job handles.
        for &(name, points) in COUNTRY.iter().chain(TOWN).chain(SUBURBS) {
            let stations: Vec<_> = (0..points.len()).map(|i| tangent(points, i)).collect();
            routes.push((name, survey(&stations)));
        }
        Network::index(routes)
    })
}

impl Network {
    pub(super) fn index(routes: Vec<(&'static str, Vec<Pos>)>) -> Self {
        let mut links = Vec::new();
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
        Network {
            root: Node::build(&mut links),
            links,
            routes,
        }
    }
    pub(super) fn routes(&self) -> impl Iterator<Item = (&'static str, &[Pos])> {
        self.routes
            .iter()
            .map(|(name, points)| (*name, points.as_slice()))
    }
    pub(super) fn nearest(&self, x: f32, z: f32, limit: f32) -> f32 {
        let mut best = (limit * limit, 1.);
        self.root.search(&self.links, x, z, &mut best);
        best.0.sqrt() * best.1
    }
}
/// Unrelated lists are never joined. X/Z in metres, Y=0; safe to use
/// when compiling parcels, before any elevation query is possible.
pub fn road_routes() -> impl Iterator<Item = (&'static str, &'static [Pos])> {
    network().routes()
}
pub(super) fn nearest(x: f32, z: f32, limit: f32) -> f32 {
    network().nearest(x, z, limit)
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
