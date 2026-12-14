//! Articulation in metres, with the ground between the feet as the root.
use crate::model::{Block, Pos, Shape};

const PLAYER: u32 = 1_000_000;
const SKIN: [u32; 7] = [
    0x784534, 0xcc8862, 0xe8b186, 0x995d40, 0xf0c6a4, 0x58342b, 0xb97550,
];
const HAIR: [u32; 6] = [0x261e26, 0x50322b, 0xbc874c, 0x1d1920, 0x833d2b, 0xaaa29a];
const CLOTH: [u32; 9] = [
    0x296b74, 0x903d50, 0xd28a32, 0x494364, 0x395980, 0x758653, 0xbd5838, 0x444653, 0xc5ad87,
];
const DENIM: [u32; 5] = [0x293d56, 0x343341, 0x46627b, 0x534339, 0x263436];
const SEATS: [u32; 6] = [0x138aa5, 0xe05338, 0x7752b8, 0xe8aa29, 0x388959, 0xcb467e];

// Offset down a bone, with optional forward displacement in the same frame.
fn along(p: Pos, pitch: f32, down: f32, forward: f32) -> Pos {
    let (s, c) = pitch.sin_cos();
    Pos::new(
        p.x,
        p.y - down * c + forward * s,
        p.z + down * s + forward * c,
    )
}

pub(crate) fn person(
    out: &mut Vec<Block>,
    feet: Pos,
    yaw: f32,
    id: u32,
    phase: f32,
    moving: bool,
    near: bool,
) {
    use Shape::*;
    let player = id >= PLAYER;
    // Mix adjacent street IDs before selecting independent wardrobe details.
    let seed = id.wrapping_add(173).wrapping_mul(0x9e3779b9);
    let bits = (seed ^ (seed >> 16)) as usize;
    let skin = SKIN[bits % SKIN.len()];
    let hair = HAIR[(bits >> 5) % HAIR.len()];
    let top = if player {
        SEATS[(id - PLAYER) as usize % SEATS.len()]
    } else {
        CLOTH[(bits >> 9) % CLOTH.len()]
    };
    let jeans = DENIM[(bits >> 14) % DENIM.len()];
    let trim = if player {
        0xffedc1
    } else {
        CLOTH[(bits >> 19) % CLOTH.len()]
    };
    let coat = !player && bits & 3 == 1;
    let bag = bits & 12 == 4 || player;
    let scale = if player {
        1.0
    } else {
        0.94 + ((bits >> 22) & 15) as f32 * 0.007
    };
    let build = 0.93 + ((bits >> 26) & 7) as f32 * 0.026;
    let v = Pos::new;
    let scaled = |p: Pos| v(p.x * scale, p.y * scale, p.z * scale);
    let mut part = |shape, color, center, size, pitch| {
        let size = scaled(size);
        let mut b = Block::part(feet, scaled(center), size, color, yaw, 0., 0.).shaped(shape);
        b.pitch = pitch;
        out.push(b);
    };
    let (stride, swing) = if moving { phase.sin_cos() } else { (0., 0.) };
    let hip = 0.95 - 0.046 * stride * stride;
    let lean = if moving { 0.038 } else { 0. };
    let width = 0.43 * build;
    part(
        Trousers,
        jeans,
        v(0., hip, 0.),
        v(0.36 * build, 0.205, 0.255),
        0.,
    );
    if coat {
        part(
            Coat,
            top,
            v(0., hip + 0.18, lean * 0.5),
            v(width + 0.025, 0.77, 0.31),
            -lean,
        );
    } else {
        part(
            Jacket,
            top,
            v(0., hip + 0.27, lean * 0.5),
            v(width, 0.59, 0.285),
            -lean,
        );
    }
    let neck = hip + 0.565;
    part(
        DistantLimb,
        skin,
        v(0., neck, lean),
        v(0.128, 0.16, 0.13),
        0.,
    );
    let head = neck + 0.137;
    let z = lean + 0.018;
    part(Face, skin, v(0., head, z), v(0.185, 0.253, 0.213), 0.);
    part(
        Hair,
        hair,
        v(0., head + 0.039, z - 0.008),
        v(0.212, 0.211, 0.24),
        0.,
    );
    match (bits >> 16) & 3 {
        0 => part(
            Knuckle,
            hair,
            v(0., head + 0.066, z - 0.114),
            v(0.116, 0.113, 0.115),
            0.,
        ),
        1 => part(
            Sleeve,
            hair,
            v(0., head - 0.05, z - 0.079),
            v(0.204, 0.26, 0.117),
            0.12,
        ),
        2 => {
            part(
                Knuckle,
                top,
                v(0., head + 0.098, z),
                v(0.226, 0.135, 0.251),
                0.,
            );
            part(
                Sole,
                top,
                v(0., head + 0.059, z + 0.104),
                v(0.179, 0.016, 0.152),
                -0.11,
            );
        }
        _ => (),
    }
    if bag {
        part(
            Satchel,
            0x253044,
            v(0., hip + 0.282, lean - 0.178),
            v(0.298, 0.395, 0.192),
            -lean,
        );
        if near {
            part(
                Satchel,
                top,
                v(0., hip + 0.215, lean - 0.268),
                v(0.212, 0.171, 0.084),
                -lean,
            );
            part(
                Sole,
                trim,
                v(0., hip + 0.23, lean - 0.308),
                v(0.143, 0.018, 0.015),
                0.,
            );
        }
    }
    if near {
        part(
            Knuckle,
            trim,
            v(0., neck - 0.022, lean),
            v(0.256, 0.101, 0.232),
            0.,
        );
        part(
            Forearm,
            skin,
            v(0., head - 0.023, z + 0.105),
            v(0.031, 0.052, 0.041),
            -0.22,
        );
        part(
            Knuckle,
            0x81473e,
            v(0., head - 0.069, z + 0.101),
            v(0.047, 0.009, 0.009),
            0.,
        );
        if coat {
            part(
                Sole,
                jeans,
                v(0., hip + 0.2, lean * 0.5),
                v(width * 0.85, 0.044, 0.28),
                -lean,
            );
        }
    }
    for side in [-1., 1.] {
        if near {
            part(
                Knuckle,
                skin,
                v(side * 0.092, head - 0.019, z),
                v(0.036, 0.064, 0.041),
                0.,
            );
            part(
                Knuckle,
                0x241f26,
                v(side * 0.039, head, z + 0.105),
                v(0.018, 0.017, 0.012),
                0.,
            );
            part(
                Knuckle,
                hair,
                v(side * 0.039, head + 0.021, z + 0.103),
                v(0.039, 0.009, 0.012),
                0.,
            );
            if bag {
                part(
                    Forearm,
                    0x253044,
                    v(side * width * 0.285, hip + 0.375, lean + 0.093),
                    v(0.046, 0.312, 0.053),
                    0.21,
                );
            }
        }
        // Solve two equal leg links to a ground-relative ankle target. Only
        // the returning foot lifts; the stance sole stays flush with the road.
        let x = side * 0.093 * build;
        let lift = (side * swing).max(0.).powi(2);
        let ankle = v(x, 0.08 + 0.134 * lift, 0.265 * stride * side);
        let drop = hip - ankle.y;
        let bend = (drop.hypot(ankle.z) / 0.88).min(1.).acos();
        let line = ankle.z.atan2(drop);
        let thigh = line + bend;
        let shin = line - bend;
        let root = v(x, hip, 0.);
        let knee = along(root, thigh, 0.44, 0.);
        let limb = |shape| if near { shape } else { DistantLimb };
        part(
            limb(Thigh),
            jeans,
            along(root, thigh, 0.22, 0.),
            v(0.184 * build, 0.51, 0.204),
            thigh,
        );
        part(
            limb(Shin),
            jeans,
            along(knee, shin, 0.22, 0.),
            v(0.144 * build, 0.49, 0.162),
            shin,
        );
        let pitch = lift * (0.42 * side * stride - 0.18);
        part(
            Sneaker,
            0x27252d,
            along(ankle, pitch, if near { 0.003 } else { 0.013 }, 0.062),
            v(0.131, 0.134, 0.287),
            pitch,
        );
        if near {
            part(Knuckle, jeans, knee, v(0.133 * build, 0.14, 0.148), line);
            part(
                Sole,
                0xd9d3bf,
                along(ankle, pitch, 0.066, 0.062),
                v(0.135, 0.028, 0.294),
                pitch,
            );
        }
        // Contralateral arm swing, with a flexed elbow and relaxed wrist.
        let shoulder = v(
            side * (width * 0.48 + 0.016),
            hip + 0.466,
            lean - 0.038 * side * stride,
        );
        let arm = -0.09 - 0.43 * side * stride;
        let elbow = along(shoulder, arm, 0.303, 0.);
        let lower = arm + 0.24 + 0.13 * swing.abs();
        let wrist = along(elbow, lower, 0.259, 0.);
        let short = !coat && !player && bits & 64 != 0;
        let sleeve = if player { trim } else { top };
        let fore = if short { skin } else { sleeve };
        part(
            limb(Sleeve),
            sleeve,
            along(shoulder, arm, 0.133, 0.),
            v(0.145, 0.391, 0.162),
            arm,
        );
        part(
            limb(Forearm),
            fore,
            along(elbow, lower, 0.129, 0.),
            v(0.12, 0.305, 0.128),
            lower,
        );
        part(
            limb(Hand),
            skin,
            along(wrist, lower, 0.076, 0.),
            v(0.077, 0.159, 0.093),
            lower,
        );
        if near {
            part(Knuckle, fore, elbow, v(0.113, 0.116, 0.122), lower);
            if !short {
                part(
                    DistantLimb,
                    if player { top } else { trim },
                    along(wrist, lower, -0.012, 0.),
                    v(0.105, 0.054, 0.111),
                    lower,
                );
            }
            let mut thumb = along(wrist, lower, 0.064, 0.036);
            thumb.x -= side * 0.025;
            part(Knuckle, skin, thumb, v(0.035, 0.065, 0.039), lower - 0.2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    fn pose(yaw: f32, phase: f32, moving: bool, near: bool) -> Vec<Block> {
        let mut parts = Vec::new();
        person(&mut parts, Pos::default(), yaw, PLAYER, phase, moving, near);
        parts
    }

    #[test]
    fn facing_and_gait() {
        let forward = pose(0., FRAC_PI_2, true, true);
        let right = pose(FRAC_PI_2, FRAC_PI_2, true, true);
        for (a, b) in forward.iter().zip(&right) {
            assert!(a.pos.rotated(FRAC_PI_2, 0., 0.).dist(b.pos) < 0.0001);
        }
        for side in [-1., 1.] {
            let on_side = |shape| {
                forward
                    .iter()
                    .find(|b| b.shape == shape && b.pos.x * side > 0.)
                    .unwrap()
            };
            assert!(on_side(Shape::Sneaker).pos.z * side > 0.16);
            assert!(on_side(Shape::Hand).pos.z * side < -0.12);
        }
    }

    #[test]
    fn idle_ignores_phase_and_lod_keeps_head_position() {
        let idle = pose(0., 0., false, true);
        let far = pose(0., 1., false, false);
        assert!(far.len() * 2 <= idle.len());
        for (a, b) in idle.iter().zip(pose(0., 2., false, true)) {
            assert_eq!((a.pos, a.pitch), (b.pos, b.pitch));
        }
        let face = |parts: &[Block]| parts.iter().find(|b| b.shape == Shape::Face).unwrap().pos;
        assert_eq!(face(&idle), face(&far));
        assert!(face(&idle).z > 0.);
    }
}
