use super::*;
use crate::model::Shape::{Bevel, Box, Jacket, Shin, Sleeve, Thigh};

const RUBBER: u32 = 0x171823;
const FRAME: u32 = 0x34384a;
const ALLOY: u32 = 0xb4bfcb;
const COPPER: u32 = 0xef8732;
const PETROL: u32 = 0x087b82;
const IVORY: u32 = 0xffedce;
const R: f32 = 0.33;

// Pitch in the bike's plane before banking. Adding pitch directly to a Block
// would turn the axle out of the forks as the wheel spins through a corner.
fn tilt(b: &mut Block, angle: f32) {
    if b.roll == 0. {
        b.pitch = angle;
        return;
    }
    let (s, c) = angle.sin_cos();
    let (bank, up) = b.roll.sin_cos();
    b.yaw += (-bank * s).atan2(c);
    b.pitch = (up * s).atan2((bank * s).hypot(c));
    b.roll = bank.atan2(up * c);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    out: &mut Vec<Block>,
    p: Pos,
    yaw: f32,
    lean: f32,
    phase: f32,
    ridden: bool,
    close: bool,
) {
    // Bank about the contact line, allowing for the rear tire's half-width.
    let p = Pos::new(p.x, p.y + 0.10 * lean.sin().abs(), p.z);
    let local = |x, y, z, w, h, d, color| {
        Block::part(
            p,
            Pos::new(x, y, z),
            Pos::new(w, h, d),
            color,
            yaw,
            0.,
            lean,
        )
    };
    for (z, width) in [(-0.69, 0.20), (0.69, 0.15)] {
        let mut tire = local(0., R, z, width, 2. * R, 2. * R, RUBBER);
        tire.wheel = true;
        tilt(&mut tire, -phase);
        out.push(tire);
        if close {
            // One through-hub and offset spokes show rotation on both faces.
            out.push(Block {
                size: Pos::new(width + 0.012, 0.46, 0.46),
                color: COPPER,
                ..tire
            });
            out.push(Block {
                size: Pos::new(width + 0.018, 0.40, 0.40),
                color: FRAME,
                ..tire
            });
            for (y, h, d) in [(0.035, 0.33, 0.045), (0., 0.045, 0.36)] {
                out.push(Block::part(
                    tire.pos,
                    Pos::new(0., y, 0.),
                    Pos::new(width + 0.025, h, d),
                    ALLOY,
                    tire.yaw,
                    tire.pitch,
                    tire.roll,
                ));
            }
        }
    }

    let mut part = |shape, x, y, z, w, h, d, color, angle| {
        let mut b = local(x, y, z, w, h, d, color).shaped(shape);
        if angle != 0. {
            tilt(&mut b, angle);
        }
        out.push(b);
    };
    // Short-tail café racer: kicked-up cowl, scalloped saddle and long tank.
    part(Bevel, 0., 0.47, -0.02, 0.37, 0.43, 0.60, FRAME, 0.);
    part(Bevel, 0., 0.72, -0.10, 0.31, 0.16, 1.01, PETROL, 0.09);
    part(Bevel, 0., 0.84, 0.19, 0.43, 0.31, 0.56, PETROL, 0.12);
    part(Bevel, 0., 0.79, -0.31, 0.34, 0.12, 0.53, RUBBER, -0.06);
    part(Bevel, 0., 0.82, -0.68, 0.31, 0.18, 0.33, PETROL, -0.15);
    part(Box, 0., 0.83, -0.85, 0.23, 0.065, 0.04, 0xff2924, 0.);
    part(Box, 0., 0.99, 0.43, 0.74, 0.055, 0.07, FRAME, 0.);
    part(Bevel, 0., 0.89, 0.58, 0.27, 0.24, 0.22, FRAME, 0.);
    part(Box, 0., 0.90, 0.695, 0.20, 0.13, 0.04, 0xffe2a6, 0.);
    for side in [-1., 1.] {
        part(
            Box,
            side * 0.12,
            0.65,
            0.57,
            0.06,
            0.73,
            0.065,
            COPPER,
            0.36,
        );
        part(
            Box,
            side * 0.14,
            0.36,
            -0.43,
            0.065,
            0.09,
            0.58,
            FRAME,
            0.12,
        );
        if close {
            part(Bevel, side * 0.21, 0.44, -0.01, 0.07, 0.23, 0.24, ALLOY, 0.);
            part(
                Box,
                side * 0.18,
                0.58,
                -0.36,
                0.045,
                0.055,
                0.51,
                COPPER,
                0.69,
            );
            part(Box, side * 0.31, 0.99, 0.43, 0.14, 0.075, 0.085, RUBBER, 0.);
            part(
                Box,
                side * 0.32,
                1.08,
                0.48,
                0.023,
                0.21,
                0.023,
                FRAME,
                -0.47,
            );
            part(Bevel, side * 0.32, 1.17, 0.53, 0.12, 0.08, 0.04, ALLOY, 0.);
        }
    }
    if close {
        part(Bevel, 0., 0.70, 0.70, 0.19, 0.065, 0.40, PETROL, -0.08);
        part(Bevel, 0., 0.85, 0.19, 0.085, 0.32, 0.57, IVORY, 0.12);
        part(Box, 0., 0.29, -0.12, 0.61, 0.045, 0.06, ALLOY, 0.);
        part(Bevel, 0.20, 0.32, -0.49, 0.13, 0.14, 0.61, ALLOY, -0.25);
        part(Box, 0.20, 0.40, -0.79, 0.09, 0.09, 0.05, RUBBER, -0.25);
    }
    if !ridden {
        return;
    }

    // Hips on the saddle, knees hugging the tank, boots back on the pegs.
    part(Bevel, 0., 0.91, -0.25, 0.39, 0.21, 0.31, FRAME, 0.);
    part(Jacket, 0., 1.18, -0.12, 0.46, 0.58, 0.31, 0xb53e28, -0.46);
    part(Bevel, 0., 1.58, 0.08, 0.33, 0.35, 0.37, IVORY, 0.);
    part(Bevel, 0., 1.60, 0.17, 0.345, 0.14, 0.23, 0x163347, 0.);
    if close {
        part(Bevel, 0., 1.58, 0.08, 0.075, 0.36, 0.38, PETROL, 0.);
        part(Box, 0., 1.31, -0.225, 0.37, 0.065, 0.04, IVORY, -0.46);
    }
    for side in [-1., 1.] {
        let x = side * 0.25;
        part(Thigh, x, 0.78, -0.05, 0.16, 0.47, 0.18, FRAME, 1.03);
        part(Shin, x, 0.51, 0.02, 0.14, 0.42, 0.15, FRAME, -0.64);
        if close {
            part(Bevel, x, 0.36, -0.06, 0.15, 0.14, 0.29, RUBBER, 0.);
            part(Sleeve, x, 1.18, 0.05, 0.15, 0.35, 0.16, 0xb53e28, 0.47);
            part(Sleeve, x, 1.02, 0.27, 0.14, 0.33, 0.14, RUBBER, 1.39);
            part(Bevel, side * 0.29, 1., 0.43, 0.14, 0.12, 0.14, RUBBER, 0.);
        } else {
            part(Box, x, 1.16, 0.20, 0.15, 0.59, 0.15, 0xb53e28, 0.92);
        }
    }
}
