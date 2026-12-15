//! Rail alighting point to a public street. Static geometry only: as with
//! urban::accessible_walk, the caller still handles traffic and live closures.
#![cfg(any(test, feature = "client"))]
use super::{Pos, R, contact, height, inside, road_distance, urban, walk};
use std::sync::OnceLock;
use urban::Use::*;

fn surface(x: f32, z: f32) -> Pos {
    Pos::new(x, height(x, z), z)
}

fn verge(p: Pos) -> bool {
    matches!(urban::ground(p.x, p.z).usage, Sidewalk | Shoulder)
}

// The 8.5 m K02 exception belongs to the platform, not a movable radius
// around the start of each new leg. Never use it to cross the tracks.
struct Platform {
    feet: Pos,
    outward: (f32, f32),
}

impl Platform {
    fn legal(&self, p: Pos) -> bool {
        let (x, z) = self.outward;
        let across = (p.x - self.feet.x) * x + (p.z - self.feet.z) * z;
        if across < -1. || inside(p) {
            return false;
        }
        let land = urban::ground(p.x, p.z);
        match land.usage {
            Sidewalk | Shoulder | Drop | Crossing | Passage | Approach | Forecourt => true,
            Road | Gutter | Curb | Vacant | Field | Park | Campus | Service | Ditch | Cycle => {
                land.owner.is_none() && p.dist(self.feet) <= 8.5 && across <= 3.1
            }
            _ => false,
        }
    }

    fn edge(&self, a: Pos, b: Pos) -> bool {
        let run = a.dist(b);
        (0.001..=0.72).contains(&run)
            && (a.y - b.y).abs() <= run / 12. + 0.0001
            && [(a, b), (b, a)].into_iter().all(|(p, q)| {
                if !self.legal(p) || !contact(p, 0).is_some_and(|y| (y - p.y).abs() < 0.002) {
                    return false;
                }
                let end = walk(p, q.x - p.x, q.z - p.z, 0);
                end.dist(q) <= 0.002 && (end.y - q.y).abs() <= 0.002
            })
    }

    // Validate just the newly appended edge, including the chord swept by
    // each wheel as the cart turns from the preceding segment.
    fn push(&self, path: &mut Vec<Pos>, b: Pos) -> bool {
        let a = path[path.len() - 1];
        if !self.edge(a, b) {
            return false;
        }
        // Contact expands obstacles by R, but not street-use boundaries.
        // As in urban::walks, check unmarked traffic at the outer edges too.
        let run = a.dist(b);
        for side in [-0.9, 0.9] {
            for p in [a, b] {
                let x = p.x + (b.z - a.z) / run * side;
                let z = p.z + (a.x - b.x) / run * side;
                let edge = surface(x, z);
                if matches!(
                    urban::ground(x, z).usage,
                    Road | Gutter | Curb | ChannelBed | RailCut
                ) && !self.legal(edge)
                {
                    return false;
                }
            }
        }
        for side in [0.29, -0.29, 0.9 - R, R - 0.9] {
            let wheel = |p: Pos, u: Pos, v: Pos| {
                let run = u.dist(v);
                surface(
                    p.x + (v.z - u.z) / run * side,
                    p.z + (u.x - v.x) / run * side,
                )
            };
            let p = wheel(a, a, b);
            if !self.edge(p, wheel(b, a, b)) {
                return false;
            }
            if path.len() > 1 {
                let start = wheel(a, path[path.len() - 2], a);
                if start.dist(p) > 0.002 {
                    let n = (start.dist(p) / 0.2).ceil() as usize;
                    let mut from = start;
                    for i in 1..=n {
                        let t = i as f32 / n as f32;
                        let q =
                            surface(start.x + (p.x - start.x) * t, start.z + (p.z - start.z) * t);
                        if !self.edge(from, q) {
                            return false;
                        }
                        from = q;
                    }
                }
            }
        }
        path.push(b);
        true
    }

    // A real 3 m continuation on the verge outside the apron, not merely
    // touching a strip of sidewalk. Estimate the tangent in world space.
    fn onward(&self, path: &mut Vec<Pos>) -> bool {
        let n = path.len();
        let p = path[n - 1];
        if p.dist(self.feet) <= 8.5 || !verge(p) {
            return false;
        }
        let dx = road_distance(p.x + 0.2, p.z) - road_distance(p.x - 0.2, p.z);
        let dz = road_distance(p.x, p.z + 0.2) - road_distance(p.x, p.z - 0.2);
        for bend in [0., 0.12, -0.12, 0.25, -0.25] {
            let (s, c) = (dx.atan2(-dz) + bend).sin_cos();
            for sign in [1., -1.] {
                let step = |i: i32| {
                    let d = sign * i as f32 * 0.25;
                    surface(p.x + d * c, p.z + d * s)
                };
                if step(12).dist(self.feet) <= p.dist(self.feet) || !verge(step(12)) {
                    continue;
                }
                if (1..=12).all(|i| {
                    let q = step(i);
                    q.dist(self.feet) > 8.5 && verge(q) && self.push(path, q)
                }) {
                    return true;
                }
                path.truncate(n);
            }
        }
        false
    }

    fn search(&self) -> Option<Vec<Pos>> {
        let (x, z) = self.outward;
        let point = |along: f32, across: f32| {
            surface(
                self.feet.x + z * along + x * across,
                self.feet.z - x * along + z * across,
            )
        };
        // Follow the paved feeder where a station is set back from the road.
        for run in urban::footways::APRONS {
            if run[0] != (self.feet.x, self.feet.z) {
                continue;
            }
            let mut path = vec![self.feet];
            for &(u, v) in &run[1..] {
                let a = *path.last()?;
                let n = (a.dist(surface(u, v)) / 0.25).ceil() as usize;
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let q = surface(a.x + t * (u - a.x), a.z + t * (v - a.z));
                    if !self.push(&mut path, q) {
                        break;
                    }
                    if self.onward(&mut path) {
                        return Some(path);
                    }
                }
                if path.last()?.dist(surface(u, v)) > 0.002 {
                    break;
                }
            }
        }
        // Try both surveyed exits first, then nearby offsets for shoulders,
        // oblique junctions and the opposite orientation of the street.
        for offset in [7.6_f32, 7., 7.3, 7.9, 6.7, 8.2, 6., 5., 4., 3., 2., 1., 0.] {
            for sign in [1., -1.] {
                let along = offset * sign;
                let mut path = vec![self.feet];
                let n = (offset / 0.2).ceil() as usize;
                if !(1..=n).all(|i| self.push(&mut path, point(along * i as f32 / n as f32, 0.))) {
                    continue;
                }
                for i in 1..=128 {
                    let across = i as f32 * 0.25;
                    if !self.push(&mut path, point(along, across)) {
                        break;
                    }
                    if self.onward(&mut path) {
                        return Some(path);
                    }
                    if i <= 12 && i % 2 == 0 && offset >= 6. {
                        let n = path.len();
                        for j in 1..=72 {
                            if !self.push(&mut path, point(along + sign * j as f32 * 0.25, across))
                            {
                                break;
                            }
                            if self.onward(&mut path) {
                                return Some(path);
                            }
                        }
                        path.truncate(n);
                    }
                }
            }
        }
        None
    }
}

/// Exact train exit (including Y) through the final street sample, inclusive.
/// A miss is not proof of isolation. Cache static proposals per station side;
/// never substitute a nearby platform or settle a caller onto another floor.
pub(crate) fn street_exit(feet: Pos) -> Option<Vec<Pos>> {
    type Exit = OnceLock<Option<Vec<Pos>>>;
    static EXITS: OnceLock<Vec<(Platform, Exit)>> = OnceLock::new();
    let exits = EXITS.get_or_init(|| {
        crate::transit::stations()
            .flat_map(|(p, _)| {
                [-1., 1.].map(move |side| {
                    let outward = if p.z == 0. || p.z == -960. {
                        (0., side)
                    } else {
                        (-side, 0.)
                    };
                    let feet = surface(p.x + 6. * outward.0, p.z + 6. * outward.1);
                    (Platform { feet, outward }, OnceLock::new())
                })
            })
            .collect()
    });
    let (platform, exit) = exits.iter().find(|(p, _)| p.feet == feet)?;
    exit.get_or_init(|| platform.search()).clone()
}
