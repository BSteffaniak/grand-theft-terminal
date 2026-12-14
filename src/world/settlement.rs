//! A cell is just a spatial index. Each address is
//! surveyed along a named road, with its front door facing the verge.
use super::*;
use std::sync::OnceLock;

impl House {
    pub(super) fn local(self, p: Pos) -> (f32, f32) {
        let (s, c) = self.yaw.sin_cos();
        let (x, z) = (p.x - self.c.x, p.z - self.c.z);
        ((x * c - z * s) / self.sx, (x * s + z * c) / self.sz)
    }
    pub(super) fn at(self, x: f32, y: f32, z: f32) -> Pos {
        let (s, c) = self.yaw.sin_cos();
        let (x, z) = (x * self.sx, z * self.sz);
        Pos::new(self.c.x + (x * c + z * s), y, self.c.z + (z * c - x * s))
    }
    pub(super) fn contains(self, p: Pos, pad: f32) -> bool {
        let (x, z) = self.local(p);
        x.abs() <= 12. + pad && z.abs() <= 9. + pad
    }
}

const WIDTH: usize = 126;
fn index(i: i32, j: i32) -> Option<usize> {
    ((-63..63).contains(&i) && (-50..50).contains(&j))
        .then(|| (j + 50) as usize * WIDTH + (i + 63) as usize)
}
#[derive(Default)]
struct Sector {
    lots: Vec<House>,
    overlap: Vec<House>,
}
struct Region(Vec<Sector>);
// Separating axes of both plots, including a setback for eaves and the
// foundation transition. Close row houses are possible on parallel streets.
fn overlaps(a: House, b: House) -> bool {
    [a.yaw, b.yaw].into_iter().all(|angle| {
        let span = |h: House| {
            let (s, c) = (angle - h.yaw).sin_cos();
            let (w, d) = (16. * h.sx, 13. * h.sz);
            (c.abs() * w + s.abs() * d, c.abs() * d + s.abs() * w)
        };
        let (u, v) = span(a);
        let (w, d) = span(b);
        let delta = Pos::new(a.c.x - b.c.x, 0., a.c.z - b.c.z).unrotated(angle, 0., 0.);
        delta.x.abs() < u + w - 0.001 && delta.z.abs() < v + d - 0.001
    })
}
// A continuous development gradient along the commuter corridor, secondary
// centers and valleys. The outer band includes gaps rather than a wall.
fn density(p: Pos) -> f32 {
    let core = ((p.x - 55.) / 1550.).hypot((p.z + 0.14 * p.x) / 980.);
    let mut value = (1.28 - core).clamp(0., 1.);
    for (x, z, r) in [
        (-1030., -360., 630.),
        (1150., 480., 740.),
        (135., -950., 540.),
        (-1320., 630., 410.),
        (2000., -970., 420.),
    ] {
        value = value.max(0.66 - p.dist(Pos::new(x, 0., z)) / r);
    }
    value
        .max(0.29 - (p.z + 960.).abs() / 700.)
        .max(0.31 - p.z.abs() / 750.)
}

impl Region {
    fn add(&mut self, h: House) {
        let p = h.c;
        let Some(n) = index(cell(p.x), cell(p.z)) else {
            return;
        };
        if self.0[n].overlap.iter().any(|other| overlaps(*other, h)) {
            return;
        }
        self.0[n].lots.push(h);
        for i in cell(p.x - 84.)..=cell(p.x + 84.) {
            for j in cell(p.z - 84.)..=cell(p.z + 84.) {
                if let Some(k) = index(i, j) {
                    self.0[k].overlap.push(h);
                }
            }
        }
    }
    fn compile() -> Self {
        let mut r = Self((0..WIDTH * 100).map(|_| Sector::default()).collect());
        // Original frontages keep their room keys and station approaches.
        for i in -7..=8 {
            if let Some(h) = house(i, 0, 0) {
                r.add(h);
            }
        }
        for i in -1..=0 {
            for j in -1..=0 {
                for k in 0..4 {
                    if let Some(h) = house(i, j, k) {
                        r.add(h);
                    }
                }
            }
        }
        for i in -10..=10 {
            for j in [0, -12] {
                if j == -12 && ![-4, -1, 2, 4].contains(&i) {
                    continue;
                }
                if let Some(h) = house(i * 6, j, 0) {
                    r.add(h);
                }
            }
        }
        // Reserve the four surveyed benches first. The cliff starts beyond
        // the back wall, the road is a short walk out of the front door.
        for (id, &(x, z, nx, nz, _, _)) in terrain::SCARPS.iter().enumerate() {
            r.add(House {
                c: Pos::new(x, terrain::grade(x, z), z),
                yaw: nx.atan2(nz),
                sx: 1.,
                sz: 1.,
                seed: 0xa119_3471u32.wrapping_mul(id as u32 + 1),
                floors: [3, 4, 5, 2][id],
            });
        }
        // Return for narrow infill sites between the larger anchor lots.
        for infill in [false, true] {
            for (name, points) in road_routes() {
                let mut hash = name.bytes().fold(2166136261u32, |h, b| {
                    (h ^ u32::from(b)).wrapping_mul(16777619)
                });
                let mut distance = 0.;
                let mut next = if infill { 4. } else { 17. };
                for pair in points.windows(2) {
                    let [a, b] = [pair[0], pair[1]];
                    let len = a.dist(b);
                    distance += len;
                    if distance < next || len < 0.01 {
                        continue;
                    }
                    hash = hash.wrapping_mul(1664525).wrapping_add(1013904223);
                    let density = density(a);
                    next = distance
                        + 30.
                        + (1. - density) * (23. + (hash % 74) as f32)
                        + (hash % 9) as f32;
                    if infill {
                        if density < 0.58 {
                            continue;
                        }
                        next = distance + 9.;
                        hash = hash.rotate_left(13);
                    }
                    for side in [-1., 1.] {
                        let seed = if side > 0. {
                            hash
                        } else {
                            hash.rotate_left(17)
                        };
                        if (seed & 255) as f32 > 53. + 202. * density
                            && terrain::grade(a.x, a.z) < 100.
                        {
                            continue;
                        }
                        let (nx, nz) = (side * (a.z - b.z) / len, side * (b.x - a.x) / len);
                        let district = neighborhood(a);
                        let wide = match district {
                            "Exchange" => 1.55,
                            "University" | "Docklands" => 1.72,
                            "Garden Belt" => 1.14,
                            _ => 1.,
                        };
                        let sx = if infill {
                            0.95
                        } else {
                            0.92 + ((seed >> 10) % 101) as f32 * 0.01 * (wide - 0.72)
                        };
                        let sz = if infill {
                            1.
                        } else {
                            0.95 + ((seed >> 19) % 77) as f32 * 0.01 * (wide - 0.66)
                        };
                        let setback =
                            12. + sz * 10. + (1. - density) * (7. + ((seed >> 7) % 11) as f32);
                        let (x, z) = (a.x + nx * setback, a.z + nz * setback);
                        let radius = (12. * sx).hypot(9. * sz);
                        if x.abs() > 4930.
                            || z.abs() > 3950.
                            || z.abs() < radius + 12.
                            || (z + 960.).abs() < radius + 13.
                            || (x + 480.).abs() < radius + 11.
                            || (x.abs() < 55. && (z - 120.).abs() < 31.)
                            || terrain::park(x, z)
                            || road_distance(x, z) < 9. + 9. * sz
                        {
                            continue;
                        }
                        let y = terrain::grade(x, z);
                        let floors = match neighborhood(Pos::new(x, y, z)) {
                            "Exchange" => 9 + (seed % 19) as i32,
                            "Chinatown" => 3 + (seed % 5) as i32,
                            "Old Town" => 2 + (seed % 4) as i32,
                            "University" => 4 + (seed % 6) as i32,
                            "Docklands" => 2 + (seed % 5) as i32,
                            _ => 2 + ((seed % 6) as f32 * density.powf(1.5)).round() as i32,
                        };
                        let h = House {
                            c: Pos::new(x, y, z),
                            sx,
                            sz,
                            seed,
                            yaw: nx.atan2(nz),
                            floors,
                        };
                        if [-12., 0., 12.].into_iter().any(|u| {
                            [-9., 0., 9.].into_iter().any(|v| {
                                let q = h.at(u, y, v);
                                road_distance(q.x, q.z) < 9.5
                            })
                        }) {
                            continue;
                        }
                        // A level bench, not a house embedded in a sheer slope.
                        let sound = [
                            (-13., -11.),
                            (13., -11.),
                            (-13., 10.),
                            (13., 10.),
                            (0., -18.),
                        ]
                        .into_iter()
                        .all(|(u, v)| {
                            let q = h.at(u, y, v);
                            (terrain::grade(q.x, q.z) - y).abs() < 3.8
                        });
                        if sound {
                            r.add(h);
                        }
                    }
                }
            }
        }
        r
    }
}
fn sector(i: i32, j: i32) -> Option<&'static Sector> {
    static REGION: OnceLock<Region> = OnceLock::new();
    let n = index(i, j)?;
    Some(&REGION.get_or_init(Region::compile).0[n])
}
pub(super) fn lots(i: i32, j: i32) -> &'static [House] {
    sector(i, j).map_or(&[], |s| &s.lots)
}
pub(super) fn close(x: f32, z: f32) -> &'static [House] {
    sector(cell(x), cell(z)).map_or(&[], |s| &s.overlap)
}
pub(super) fn foundation(x: f32, z: f32, natural: f32) -> f32 {
    for &h in close(x, z) {
        let (u, v) = h.local(Pos::new(x, natural, z));
        let t = ((u.abs() - 12.6) / 3.4).max((v.abs() - 10.4) / 2.6).max(0.);
        if t < 1. {
            return h.c.y + (natural - h.c.y) * (t * t * (3. - 2. * t));
        }
    }
    natural
}
