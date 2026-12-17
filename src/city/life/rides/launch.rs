use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    out: &mut Vec<Block>,
    p: Pos,
    yaw: f32,
    lean: f32,
    speed: f32,
    tick: u64,
    ridden: bool,
    close: bool,
) {
    use crate::model::Shape::{Bevel, Chassis, Face, Glass, Jacket, Roof};
    const TEAL: u32 = 0x087978;
    const IVORY: u32 = 0xffefd0;
    const NAVY: u32 = 0x172e40;
    const TEAK: u32 = 0xad5732;
    const SKIN: u32 = 0xc88259;

    let plane = (speed.abs() / 10.).min(1.);
    let mut part = |shape, x, y, z, w, h, d, color| {
        out.push(
            Block::part(
                p,
                Pos::new(x, y, z),
                Pos::new(w, h, d),
                color,
                yaw,
                0.055 * plane,
                lean,
            )
            .shaped(shape),
        );
    };

    // Stepped chines taper into a raised bow. Keep the cockpit open down to the sole.
    part(Chassis, 0., 0.03, -0.35, 1.72, 0.4, 2.9, TEAL);
    part(Chassis, 0., 0.17, 0.99, 1.38, 0.55, 1.12, TEAL);
    part(Bevel, 0., 0.27, 1.69, 0.85, 0.52, 0.78, TEAL);
    part(Roof, 0., 0.52, 1.03, 1.46, 0.17, 1.15, IVORY);
    part(Roof, 0., 0.59, 1.7, 0.91, 0.14, 0.8, IVORY);
    for side in [-1., 1.] {
        part(Bevel, side * 0.78, 0.38, -0.36, 0.22, 0.42, 2.85, TEAL);
        if close {
            part(Bevel, side * 0.78, 0.59, -0.36, 0.24, 0.08, 2.87, IVORY);
            part(Bevel, side * 0.89, 0.44, -0.38, 0.03, 0.065, 2.69, 0xffb739);
            part(
                Bevel,
                side * 0.74,
                0.66,
                0.86,
                0.11,
                0.09,
                0.19,
                if side < 0. { 0xf13726 } else { 0x27e59a },
            );
        }
    }
    // Transom bench, outboard and wraparound windscreen.
    part(Bevel, 0., 0.39, -1.48, 1.42, 0.39, 0.61, IVORY);
    part(Bevel, 0., 0.37, -1.93, 0.51, 0.74, 0.47, NAVY);
    part(Glass, 0., 0.79, 0.58, 1.44, 0.41, 0.25, 0x5599aa);
    part(Bevel, 0., 0.66, -0.63, 0.65, 0.52, 0.16, IVORY);
    part(Bevel, 0., 0.4, -0.35, 0.64, 0.36, 0.55, IVORY);
    if close {
        part(Bevel, 0., 0.24, -0.37, 1.36, 0.05, 1.8, TEAK);
        part(Bevel, 0., 0.5, 0.35, 1.34, 0.53, 0.27, TEAK);
        part(Bevel, 0., 0.82, 0.17, 0.45, 0.09, 0.18, NAVY);
        part(Bevel, 0., 1., 0.55, 1.32, 0.04, 0.1, IVORY);
        part(Bevel, 0., 0.62, 1.15, 0.39, 0.04, 0.77, TEAK);
        part(Bevel, 0., 0.68, 1.79, 0.25, 0.06, 0.08, NAVY);
        part(Bevel, 0., 0.6, -1.51, 1.32, 0.075, 0.48, TEAK);
        part(Bevel, 0., 0.57, -1.94, 0.53, 0.1, 0.48, 0xf55332);
    }
    if ridden {
        part(Jacket, 0., 0.84, -0.33, 0.46, 0.59, 0.32, 0xff7029);
        part(Face, 0., 1.27, -0.29, 0.29, 0.33, 0.3, SKIN);
        if close {
            part(Bevel, 0., 1.42, -0.25, 0.34, 0.13, 0.45, NAVY);
            part(Bevel, 0., 1.29, -0.14, 0.29, 0.07, 0.05, NAVY);
            for side in [-1., 1.] {
                part(Bevel, side * 0.13, 0.57, -0.13, 0.2, 0.18, 0.56, NAVY);
                part(Bevel, side * 0.13, 0.42, 0.09, 0.18, 0.3, 0.16, NAVY);
                part(Bevel, side * 0.25, 0.94, -0.26, 0.15, 0.3, 0.2, NAVY);
                part(Bevel, side * 0.22, 0.87, -0.04, 0.13, 0.14, 0.4, SKIN);
            }
        }
    }

    // Foam travels aft in water space, independent of the boat's bank and trim.
    if plane < 0.05 {
        return;
    }
    let count = if close { 6 } else { 1 };
    let phase = if close {
        (tick % 12) as f32 / 12.
    } else {
        0.33
    };
    for i in 0..count {
        let t = (i as f32 + phase) / count as f32;
        let aft = t * (1. + 5. * plane);
        for side in [-1., 1.] {
            let mut foam = Block::part(
                p,
                Pos::new(side * (0.82 + aft * 0.34), 0.025, -1.5 - aft),
                Pos::new(
                    (0.1 + 0.23 * plane) * (1. - 0.65 * t),
                    0.05,
                    if close {
                        0.39 + 0.55 * plane
                    } else {
                        1. + 3. * plane
                    },
                ),
                if t < 0.5 { 0xe4fffa } else { 0x91d4d4 },
                yaw,
                0.,
                0.,
            )
            .shaped(Bevel);
            foam.yaw -= side * 0.33;
            out.push(foam);
        }
    }
}
