use super::*;

pub(in crate::city) fn vehicle(out: &mut Vec<Block>, c: &Car, id: usize, near: bool) {
    assembly(out, c, id, near, [c.spin; 4]);
}

// Carry the racing bands over the roof and down the tail, so both
// overhead and trailing cameras see the finish at either detail level.
pub(super) fn livery(out: &mut Vec<Block>, c: &Car, id: usize, style: i32) {
    let (width, offsets, ink): (_, &[f32], _) = match style {
        1 => (0.21, &[-0.18, 0.18], 0xfff1c4),
        2 => (0.42, &[0.28], 0x181532),
        _ => return,
    };
    let length = spec(id).length;
    let (roof, center, span) = match id % 3 {
        1 => (2.18, 0.42, 2.61),
        2 => (1.34, -0.15, 2.88),
        _ => (1.54, -0.15, 2.61),
    };
    for &x in offsets {
        let mut band = |y, z, h, d| {
            out.push(Block::part(
                c.pos,
                Pos::new(x, y, z),
                Pos::new(width, h, d),
                ink,
                c.yaw,
                c.pitch,
                c.roll,
            ))
        };
        band(roof + 0.059, center - 0.045 * span, 0.012, span * 0.60);
        let nose = center + span * 0.5;
        band(1.004, (nose + length) / 2., 0.014, length - nose);
        band(0.885, -length, 0.21, 0.018);
        if id % 3 == 1 {
            band(2.225, -1.25, 0.014, 2.38);
            band(1.58, -2.445, 1.23, 0.014);
        }
    }
}

/// Wheel phases in radians, FL FR RL RR. Positive travel takes the top forward.
pub(in crate::city) fn assembly(
    out: &mut Vec<Block>,
    c: &Car,
    id: usize,
    near: bool,
    phases: [f32; 4],
) {
    let s = spec(id);
    let van = id % 3 == 1;
    let roof = if van {
        2.18
    } else if id % 3 == 2 {
        1.34
    } else {
        1.54
    };
    use crate::model::Shape::{Bevel, Chassis, Glass, Roof};
    let mut part = |shape, x, y, z, w, h, d, color| {
        out.push(
            Block::part(
                c.pos,
                Pos::new(x, y, z),
                Pos::new(w, h, d),
                color,
                c.yaw,
                c.pitch,
                c.roll,
            )
            .shaped(shape),
        )
    };
    let coupe = id % 3 == 2;
    let glass_length = if coupe { 2.88 } else { 2.61 };
    let center = if van { 0.42 } else { -0.15 };
    // Leave actual openings below the beltline rather than painting circles
    // over the side panels. The recessed spine joins the nose and tail.
    let gap = R + 0.09;
    let end = s.length - s.axle - gap;
    part(Chassis, 0., 0.885, 0., 1.89, 0.23, s.length * 2., c.color);
    part(
        Bevel,
        0.,
        0.565,
        0.,
        0.94,
        0.5,
        2. * s.length - 0.4,
        0x252934,
    );
    part(
        Bevel,
        0.,
        0.545,
        0.,
        1.84,
        0.5,
        2. * (s.axle - gap),
        c.color,
    );
    for sign in [-1., 1.] {
        part(
            Bevel,
            0.,
            0.60,
            sign * (s.length - end / 2.),
            1.83,
            0.415,
            end,
            c.color,
        );
    }
    part(
        Glass,
        0.,
        (roof + 0.94) / 2.,
        center,
        1.76,
        roof - 0.94,
        glass_length,
        0x49718a,
    );
    part(
        Roof,
        0.,
        roof,
        center - 0.045 * glass_length,
        1.48,
        0.115,
        glass_length * 0.61,
        c.color,
    );
    if van {
        part(Bevel, 0., 1.54, -1.25, 1.84, 1.36, 2.38, c.color);
        if near {
            // Split cargo doors and high vertical lamps.
            part(Bevel, 0., 1.59, -2.44, 0.036, 1.22, 0.035, 0x303544);
            for side in [-1., 1.] {
                part(Bevel, side * 0.69, 1.31, -2.44, 0.11, 0.56, 0.05, 0xc52d22);
            }
        }
    } else if coupe {
        // Keep the ducktail in the distant silhouette too.
        part(
            Roof,
            0.,
            1.025,
            -s.length + 0.22,
            1.63,
            0.09,
            0.24,
            0x292737,
        );
    } else {
        // Upright hatch behind the compact's short cabin.
        part(Bevel, 0., 1.19, -1.36, 1.53, 0.49, 0.60, c.color);
        part(Glass, 0., 1.25, -1.66, 1.32, 0.30, 0.07, 0x385469);
    }
    if near {
        part(Bevel, 0., 0.68, s.length, 0.85, 0.17, 0.045, 0x182231);
        part(Bevel, 0., 0.72, -s.length, 0.36, 0.13, 0.045, 0xeedab4);
        for side in [-1., 1.] {
            part(
                Bevel,
                side * 0.59,
                0.79,
                s.length - 0.01,
                0.45,
                0.12,
                0.08,
                0xfff1b2,
            );
            part(
                Bevel,
                side * 0.59,
                0.78,
                -s.length + 0.01,
                0.49,
                0.135,
                0.08,
                if c.speed < 0. { 0xffeece } else { 0xff3727 },
            );
            part(
                Bevel,
                0.,
                0.48,
                side * (s.length - 0.16),
                1.8,
                0.22,
                0.32,
                0x343744,
            );
            part(
                Bevel,
                side * 0.94,
                1.05,
                center + 0.73,
                0.245,
                0.115,
                0.18,
                c.color,
            );
            part(
                Bevel,
                side * 0.81,
                (roof + 0.94) / 2.,
                center - 0.2,
                0.15,
                roof - 0.94,
                0.105,
                0x23303e,
            );
            part(
                Bevel,
                side * 0.914,
                0.38,
                0.,
                0.06,
                0.075,
                2. * (s.axle - gap),
                0x293445,
            );
        }
    }
    for (i, phase) in phases.into_iter().enumerate() {
        let (x, z) = s.arm(i);
        let side = x.signum();
        if near {
            // Fixed arch lip, independent of suspension stroke and rack angle.
            let trim = if coupe { c.color } else { 0x343744 };
            for slope in [-1_f32, 0., 1.] {
                let mut lip = Block::part(
                    c.pos,
                    Pos::new(side * 0.925, 0.79 - 0.13 * slope.abs(), z + 0.31 * slope),
                    Pos::new(0.085, 0.078, if slope == 0. { 0.41 } else { 0.38 }),
                    trim,
                    c.yaw,
                    c.pitch,
                    c.roll,
                )
                .shaped(Bevel);
                orient(&mut lip, c, 0., -slope * 0.84);
                out.push(lip);
            }
        }
        let mut tire = Block::part(
            c.pos,
            Pos::new(x, R + c.suspension[i], z),
            Pos::new(0.30, 2. * R, 2. * R),
            0x191922,
            c.yaw,
            c.pitch,
            c.roll,
        );
        let (sn, cs) = s.steering(i, c.steer);
        orient(&mut tire, c, sn.atan2(cs), -phase);
        tire.wheel = true;
        out.push(tire);
        if near {
            let (diameter, alloy) = match id % 3 {
                1 => (0.36, 0x818997),
                2 => (0.48, 0xd4b171),
                _ => (0.41, 0xb7c2ce),
            };
            let mut hub = Block::part(
                tire.pos,
                Pos::new(0.16 * side, 0., 0.),
                Pos::new(0.04, diameter, diameter),
                alloy,
                tire.yaw,
                tire.pitch,
                tire.roll,
            );
            hub.wheel = true;
            out.push(hub);
            // Unequal spokes make direction readable, even at low speeds.
            for (offset, h, d) in [
                (0.08 * diameter, 0.72 * diameter, 0.07),
                (0., 0.055, 0.61 * diameter),
            ] {
                out.push(Block::part(
                    hub.pos,
                    Pos::new(0.024 * side, offset, 0.),
                    Pos::new(0.018, h, d),
                    0x343444,
                    tire.yaw,
                    tire.pitch,
                    tire.roll,
                ));
            }
        }
    }
}

// Compose body × steering × local pitch. Recover the Block angles from the
// basis, not by adding world angles. At quarter turns forward may be vertical;
// choose zero roll there and recover the remaining heading from the axle.
fn orient(block: &mut Block, c: &Car, steer: f32, pitch: f32) {
    let rotate = |p: Pos| p.rotated(steer, pitch, 0.).rotated(c.yaw, c.pitch, c.roll);
    let forward = rotate(Pos::new(0., 0., 1.));
    let axle = rotate(Pos::new(1., 0., 0.));
    let horizontal = forward.x.hypot(forward.z);
    block.pitch = forward.y.atan2(horizontal);
    if horizontal < 1e-5 {
        block.yaw = (-axle.z).atan2(axle.x);
        block.roll = 0.;
    } else {
        block.yaw = forward.x.atan2(forward.z);
        block.roll = axle.y.atan2(rotate(Pos::new(0., 1., 0.)).y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    fn close(a: Pos, b: Pos) {
        assert!(
            a.dist(b) < 0.0001 && (a.y - b.y).abs() < 0.0001,
            "{a:?} vs {b:?}"
        );
    }

    #[test]
    fn independent_wheels_on_a_banked_turn_and_at_vertical_forward() {
        let phases = [FRAC_PI_2, -FRAC_PI_2, 0.37, -2.1];
        for (pitch, roll) in [(0.21, -0.13), (0., 0.)] {
            let c = Car {
                pos: Pos::new(-2., 4., 7.),
                yaw: 1.1,
                steer: 0.42,
                pitch,
                roll,
                suspension: [0.05, -0.04, 0.01, -0.1],
                ..Default::default()
            };
            let body = |p: Pos| p.rotated(c.yaw, pitch, roll);
            for near in [false, true] {
                let mut out = vec![];
                assembly(&mut out, &c, 2, near, phases);
                let mut wheels = out.iter().filter(|b| b.wheel);
                for (i, phase) in phases.into_iter().enumerate() {
                    let tire = wheels.next().unwrap();
                    let (x, z) = spec(2).arm(i);
                    let offset = body(Pos::new(x, R + c.suspension[i], z));
                    close(
                        tire.pos,
                        Pos::new(c.pos.x + offset.x, c.pos.y + offset.y, c.pos.z + offset.z),
                    );
                    let (sn, cs) = spec(2).steering(i, c.steer);
                    let axle = body(Pos::new(cs, 0., -sn));
                    let (sin, cos) = phase.sin_cos();
                    let top = body(Pos::new(sn * sin, cos, cs * sin));
                    close(
                        Pos::new(1., 0., 0.).rotated(tire.yaw, tire.pitch, tire.roll),
                        axle,
                    );
                    close(
                        Pos::new(0., 1., 0.).rotated(tire.yaw, tire.pitch, tire.roll),
                        top,
                    );
                    if near {
                        let hub = wheels.next().unwrap();
                        let d = 0.16 * x.signum();
                        close(
                            hub.pos,
                            Pos::new(
                                tire.pos.x + d * axle.x,
                                tire.pos.y + d * axle.y,
                                tire.pos.z + d * axle.z,
                            ),
                        );
                        close(
                            Pos::new(0., 1., 0.).rotated(hub.yaw, hub.pitch, hub.roll),
                            top,
                        );
                    }
                }
                assert!(wheels.next().is_none());
            }
        }
    }

    #[test]
    fn shared_spin_follows_the_same_convention_for_each_class() {
        let c = Car {
            spin: FRAC_PI_2,
            ..Default::default()
        };
        for id in 0..3 {
            let mut out = vec![];
            vehicle(&mut out, &c, id, true);
            assert_eq!(out.iter().filter(|b| b.wheel).count(), 8);
            for b in out.iter().filter(|b| b.wheel) {
                close(
                    Pos::new(0., 1., 0.).rotated(b.yaw, b.pitch, b.roll),
                    Pos::new(0., 0., 1.),
                );
            }
        }
    }
}
