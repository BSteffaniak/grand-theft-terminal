//! Local road reservations for the historical survey. The regional highways
//! were appended later and cannot decide which old addresses exist.
use super::*;

pub(super) const ORIGINAL: usize = 112;

#[derive(Clone, Copy)]
struct Chord {
    a: Pos,
    dx: f32,
    dz: f32,
    inv: f32,
}

pub(super) struct Survey(Vec<Vec<Chord>>);

impl Survey {
    pub(super) fn original() -> Self {
        let mut bins = vec![Vec::new(); WIDTH * WIDTH];
        for (_, road) in road_routes().take(ORIGINAL) {
            for pair in road.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let (dx, dz) = (b.x - a.x, b.z - a.z);
                let chord = Chord {
                    a,
                    dx,
                    dz,
                    inv: 1. / (dx * dx + dz * dz),
                };
                // Index a 24 m margin; wider queries expand their search below.
                for i in cell(a.x.min(b.x) - 24.)..=cell(a.x.max(b.x) + 24.) {
                    for j in cell(a.z.min(b.z) - 24.)..=cell(a.z.max(b.z) + 24.) {
                        bins[index(i, j).unwrap()].push(chord);
                    }
                }
            }
        }
        Self(bins)
    }

    pub(super) fn occupied(&self, x: f32, z: f32, r: f32) -> bool {
        // Wider footprints also need chords indexed in adjacent sectors.
        let extra = (r - 24.).max(0.);
        (cell(x - extra)..=cell(x + extra)).any(|i| {
            (cell(z - extra)..=cell(z + extra)).any(|j| {
                index(i, j).is_some_and(|n| {
                    self.0[n].iter().any(|l| {
                        let (u, v) = (x - l.a.x, z - l.a.z);
                        let t = ((u * l.dx + v * l.dz) * l.inv).clamp(0., 1.);
                        (u - t * l.dx).powi(2) + (v - t * l.dz).powi(2) < r * r
                    })
                })
            })
        })
    }
}

// The old survey is fitted in full before easing any title out of the way.
// Otherwise a rejected house frees a plot for a later proposal and changes
// the identity of the entire row. Only the expanded roads can trigger this.
pub(super) fn ease_crossings(r: &mut Region) {
    const CROSSINGS: &[(u32, [i32; 3], [i32; 3], &str); 13] = &include!("crossings.in");
    let mut affected = std::collections::BTreeMap::new();
    for (name, road) in road_routes().skip(ORIGINAL) {
        for &p in road {
            if p.x.abs() > 5000. || p.z.abs() > 4000. {
                continue;
            }
            for i in cell(p.x - 32.)..=cell(p.x + 32.) {
                for j in cell(p.z - 32.)..=cell(p.z + 32.) {
                    for &h in &r.0[index(i, j).unwrap()].lots {
                        if h.distance_to_edge(p) < 9. && h.modern() && h.landmark().is_none() {
                            // A new road may not silently acquire another title.
                            if CROSSINGS
                                .iter()
                                .any(|&(id, _, _, road)| h.seed == id && name == road)
                            {
                                affected.insert(h.seed, h);
                            }
                        }
                    }
                }
            }
        }
    }
    if affected.is_empty() {
        return;
    }
    for s in &mut r.0 {
        s.lots.retain(|h| !affected.contains_key(&h.seed));
        s.overlap.retain(|h| !affected.contains_key(&h.seed));
    }
    for (_, h) in affected {
        // Look along the original street first. At a fork the closest free
        // frontage can instead be on the opposite verge or on the new arm.
        let mut candidates = Vec::new();
        for (_, road) in road_routes() {
            for pair in road.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if (a.x - h.c.x).abs() > 190. || (a.z - h.c.z).abs() > 190. {
                    continue;
                }
                let len = a.dist(b);
                if len < 0.01 {
                    continue;
                }
                for side in [-1., 1.] {
                    let (nx, nz) = (side * (a.z - b.z) / len, side * (b.x - a.x) / len);
                    let d = 13. + h.d() * 0.5;
                    let c = Pos::new(a.x + nx * d, 0., a.z + nz * d);
                    let yaw = nx.atan2(nz);
                    candidates.push((
                        c.dist(h.c) + 12. * (1. - (yaw - h.yaw).cos()),
                        House { c, yaw, ..h },
                    ));
                }
            }
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        let fitted = candidates.into_iter().any(|(_, mut q)| {
            let (x, z) = (q.c.x, q.c.z);
            if x.abs() > 4930.
                || z.abs() > 3950.
                || z.abs() < 30.
                || terrain::park(x, z)
                || road_distance(x, z) < q.d() * 0.5 + 10.
            {
                return false;
            }
            q.c.y = terrain::grade(x, z);
            let landing = q.point(q.layout().entry, 0., -q.d() * 0.5 - 2.6 * q.sz);
            q.c.y = terrain::grade(landing.x, landing.z);
            for u in [-12., -6., 0., 6., 12.] {
                for v in [-9., -4.5, 0., 4.5, 9.] {
                    let p = q.at(u, 0., v);
                    if road_distance(p.x, p.z) < 10.
                        || (terrain::grade(p.x, p.z) - q.c.y).abs() > 3.8
                    {
                        return false;
                    }
                }
            }
            r.add(q)
        });
        assert!(fitted, "no clear frontage for {:08x}", h.seed);
    }
}

#[test]
fn expanded_pavement_clears_every_footprint() {
    let r = region();
    let mut seen = std::collections::BTreeSet::new();
    let mut min = f32::INFINITY;
    for (name, road) in road_routes().skip(ORIGINAL).chain(
        port_routes().filter(|(name, _)| matches!(*name, "Assay Flyover" | "Gilders Flyover")),
    ) {
        // Distance to an oriented footprint is 1-Lipschitz. Subtract half
        // a chord to bound the entire pavement, not just its endpoints.
        for pair in road.windows(2) {
            let p = Pos::new(
                (pair[0].x + pair[1].x) * 0.5,
                0.,
                (pair[0].z + pair[1].z) * 0.5,
            );
            let radius = pair[0].dist(pair[1]) * 0.5;
            for i in cell(p.x - 36.)..=cell(p.x + 36.) {
                for j in cell(p.z - 36.)..=cell(p.z + 36.) {
                    for &h in &r.0[index(i, j).unwrap()].lots {
                        let gap = h.distance_to_edge(p) - radius;
                        min = min.min(gap);
                        if gap < 6.25 && seen.insert(h.seed) {
                            eprintln!("{name} {gap:.2} {:08x} {:?}", h.seed, h.c);
                        }
                    }
                }
            }
        }
    }
    eprintln!("min expanded clearance {min}, conflicts {}", seen.len());
    assert!(seen.is_empty());
}
