//! Extra structures only. The short city span is still emitted by view.
use super::layers::{Kind, SPANS, Span};
use crate::model::{Block, Pos};

const IRON: u32 = 0x32465a;
const STONE: u32 = 0xb7a58c;
const OXIDE: u32 = 0xbc5535;

impl Span {
    fn size(self, length: f32, height: f32, width: f32) -> Pos {
        if self.along_x() {
            Pos::new(length, height, width)
        } else {
            Pos::new(width, height, length)
        }
    }
    // Anchor along the top face. In particular rolling about the centre of
    // the box leaves a visible gap above the bearing at each grade change.
    fn beam(
        self,
        out: &mut Vec<Block>,
        from: (f32, f32),
        to: (f32, f32),
        v: f32,
        section: (f32, f32),
        color: u32,
    ) {
        let (a, low) = from;
        let (b, high) = to;
        let (depth, width) = section;
        let slope = (high - low).atan2(b - a);
        let (pitch, roll) = if self.along_x() {
            (0., slope)
        } else {
            (slope, 0.)
        };
        out.push(Block::part(
            self.point((a + b) * 0.5, (low + high) * 0.5, v),
            Pos::new(0., -depth * 0.5, 0.),
            self.size((b - a).hypot(high - low), depth, width),
            color,
            0.,
            pitch,
            roll,
        ));
    }
    fn panel(self, out: &mut Vec<Block>, a: f32, b: f32, detail: bool) {
        let u = (a + b) * 0.5;
        let (ya, yb) = (self.top(a), self.top(b));
        let deck = if self.kind == Kind::Arch {
            0x968578
        } else {
            0x67707a
        };
        let ramp = u.abs() > self.opening;
        let width = self.half_width * 2.;
        // Even the longest distant chord must bear on the horizontal
        // earthwork below its high end. The first chord bears on datum.
        let depth = if ramp {
            (ya - yb).abs().max(0.4)
        } else if !self.girders().is_empty() {
            for &axis in self.girders() {
                self.beam(
                    out,
                    (a, ya - Self::SKIN),
                    (b, yb - Self::SKIN),
                    axis,
                    (self.thickness(u) - Self::SKIN, Self::FLANGE),
                    IRON,
                );
            }
            Self::SKIN
        } else {
            self.thickness(u)
        };
        self.beam(out, (a, ya), (b, yb), 0., (depth, width), deck);
        if ramp && ya.min(yb) > 0. {
            let h = ya.min(yb);
            let size = self.size(b - a, h, width);
            out.push(Block::new(
                self.point(u, h * 0.5, 0.),
                size.x,
                h,
                size.z,
                STONE,
            ));
        }
        for v in [-self.half_width, self.half_width] {
            if self.stair_exit(u, v, 0.) || self.kind == Kind::Ridge && v < 0. && !ramp {
                continue;
            }
            let h = self.guard();
            self.beam(
                out,
                (a, ya + h),
                (b, yb + h),
                v,
                (h, 0.2),
                if self.kind == Kind::Arch { STONE } else { IRON },
            );
        }
        if self.kind == Kind::Harbor {
            self.beam(out, (a, ya + 1.5), (b, yb + 1.5), 5., (1.5, 0.3), IRON);
            self.beam(
                out,
                (a, ya + 0.02),
                (b, yb + 0.02),
                7.,
                (0.02, 3.6),
                0x348078,
            );
        }
        // Follow the unbroken parapet for the step-free route. Contrast
        // the stair mouths on the other side without adding a raised lip.
        if detail && self.stairs() != 0 {
            self.beam(
                out,
                (a, ya + 0.018),
                (b, yb + 0.018),
                1.25 - self.half_width,
                (0.018, 0.18),
                0x79dfcb,
            );
            if self.stair_exit(u, self.half_width, 0.) {
                self.beam(
                    out,
                    (a, ya + 0.018),
                    (b, yb + 0.018),
                    self.half_width - 0.35,
                    (0.018, 0.4),
                    0xffce71,
                );
            }
        }
        if detail && self.kind != Kind::Rail {
            self.beam(
                out,
                (a, ya + 0.025),
                (b, yb + 0.025),
                if self.kind == Kind::Harbor { -2. } else { 0. },
                (0.02, 0.15),
                0xffce71,
            );
        }
    }
    fn draw(self, out: &mut Vec<Block>, detail: bool) {
        let t = self.opening;
        let mut a = -self.end();
        while a < self.end() {
            let b = if a < -t || a >= t {
                // Short chords on both vertical curves; longer runs on
                // the straight part where only the masonry fill steps.
                let limit = if a < -t { -t } else { self.end() };
                // Split at both tangent points even when the stair mouth
                // has shifted the sampling grid by three metres.
                let remaining = limit - a;
                let step = if !detail {
                    16.
                } else if remaining <= 4. || remaining > self.ramp - 4. {
                    1.
                } else {
                    (remaining - 4.).min(4.)
                };
                (a + step).min(limit)
            } else if self.kind == Kind::Arch {
                (a + 2.).min(t)
            } else {
                t
            };
            // Keep the parapet openings exact even at the distant LOD.
            let b = if self.stairs() != 0 && a < -t - 3. {
                b.min(-t - 3.)
            } else if self.stairs() != 0 && a >= t && a < t + 3. {
                b.min(t + 3.)
            } else {
                b
            };
            self.panel(out, a, b, detail);
            a = b;
        }
        for sign in [-1., 1.] {
            for n in 0..self.stairs() {
                let v = self.half_width + 0.5 * n as f32 + 0.25;
                let u = sign * (t + 1.5);
                let h = self.stair_height(n);
                out.push(Block::new(self.point(u, h / 2., v), 0.5, h, 3., STONE));
                for edge in [-1.45, 1.45] {
                    out.push(Block::new(
                        self.point(u + edge, h + 0.75, v),
                        0.5,
                        1.5,
                        0.1,
                        IRON,
                    ));
                }
            }
            let joint = self.size(0.22, 0.04, self.half_width * 2.);
            out.push(Block::new(
                self.point(sign * t, self.rise, 0.),
                joint.x,
                joint.y,
                joint.z,
                IRON,
            ));
            if self.kind == Kind::Freight {
                let soffit = self.rise - self.thickness(0.);
                out.push(Block::new(
                    self.point(sign * 18., soffit / 2., 0.),
                    1.6,
                    soffit,
                    self.half_width * 2.,
                    STONE,
                ));
            }
        }
        if detail && matches!(self.kind, Kind::Freight | Kind::Ridge) {
            // Reflectors and lamps are mounted on existing parapets. Keep
            // the lookout's open south edge and the underpass clear.
            for v in [-self.half_width, self.half_width] {
                for i in -6..=6 {
                    let u = i as f32 * 18.;
                    if self.kind == Kind::Ridge && v < 0. && u.abs() <= t {
                        continue;
                    }
                    let y = self.top(u);
                    out.push(Block::new(
                        self.point(u, y + 1.42, v),
                        1.6,
                        0.14,
                        0.24,
                        0xf5c25b,
                    ));
                    if i % 2 == 0 {
                        out.push(Block::new(
                            self.point(u, y + 2.75, v),
                            0.18,
                            2.5,
                            0.18,
                            IRON,
                        ));
                        out.push(Block::new(
                            self.point(u, y + 4., v),
                            1.1,
                            0.32,
                            0.45,
                            0xffde91,
                        ));
                    }
                }
            }
            if self.kind == Kind::Freight {
                // Recess the fittings in the slab. Suspended fixtures used
                // to project 18 cm into the published clearance envelope.
                let soffit = self.rise - self.thickness(0.);
                for u in [-9., 9.] {
                    out.push(Block::new(
                        self.point(u, 0.012, 0.),
                        2.4,
                        0.024,
                        18.,
                        0xa49f8f,
                    ));
                    for v in [-4., 4.] {
                        out.push(Block::new(
                            self.point(u, soffit + 0.075, v),
                            1.8,
                            0.15,
                            0.7,
                            0xffedbb,
                        ));
                    }
                }
            }
        }
        // Through truss: both chords sit outside the two traffic lanes
        // and cycle strip, with no tower or pier in the shipping envelope.
        if self.kind == Kind::Harbor {
            for side in [-self.half_width, self.half_width] {
                self.beam(out, (-t, 16.), (t, 16.), side, (0.65, 0.4), OXIDE);
                for i in 0..16 {
                    let a = -t + i as f32 * 8.;
                    let (lo, hi) = if i % 2 == 0 { (7., 16.) } else { (16., 7.) };
                    self.beam(out, (a, lo), (a + 8., hi), side, (0.45, 0.38), OXIDE);
                }
            }
        }
    }
}

// The 128 m opening fits a through truss outside the protected strip.
// A cable-stayed alternative needs pylons; suspension adds anchorages on
// the ramp approaches. Neither buys more channel width here.
#[test]
fn harbor_both_shores_keep_the_shipping_envelope_open() {
    let span = SPANS.into_iter().find(|s| s.kind == Kind::Harbor).unwrap();
    let mut blocks = Vec::new();
    for z in [180., 300.] {
        blocks.clear();
        emit(Pos::new(span.x, 1.7, z), &mut blocks);
        for side in [-1., 1.] {
            assert!(blocks.iter().any(|b| {
                b.color == OXIDE
                    && b.size.z >= 128.
                    && b.pos.y > 15.
                    && (b.pos.x - span.x) * side > 8.
            }));
        }
    }
    // Sweep the full launch beam, including the space between corner
    // samples. The ferry's worst-tide roof is at datum +2.6 m.
    let clear = |blocks: &[Block], p: Pos| {
        blocks.iter().all(|b| {
            (b.pos.x - p.x).abs() > b.size.x * 0.5 + 4.6
                || (b.pos.z - p.z).abs() > b.size.z * 0.5 + 2.
                || b.pos.y - b.size.y * 0.5 > 2.6
        })
    };
    let mid = Pos::new(span.x, 0., span.z);
    assert!(clear(&blocks, mid));
    #[cfg(feature = "client")]
    {
        let mut passages = 0;
        for t in (0..8 * crate::ferry::LEG).step_by(10) {
            for boat in crate::ferry::fleet(t) {
                if (boat.x - span.x).abs() <= 13.6 {
                    assert!(clear(&blocks, boat), "{t}: {boat:?}");
                    passages += 1;
                }
            }
        }
        assert!(passages > 0);
    }
    blocks.push(Block::new(mid, 0.5, 10., 0.5, IRON));
    assert!(!clear(&blocks, mid));
}

#[test]
fn approach_panels_meet_fill_and_track_wheel_grade() {
    for span in SPANS.into_iter().chain([super::hillside::RIDGE]) {
        for detail in [false, true] {
            let mut blocks = Vec::new();
            span.draw(&mut blocks, detail);
            let mut run = 0.;
            for b in blocks.iter().filter(|b| {
                matches!(b.color, 0x968578 | 0x67707a) && (b.roll != 0. || b.pitch != 0.)
            }) {
                let length = if span.along_x() { b.size.x } else { b.size.z };
                let angle = b.pitch + b.roll;
                let horizontal = length * angle.cos();
                run += horizontal;
                // Vertical depth at a fixed station must cover the full
                // rise above the stepped earthwork, including distant LOD.
                assert!(b.size.y / angle.cos() >= length * angle.sin().abs() - 0.0001);
                if detail {
                    let middle = if span.along_x() {
                        b.pos.x - span.x
                    } else {
                        b.pos.z - span.z
                    };
                    let u = middle - b.size.y * 0.5 * angle.sin();
                    let y = b.pos.y + b.size.y * 0.5 * angle.cos();
                    for i in -4..=4 {
                        let d = horizontal * i as f32 / 8.;
                        assert!((span.top(u + d) - (y + d * angle.tan())).abs() < 0.003);
                    }
                }
            }
            assert!((run - span.ramp * 2.).abs() < 0.001);
        }
    }
}

pub(super) fn emit(eye: Pos, out: &mut Vec<Block>) {
    for span in SPANS.into_iter().chain([super::hillside::RIDGE]) {
        let range = (eye.x - span.x).hypot(eye.z - span.z) - span.end();
        if range < 1200. {
            span.draw(out, range < 180.);
        }
    }
}
