//! Local reflections. The port supplies actual tidal planes. On wet streets
//! retain the paving depth before vehicles, buildings and props are drawn.
use super::{Block, FrameBuffer, PointLight, Vec3, Weather, mix, smooth};

use crate::model::Pos;
use bmux_tui_components::world::Lens;

/// An open tidal surface.
pub(super) fn tide(b: &Block) -> bool {
    b.color == 0x287784 && b.size.y == 0.1 && b.size.z >= 20.
}

pub(super) fn plate(b: &Block) -> bool {
    b.color == 0x68859a && b.size.y == 0.016 && b.shape == crate::model::Shape::Bevel
}

struct Pool {
    pos: Pos,
    strength: f32,
}

#[derive(Default)]
pub(super) struct Surfaces {
    water: Vec<Block>,
    pools: Vec<Pool>,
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
            if tide(b) {
                self.water.push(*b);
            } else if plate(b) {
                self.pools.push(Pool {
                    pos: b.pos,
                    strength: b.size.x / 1.6,
                });
            }
        }
        if !self.pools.is_empty() {
            // Only the max matters. Keep the light blending order independent of this index.
            self.pools
                .sort_unstable_by(|a, b| a.pos.x.total_cmp(&b.pos.x));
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

    /// Water planes (the middle of the top and half the size) and the pools that reach any
    /// pavement near enough to be wet, with their strength, as offsets from the eye.
    pub(super) fn offsets(&self, view: &super::View) -> (Vec<[[f32; 4]; 2]>, Vec<[f32; 4]>) {
        let lens = view.lens();
        let eye = lens.camera.eye;
        let to = |pos: Pos, up: f64| {
            let [x, y, z] = [pos.x, pos.y, -pos.z].map(f64::from);
            [x - eye.x, y + up - eye.y, z - eye.z].map(|v| v as f32)
        };
        // `shade` looks for water within 2 m of the datum only.
        let tidal = |b: &&Block| (b.pos.y + 0.05).abs() < 2.;
        let water = self.water.iter().filter(tidal).map(|b| {
            let [x, y, z] = to(b.pos, 0.05);
            [[x, y, z, 0.], [b.size.x * 0.5, 0., b.size.z * 0.5, 0.]]
        });
        // The longest ray, to the farthest corner; and a pool ends at sqrt(32).
        let pixels = view.pixels();
        let dx = lens.cx.max(f64::from(pixels.width) - lens.cx) / lens.fx;
        let dy = lens.cy.max(f64::from(pixels.height) - lens.cy) / lens.fy;
        let reach = (36. * (1. + dx * dx + dy * dy).sqrt() + 6.) as f32;
        let pools = self.pools.iter().filter_map(|pool| {
            let [x, y, z] = to(pool.pos, 0.);
            (x.hypot(z) <= reach).then_some([x, y, z, pool.strength])
        });
        (water.collect(), pools.collect())
    }

    fn wetness(&self, x: f32, y: f32, z: f32) -> f32 {
        // smooth clamps to zero beyond sqrt(32). Use a loose bound before
        // evaluating the original falloff so even edge pixels round identically.
        let first = self.pools.partition_point(|b| x - b.pos.x > 6.);
        let mut amount = 0_f32;
        for b in &self.pools[first..] {
            let dx = x - b.pos.x;
            if dx < -6. {
                break;
            }
            let dz = z - b.pos.z;
            let d2 = dx * dx + dz * dz;
            if d2 < 32. && (y - b.pos.y).abs() < 0.32 {
                amount = amount.max(b.strength * smooth(1. - d2 / 32.));
            }
        }
        amount
    }

    pub(super) fn shade(
        &self,
        view: &ReflectionView,
        pixel: [u16; 2],
        ray: Vec3,
        depth: f64,
        color: u32,
    ) -> u32 {
        if ray.y >= 0. || (self.water.is_empty() && depth > 36.) {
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
            let exposed = view.ground.unwrap_or_else(|| {
                let index = usize::from(pixel[1]) * usize::from(view.frame.pixels().width)
                    + usize::from(pixel[0]);
                self.ground[index] == depth
            });
            if !exposed {
                return color;
            }
            // Exposed puddles anchor broken patches of wet pavement. Never
            // extend them onto a different deck or across the entire frame.
            let amount = self.wetness(x, p.y as f32, z);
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
        let result = mix(color, mirror, wet * (0.18 + 0.24 * grazing + 0.12 * wave));
        streaks(result, view.lights, p, normal, wet, wave)
    }
}

fn streaks(
    mut result: u32,
    lights: &[PointLight],
    p: Vec3,
    normal: Vec3,
    wet: f32,
    wave: f32,
) -> u32 {
    for light in lights {
        let to = light.position - p;
        if to.y <= 0. || light.spot.is_some_and(|s| s.direction.y > -0.95) {
            continue;
        }
        let along = to.x * normal.x + to.z * normal.z;
        if along <= 0. {
            continue;
        }
        // Reject distant lights without sqrt; keep the original rounded boundary test.
        let distance2 = to.dot(to);
        if distance2 > light.radius * light.radius {
            continue;
        }
        let r = distance2.sqrt();
        if r >= light.radius {
            continue;
        }
        let side = (to.x * normal.z - to.z * normal.x).abs();
        let streak = smooth(1. - side as f32 / (0.36 + 0.10 * r as f32));
        if streak == 0. {
            continue;
        }
        let power = (light.intensity * (1. - r / light.radius)) as f32;
        let c = light.color;
        let tint = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
        result = mix(result, tint, wet * power * streak * (1.05 + 0.63 * wave));
    }
    result
}

pub(super) struct ReflectionView<'a> {
    pub lens: &'a Lens,
    pub frame: &'a FrameBuffer,
    /// Whether the pixel shows the ground, where the caller knows.
    pub ground: Option<bool>,
    pub lights: &'a [PointLight],
    pub weather: &'a Weather,
}

#[test]
fn reflected_light_requires_exposed_ground_or_open_water() {
    use crate::model::Shape;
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

#[test]
fn indexed_wetness_matches_full_plate_scan() {
    let blocks: Vec<_> = (0..49)
        .rev()
        .map(|i| {
            Block::new(
                Pos::new(
                    (i % 7) as f32 * 5. - 15.,
                    (i % 3) as f32 * 0.32,
                    (i / 7) as f32 * 5. - 15.,
                ),
                0.3 + i as f32 * 0.025,
                0.016,
                2.,
                0x68859a,
            )
            .shaped(crate::model::Shape::Bevel)
        })
        .collect();
    let mut surfaces = Surfaces::default();
    surfaces.prepare(&blocks, &FrameBuffer::new(), false);
    for i in -88..=88 {
        let x = i as f32 * 0.25;
        for z in [-16., -4., 0., 4., 5.656854, 12.] {
            for y in [0., 0.31999996, 0.32, 0.6] {
                let mut expected = 0_f32;
                for b in &blocks {
                    let dx = x - b.pos.x;
                    let dz = z - b.pos.z;
                    if (y - b.pos.y).abs() < 0.32 {
                        expected =
                            expected.max(b.size.x / 1.6 * smooth(1. - (dx * dx + dz * dz) / 32.));
                    }
                }
                assert_eq!(surfaces.wetness(x, y, z).to_bits(), expected.to_bits());
            }
        }
    }
}

#[test]
fn streak_culling_matches_ordered_blends() {
    let normal = Vec3::new(0., -0.6, 0.8);
    let p = Vec3::ZERO;
    let mut lights = Vec::new();
    for (i, z) in [-2., 1., 2., 3.9999999999999996, 4., 4.000000000000001, 5.]
        .into_iter()
        .enumerate()
    {
        let color = if i % 2 == 0 { 0xfba416 } else { 0x20aaff };
        for x in [0., 0.35, 2.] {
            lights.push(PointLight::new(
                Vec3::new(x, 3., z),
                super::rgb(color).rgb().unwrap(),
                5.,
            ));
        }
    }
    for wave in [-0.8, 0., 0.7] {
        let mut expected = 0x234567;
        for light in &lights {
            let to = light.position - p;
            let r = to.length();
            if r >= light.radius || to.z * normal.z <= 0. {
                continue;
            }
            let side = (to.x * normal.z - to.z * normal.x).abs();
            let streak = smooth(1. - side as f32 / (0.36 + 0.10 * r as f32));
            let power = (light.intensity * (1. - r / light.radius)) as f32;
            let c = light.color;
            let tint = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
            expected = mix(expected, tint, 0.75 * power * streak * (1.05 + 0.63 * wave));
        }
        assert_eq!(streaks(0x234567, &lights, p, normal, 0.75, wave), expected);
    }
}
