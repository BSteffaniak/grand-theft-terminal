//! Landmark elevations. All origins are parcel-local metres, with y measured
//! from street level. Keep the walkable roof (including stair exits) clear:
//! inhabited buildings carry their roof ornaments on perimeter or raised frames.
use super::*;
use crate::model::Shape;
use std::f32::consts::FRAC_PI_2;

const BOTH: [f32; 2] = [-1., 1.];
const IRON: u32 = 0x263946;
const STONE: u32 = 0xead9b7;
const GOLD: u32 = 0xf5bb59;
const VERDIGRIS: u32 = 0x387b78;
const TILE: u32 = 0x254852;
const BRICK: u32 = 0xa45139;

struct Elevation<'a> {
    h: House,
    out: &'a mut Vec<Block>,
    range: f32,
    eye: (f32, f32),
    roof: f32,
}

pub(super) fn emit(h: House, eye: Pos, out: &mut Vec<Block>) {
    let Some(site) = h.landmark() else { return };
    let mut e = Elevation {
        h,
        out,
        range: h.distance_to_edge(eye),
        eye: h.metric(eye),
        roof: h.y(h.floors) - h.y(0),
    };
    if e.range >= 110. {
        e.mass(site);
    }
    match site {
        Landmark::Crown => e.crown(),
        Landmark::Works => e.works(),
        Landmark::Guild => e.guild(),
        Landmark::Court => e.court(),
        Landmark::Glass => e.glass(),
        Landmark::Hotel => e.hotel(),
    }
}

impl Elevation<'_> {
    fn part(&mut self, [x, y, z]: [f32; 3], [w, h, d]: [f32; 3], color: u32) -> &mut Block {
        let p = self.h.point(x, self.h.y(0) + y, z);
        let mut b = Block::new(p, w, h, d, color);
        b.yaw = self.h.yaw;
        self.out.push(b);
        self.out.last_mut().unwrap()
    }

    fn beam(&mut self, [x, y, z]: [f32; 3], [u, v, t]: [f32; 3], width: f32, color: u32) {
        let run = (u - x).hypot(t - z);
        let b = self.part(
            [(x + u) * 0.5, (y + v) * 0.5, (z + t) * 0.5],
            [width, width, run.hypot(v - y) + 0.03],
            color,
        );
        b.yaw += (u - x).atan2(t - z);
        b.pitch = (v - y).atan2(run);
    }

    // Only the first metre outside the footprint is guaranteed level.
    fn pier(&mut self, [x, top, z]: [f32; 3], w: f32, d: f32, color: u32) {
        let p = self.h.point(x, self.h.y(0), z);
        let foot = (height(p.x, p.z) - p.y).min(0.) - 0.12;
        self.part([x, (foot + top) * 0.5, z], [w, top - foot, d], color);
    }

    fn nearby(&self, x: f32, z: f32) -> bool {
        (self.eye.0 - x).abs() < 45. && (self.eye.1 - z).abs() < 45.
    }

    // Collapse each run of identical plates to one volume, never across an
    // open court. Dark recesses terminate at the actual slab edges.
    fn mass(&mut self, site: Landmark) {
        let color = match site {
            Landmark::Crown => 0x436376,
            Landmark::Works => 0x534849,
            Landmark::Guild => 0xa69074,
            Landmark::Court => 0x895549,
            Landmark::Glass => 0x689b9d,
            Landmark::Hotel => 0x665454,
        };
        let h = self.h;
        let mut first = 0;
        while first < h.floors {
            let plate @ Rect(_, _, w, d) = h.plate(first);
            let end = match (site, first) {
                (Landmark::Crown, 0) => 3,
                (Landmark::Crown, 3) => 38,
                _ => h.floors,
            };
            let bottom = h.y(first) - h.y(0) - if first == 0 { 0.35 } else { 0. };
            let top = h.y(end) - h.y(0);
            let mut fill = |Rect(x, z, width, depth)| {
                self.part(
                    [x, (bottom + top) * 0.5, z],
                    [width, top - bottom, depth],
                    color,
                );
            };
            if let Some(Rect(x, z, cw, cd)) = h.layout().court {
                for s in BOTH {
                    let side = (w - cw) * 0.5 - s * x;
                    let strip = (d - cd) * 0.5 - s * z;
                    fill(Rect(s * (w - side) * 0.5, 0., side, d));
                    fill(Rect(x, s * (d - strip) * 0.5, cw, strip));
                }
            } else {
                fill(plate);
            }
            first = end;
        }
    }

    // Jambs sit outside the full 2.4m structural opening. The soffit and
    // suspended downlights stay above both the door leaf and the camera.
    fn entrance(&mut self, span: f32, projection: f32, color: u32) {
        let x = self.h.layout().entry;
        let z = -self.h.d() * 0.5;
        // Compress the street passage at the guild and tea court. At
        // the tower and glasshouse the braces climb to a much higher visor.
        // These are soffits, not fictitious extra-height doors.
        let (soffit, reveal) = match self.h.landmark().unwrap() {
            Landmark::Crown => (4.65, 0.48),
            Landmark::Glass => (4.12, 0.36),
            Landmark::Guild => (2.96, 0.92),
            Landmark::Court => (3.12, 0.64),
            Landmark::Works => (3.48, 0.56),
            Landmark::Hotel => (3.76, 0.8),
        };
        self.part(
            [x, soffit + 0.17, z - projection * 0.5],
            [span, 0.34, projection + 0.12],
            color,
        );
        self.part([x, soffit + 0.02, z - projection], [span, 0.09, 0.16], GOLD);
        if !self.nearby(x, z) {
            return;
        }
        for s in BOTH {
            let jamb = x + s * 1.32;
            self.part(
                [jamb, soffit * 0.5, z - reveal * 0.5],
                [0.22, soffit, reveal],
                IRON,
            );
            self.part([jamb, 1.55, z - reveal], [0.07, 1.7, 0.05], GOLD);
            self.part(
                [x + s * 0.96, soffit - 0.04, z - projection * 0.6],
                [0.16, 0.1, projection * 0.55],
                0xffebac,
            );
            self.beam(
                [jamb, 2.66, z - reveal],
                [x + s * (span * 0.45), soffit, z - projection * 0.9],
                0.11,
                IRON,
            );
        }
    }

    fn crown(&mut self) {
        let r = self.roof;
        // Two offset blades continue past the slab as open-ended lanterns.
        // The shorter copper blade faces the harbour; leave sky between them.
        for s in BOTH {
            let x = 10. * s;
            let top = r + if s < 0. { 32. } else { 16. };
            let stone = if s < 0. { STONE } else { 0x9fc6b9 };
            let z = 3.5 * s;
            for t in BOTH {
                self.part(
                    [x + t * 6., r + (top - r) * 0.5, z],
                    [1.45, top - r, 22.],
                    stone,
                );
            }
            self.part([x, top - 1., z], [14., 2., 23.], stone);
            self.part([x, top - 2.18, z], [12., 0.36, 22.], GOLD);
            self.part(
                [x, r + (top - r - 5.) * 0.5, z],
                [11., top - r - 5., 15.],
                TILE,
            );
            if self.range < 950. {
                for i in -2..=2 {
                    self.part(
                        [x + i as f32 * 2., (r + top) * 0.5, z],
                        [0.36, top - r, 18.],
                        VERDIGRIS,
                    );
                }
            }
        }
        for (first, end) in [(0, 3), (3, 38), (38, self.h.floors)] {
            let Rect(_, _, w, d) = self.h.plate(first);
            let base = self.h.y(first) - self.h.y(0);
            let top = self.h.y(end) - self.h.y(0);
            for s in BOTH {
                self.part([0., top - 0.24, s * d * 0.5], [w + 1.6, 0.48, 1.6], STONE);
                self.part([s * w * 0.5, top - 0.24, 0.], [1.6, 0.48, d], STONE);
                // Return fins grow deeper at diagonally opposite corners.
                let depth = if first == 0 { 0.48 } else { 1.8 };
                self.part(
                    [
                        s * (w * 0.5 + depth * 0.5 - 0.06),
                        (top + base) * 0.5,
                        s * (d * 0.5 - 1.),
                    ],
                    [depth, top - base, 2.],
                    STONE,
                );
                if self.range < 720. {
                    for i in [-3, -2, -1, 1, 2, 3] {
                        let x = i as f32 * (w - 0.26) / 8.;
                        self.part(
                            [x, (base + top) * 0.5, s * (d * 0.5 + depth * 0.25)],
                            [0.25, top - base, depth * 0.55],
                            if i > 0 { VERDIGRIS } else { STONE },
                        );
                    }
                }
            }
            if self.range < 650. {
                for f in first + 1..end {
                    let belt = f % 7 == 3;
                    if !belt && self.range > 310. {
                        continue;
                    }
                    let y = self.h.y(f) - self.h.y(0);
                    // A perimeter lip, not a second floor across the cores.
                    for s in BOTH {
                        self.part(
                            [0., y - 0.1, s * d * 0.5],
                            [
                                w,
                                if belt { 0.76 } else { 0.34 },
                                if belt { 1.5 } else { 0.44 },
                            ],
                            if belt { STONE } else { 0x87a5aa },
                        );
                    }
                }
            }
        }
        if self.range < 360. {
            self.part([0., 6.3, -34.], [52., 0.65, 3.2], TILE);
            for i in -4..=4 {
                if i == 0 {
                    continue;
                }
                let x = i as f32 * 6.;
                self.pier([x, 6., -35.], 0.8, 0.8, STONE);
                self.part([x, 5.84, -35.], [1.6, 0.36, 1.2], GOLD);
            }
            self.entrance(10., 4.4, VERDIGRIS);
        }
    }

    fn works(&mut self) {
        let r = self.roof;
        // Seven asymmetrical sheds. A steep glazed face returns each long
        // zinc slope to its gutter; the ridge never changes location at LOD.
        for i in -3..=3 {
            let x = i as f32 * 20.;
            for (a, b, y, color) in [(-10_f32, 6., 5., 0x62747a), (6., 10., -5., 0x99cdca)] {
                self.part(
                    [x + (a + b) * 0.5, r + 2.5, 0.],
                    [(b - a).hypot(y) + 0.28, 0.48, 76.],
                    color,
                )
                .roll = y.atan2(b - a);
            }
            if self.range < 600. {
                self.part([x + 6., r + 5., 0.], [0.7, 0.55, 76.4], IRON);
                for s in BOTH {
                    let z = s * 37.65;
                    self.beam([x - 10., r, z], [x + 6., r + 5., z], 0.46, BRICK);
                    self.beam([x + 6., r + 5., z], [x + 10., r, z], 0.46, BRICK);
                    self.part([x + 6., r + 2.5, z], [0.38, 5., 0.4], IRON);
                    if self.range < 180. {
                        self.beam([x - 2., r + 2.5, z], [x + 6., r, z], 0.24, IRON);
                        self.beam([x - 2., r + 2.5, z], [x - 2., r, z], 0.24, IRON);
                    }
                }
            }
        }
        for (x, up) in [(53., 19.), (60., 13.)] {
            self.part([x, r + up * 0.5, 24.], [3.2, up, 3.2], BRICK)
                .shape = Shape::Column;
            self.part([x, r + up, 24.], [2.8, 1., 2.8], IRON).shape = Shape::Drum;
        }
        if self.range > 720. {
            return;
        }
        for s in BOTH {
            self.part([0., r - 0.33, s * 37.6], [141., 0.7, 1.], BRICK);
            self.part([s * 70., r - 0.33, 0.], [1., 0.7, 75.], BRICK);
            for i in -6..=6 {
                self.part([s * 70., r * 0.5, i as f32 * 6.15], [0.82, r, 0.86], BRICK);
            }
            for i in 0..=11 {
                let x = s * (1.58 + 68.04 * i as f32 / 11.);
                self.part([x, r * 0.5, -37.72], [0.76, r, 0.56], BRICK);
                if i % 2 == 1 {
                    self.pier([x, 6.2, -39.], 0.54, 3., BRICK);
                    if self.nearby(x, -40.) {
                        self.part([x, 0.65, -40.53], [0.62, 1.3, 0.19], IRON);
                        self.part([x, 1.14, -40.64], [0.64, 0.14, 0.07], GOLD);
                        self.beam([x, 8., -37.9], [x, 6.2, -42.], 0.12, IRON);
                    }
                }
            }
            self.part([s * 38., 6.2, -39.8], [63., 0.34, 4.8], IRON);
            self.part([s * 38., 6.2, -42.2], [63., 0.32, 0.18], 0xe49a32);
        }
        self.entrance(8., 3., BRICK);
    }

    fn guild(&mut self) {
        let r = self.roof;
        // Separate ridges around the open cloister. The belfry stands over
        // the west end of the loggia, away from the roof stair.
        self.part([0., r + 3., -14.], [66., 6., 16.5], TILE).shape = Shape::Hip;
        self.part([0., r + 2., 18.5], [66., 4., 7.], VERDIGRIS)
            .shape = Shape::Hip;
        for s in BOTH {
            self.part([s * 21., r + 2., 3.], [15., 4., 17.], TILE).shape = Shape::Hip;
        }
        let x = -22.;
        self.part([x, 26., -16.], [10., 16., 10.], 0xc19464);
        self.part([x, 34., -16.], [11.5, 1., 11.5], STONE);
        for s in BOTH {
            for t in BOTH {
                self.part([x + s * 4., 37., -16. + t * 4.], [1.4, 5., 1.4], STONE);
            }
        }
        self.part([x, 39.5, -16.], [11., 0.8, 11.], TILE);
        self.part([x, 43.5, -16.], [12., 8., 12.], VERDIGRIS).shape = Shape::Spire;
        self.part([x, 47.5, -16.], [0.6, 1., 0.6], GOLD);
        if self.range > 850. {
            return;
        }
        for s in BOTH {
            let z = -16. + s * 5.12;
            let dial = self.part([x, 29., z], [6.5, 0.42, 6.5], IRON);
            dial.shape = Shape::Drum;
            dial.pitch = FRAC_PI_2;
            let face = self.part([x, 29., z + s * 0.24], [5.7, 0.1, 5.7], STONE);
            face.shape = Shape::Drum;
            face.pitch = FRAC_PI_2;
            for (dx, dy) in [(-1.3, 0.8), (1.8, 1.1)] {
                self.beam(
                    [x, 29., z + s * 0.34],
                    [x + dx, 29. + dy, z + s * 0.34],
                    0.24,
                    IRON,
                );
            }
            self.part([s * 32.5, r - 0.5, 0.], [1.5, 1., 45.], STONE);
            self.part([0., r - 0.5, s * 22.], [66., 1., 1.5], STONE);
        }
        if self.range > 420. {
            return;
        }
        self.part([0., 7., -23.6], [71., 0.75, 3.6], STONE);
        self.part([33.95, 7., 0.], [3.4, 0.75, 44.], STONE);
        for side in [false, true] {
            let n = if side { 7 } else { 11 };
            let step = if side { 6.3 } else { 6.36 };
            for i in 0..=n {
                let u = (i as f32 - n as f32 * 0.5) * step;
                let at = |offset, y| {
                    if side {
                        [35., y, u + offset]
                    } else {
                        [u + offset, y, -24.9]
                    }
                };
                self.pier(at(0., 6.7), 0.88, 0.88, STONE);
                if self.nearby(at(0., 0.)[0], at(0., 0.)[2]) {
                    self.part(at(0., 0.33), [1.22, 0.66, 1.22], 0x967458);
                    self.part(at(0., 4.6), [1.3, 0.34, 1.3], GOLD);
                }
                if i == n {
                    continue;
                }
                for s in BOTH {
                    let mid = step * 0.5;
                    self.beam(at(mid + s * mid, 4.55), at(mid + s * 1.95, 6.), 0.58, STONE);
                    self.beam(at(mid + s * 1.95, 6.), at(mid, 6.6), 0.58, STONE);
                }
            }
        }
        self.entrance(5.8, 2.6, TILE);
    }

    fn court(&mut self) {
        let r = self.roof;
        // Stagger the party parapets and ridge heights, keeping the middle
        // of the block completely open to sky.
        for s in BOTH {
            self.part([s * 28., r + 2., 2.], [20., 4., 25.], VERDIGRIS)
                .shape = Shape::Hip;
            for i in -5..=5 {
                let x = i as f32 * 8.;
                let up = match (i + 6) % 3 {
                    0 => 1.8,
                    1 => 3.7,
                    _ => 2.6,
                };
                let z = s * 23.;
                self.part(
                    [x, r + up * 0.5, z],
                    [8.6, up, 14.8],
                    if i % 2 == 0 { TILE } else { VERDIGRIS },
                )
                .shape = Shape::Hip;
                if self.range < 440. {
                    self.part([x + 4., r + up * 0.36, z], [0.42, up * 0.75, 14.], STONE);
                    self.part(
                        [x, 4.5, s * 31.],
                        [8.05, 0.45, 2.6],
                        if i % 2 == 0 { BRICK } else { TILE },
                    );
                    self.pier([x + 4., 4.4, s * 32.], 0.34, 0.34, BRICK);
                    if self.nearby(x, s * 32.) {
                        for t in BOTH {
                            let u = x + 2.9 * t;
                            self.part([u, 4., s * 32.], [0.09, 0.65, 0.09], IRON);
                            self.part([u, 3.58, s * 32.], [0.53, 0.72, 0.53], 0xff7533)
                                .shape = Shape::Drum;
                            self.part([u, 3.13, s * 32.], [0.12, 0.25, 0.12], GOLD);
                        }
                    }
                }
            }
            if self.range < 440. {
                for y in [5., 8.6, r] {
                    self.part([0., y - 0.17, s * 30.], [92., 0.34, 2.], TILE);
                    self.part([s * 45., y - 0.17, 0.], [2., 0.34, 60.], TILE);
                }
                self.pier([s * 4., 10., -32.5], 0.64, 0.64, BRICK);
            }
        }
        if self.range < 440. {
            self.part([0., 9.8, -32.], [12., 0.55, 3.6], GOLD);
            self.part([0., 10.9, -32.], [13., 2., 4.], TILE).shape = Shape::Hip;
            for s in BOTH {
                self.beam([s * 4., 10., -33.6], [s * 7., 10.75, -33.6], 0.38, TILE);
            }
            self.entrance(6., 3.6, BRICK);
        }
    }

    fn glass(&mut self) {
        let r = self.roof;
        for (x, width, rise, depth) in [
            (0., 48., 14., 70.),
            (-39., 26., 6., 58.),
            (39., 26., 6., 58.),
        ] {
            self.part([x, r + rise * 0.5, 0.], [width, rise, depth], 0x92ceca)
                .shape = Shape::Vault;
            self.part([x, r + rise, 0.], [1.6, 0.48, depth + 0.5], VERDIGRIS);
            if self.range > 900. {
                continue;
            }
            // The ribs are concentric with the glazing, not free-standing
            // hoops. Their ends return into the masonry springing course.
            let n = if x == 0. { 12 } else { 6 };
            for i in 0..=n {
                let z = depth * (i as f32 / n as f32 - 0.5);
                self.part(
                    [x, r + rise * 0.5, z],
                    [width + 0.8, rise + 0.75, 0.44],
                    VERDIGRIS,
                )
                .shape = Shape::Vault;
            }
            for s in BOTH {
                self.part(
                    [x + s * width * 0.5, r - 0.25, 0.],
                    [1., 0.6, depth + 1.],
                    STONE,
                );
            }
        }
        if self.range > 480. {
            return;
        }
        for s in BOTH {
            for i in 0..=13 {
                let x = s * (1.33 + 53.54 * i as f32 / 13.);
                self.part([x, 7., -35.14], [0.26, 14., 0.38], VERDIGRIS);
                if i % 3 == 1 {
                    self.beam([x, 3., -35.2], [x, 5., -37.6], 0.18, STONE);
                    self.beam([x, 5., -37.6], [x, 9., -35.2], 0.15, VERDIGRIS);
                }
            }
            self.part([0., 13.6, s * 35.], [111., 0.8, 1.], STONE);
            self.part([s * 55., 13.6, 0.], [1., 0.8, 70.], STONE);
        }
        self.part([0., 5., -36.4], [110., 0.24, 3.], VERDIGRIS);
        self.part([0., 6.35, -36.8], [12., 2.6, 3.6], 0x8ec4bb)
            .shape = Shape::Vault;
        self.entrance(7., 3.8, STONE);
    }

    fn hotel(&mut self) {
        let r = self.roof;
        let entry = self.h.layout().entry;
        // Shingled wings step up towards a split ridge. The rear brow is
        // deeper at each successive level, facing the valley.
        for s in BOTH {
            for (x, w, up) in [(21., 40., 8.), (55., 28., 4.)] {
                self.part(
                    [s * x, r + up * 0.5, 0.],
                    [w, up, 33.],
                    if s > 0. { TILE } else { 0x60483e },
                )
                .shape = Shape::Hip;
            }
            self.part([s * 35., r + 4.5, 4.], [2.4, 9., 3.], BRICK);
            self.part([s * 35., r + 9., 4.], [3., 0.5, 3.6], IRON);
        }
        self.part([entry, 6., -19.], [27., 0.65, 6.4], 0x603934);
        self.part([entry, 7.8, -19.], [28., 3., 7.], TILE).shape = Shape::Hip;
        for s in BOTH {
            let x = entry + s * 11.;
            self.pier([x, 6., -21.], 1., 1., STONE);
            if self.range > 810. {
                continue;
            }
            self.beam([x, 3.4, -21.], [x - s * 3.3, 5.8, -21.], 0.43, 0x864837);
            self.part([s * 75., r * 0.5, 0.], [0.85, r, 2.], STONE);
        }
        if self.range > 810. {
            return;
        }
        for f in 1..=self.h.floors {
            let y = self.h.y(f) - self.h.y(0);
            let over = 1. + f as f32 * 0.34;
            self.part(
                [0., y - 0.16, 16. + over * 0.5],
                [151., 0.34, over + 0.15],
                STONE,
            );
            self.part([0., y - 0.2, -16.3], [151., 0.42, 0.8], 0xb06b4c);
            if self.range < 350. {
                self.part([0., y - 0.14, 16. + over], [151., 0.23, 0.24], IRON);
                for i in -7..=7 {
                    let x = i as f32 * 9.94;
                    self.beam(
                        [x, y - 1.25, 16.],
                        [x, y - 0.24, 16. + over],
                        0.18,
                        0x6e4437,
                    );
                }
            }
        }
        if self.range < 350. {
            for i in -7..=7 {
                let x = i as f32 * 9.94;
                self.part([x, r * 0.5, 16.2], [0.58, r, 0.58], 0x805141);
                if self.nearby(x, 16.) {
                    self.part([x, 2.5, 16.48], [0.76, 5., 0.46], STONE);
                    self.part([x, 4.5, 16.77], [0.22, 0.8, 0.18], GOLD);
                }
            }
            self.entrance(9., 4., 0x8e503a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landmark_lods_leave_the_approach_clear_and_bound_skyline_cost() {
        let mut blocks = Vec::new();
        for &h in sites() {
            let entry = h.layout().entry;
            let front = -h.d() * 0.5;
            for range in [1., 109., 111., 350., 1000., 3999.] {
                blocks.clear();
                emit(h, h.point(entry, h.y(0) + 1.63, front - range), &mut blocks);
                assert!(
                    !blocks.is_empty() && blocks.len() < 420,
                    "{:?} {} {}",
                    h.landmark(),
                    range,
                    blocks.len()
                );
                if range > 900. {
                    assert!(blocks.len() < 48);
                }
                for b in &blocks {
                    assert!(b.size.x > 0. && b.size.y > 0. && b.size.z > 0.);
                    if range < 110.
                        && b.pitch == 0.
                        && b.roll == 0.
                        && b.pos.y - b.size.y * 0.5 < h.y(0) + 2.1
                    {
                        let (x, z) = h.metric(b.pos);
                        assert!(
                            z - b.size.z * 0.5 > front + 0.1
                                || (x - entry).abs() - b.size.x * 0.5 >= 1.19,
                            "{:?} {b:?}",
                            h.landmark()
                        );
                    }
                }
            }
        }
    }
}
