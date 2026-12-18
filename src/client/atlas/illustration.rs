//! North-west light, surveyed ground and roof plates. All textures are
//! registered to metres or absolute sheet coordinates, never to the viewport.
use super::*;

fn wash(rgb: u32, gain: f32, light: f32) -> Color {
    let channel = |v: u32| ((v & 255) as f32 * gain + light).clamp(10., 215.) as u8;
    Rgb(channel(rgb >> 16), channel(rgb >> 8), channel(rgb))
}

pub(super) fn relief(x: f32, z: f32, h: f32, dx: f32, dy: f32, s: f32) -> Ink {
    if !world::on_sheet(x, z) {
        return Ink {
            ch: ' ',
            fg: INK,
            bg: INK,
        };
    }
    let grain = (((x / s) as i32 * 17) ^ ((z / (2. * s)) as i32 * 31)).rem_euclid(11);
    if world::atlas_sea(x, z, h) {
        let shelf = (1. + h / 36.).clamp(0., 1.);
        return Ink {
            ch: if grain < 1 + (shelf * 3.) as i32 {
                '≈'
            } else {
                ' '
            },
            fg: wash(0x38779a, 1., 68. * shelf),
            bg: wash(0x123652, 1., 38. * shelf),
        };
    }
    if let Some(y) = world::water_level(x, z) {
        return Ink {
            ch: '≈',
            fg: RIDGE,
            bg: wash(0x174762, 1., (h - y).clamp(-26., 0.)),
        };
    }
    if geography::wet_cell(x, z, s) {
        return geography::WATER;
    }
    let mut ink = land(x, z, h, dx, dy, s, grain);
    geography::tint(x, z, &mut ink);
    ink
}

fn land(x: f32, z: f32, h: f32, dx: f32, dy: f32, s: f32, grain: i32) -> Ink {
    use Use::*;
    let parcel = urban::ground(x, z);
    let paving = parcel.material.color(x, z);
    let slope = dx.hypot(dy);
    let light = 86. * (dx + dy) / (0.35 + slope);
    let (base, symbol, density) = match parcel.usage {
        ChannelBed => {
            return Ink {
                ch: if grain < 3 { '≈' } else { ' ' },
                fg: Rgb(91, 183, 184),
                bg: wash(0x21687d, 1., (h * 5.).max(-28.)),
            };
        }
        Park => (0x296346, '♣', 4),
        TreePit | Garden => (0x507442, '♠', 5),
        Campus => (0x62794d, '♣', 2),
        Works | BackCourt => (0x69524b, '╱', 3),
        Quay => (0x89735c, '≡', 5),
        Crossing => (0x8f806b, '░', 11),
        Road | RailCut | Gutter => (0x423d3c, ' ', 0),
        Service | Parking => (0x584e48, '·', 2),
        Cycle => (0x386760, '·', 6),
        Ditch => (0x385c56, '~', 5),
        Vacant => (0x806748, '˙', 2),
        Field => {
            // Tan rock faces over olive foothills. Contour strokes follow the
            // tangent; increase the interval before lines collapse at low zoom.
            let interval = (s * 0.8).clamp(12., 80.);
            let contour = slope > 0.045 && h.rem_euclid(interval) < (s * slope).min(interval * 0.4);
            let stroke = if dx.abs() > 2. * dy.abs() {
                '│'
            } else if dy.abs() > 2. * dx.abs() {
                '─'
            } else if dx * dy > 0. {
                '╱'
            } else {
                '╲'
            };
            let base = if h > 340. {
                0xb3a48b
            } else if slope > 0.19 {
                0x93734e
            } else if h > 85. {
                0x83804e
            } else {
                0x536e45
            };
            let value = light + (h / 10.).clamp(-20., 30.);
            return Ink {
                ch: if contour { stroke } else { ' ' },
                fg: wash(base, 0.62, value),
                bg: wash(base, 1., value),
            };
        }
        Building => (0x965f45, '▪', 8),
        Threshold | Approach => (0xbb9967, '·', 8),
        Forecourt | Passage | Sidewalk | Shoulder | Curb | Drop => {
            return Ink {
                ch: if grain < 2 { '·' } else { ' ' },
                fg: wash(paving, 0.9, light),
                bg: wash(paving, 0.63, light),
            };
        }
    };
    Ink {
        ch: if grain < density { symbol } else { ' ' },
        fg: wash(base, 1.35, light + 8.),
        bg: wash(base, 1., light),
    }
}

impl Plate {
    pub(super) fn footprint(&mut self, floor: world::AtlasFloor, purpose: &'static str) {
        let (x, y) = self.xy(floor.center);
        let (w, d) = floor.size();
        let (sin, cos) = floor.yaw.sin_cos();
        let s = self.scale as f32;
        let rx = ((w * cos.abs() + d * sin.abs()) / (2. * s)).ceil() as i32;
        let ry = ((w * sin.abs() + d * cos.abs()) / (4. * s)).ceil() as i32;
        let (stock, tiers) = floor.skyline_plan();
        let court = floor.court();
        // Occlusion is southeast. Paint shadows only onto bare ground so
        // building order never darkens another roof or a swept doorway.
        for j in -ry..=ry {
            for i in -rx..=rx {
                let at = (x + i, y + j);
                let p = floor.local(Pos::new(
                    (self.left + at.0) as f32 * s,
                    0.,
                    -(self.top + at.1) as f32 * s * 2.,
                ));
                if court.is_some_and(|(cx, cz, w, d)| {
                    (p.x - cx).abs() < w / 2. && (p.z - cz).abs() < d / 2.
                }) {
                    continue;
                }
                let Some(&(level, a, b)) = tiers
                    .iter()
                    .find(|&&(_, a, b)| p.x.abs() <= a && p.z.abs() <= b)
                    .or_else(|| (i == 0 && j == 0).then(|| tiers.last()).flatten())
                else {
                    continue;
                };
                let edge = (a - p.x.abs()).min(b - p.z.abs());
                let lit = i + 2 * j <= 0;
                let rim = edge < s * 0.85;
                let ch = if self.scale >= 10 || (i, j) == (0, 0) {
                    if level >= 7 { '▣' } else { '▪' }
                } else if rim {
                    if lit { '▀' } else { '▄' }
                } else if p.z.abs() < s {
                    if sin.abs() < 0.35 {
                        '─'
                    } else if cos.abs() < 0.35 {
                        '│'
                    } else if sin * cos > 0. {
                        '╲'
                    } else {
                        '╱'
                    }
                } else {
                    ' '
                };
                let value = (level as f32).sqrt() * 7. + if lit { 13. } else { -13. };
                if let Some(t) = self.at(at) {
                    t.ink = Ink {
                        ch,
                        fg: ROOF,
                        bg: wash(stock, 0.72, value),
                    };
                }
                if self.scale <= 5
                    && let Some(t) = self.at((at.0 + 1, at.1 + 1))
                    && t.ink.fg != ROOF
                    && let Rgb(r, g, b) = t.ink.bg
                {
                    t.ink.bg = Rgb(r / 2, g / 2, b / 2);
                }
            }
        }
        if self.scale <= 5 && floor.site().is_none() && !purpose.is_empty() {
            self.labels.push(Label {
                at: (x, y),
                text: purpose,
                color: ROOF,
                rank: 3,
            });
        }
    }
}
