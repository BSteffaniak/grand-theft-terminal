//! Frozen 05c4eb5 compiler for whole-graph differential checks and CPU comparisons.
use super::*;

fn intersection(a: Pos, b: Pos, c: Pos, d: Pos) -> Option<(Pos, f32, f32)> {
    let (x, z) = (b.x - a.x, b.z - a.z);
    let (u, v) = (d.x - c.x, d.z - c.z);
    let det = x * v - z * u;
    if det.abs() <= 0.72 * a.dist(b) * c.dist(d) {
        return None;
    }
    let (dx, dz) = (c.x - a.x, c.z - a.z);
    let t = (dx * v - dz * u) / det;
    let q = (dx * z - dz * x) / det;
    if !(0.0..=1.).contains(&t) || !(0.0..=1.).contains(&q) {
        return None;
    }
    let p = mix(a, b, t);
    ((p.y - mix(c, d, q).y).abs() <= 0.65).then_some((p, t, q))
}

impl Arm {
    fn reference_lane(&self, roads: &[Street<'_>], d: f32, offset: f32) -> Pos {
        let r = &roads[self.road];
        let s = self.at + d * self.sign;
        let a = r.at(s - self.sign);
        let b = r.at(s + self.sign);
        let p = drive::offset(r.at(s), a, b, offset, 0.);
        ground(p.x, p.z)
    }
}
impl Movement {
    fn reference(roads: &[Street<'_>], from: &Arm, exit: &Arm, to: usize) -> Self {
        let turn = from.road != exit.road;
        let start = from.reference_lane(roads, 10., 0.);
        let end = exit.reference_lane(roads, 10., 0.);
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
            path.push(from.reference_lane(roads, 2. * d as f32, -side));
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
        let b = from.reference_lane(roads, control, -pocket);
        let c = exit.reference_lane(roads, control, 2.2);
        let d = exit.reference_lane(roads, 10., 2.2);
        for k in 1..=12 {
            let t = k as f32 / 12.;
            let mid = mix(b, c, t);
            let q = mix(mix(mix(a, b, t), mid, t), mix(mid, mix(c, d, t), t), t);
            path.push(ground(q.x, q.z));
        }
        for k in 6..=11 {
            path.push(exit.reference_lane(roads, 2. * k as f32, 2.2));
        }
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
impl Graph {
    fn reference<'a>(survey: impl Iterator<Item = &'a [Pos]>) -> Self {
        let mut graph = Self::default();
        let mut roads = Vec::new();
        // Same cuts and minimum length as drive::lanes. Ordinary survey Y
        // is zero: drape on the bare street, never on an overhead span.
        for (survey_id, road) in survey.enumerate() {
            let mut start = 0;
            for points in road.split(rail_buffer) {
                let mut metres = vec![0.];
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
                                .find(|j| j.center.dist(p) < 1.)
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
        for (node, j) in graph.nodes.iter().enumerate() {
            for (exit, arm) in j.arms.iter().enumerate() {
                let length = arm.next.map_or(40., |(next, inbound)| {
                    (graph.nodes[next].arms[inbound].at - arm.at).abs()
                });
                // Match reports to directed lanes along the survey, not to
                // chords between distant junction centres.
                for d in (4..length.ceil() as usize).step_by(3) {
                    let p = arm.reference_lane(&roads, d as f32, 2.2);
                    graph
                        .outbound
                        .entry(bin(p))
                        .or_default()
                        .push((p, node, exit));
                }
                if arm.next.is_none() {
                    continue;
                }
                let mut s = 16.;
                while s < length - 26. {
                    let p = arm.reference_lane(&roads, s, 2.2);
                    let aim = arm.reference_lane(&roads, s + 6., 2.2);
                    graph.links.entry(bin(p)).or_default().push((p, aim));
                    s += 3.;
                }
            }
        }
        for j in &mut graph.nodes {
            for i in 0..j.arms.len() {
                j.arms[i].exits = j
                    .arms
                    .iter()
                    .enumerate()
                    .filter(|(n, _)| *n != i)
                    .map(|(n, exit)| Movement::reference(&roads, &j.arms[i], exit, n))
                    .collect();
            }
        }
        graph
    }
}

fn bits(p: Pos) -> [u32; 3] {
    [p.x, p.y, p.z].map(f32::to_bits)
}

fn signal(c: Crossing) -> ([u32; 3], [u32; 2], u64) {
    (bits(c.center), c.headings.map(f32::to_bits), c.phase)
}

#[test]
fn actual_graph_matches_05c4eb5() {
    let old = Graph::reference(world::road_routes().map(|(_, r)| r));
    let new = graph();
    assert_eq!(new.fragments, old.fragments);
    assert_eq!(new.nearby, old.nearby);
    assert_eq!(new.nodes.len(), old.nodes.len());
    for (a, b) in new.nodes.iter().zip(&old.nodes) {
        assert_eq!(bits(a.center), bits(b.center));
        assert_eq!(a.signal.map(signal), b.signal.map(signal));
        assert_eq!(a.arms.len(), b.arms.len());
        for (x, y) in a.arms.iter().zip(&b.arms) {
            assert_eq!((x.road, x.next), (y.road, y.next));
            assert_eq!(x.at.to_bits(), y.at.to_bits());
            assert_eq!(x.sign.to_bits(), y.sign.to_bits());
            assert_eq!(x.exits.len(), y.exits.len());
            for (m, n) in x.exits.iter().zip(&y.exits) {
                assert_eq!((m.to, m.class), (n.to, n.class));
                assert_eq!(m.path.len(), n.path.len());
                for (&p, &q) in m.path.iter().zip(&n.path) {
                    assert_eq!(bits(p), bits(q));
                }
            }
        }
    }
    // Map iteration is randomized; order within each lookup bucket is not.
    assert_eq!(new.outbound.len(), old.outbound.len());
    for (key, bucket) in &old.outbound {
        let samples = &new.outbound[key];
        assert_eq!(samples.len(), bucket.len());
        for (&(p, i, j), &(q, k, l)) in samples.iter().zip(bucket) {
            assert_eq!((bits(p), i, j), (bits(q), k, l));
        }
    }
    assert_eq!(new.links.len(), old.links.len());
    for (key, bucket) in &old.links {
        let links = &new.links[key];
        assert_eq!(links.len(), bucket.len());
        for (&(p, a), &(q, b)) in links.iter().zip(bucket) {
            assert_eq!((bits(p), bits(a)), (bits(q), bits(b)));
        }
    }
}

// Run each with --exact in a fresh release test process. Construct the survey
// iterator before the clock, as at the Graph::build call boundary; don't time
// destruction or pre-initialize streets, terrain, or the graph singleton.
#[cfg(target_os = "macos")]
fn build_cpu(reference: bool) {
    fn cpu_ns() -> u64 {
        unsafe extern "C" {
            fn clock_gettime_nsec_np(id: std::ffi::c_uint) -> u64;
        }
        // SAFETY: Darwin CLOCK_THREAD_CPUTIME_ID; scalar argument and result.
        unsafe { clock_gettime_nsec_np(16) }
    }
    let survey = world::road_routes().map(|(_, r)| r);
    let start = cpu_ns();
    let map = if reference {
        Graph::reference(survey)
    } else {
        Graph::build(survey)
    };
    std::hint::black_box(&map);
    let ns = cpu_ns() - start;
    eprintln!(
        "reference={reference} build_cpu_ns={ns} nodes={}",
        map.nodes.len()
    );
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "cold build CPU; run alone in release"]
fn reference_build_cpu() {
    build_cpu(true);
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "cold build CPU; run alone in release"]
fn current_build_cpu() {
    build_cpu(false);
}
