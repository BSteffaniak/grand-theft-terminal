//! Ordinary street elevations. Dimensions are metres, y is the absolute base
//! of a piece. The inhabited shell belongs to `modern`; nothing here seals a
//! window, fills a light well or assumes the roof is an unoccupied attic.
use super::*;
use crate::model::Shape::{self, Bevel, Hip, Vault};

const IRON: u32 = 0x293944;
const LIMESTONE: u32 = 0xe0d4b9;
const COPPER: u32 = 0x447672;
const OAK: u32 = 0x995b36;
const SIDES: [f32; 2] = [-1., 1.];

struct Street<'a> {
    h: House,
    out: &'a mut Vec<Block>,
    family: Family,
    area: &'static str,
    key: u32,
    wall: u32,
    trim: u32,
    roof: u32,
    range: f32,
}

pub(super) fn emit(h: House, eye: Pos, out: &mut Vec<Block>) {
    let range = h.distance_to_edge(eye);
    let layout = h.layout();
    let area = neighborhood(h.c);
    // Several lots may share a tenant seed. Mix in the actual street address.
    let mut key = h.seed ^ h.c.x.to_bits().rotate_left(9) ^ h.c.z.to_bits().rotate_right(11);
    key = (key ^ (key >> 16)).wrapping_mul(0x7feb352d);
    key ^= key >> 15;
    let (wall, trim, roof) = match area {
        "Old Town" => (0xbd8a66, LIMESTONE, 0x784738),
        "Chinatown" => (0xe0bb87, 0xb33f29, 0x315d58),
        "Exchange" => (0x6e909b, 0xdab175, IRON),
        "University" => (0xad6551, LIMESTONE, COPPER),
        "Docklands" => (0x975b47, 0xd89340, 0x53636c),
        "Garden Belt" => (0xdac7a2, COPPER, 0x835145),
        "Hill Country" => (0xc69f79, OAK, 0x354e51),
        _ if key & 1 == 0 => (0xcba77c, 0x724837, 0x854b37),
        _ => (0xd7d1bb, 0x47655c, 0x536674),
    };
    let mut street = Street {
        h,
        out,
        family: layout.family,
        area,
        key,
        wall,
        trim,
        roof,
        range,
    };
    let (w, d) = (h.w(), h.d());
    let top = h.y(h.floors);
    // Keep the same roof structure at every LOD. Split distant solids at
    // the actual court boundaries, including for an off-centre court.
    if let Some(Rect(cx, cz, cw, cd)) = layout.court {
        for s in SIDES {
            let depth = (d - cd) * 0.5 - s * cz;
            let z = s * (d - depth) * 0.5;
            let width = (w - cw) * 0.5 - s * cx;
            if range >= 110. {
                street.slab([0., h.y(0), z], [w, top - h.y(0), depth], wall);
                street.slab(
                    [s * (w - width) * 0.5, h.y(0), cz],
                    [width, top - h.y(0), cd],
                    wall,
                );
            }
            street.pavilion(z + s * 0.25, depth + 0.5, s > 0.);
        }
    } else {
        if range >= 110. {
            street.slab([0., h.y(0), 0.], [w, top - h.y(0), d], wall);
        }
        street.pavilion(0., d + 1., false);
    }
    if range > 185. {
        return;
    }
    let (x, z) = h.metric(eye);
    // Don't compile the opposite elevation from across the street. Retain
    // returns around corners and the view out from inside the building.
    if z < d * 0.5 + 2. {
        street.threshold(layout.entry);
        street.elevation(-1., eye.y);
    }
    if z > -d * 0.5 - 2. {
        street.elevation(1., eye.y);
    }
    for s in SIDES {
        if s * x > -w * 0.5 - 2. {
            street.flank(s);
        }
    }
}

impl Street<'_> {
    fn piece(
        &mut self,
        [x, y, z]: [f32; 3],
        [w, r, d]: [f32; 3],
        color: u32,
        shape: Shape,
    ) -> &mut Block {
        let mut b = Block::new(self.h.point(x, y + r * 0.5, z), w, r, d, color).shaped(shape);
        b.yaw = self.h.yaw;
        self.out.push(b);
        self.out.last_mut().unwrap()
    }

    fn slab(&mut self, p: [f32; 3], size: [f32; 3], color: u32) {
        self.piece(p, size, color, Shape::Box);
    }

    // A clear-span roof over a usable terrace. The two end screens sit on
    // exterior edge beams, not on either landing or the walkable deck.
    fn pavilion(&mut self, z: f32, depth: f32, rear: bool) {
        use Family::*;
        let h = self.h;
        let w = h.w();
        let top = h.y(h.floors);
        let span = w + 1.4;
        let k = (self.key >> 4) & 7;
        let clearance = match self.family {
            Hall | Campus => 3.65,
            Industrial => 3.25,
            Home | Shop => 2.48,
            _ => 2.85,
        };
        let eaves = top + clearance;
        let rise = (depth * 0.22).clamp(1.4, 4.8) * (0.78 + k as f32 * 0.055);
        let split = matches!(self.family, Office | Flats | Clinic | Hotel) && h.floors >= 4;
        for side in SIDES {
            self.slab(
                [side * (w * 0.5 + 0.16), top - 0.32, z],
                [0.36, clearance + 0.32, depth - 0.55],
                self.trim,
            );
        }
        if rear || split {
            // Deep shadow gap below the penthouse; its long edge faces the
            // street in hotels and turns down the lot in commercial towers.
            self.slab([0., eaves, z], [span, 0.38, depth], self.roof);
            if rear {
                return;
            }
            let hand = if k & 1 == 0 { 1. } else { -1. };
            let tall = matches!(self.family, Office | Clinic);
            let (a, b) = if tall { (0.32, 0.78) } else { (0.67, 0.43) };
            let height = rise * if tall { 1.6 } else { 0.75 };
            let x = hand * (0.41 - a * 0.5) * w;
            self.piece(
                [x, eaves + 0.38, z],
                [w * a, height, depth * b],
                0x55727c,
                Bevel,
            );
            self.slab(
                [x, eaves + 0.38 + height, z],
                [w * a + 0.6, 0.26, depth * b + 0.6],
                self.trim,
            );
            if tall {
                self.slab(
                    [-hand * w * 0.27, eaves + 0.38, z + depth * 0.14],
                    [w * 0.21, height * 0.53, depth * 0.51],
                    self.wall,
                );
            }
        } else if matches!(self.family, Industrial) || self.area == "Docklands" && k < 4 {
            // Long north-light runs. The upstand closes each high edge;
            // both the low and high ends bear on the transverse ties.
            for side in SIDES {
                self.slab(
                    [0., eaves, z + side * (depth * 0.5 - 0.47)],
                    [span, 0.29, 0.4],
                    IRON,
                );
            }
            let n = (span / 9.).round().clamp(2., 5.) as i32;
            let bay = span / n as f32;
            for i in 0..n {
                let x = -span * 0.5 + bay * i as f32;
                let r = bay * (0.22 + k as f32 * 0.018);
                self.slab(
                    [x + bay - 0.09, eaves + 0.29, z],
                    [0.18, r, depth],
                    0x71989f,
                );
                self.slab_slope(
                    [x, eaves + 0.29],
                    [x + bay, eaves + 0.29 + r],
                    z,
                    depth,
                    self.roof,
                );
            }
        } else if matches!(self.family, Hall | Campus) || self.area == "University" {
            let nave = span * (0.48 + 0.04 * k as f32);
            self.slab([0., eaves, z], [span, 0.36, depth], self.trim);
            self.piece(
                [0., eaves + 0.36, z],
                [nave, rise * 1.26, depth],
                self.roof,
                Vault,
            );
            if k < 5 {
                for s in SIDES {
                    self.piece(
                        [s * (span + nave) * 0.25, eaves + 0.36, z],
                        [(span - nave) * 0.5, rise * 0.48, depth],
                        self.roof,
                        Hip,
                    );
                }
            }
        } else if self.area == "Chinatown" || (w > 18. && k < 3) {
            // Unequal cross ridges sharing a valley, with a single eaves tie.
            self.slab([0., eaves, z], [span, 0.24, depth], IRON);
            let left = span * (0.35 + 0.04 * k as f32);
            for (x, width, r) in [
                ((left - span) * 0.5, left, rise),
                (left * 0.5, span - left, rise * 0.76),
            ] {
                let cap = self.piece([x, eaves + 0.24, z], [depth, r, width], self.roof, Hip);
                cap.yaw += std::f32::consts::FRAC_PI_2;
            }
        } else {
            let r = if self.area == "Hill Country" {
                rise * 1.52
            } else {
                rise
            };
            self.piece([0., eaves, z], [span, r, depth], self.roof, Hip);
            if self.area == "Old Town" || k & 1 == 1 {
                let x = w * if k < 4 { -0.27 } else { 0.27 };
                self.slab(
                    [x, eaves, z + depth * 0.18],
                    [0.91, r + 0.58, 0.78],
                    self.wall,
                );
                self.slab(
                    [x, eaves + r + 0.58, z + depth * 0.18],
                    [1.14, 0.18, 1.02],
                    IRON,
                );
            }
        }
    }

    fn slab_slope(&mut self, [a, y]: [f32; 2], [b, high]: [f32; 2], z: f32, d: f32, color: u32) {
        let rise = high - y;
        let len = b - a;
        let roll = rise.atan2(len);
        self.piece(
            [(a + b) * 0.5, y + rise * 0.5 - 0.11, z],
            [len.hypot(rise), 0.22, d],
            color,
            Shape::Box,
        )
        .roll = roll;
    }

    // Use the same spacing and pier centres as modern::perimeter. Ground
    // floor runs stop on either side of the entry; upper runs are continuous.
    fn grid(&self, span: f32) -> (i32, f32, f32) {
        use Family::*;
        let (spacing, pier): (f32, f32) = match self.family {
            Home | Flats | Hotel => (3.3, 0.85),
            Industrial => (6., 0.76),
            Hall => (4.8, 0.55),
            _ => (4., 0.26),
        };
        let count = (span / spacing).round().max(1.) as i32;
        let width = pier.min(span * 0.45);
        (count, (span - width) / count as f32, width)
    }

    fn threshold(&mut self, entry: f32) {
        use Family::*;
        let h = self.h;
        let w = h.w();
        let z = -h.d() * 0.5;
        let y = h.y(0);
        let low = matches!(self.family, Home | Flats);
        let (x, width, projection) = match self.family {
            Home if self.key & 2 == 0 => (entry, 4.1, 1.35),
            Home | Flats => (entry + w * 0.09, w * 0.62, 1.65),
            Shop | Campus | Hall => (0., w + 0.36, 1.98),
            Industrial => (entry, w * 0.68, 2.35),
            Hotel => (entry, w * 0.54, 2.65),
            Clinic => (0., w * 0.83, 2.15),
            Office => (0., w * 0.46, 1.82),
        };
        let base = y + if low {
            2.49
        } else if self.family == Industrial {
            4.15
        } else {
            3.06
        };
        let outer = z - projection;
        self.slab(
            [x, base, z - projection * 0.5],
            [width, 0.19, projection],
            self.trim,
        );
        if self.family == Home {
            self.piece(
                [x, base + 0.19, z - projection * 0.5],
                [width + 0.32, 0.46, projection + 0.16],
                self.roof,
                Hip,
            );
        }
        if self.range > 82. {
            return;
        }
        self.slab([x, base - 0.08, outer], [width + 0.09, 0.17, 0.14], IRON);
        let arcaded = matches!(self.family, Hall | Campus) || self.area == "Old Town" && !low;
        // Deep reveals carried back to the jambs. Keep the whole 2.4 m
        // opening clear and the street free of uncollidable freestanding posts.
        for s in SIDES {
            let span = w * 0.5 - s * entry - 1.2;
            let (n, bay, pier) = self.grid(span);
            let start = entry + s * (1.2 + 0.5 * pier);
            let depth = if arcaded { 0.53 } else { 0.23 };
            for i in 0..=n {
                let u = start + s * i as f32 * bay;
                if i == 0 || arcaded || self.family == Shop || i == n {
                    self.slab(
                        [u, y, z - depth * 0.5],
                        [pier * 0.92, base - y, depth],
                        if i == 0 { self.trim } else { self.wall },
                    );
                }
                if i == n || self.range > 42. {
                    continue;
                }
                let mid = u + s * bay * 0.5;
                if arcaded && (mid - x).abs() + bay * 0.5 <= width * 0.5 {
                    // Splayed haunches spring from the masonry, leaving
                    // daylight between them and a straight lintel above.
                    for hand in SIDES {
                        let a = mid + hand * bay * 0.5;
                        let b = mid + hand * bay * 0.19;
                        self.slab_slope(
                            [a, base - 0.62],
                            [b, base - 0.02],
                            z - 0.46,
                            0.94,
                            LIMESTONE,
                        );
                    }
                } else if self.family == Shop {
                    self.slab(
                        [mid, y + 0.24, z - 0.10],
                        [bay - pier * 0.6, 0.09, 0.25],
                        IRON,
                    );
                    if self.area == "Chinatown" || self.key & 1 == 0 {
                        self.piece(
                            [u, base - 0.61, outer + 0.18],
                            [0.33, 0.62, 0.33],
                            0xe69445,
                            Shape::Drum,
                        );
                    }
                }
            }
        }
        if self.range > 28. {
            return;
        }
        self.slab(
            [entry, y + if low { 2.31 } else { 2.56 }, z - 0.09],
            [2.48, 0.12, 0.21],
            IRON,
        );
        self.slab([entry, base - 0.06, z - 0.63], [1.26, 0.07, 0.18], 0xffdaa0);
        if matches!(self.family, Industrial | Hotel | Office | Clinic) {
            for side in SIDES {
                let span = w * 0.5 - side * entry - 1.2;
                let (_, bay, pier) = self.grid(span);
                let runs = ((width * 0.38 - 1.2 - pier * 0.5) / bay).floor().max(0.);
                let u = entry + side * (1.2 + 0.5 * pier + runs * bay);
                self.piece(
                    [u, base + 0.52, z - projection * 0.45],
                    [0.085, 0.085, (projection * 0.9).hypot(0.8)],
                    IRON,
                    Shape::Box,
                )
                .pitch = 0.8_f32.atan2(projection * 0.9);
            }
        }
    }

    fn elevation(&mut self, s: f32, eye_y: f32) {
        use Family::*;
        let h = self.h;
        let w = h.w();
        let z = s * h.d() * 0.5;
        let top = h.y(h.floors);
        let (n, bay, pier) = self.grid(w);
        let start = -w * 0.5 + pier * 0.5;
        let front = s < 0.;
        let bottom = if front { h.y(1) } else { h.y(0) };
        let domestic = matches!(self.family, Home | Flats | Hotel);
        let vertical = matches!(self.family, Office | Industrial | Campus | Hall);
        let trim = self.trim;
        self.slab(
            [0., top - 0.29, z + s * 0.19],
            [w + 0.63, 0.29, 0.4],
            self.roof,
        );
        if self.range > 122. {
            return;
        }
        if top > bottom {
            for i in 0..=n {
                if i != 0 && i != n && (!vertical && i % 3 != 1 || self.range > 60. && i % 2 == 1) {
                    continue;
                }
                let x = start + i as f32 * bay;
                let depth = if vertical { 0.69 } else { 0.24 };
                self.slab(
                    [x, bottom, z + s * depth * 0.5],
                    [pier * 0.84, top - bottom, depth],
                    if vertical { trim } else { self.wall },
                );
            }
        }
        let group = (1 + (self.key % 3) as i32).min(n);
        for f in 1..h.floors {
            let y = h.y(f);
            let close = self.range < 39. && (eye_y - y).abs() < 15.;
            if domestic && (front || self.area == "Hill Country" || self.key & 4 != 0) {
                let shift = if self.key & 8 == 0 { 0 } else { f / 2 };
                let first = (shift + (self.key >> 8) as i32) % (n - group + 1);
                let x = start + (first as f32 + group as f32 * 0.5) * bay;
                let width = group as f32 * bay + 0.24;
                let depth = if self.family == Hotel { 1.7 } else { 1.16 };
                let face = z + s * depth;
                self.slab(
                    [x, y - 0.18, z + s * depth * 0.5],
                    [width, 0.2, depth],
                    LIMESTONE,
                );
                self.slab([x, y, face], [width, 0.61, 0.13], trim);
                if close {
                    for side in SIDES {
                        self.slab(
                            [x + side * (width - 0.11) * 0.5, y, z + s * depth * 0.5],
                            [0.11, 1.04, depth],
                            self.wall,
                        );
                    }
                    self.slab([x, y + 0.99, face], [width, 0.08, 0.12], IRON);
                    for i in 1..group {
                        self.slab(
                            [x - width * 0.5 + 0.12 + i as f32 * bay, y + 0.6, face],
                            [0.06, 0.4, 0.06],
                            IRON,
                        );
                    }
                    if (f as u32)
                        .wrapping_add(self.key.rotate_right(5))
                        .is_multiple_of(3)
                    {
                        self.slab([x, y + 0.61, face], [1.41, 0.19, 0.31], OAK);
                        self.piece([x, y + 0.8, face], [1.38, 0.39, 0.39], 0x4b7549, Bevel);
                    }
                }
            } else if !vertical || close || f % 3 == 0 {
                let depth = if self.family == Clinic { 0.93 } else { 0.44 };
                self.slab(
                    [0., y - 0.19, z + s * depth * 0.5],
                    [w + 0.24, 0.24, depth],
                    if f % 2 == 0 { self.wall } else { trim },
                );
            }
        }
    }

    fn flank(&mut self, s: f32) {
        let h = self.h;
        let x = s * h.w() * 0.5;
        let d = h.d();
        let top = h.y(h.floors);
        self.slab(
            [x + s * 0.23, top - 0.3, 0.],
            [0.47, 0.3, d + 0.62],
            self.roof,
        );
        if self.range > 85. {
            return;
        }
        let (n, bay, pier) = self.grid(d - 0.44);
        let screens = matches!(
            self.family,
            Family::Office | Family::Industrial | Family::Hall
        );
        for i in 0..=n {
            if i != 0 && i != n && !screens {
                continue;
            }
            let z = (i as f32 - n as f32 * 0.5) * bay;
            let depth = if screens { 0.64 } else { 0.19 };
            self.slab(
                [x + s * depth * 0.5, h.y(0), z],
                [depth, top - h.y(0), pier * 0.78],
                self.wall,
            );
            if i == n && self.range < 33. {
                self.piece(
                    [x + s * (depth + 0.045), h.y(0), z],
                    [0.14, top - h.y(0), 0.14],
                    IRON,
                    Shape::Drum,
                );
            }
        }
        if self.range < 57. && !screens {
            for f in 1..h.floors {
                self.slab(
                    [x + s * 0.2, h.y(f) - 0.16, 0.],
                    [0.42, 0.18, d + 0.2],
                    self.trim,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threshold_and_skyline_agree_on_rotated_lots() {
        for (area, x, z) in neighborhood_centers().iter().copied() {
            for seed in 0..24 {
                let h = House {
                    sx: 1.2,
                    sz: 0.93,
                    c: Pos::new(x, 11., z),
                    yaw: 0.62,
                    seed,
                    floors: 1 + (seed % 8) as i32,
                };
                let door = h.layout().entry;
                let mut near = Vec::new();
                let mut far = Vec::new();
                emit(h, h.point(door, h.y(0), -h.d() * 0.5 - 3.), &mut near);
                emit(h, h.point(door, h.y(0), -h.d() * 0.5 - 250.), &mut far);
                assert!(far.len() <= 16, "{area} {seed}: {}", far.len());
                let mass = far[0];
                assert_eq!((mass.size.x, mass.size.z), (h.w(), h.d()));
                assert_eq!(mass.size.y, h.y(h.floors) - h.y(0));
                for (a, b) in near.iter().zip(&far[1..]) {
                    assert_eq!((a.shape, a.yaw, a.roll), (b.shape, b.yaw, b.roll));
                    assert_eq!(a.pos, b.pos);
                    assert_eq!(a.size, b.size);
                }
                for b in near {
                    assert!(b.size.x > 0. && b.size.y > 0. && b.size.z > 0.);
                    let (x, z) = h.metric(b.pos);
                    let low = b.pos.y
                        - b.size.y * 0.5
                        - b.size.x * b.roll.sin().abs() * 0.5
                        - b.size.z * b.pitch.sin().abs() * 0.5;
                    if low < h.y(0) + 2.25 && z - b.size.z * 0.5 < -h.d() * 0.5 + 0.1 {
                        assert!(
                            (x - door).abs() - b.size.x * 0.5 >= 1.19,
                            "{area} {seed}: {b:?}"
                        );
                    }
                }
            }
        }
    }
}
