//! Local reflections. The port supplies actual tidal planes. On wet streets
//! retain the paving depth before vehicles, buildings and props are drawn.
use super::{Block, FrameBuffer, PointLight, Vec3, Weather, mix, smooth};

use bmux_tui_components::world::Lens;

pub(super) fn plate(b: &Block) -> bool {
    b.color == 0x68859a && b.size.y == 0.016 && b.shape == crate::model::Shape::Bevel
}

#[derive(Default)]
pub(super) struct Surfaces {
    water: Vec<Block>,
    pools: Vec<Block>,
    ground: Vec<f64>,
}

impl Surfaces {
    pub(super) fn prepare(&mut self, blocks: &[Block], frame: &FrameBuffer, indoor: bool) {
        self.water.clear();
        self.pools.clear();
        self.ground.clear();
        if indoor {
            return;
        }
        for b in blocks {
            if b.color == 0x287784 && b.size.y == 0.1 && b.size.z >= 20. {
                self.water.push(*b);
            } else if plate(b) {
                self.pools.push(*b);
            }
        }
        if !self.pools.is_empty() {
            let size = frame.pixels();
            for y in 0..size.height {
                self.ground
                    .extend((0..size.width).map(|x| frame.depth(x, y).unwrap_or(0.)));
            }
        }
    }
    pub(super) fn active(&self) -> bool {
        !self.water.is_empty() || !self.pools.is_empty()
    }

    pub(super) fn shade(
        &self,
        view: &ReflectionView,
        pixel: [u16; 2],
        ray: Vec3,
        depth: f64,
        color: u32,
    ) -> u32 {
        if ray.y >= 0. {
            return color;
        }
        let p = view.lens.camera.eye.add_scaled(ray, depth);
        let x = p.x as f32;
        let z = -p.z as f32;
        let water = !self.water.is_empty()
            && p.y.abs() < 2.
            && self.water.iter().any(|b| {
                (p.y - f64::from(b.pos.y) - 0.05).abs() < 0.0005
                    && (x - b.pos.x).abs() <= b.size.x * 0.5
                    && (z - b.pos.z).abs() <= b.size.z * 0.5
            });
        let wet = if water {
            1.
        } else {
            if depth > 36. || self.pools.is_empty() {
                return color;
            }
            let index = usize::from(pixel[1]) * usize::from(view.frame.pixels().width)
                + usize::from(pixel[0]);
            if self.ground[index] != depth {
                return color;
            }
            // Exposed puddles anchor broken patches of wet pavement. Never
            // extend them onto a different deck or across the entire frame.
            let mut amount = 0_f32;
            for b in &self.pools {
                let dx = x - b.pos.x;
                let dz = z - b.pos.z;
                if (p.y as f32 - b.pos.y).abs() < 0.32 {
                    amount = amount.max(b.size.x / 1.6 * smooth(1. - (dx * dx + dz * dz) / 32.));
                }
            }
            if amount <= 0. {
                return color;
            }
            amount
        };
        let phase = if water {
            (view.weather.tick % 360) as f32 * std::f32::consts::TAU / 360.
        } else {
            0.
        };
        // Sub-cell ripples merge into a calmer reflection across the channel.
        let ripple = (z * 3.1 + x * 0.67 + phase + (x * 2.7 - z * 1.4 - phase).sin()).sin();
        let wave = ripple * (0.16 + 0.84 * smooth(1. - depth as f32 / 55.));
        let normal = ray.scale(1. / ray.length());
        let reflected = Vec3::new(normal.x, -normal.y + f64::from(wave) * 0.023, normal.z);
        let grazing = (1. + normal.y) as f32;
        let mut hit = None;
        // Reproject beyond the hit, not from the eye: a nearby ferry
        // reflects just below its hull, a distant ridge near the horizon.
        for reach in [4., 14., 50., 220., 1800.] {
            let probe = p.add_scaled(reflected, reach);
            let Some([u, v]) = view.lens.project(probe) else {
                break;
            };
            if u < 0. || v < 0. {
                break;
            }
            let (u, v) = (u as u16, v as u16);
            if let Some(d) = view.frame.depth(u, v)
                && d > depth + 0.1
                && d <= view.lens.depth(probe)
            {
                let c = view.frame.pixel(u, v).unwrap();
                hit = Some((u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b));
                break;
            }
        }
        let mirror = hit.unwrap_or_else(|| view.weather.sky(reflected));
        if water {
            return mix(
                color,
                mirror,
                (0.18 + 0.58 * grazing * grazing) * (0.90 + 0.10 * wave),
            );
        }
        let mut result = mix(color, mirror, wet * (0.18 + 0.24 * grazing + 0.12 * wave));
        for light in view.lights {
            let to = light.position - p;
            let r = to.length();
            if to.y <= 0. || r >= light.radius || light.spot.is_some_and(|s| s.direction.y > -0.95)
            {
                continue;
            }
            let along = to.x * normal.x + to.z * normal.z;
            if along <= 0. {
                continue;
            }
            let side = (to.x * normal.z - to.z * normal.x).abs();
            let streak = smooth(1. - side as f32 / (0.36 + 0.10 * r as f32));
            let power = (light.intensity * (1. - r / light.radius)) as f32;
            let c = light.color;
            let tint = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
            result = mix(result, tint, wet * power * streak * (1.05 + 0.63 * wave));
        }
        result
    }
}

pub(super) struct ReflectionView<'a> {
    pub lens: &'a Lens,
    pub frame: &'a FrameBuffer,
    pub lights: &'a [PointLight],
    pub weather: &'a Weather,
}

#[test]
fn reflected_light_requires_exposed_ground_or_open_water() {
    use crate::model::{Pos, Shape};
    let pos = Pos::new(0., 0., 0.);
    let puddle = Block::new(pos, 1.6, 0.016, 2., 0x68859a).shaped(Shape::Bevel);
    let channel = Block::new(pos, 16., 0.1, 80., 0x287784);
    let mut surfaces = Surfaces::default();
    let frame = FrameBuffer::new();
    for b in [puddle, channel] {
        surfaces.prepare(&[b], &frame, false);
        assert!(surfaces.active());
        surfaces.prepare(&[b], &frame, true);
        assert!(!surfaces.active());
    }
    surfaces.prepare(
        &[
            Block {
                color: 0x194450,
                ..channel
            },
            Block {
                size: Pos::new(1., 1., 1.),
                ..puddle
            },
        ],
        &frame,
        false,
    );
    assert!(!surfaces.active());
}
