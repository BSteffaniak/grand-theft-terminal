//! Local detail uses existing surface extents, never new collision geometry.
use super::*;
use std::f32::consts::TAU;

mod surf;

fn seed(p: Pos) -> f32 {
    let x = (p.x * 4.).round() as i32 as u32;
    let z = (p.z * 4.).round() as i32 as u32;
    ((x.wrapping_mul(0x9e3779b9) ^ z.wrapping_mul(0x85ebca6b)) >> 16) as f32 / 65536.
}

pub(super) fn landscape(out: &mut Vec<Block>, eye: Pos, tick: u64) {
    let phase = TAU * (tick % 360) as f32 / 360.;
    #[cfg(feature = "client")]
    let wind = env::front(tick, eye.x, eye.z).wind;
    #[cfg(not(feature = "client"))]
    let wind = [3_f32, 1.];
    for i in 0..out.len() {
        // The urban strip emits plain survey boxes, unlike the grove emitter.
        // Only dress the tree dimensions; palette alone is shared with props.
        match (out[i].color, out[i].size) {
            (
                0x77533b,
                Pos {
                    x: 0.42,
                    y: 3.6,
                    z: 0.42,
                },
            ) => out[i].shape = Shape::Column,
            (
                0x346347,
                Pos {
                    x: 3.1,
                    y: 1.9,
                    z: 3.1,
                },
            )
            | (
                0x609149,
                Pos {
                    x: 2.35,
                    y: 1.05,
                    z: 2.35,
                },
            ) => out[i].shape = Shape::Crown,
            _ => {}
        }
        let b = out[i];
        let p = b.pos;
        if b.size.y == 0.1 && matches!(b.color, 0x287784 | 0x194450) && b.size.z >= 20. {
            ripples(out, eye, b, phase, env::light(tick));
        }
        if !matches!(b.shape, Shape::Crown | Shape::Palm) || b.size.x < 2.5 {
            continue;
        }
        let d = p.dist(eye);
        let azimuth = b.yaw + TAU * seed(p);
        out[i].yaw = azimuth;
        if d >= 52. {
            continue;
        }
        // Rotate about the root of the crown rather than sliding it off the trunk.
        let gust = (phase * 2. + p.x * 0.18 + p.z * 0.09).sin() * 0.004 * (1. - d / 52.);
        let tilt = gust * wind[0].hypot(wind[1]);
        let up = Pos::new(0., b.size.y * 0.5, 0.).rotated(azimuth, tilt, 0.);
        out[i].pitch = tilt;
        out[i].pos = Pos::new(p.x + up.x, p.y + up.y - b.size.y * 0.5, p.z + up.z);
        if d > 32. {
            continue;
        }
        if b.shape == Shape::Palm {
            // Short older fronds hanging below the fresh fan.
            let mut fan = out[i];
            fan.yaw += 0.72;
            fan.pos.y -= b.size.y * 0.28;
            fan.size = Pos::new(b.size.x * 0.77, b.size.y * 0.44, b.size.z * 0.77);
            fan.color = 0x596e3a;
            out.push(fan);
        } else {
            // Two asymmetric, differently lit leaf masses break the round outline.
            for (angle, rise, tint) in [(azimuth, 0.24, 0x93aa59), (azimuth + 2.5, -0.12, 0x355f48)]
            {
                let mut lobe = out[i];
                lobe.pos.x += angle.cos() * b.size.x * 0.35;
                lobe.pos.z += angle.sin() * b.size.z * 0.35;
                lobe.pos.y += rise * b.size.y;
                lobe.size = Pos::new(b.size.x * 0.56, b.size.y * 0.49, b.size.z * 0.45);
                lobe.color = if b.color == 0xac6339 {
                    if rise > 0. { 0xdb9644 } else { 0x874531 }
                } else {
                    tint
                };
                out.push(lobe);
            }
        }
    }
    surf::draw(out, eye, tick, wind[0].hypot(wind[1]));
}

fn ripples(out: &mut Vec<Block>, eye: Pos, tile: Block, phase: f32, day: f32) {
    let p = tile.pos;
    if (eye.x - p.x).abs() > 85. || tile.size.x < 2. {
        return;
    }
    let s = seed(p);
    let rows = (tile.size.z / 4.) as usize;
    for row in 0..rows {
        let u = (s + row as f32 * 0.618034).fract();
        let crest = (phase * 3. + u * TAU).sin();
        let z = p.z - tile.size.z * 0.5 + (row as f32 + 0.5) * 4. + crest * 0.56;
        let x = p.x + (u - 0.5) * tile.size.x * 0.61;
        let a = Pos::new(x, p.y + 0.057, z);
        let d = a.dist(eye);
        if d > 76. || (d > 36. && row % 3 != 0) {
            continue;
        }
        let color = if tile.color == 0x194450 {
            0x285461
        } else if day < 0.34 {
            0x467182
        } else {
            0x69a4a9
        };
        let width = (2.5 + crest * 1.25).min(tile.size.x * 0.36);
        out.push(Block::new(a, width, 0.009, 0.14 + u * 0.15, color).shaped(Shape::Bevel));
    }
}

pub(super) fn puddle(out: &mut Vec<Block>, p: Pos, wet: f32, eye: Pos) {
    if wet <= 0.05 || env::covered(p) {
        return;
    }
    // The light pass reads saturation back from the main plate's width.
    let s = seed(p);
    let mut pool =
        Block::new(p, 1.6 * wet, 0.016, (1.9 + 1.4 * s) * wet, 0x68859a).shaped(Shape::Bevel);
    pool.yaw = s * TAU;
    let h = |x, z| world::height(p.x + x, p.z + z);
    let (sin, cos) = pool.yaw.sin_cos();
    pool.pitch = (h(0.5 * sin, 0.5 * cos) - h(-0.5 * sin, -0.5 * cos)).atan();
    pool.roll = (h(0.5 * cos, -0.5 * sin) - h(-0.5 * cos, 0.5 * sin)).atan();
    out.push(pool);
    if eye.dist(p) < 20. {
        for side in [-1., 1.] {
            let local = Pos::new(side * 0.51 * wet, 0.011, side * pool.size.z * 0.22);
            let size = Pos::new((0.11 + s * 0.17) * wet, 0.004, pool.size.z * 0.29);
            let color = if side > 0. { 0x99b1bc } else { 0x435d70 };
            out.push(
                Block::part(p, local, size, color, pool.yaw, pool.pitch, pool.roll)
                    .shaped(Shape::Bevel),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wet_detail_drains_and_respects_cover() {
        let road = Pos::new(0., world::height(0., 108.) + 0.035, 108.);
        let mut parts = vec![];
        puddle(&mut parts, road, 0., road);
        let home = world::spawn();
        assert!(env::covered(home));
        puddle(&mut parts, home, 1., home);
        assert!(parts.is_empty());
        puddle(&mut parts, road, 0.5, road);
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0].size.x, 0.8);
        assert_eq!(parts[0].shape, Shape::Bevel);
    }

    #[test]
    fn crests_track_tide_and_thin_with_distance() {
        let p = Pos::new(4712., -0.4, 240.);
        let tile = Block::new(p, 16., 0.1, 80., 0x287784);
        let draw = |x, phase| {
            let mut v = vec![];
            ripples(&mut v, Pos { x, ..p }, tile, phase, 1.);
            v
        };
        let near = draw(p.x, 0.);
        assert!(near.len() > draw(p.x + 48., 0.).len());
        assert!(draw(p.x + 100., 0.).is_empty());
        assert_ne!(near[0].pos.z, draw(p.x, 0.4)[0].pos.z);
        for b in near {
            assert!((b.pos.x - p.x).abs() + b.size.x * 0.5 < 8.);
            assert!((b.pos.z - p.z).abs() + b.size.z * 0.5 < 40.);
            assert!((b.pos.y - p.y - 0.057).abs() < 0.001);
        }
    }
    #[test]
    fn canopy_wind_preserves_trunk_socket_and_far_budget() {
        let p = Pos::new(10., 5., 20.);
        let mut tree = vec![Block::new(p, 4., 4., 4., 0x457853).shaped(Shape::Crown)];
        let mut far = tree.clone();
        landscape(&mut far, Pos { x: 100., ..p }, 50);
        assert_eq!(far.len(), 1);
        landscape(&mut tree, p, 50);
        assert_eq!(tree.len(), 3);
        let b = tree[0];
        let root = Pos::new(0., -2., 0.).rotated(b.yaw, b.pitch, b.roll);
        assert!((b.pos.x + root.x - p.x).abs() < 0.001 && (b.pos.z + root.z - p.z).abs() < 0.001);
        assert!((b.pos.y + root.y - 3.).abs() < 0.001);
    }
}
