//! Ordinary street elevations. Dimensions are metres, y is the absolute base
//! of a piece. The inhabited shell belongs to `modern`; nothing here seals a
//! window, fills a light well or assumes the roof is an unoccupied attic.
use super::*;
use crate::model::Shape::{self, Bevel, Hip, Vault};

use Idiom::*;

#[cfg(test)]
mod bay_tests;
mod bays;

const SIDES: [f32; 2] = [-1., 1.];

struct Street<'a> {
    h: House,
    out: &'a mut Vec<Block>,
    family: Family,
    style: Style,
    key: u32,
    range: f32,
}

pub(super) fn emit(h: House, eye: Pos, out: &mut Vec<Block>) {
    let range = h.distance_to_edge(eye);
    let layout = h.layout();
    let style = h.style();
    let wall = style.wall;
    // Several lots may share a tenant seed. Mix in the actual street address.
    let mut key = h.seed ^ h.c.x.to_bits().rotate_left(9) ^ h.c.z.to_bits().rotate_right(11);
    key = (key ^ (key >> 16)).wrapping_mul(0x7feb352d);
    key ^= key >> 15;
    let mut street = Street {
        h,
        out,
        family: layout.family,
        style,
        key,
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

    // The lowland settlements share Garden joinery indoors, but not the
    // belt's glass nursery roofs or fabric sun shades.
    fn farmstead(&self) -> bool {
        self.style.idiom == Garden && neighborhood(self.h.c) == "Countryside"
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
        let Style {
            idiom,
            wall,
            trim,
            wood,
            accent,
            ..
        } = self.style;
        for side in SIDES {
            self.slab(
                [side * (w * 0.5 + 0.16), top - 0.32, z],
                [0.36, clearance + 0.32, depth - 0.55],
                self.style.trim,
            );
        }
        // Only the street wing gets the full profile: at most seven pieces
        // above the two edge beams, even on a courtyard lot.
        if rear {
            self.slab([0., eaves, z], [span, 0.38, depth], accent);
            return;
        }
        let hand = if k & 1 == 0 { 1. } else { -1. };
        let civic = matches!(self.family, Hall | Campus | Hotel);
        // A second construction within each street tradition. Use a different
        // address bit from the ridge height and handedness; never camera range.
        let split = self.key & 0x100 != 0;
        match idiom {
            Lantern if split => {
                // A fire wall separates two narrow merchants' roofs. The
                // raised party wall returns all the way to the rear lane.
                for s in SIDES {
                    let r = rise * (0.72 + s * hand * 0.18);
                    let x = s * span * 0.25;
                    self.piece([x, eaves, z], [span * 0.5, r, depth], accent, Hip);
                    self.slab(
                        [x, eaves + r * 0.84, z],
                        [span * 0.32, 0.24, depth * 0.28],
                        trim,
                    );
                }
                self.slab([0., eaves, z], [0.32, rise + 0.35, depth], wall);
                self.slab([0., eaves + rise + 0.35, z], [0.65, 0.18, depth], trim);
            }
            Lantern => {
                // Stacked eaves, swept tips and a narrower upper lantern.
                self.piece(
                    [0., eaves, z],
                    [span + 0.9, rise * 0.54, depth],
                    accent,
                    Hip,
                );
                for s in SIDES {
                    self.slab_slope(
                        [s * span * 0.42, eaves + 0.12],
                        [s * (span * 0.5 + 0.62), eaves + 0.68],
                        z,
                        depth,
                        trim,
                    );
                }
                let upper = if civic { 0.69 } else { 0.48 };
                self.slab(
                    [0., eaves + rise * 0.28, z],
                    [span * upper, rise * 0.38, depth * 0.48],
                    trim,
                );
                self.piece(
                    [0., eaves + rise * 0.66, z],
                    [span * (upper + 0.18), rise * 0.55, depth * 0.68],
                    accent,
                    Hip,
                );
            }
            Heritage if split => {
                // Stepped end gable on the street, slate pitch behind.
                self.piece([0., eaves, z], [depth, rise, span], trim, Hip)
                    .yaw += std::f32::consts::FRAC_PI_2;
                for i in 0..4 {
                    self.slab(
                        [0., eaves + rise * 0.3 * i as f32, z - depth * 0.5],
                        [span * (1. - 0.24 * i as f32), rise * 0.3, 0.44],
                        wall,
                    );
                }
            }
            Heritage => {
                // Broken ridge line with a capped masonry stack.
                let left = span * (0.35 + 0.04 * k as f32);
                for (x, width, r) in [
                    ((left - span) * 0.5, left, rise * 1.28),
                    (left * 0.5, span - left, rise * 0.87),
                ] {
                    self.piece([x, eaves, z], [depth, r, width], accent, Hip)
                        .yaw += std::f32::consts::FRAC_PI_2;
                }
                let x = (left - span) * 0.5;
                self.slab([x, eaves, z], [0.91, rise * 1.28 + 0.58, 0.78], wall);
                self.slab([x, eaves + rise * 1.28 + 0.58, z], [1.14, 0.18, 1.02], trim);
            }
            Marble => {
                self.slab([0., eaves, z], [span, 0.36, depth], trim);
                self.slab([0., eaves + 0.36, z], [span + 0.54, 0.19, depth], wall);
                let r = rise * if civic { 0.94 } else { 0.61 };
                if split {
                    // A blue rotunda on a stone drum instead of a pediment.
                    let diameter = span.min(depth) * 0.72;
                    self.piece(
                        [0., eaves + 0.55, z],
                        [diameter, r * 0.58, diameter],
                        wall,
                        Shape::Drum,
                    );
                    self.piece(
                        [0., eaves + 0.55 + r * 0.58, z],
                        [diameter, r * 1.24, diameter],
                        accent,
                        Shape::Dome,
                    );
                    return;
                }
                for s in SIDES {
                    self.slab_slope(
                        [s * span * 0.5, eaves + 0.65],
                        [0., eaves + 0.65 + r],
                        z,
                        depth,
                        trim,
                    );
                }
            }
            Terracotta if split => {
                // Paired tiled loggias with an open slot over the shared deck.
                self.slab([0., eaves, z], [span, 0.24, depth], wood);
                for s in SIDES {
                    self.piece(
                        [s * span * 0.3, eaves + 0.24, z],
                        [span * 0.4, rise * (0.65 + 0.2 * s * hand), depth],
                        accent,
                        Hip,
                    );
                }
            }
            Terracotta => {
                self.piece([0., eaves, z], [span, rise * 0.68, depth], accent, Hip);
                let x = hand * w * 0.26;
                let tower = if civic { rise * 1.52 } else { rise };
                self.slab([x, eaves, z], [w * 0.23, tower, depth * 0.31], wall);
                self.piece(
                    [x, eaves + tower, z],
                    [w * 0.29, rise * 0.42, depth * 0.39],
                    accent,
                    Hip,
                );
            }
            Steel if split => {
                // Converted cold store: segmental shed with a long ridge vent.
                self.piece([0., eaves, z], [span, rise, depth], trim, Vault);
                self.slab(
                    [0., eaves + rise * 0.9, z],
                    [span * 0.22, rise * 0.42, depth * 0.8],
                    wall,
                );
                self.slab(
                    [0., eaves + rise * 1.32, z],
                    [span * 0.28, 0.28, depth * 0.86],
                    accent,
                );
            }
            Steel => {
                let n = if matches!(self.family, Industrial | Hall) {
                    3
                } else {
                    2
                };
                let bay = span / n as f32;
                // A transverse tie carries the inner sawtooth valleys.
                self.slab([0., eaves, z], [span, 0.17, depth], trim);
                for i in 0..n {
                    let x = -span * 0.5 + bay * i as f32;
                    self.slab([x + bay - 0.09, eaves, z], [0.18, rise, depth], trim);
                    self.slab_slope([x, eaves + 0.11], [x + bay, eaves + rise], z, depth, accent);
                }
            }
            Glass => {
                self.slab([0., eaves, z], [span, 0.38, depth], trim);
                if split {
                    // Twin lift screens recede on opposite diagonals.
                    for s in SIDES {
                        self.piece(
                            [s * w * 0.24, eaves + 0.38, s * depth * 0.15 + z],
                            [w * 0.32, rise * (1.28 + s * hand * 0.43), depth * 0.64],
                            accent,
                            Bevel,
                        );
                    }
                    return;
                }
                let tall = matches!(self.family, Office | Clinic);
                let (a, b) = if tall { (0.32, 0.78) } else { (0.67, 0.43) };
                let height = rise * if tall { 1.6 } else { 0.75 };
                let x = hand * (0.41 - a * 0.5) * w;
                self.piece(
                    [x, eaves + 0.38, z],
                    [w * a, height, depth * b],
                    accent,
                    Bevel,
                );
                self.slab(
                    [x, eaves + 0.38 + height, z],
                    [w * a + 0.6, 0.26, depth * b + 0.6],
                    trim,
                );
            }
            Garden if self.farmstead() => {
                // Barn truss. A hay loft has two pitches on each side;
                // the lower lean-to version has a single off-centre ridge.
                self.slab([0., eaves, z], [span, 0.22, depth], wood);
                let peak = [
                    if split { 0. } else { hand * span * 0.21 },
                    eaves + rise * 1.32,
                ];
                for s in SIDES {
                    let foot = [s * span * 0.5, eaves + 0.12];
                    if split {
                        let knee = [s * span * 0.33, eaves + rise];
                        self.slab_slope(foot, knee, z, depth, trim);
                        self.slab_slope(knee, peak, z, depth, trim);
                    } else {
                        self.slab_slope(foot, peak, z, depth, trim);
                    }
                }
            }
            Garden if split => {
                self.slab([0., eaves, z], [span, 0.24, depth], wood);
                self.piece([0., eaves + 0.24, z], [span, rise, depth], accent, Hip);
                self.piece(
                    [hand * span * 0.23, eaves + 0.24, z - depth * 0.26],
                    [span * 0.38, rise * 0.86, depth * 0.48],
                    trim,
                    Vault,
                );
            }
            Garden => {
                self.slab([0., eaves, z], [span, 0.24, depth], wood);
                for s in SIDES {
                    self.piece(
                        [s * span * 0.25, eaves + 0.24, z],
                        [span * 0.5, rise * 0.72, depth],
                        accent,
                        Vault,
                    );
                }
            }
            Alpine => {
                let ridge = if split { hand * span * 0.23 } else { 0. };
                self.slab([0., eaves, z], [span + 1.2, 0.21, depth], wood);
                for s in SIDES {
                    self.slab_slope(
                        [s * (span * 0.5 + 0.6), eaves + 0.11],
                        [ridge, eaves + rise * 1.68],
                        z,
                        depth,
                        accent,
                    );
                }
                self.slab(
                    [ridge, eaves + rise * 1.68 - 0.22, z],
                    [0.38, 0.42, depth],
                    wood,
                );
            }
            Academic => {
                let nave = span * (0.48 + 0.04 * k as f32);
                self.slab([0., eaves, z], [span, 0.36, depth], trim);
                self.piece(
                    [0., eaves + 0.36, z],
                    [nave, rise * 1.26, depth],
                    accent,
                    Vault,
                );
                if split {
                    // A reading-room lantern along the crown of the vault.
                    self.slab(
                        [0., eaves + 0.36 + rise * 1.13, z],
                        [nave * 0.37, rise * 0.43, depth * 0.68],
                        wall,
                    );
                    self.piece(
                        [0., eaves + 0.36 + rise * 1.56, z],
                        [nave * 0.45, rise * 0.31, depth * 0.74],
                        trim,
                        Hip,
                    );
                } else if civic {
                    for s in SIDES {
                        self.piece(
                            [s * (span + nave) * 0.25, eaves + 0.36, z],
                            [(span - nave) * 0.5, rise * 0.48, depth],
                            accent,
                            Hip,
                        );
                    }
                }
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
        let (x, width, projection): (f32, f32, f32) = match self.family {
            Home if self.key & 2 == 0 => (entry, 4.1, 1.35),
            Home | Flats => (entry + w * 0.09, w * 0.62, 1.65),
            // A shop door gets its own narrow hood. Shade the display runs
            // separately, on the actual window grid rather than stretching
            // one awning across a whole block.
            Shop => (entry, 4.2, if self.key & 2 == 0 { 2.56 } else { 1.48 }),
            Campus | Hall => (0., w + 0.36, 1.98),
            Industrial => (entry, w * 0.68, 2.35),
            Hotel => (entry, w * 0.54, 2.65),
            Clinic => (0., w * 0.83, 2.15),
            Office => (0., w * 0.46, 1.82),
        };
        // Keep the entrance and its fittings under the awning even on
        // asymmetric plans (e.g. a shop with a side stair).
        let margin = (width * 0.5 - 1.95).max(0.);
        let x = x.clamp(entry - margin, entry + margin);
        let base = y + if low {
            2.49
        } else if self.family == Industrial {
            4.15
        } else {
            3.06
        };
        let Style {
            idiom,
            trim,
            wood,
            accent,
            wall,
            ceiling,
            ..
        } = self.style;
        // The district sets the section of the porch; the tenant still
        // determines its span and the actual opening determines its centre.
        let farm = self.farmstead();
        let projection = match idiom {
            Lantern => projection.max(2.32_f32), // continuous covered passage
            Heritage => projection.min(1.28),
            Marble => 2.6,
            Terracotta => projection.max(1.94),
            Glass => 2.42,
            Academic => 2.14,
            Alpine => 2.24,
            Garden if farm => 2.52,
            Garden | Steel => projection,
        };
        let outer = z - projection;
        let cloth = !farm
            && matches!(idiom, Terracotta | Garden | Heritage)
            && !matches!(self.family, Industrial | Office | Clinic);
        let center = z - projection * 0.5;
        if cloth {
            // A level soffit carries the lights beneath the pitched fabric.
            self.slab([x, base, center], [width, 0.06, projection], wood);
            // Alternate whole fabric panels, not floating stripes. Merge them
            // to one pitched plane beyond storefront viewing distance.
            let count = if self.range < 29. && matches!(self.family, Shop | Hotel) {
                ((width / 2.).round() as i32).clamp(2, 6) * 2 + 1
            } else {
                1
            };
            let panel = width / count as f32;
            for i in 0..count {
                let u = x - width * 0.5 + (i as f32 + 0.5) * panel;
                self.piece(
                    [u, base + 0.21, center],
                    [panel, 0.1, projection.hypot(0.42)],
                    if i % 2 == 0 { accent } else { ceiling },
                    Shape::Box,
                )
                .pitch = 0.42_f32.atan2(projection);
            }
        } else {
            self.slab([x, base, center], [width, 0.19, projection], trim);
            if farm {
                for side in SIDES {
                    self.slab_slope(
                        [x + side * width * 0.5, base + 0.28],
                        [x, base + 0.97],
                        center,
                        projection,
                        wood,
                    );
                }
            } else if matches!(idiom, Lantern | Alpine) || self.family == Home {
                self.piece(
                    [x, base + 0.19, center],
                    [width + 0.32, 0.46, projection + 0.16],
                    accent,
                    Hip,
                );
            }
        }
        if self.family == Shop {
            // Group one or two bays. Start at the edge of the entrance
            // hood; stop at the last pier. Leave clerestories above.
            for side in SIDES {
                let span = w * 0.5 - side * entry - 1.2;
                let (n, bay, pier) = self.grid(span);
                let mut left = width * 0.5;
                let group = if self.key & 4 == 0 { 1 } else { 2 };
                for i in (0..n).step_by(group) {
                    let right = 1.2 + pier * 0.5 + (i + group as i32).min(n) as f32 * bay;
                    let length = right - left - 0.06;
                    if length > 0.35 {
                        let u = entry + side * (left + right) * 0.5;
                        // Shop runs share the lane eave in Chinatown. Stone
                        // terraces use deeper shades; the old brick lanes
                        // leave the upper lights exposed under short hoods.
                        let (run, fall): (f32, f32) = match idiom {
                            Lantern => (projection, 0.18),
                            Marble => (2.34, 0.31),
                            Heritage => (1.16, 0.42),
                            Terracotta => (1.86, 0.54),
                            Glass => (2.12, 0.12),
                            _ => (
                                if projection > 2. { 1.32 } else { 2.08 },
                                if cloth { 0.54 } else { 0.28 },
                            ),
                        };
                        self.piece(
                            [u, base + 0.12 - fall * 0.5, z - run * 0.5],
                            [length, 0.12, run.hypot(fall)],
                            accent,
                            Shape::Box,
                        )
                        .pitch = fall.atan2(run);
                        if self.range < 42. {
                            self.slab([u, base - fall, z - run], [length, 0.18, 0.1], wood);
                        }
                    }
                    left = right;
                }
            }
        }
        if self.range > 82. {
            return;
        }
        let fascia = match self.family {
            Hotel | Shop => 0.42,
            Industrial => 0.33,
            _ => 0.18,
        };
        self.slab(
            [x, base - 0.09, outer],
            [width + 0.09, fascia, 0.14],
            if cloth { accent } else { wood },
        );
        // Keep the public opening between runs. Shops already shade each display.
        if self.family != Shop {
            self.bays(-1., 0, Some((entry, 2.4)));
        }
        let arcaded =
            matches!(idiom, Marble | Academic | Terracotta) || matches!(self.family, Hall | Campus);
        // Deep reveals carried back to the jambs. Keep the whole 2.4 m
        // opening clear and the street free of uncollidable freestanding posts.
        for s in SIDES {
            let span = w * 0.5 - s * entry - 1.2;
            let (n, bay, pier) = self.grid(span);
            let start = entry + s * (1.2 + 0.5 * pier);
            for i in 0..=n {
                let depth = if i == 0 && self.family == Shop {
                    0.78
                } else if arcaded {
                    0.53
                } else {
                    0.23
                };
                let u = start + s * i as f32 * bay;
                if i == 0 || arcaded || self.family == Shop || i == n || self.range < 30. {
                    let column = matches!(idiom, Marble);
                    let color = if column {
                        ceiling
                    } else if i == 0 {
                        accent
                    } else {
                        trim
                    };
                    self.piece(
                        [u, y, z - depth * 0.5],
                        [pier * 0.92, base - y, depth],
                        color,
                        if column { Shape::Drum } else { Shape::Box },
                    );
                    if self.range < 30. && (column || i == 0) {
                        self.slab(
                            [u, base - 0.19, z - depth * 0.5],
                            [pier, 0.19, depth + 0.18],
                            wall,
                        );
                        self.slab([u, y, z - depth * 0.5], [pier, 0.31, depth + 0.09], wood);
                    }
                }
                if i == n || self.range > 42. {
                    continue;
                }
                let mid = u + s * bay * 0.5;
                if self.range < 30. {
                    let sill = if matches!(self.family, Home | Flats | Hotel) {
                        0.83
                    } else {
                        0.32
                    };
                    self.slab([mid, y + sill - 0.12, z - 0.14], [bay, 0.12, 0.3], wood);
                    if matches!(idiom, Garden | Terracotta) && sill > 0.8 {
                        self.piece(
                            [mid, y + 0.22, z - 0.29],
                            [bay * 0.62, 0.29, 0.48],
                            accent,
                            Bevel,
                        );
                        self.piece(
                            [mid, y + 0.51, z - 0.29],
                            [bay * 0.65, 0.28, 0.5],
                            0x4b7549,
                            Bevel,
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
            self.style.trim,
        );
        self.slab([entry, base - 0.06, z - 0.63], [1.26, 0.07, 0.18], 0xffdaa0);
        // Fixtures attach to the canopy or a jamb, never to the paving.
        match idiom {
            Lantern if low => {
                // A hanging tassel under a house eave would be at face
                // height. Recess a pair of lights into the porch instead.
                for side in SIDES {
                    self.slab(
                        [entry + side * 1.58, base - 0.08, outer + 0.28],
                        [0.32, 0.09, 0.32],
                        0xffdaa0,
                    );
                }
            }
            Lantern => {
                for side in SIDES {
                    let u = entry + side * 1.58;
                    self.piece(
                        [u, base - 0.66, outer + 0.28],
                        [0.43, 0.59, 0.43],
                        accent,
                        Shape::Drum,
                    );
                    self.slab([u, base - 0.07, outer + 0.28], [0.32, 0.08, 0.32], wood);
                    self.slab([u, base - 0.82, outer + 0.28], [0.08, 0.16, 0.08], trim);
                }
            }
            Marble | Academic => {
                for side in SIDES {
                    self.slab_slope(
                        [entry + side * 1.72, base + 0.22],
                        [entry, base + 0.86],
                        outer,
                        0.32,
                        ceiling,
                    );
                }
            }
            Alpine | Heritage => {
                for side in SIDES {
                    self.slab_slope(
                        [entry + side * 1.46, base - 0.62],
                        [entry + side * 1.91, base],
                        z - 0.28,
                        0.45,
                        wood,
                    );
                }
            }
            Steel | Glass => self.slab([x, base + 0.19, outer], [width, 0.08, 0.19], accent),
            Garden | Terracotta => {
                self.piece(
                    [entry, base - 0.09, outer - 0.1],
                    [2.32, 0.3, 0.15],
                    ceiling,
                    Bevel,
                );
            }
        }
        if self.family == Clinic {
            for size in [[0.78, 0.24, 0.14], [0.24, 0.78, 0.14]] {
                self.slab(
                    [entry, base + 0.39 - size[1] * 0.5, outer - 0.13],
                    size,
                    accent,
                );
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
        let gate = if front { None } else { h.rear_gate() };
        let bottom = if front || gate.is_some() {
            h.y(1)
        } else {
            h.y(0)
        };
        let domestic = matches!(self.family, Home | Flats | Hotel);
        let vertical = matches!(self.family, Office | Industrial | Campus | Hall);
        let Style {
            idiom,
            trim,
            wood,
            accent,
            ceiling,
            ..
        } = self.style;
        // The deepest returns sit on real piers. Rhythm continues through
        // upper levels, so the street and lane read as one building even
        // when the roof is cropped out. No extra row of cosmetic windows.
        let farm = self.farmstead();
        let (frame, projection, cadence, relief) = match idiom {
            Lantern => (accent, 0.33, 2, 0.37),
            Heritage => (wood, 0.28, 3, 0.19),
            Marble => (ceiling, 0.42, 2, 0.46),
            Terracotta => (trim, 0.19, 3, 0.34),
            Steel => (trim, 0.59, 2, 0.53),
            Glass => (trim, 0.59, 4, 0.72),
            Academic => (ceiling, 0.42, 3, 0.6),
            Garden if farm => (wood, 0.26, 2, 0.25),
            Garden => (trim, 0.19, 4, 0.17),
            Alpine => (wood, 0.28, 2, 0.5),
        };
        let detail = front && self.range < 26.;
        self.slab(
            [0., top - 0.29, z + s * 0.19],
            [w + 0.63, 0.29, 0.4],
            self.style.accent,
        );
        if self.range > 122. {
            return;
        }
        if top > bottom {
            for i in 0..=n {
                if !detail
                    && i != 0
                    && i != n
                    && (!vertical && i % 3 != 1 || self.range > 60. && i % 2 == 1)
                {
                    continue;
                }
                let x = start + i as f32 * bay;
                let primary = i == 0 || i == n || i % cadence == 0;
                let depth = projection
                    + if vertical { 0.18 } else { 0. }
                    + if primary && bottom > h.y(0) {
                        relief
                    } else {
                        0.
                    };
                self.slab(
                    [x, bottom, z + s * depth * 0.5],
                    [pier * 0.84, top - bottom, depth],
                    frame,
                );
            }
        }
        if !front && self.range <= 82. {
            self.bays(s, 0, gate);
        }
        for f in 1..h.floors {
            let y = h.y(f);
            let close = self.range < 39. && (eye_y - y).abs() < 15.;
            // Horizontal rails hug modern::perimeter's opaque sill and
            // head. Continuous jambs above serve every floor; individual
            // hoods and shutters only appear near the viewer's level.
            if detail && (eye_y - y).abs() < 7. {
                let sill = y + if domestic { 0.83 } else { 0.68 };
                let head = h.y(f + 1) - if domestic { 0.6 } else { 0.48 };
                self.slab([0., sill - 0.13, z - 0.16], [w, 0.13, 0.34], frame);
                let hood = match idiom {
                    Glass | Steel => 0.8,
                    Lantern | Alpine => 0.61,
                    _ => 0.39,
                };
                self.slab([0., head, z - hood * 0.5], [w, 0.16, hood], frame);
                if (eye_y - y).abs() < 4. {
                    for i in 0..n {
                        let x = start + (i as f32 + 0.5) * bay;
                        match idiom {
                            Terracotta | Garden if domestic => {
                                for side in SIDES {
                                    self.slab(
                                        [
                                            x + side * (bay * 0.5 - pier * 0.24),
                                            sill,
                                            z - projection - 0.04,
                                        ],
                                        [pier * 0.39, head - sill, 0.09],
                                        trim,
                                    );
                                }
                            }
                            Academic | Marble => {
                                self.piece(
                                    [x, head, z - 0.24],
                                    [bay * 0.84, 0.28, 0.52],
                                    ceiling,
                                    Hip,
                                );
                            }
                            Heritage | Alpine => self.slab_slope(
                                [x - bay * 0.45, sill - 0.51],
                                [x + bay * 0.45, sill - 0.14],
                                z - 0.11,
                                0.21,
                                wood,
                            ),
                            Lantern => {
                                self.slab([x, head + 0.16, z - 0.22], [bay * 0.74, 0.1, 0.47], wood)
                            }
                            _ => {}
                        }
                    }
                }
            }
            if domestic || close {
                self.bays(s, f, None);
            } else if !vertical || f % 3 == 0 {
                let depth = if self.family == Clinic { 0.93 } else { 0.44 };
                self.slab(
                    [0., y - 0.19, z + s * depth * 0.5],
                    [w + 0.24, 0.24, depth],
                    if f % 2 == 0 { self.style.wall } else { trim },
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
            self.style.accent,
        );
        if self.range > 85. {
            return;
        }
        let (n, bay, pier) = self.grid(d - 0.44);
        let screens = matches!(self.style.idiom, Glass | Steel | Marble)
            || matches!(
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
                self.style.wall,
            );
            if i == n && self.range < 33. {
                self.piece(
                    [x + s * (depth + 0.045), h.y(0), z],
                    [0.14, top - h.y(0), 0.14],
                    self.style.trim,
                    Shape::Drum,
                );
            }
        }
        if self.range < 57. && !screens {
            for f in 1..h.floors {
                self.slab(
                    [x + s * 0.2, h.y(f) - 0.16, 0.],
                    [0.42, 0.18, d + 0.2],
                    self.style.trim,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idioms_change_geometry_without_relying_on_color_or_address() {
        let h = House {
            sx: 1.,
            sz: 1.,
            c: Pos::default(),
            yaw: 0.,
            seed: 0,
            floors: 4,
        };
        let mut profiles = std::collections::HashSet::new();
        for idiom in [
            Lantern, Heritage, Marble, Terracotta, Steel, Glass, Garden, Alpine, Academic,
        ] {
            let mut out = Vec::new();
            Street {
                h,
                out: &mut out,
                family: Family::Shop,
                style: Style { idiom, ..h.style() },
                key: 0,
                range: 250.,
            }
            .pavilion(0., h.d() + 1., false);
            assert!(out.len() <= 9);
            let profile: Vec<_> = out
                .iter()
                .map(|b| {
                    (
                        b.shape as u32,
                        b.size.x.to_bits(),
                        b.size.y.to_bits(),
                        b.roll.to_bits(),
                    )
                })
                .collect();
            assert!(profiles.insert(profile), "{idiom:?}");
            for b in &out[2..] {
                let low = b.pos.y - (b.size.y + b.size.x * b.roll.sin().abs()) * 0.5;
                assert!(low >= h.y(h.floors) + 2.25, "{idiom:?}: {b:?}");
            }
        }
    }

    #[test]
    fn paired_sections_are_distinct_at_fixed_span_rise_and_use() {
        // Keep the key's height and orientation bits fixed. Coordinates,
        // colours and world transforms are deliberately not part of the key.
        let mut profiles = std::collections::HashSet::new();
        for (idiom, rural) in [
            (Lantern, false),
            (Heritage, false),
            (Marble, false),
            (Terracotta, false),
            (Steel, false),
            (Glass, false),
            (Academic, false),
            (Garden, false),
            (Garden, true),
            (Alpine, false),
        ] {
            let h = House {
                c: Pos::new(if rural { 3000. } else { -925. }, 11., 515.),
                sx: 1.1,
                sz: 1.,
                yaw: 0.43,
                seed: 0,
                floors: 3,
            };
            for key in [0, 0x100] {
                let mut out = Vec::new();
                Street {
                    h,
                    out: &mut out,
                    family: Family::Home,
                    style: Style { idiom, ..h.style() },
                    key,
                    range: 250.,
                }
                .pavilion(0., h.d() + 1., false);
                assert!(out.len() <= 9);
                let profile: Vec<_> = out[2..]
                    .iter()
                    .map(|b| {
                        let low = b.pos.y - (b.size.y + b.size.x * b.roll.sin().abs()) * 0.5;
                        assert!(low >= h.y(h.floors) + 2.25, "{idiom:?}: {b:?}");
                        (
                            b.shape as u32,
                            b.size.x.to_bits(),
                            b.size.y.to_bits(),
                            b.size.z.to_bits(),
                            b.roll.to_bits(),
                        )
                    })
                    .collect();
                assert!(
                    profiles.insert(profile),
                    "{idiom:?} rural={rural} key={key}"
                );
            }
        }
    }

    #[test]
    fn shop_shades_stop_at_the_door_and_break_on_piers() {
        let h = House {
            sx: 1.6,
            sz: 1.,
            c: Pos::default(),
            yaw: 0.63,
            seed: 0,
            floors: 3,
        };
        let entry = -0.12 * h.w();
        let mut counts = Vec::new();
        for key in [0, 6] {
            let mut out = Vec::new();
            let mut street = Street {
                h,
                out: &mut out,
                family: Family::Shop,
                style: Style {
                    idiom: Steel,
                    ..h.style()
                },
                key,
                range: 2.,
            };
            street.threshold(entry);
            let mut count = 0;
            for b in street.out.iter().filter(|b| b.pitch != 0.) {
                let (x, _) = h.metric(b.pos);
                let edge = (x - entry).abs() - b.size.x * 0.5;
                assert!(edge > 2.09, "display awning crosses entry: {b:?}");
                let span = h.w() * 0.5 - (x - entry).signum() * entry - 1.2;
                let (_, bay, pier) = street.grid(span);
                let end = (edge + b.size.x + 0.03 - 1.2 - pier * 0.5) / bay;
                assert!((end - end.round()).abs() < 0.001, "off-grid shade: {b:?}");
                count += 1;
            }
            counts.push(count);
        }
        assert!(counts[0] > counts[1] && counts[1] > 1);
    }

    #[test]
    fn threshold_and_skyline_agree_on_rotated_lots() {
        for (area, x, z) in neighborhood_centers()
            .iter()
            .chain(QUARTERS.iter())
            .copied()
        {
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
