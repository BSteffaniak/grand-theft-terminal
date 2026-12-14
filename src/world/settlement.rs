//! Outside the old town, a cell is just a spatial index. Each address is
//! surveyed along a named road, with its front door facing the verge.
use super::*;
use std::sync::OnceLock;

impl House {
    pub(super) fn local(self, p: Pos) -> (f32, f32) {
        let (s, c) = self.yaw.sin_cos();
        let (x, z) = (p.x - self.c.x, p.z - self.c.z);
        (x * c - z * s, x * s + z * c)
    }
    pub(super) fn at(self, x: f32, y: f32, z: f32) -> Pos {
        let (s, c) = self.yaw.sin_cos();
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
impl Region {
    fn add(&mut self, h: House) {
        let p = h.c;
        let Some(n) = index(cell(p.x), cell(p.z)) else {
            return;
        };
        if self.0[n].overlap.iter().any(|other| other.c.dist(p) < 43.) {
            return;
        }
        self.0[n].lots.push(h);
        for i in cell(p.x - 44.)..=cell(p.x + 44.) {
            for j in cell(p.z - 44.)..=cell(p.z + 44.) {
                if let Some(k) = index(i, j) {
                    self.0[k].overlap.push(h);
                }
            }
        }
    }
    fn compile() -> Self {
        let mut r = Self((0..WIDTH * 100).map(|_| Sector::default()).collect());
        // Original frontages keep their room keys and station approaches.
        for i in -10..=10 {
            for j in [0, -12] {
                if j == -12 && ![-4, -1, 2, 4].contains(&i) {
                    continue;
                }
                if let Some(h) = house(i * 6, j, 0)
                    && !downtown(h.c.x, h.c.z)
                {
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
                seed: 0xa119_3471u32.wrapping_mul(id as u32 + 1),
                floors: [3, 4, 5, 2][id],
            });
        }
        for (name, points) in road_routes() {
            let mut hash = name.bytes().fold(2166136261u32, |h, b| {
                (h ^ u32::from(b)).wrapping_mul(16777619)
            });
            let mut distance = 0.;
            let mut next = 17.;
            for pair in points.windows(2) {
                let [a, b] = [pair[0], pair[1]];
                let len = a.dist(b);
                distance += len;
                if distance < next || len < 0.01 {
                    continue;
                }
                hash = hash.wrapping_mul(1664525).wrapping_add(1013904223);
                // Traffic nodes collect short runs of tight frontage. High
                // country has long gaps between homesteads and lookouts.
                let near = a.x.hypot(a.z) < 1300. || a.z.abs() < 220. || (a.z + 960.).abs() < 185.;
                next = distance
                    + if near {
                        44. + (hash % 19) as f32
                    } else {
                        64. + (hash % 133) as f32
                    };
                for side in [-1., 1.] {
                    let seed = if side > 0. {
                        hash
                    } else {
                        hash.rotate_left(17)
                    };
                    if !near && seed & 3 != 0 && terrain::grade(a.x, a.z) < 100. {
                        continue;
                    }
                    let (nx, nz) = (side * (a.z - b.z) / len, side * (b.x - a.x) / len);
                    let setback = 30. + ((seed >> 7) % 10) as f32;
                    let (x, z) = (a.x + nx * setback, a.z + nz * setback);
                    if x.abs() > 4930.
                        || z.abs() > 3950.
                        || z.abs() < 66.
                        || (x.abs() < 748. && z.abs() < 190.)
                        || (z + 960.).abs() < 29.
                        || (x + 480.).abs() < 29.
                        || terrain::park(x, z)
                        || road_distance(x, z) < 27.
                    {
                        continue;
                    }
                    let y = terrain::grade(x, z);
                    let h = House {
                        c: Pos::new(x, y, z),
                        seed,
                        yaw: nx.atan2(nz),
                        floors: if near && y < 70. {
                            2 + ((seed >> 24) % 5) as i32
                        } else {
                            2 + ((seed >> 24) % 2) as i32
                        },
                    };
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
        let t = ((u.abs() - 12.6) / 5.).max((v.abs() - 10.4) / 5.).max(0.);
        if t < 1. {
            return h.c.y + (natural - h.c.y) * (t * t * (3. - 2. * t));
        }
    }
    natural
}
