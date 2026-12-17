use super::*;
use crate::model::Shape::{self, Bevel, Chassis, Glass, Roof};
use catalog::{Class::*, Model};

#[path = "drive_view/bike.rs"]
mod bike;
#[path = "drive_view/body.rs"]
mod body;
#[path = "drive_view/condition.rs"]
mod effects;

const DARK: u32 = 0x292937;
const STEEL: u32 = 0xbac6cd;
const WINDOW: u32 = 0x426781;

struct Builder<'a> {
    out: &'a mut Vec<Block>,
    car: &'a Car,
}
impl Builder<'_> {
    fn part(
        &mut self,
        shape: Shape,
        [x, y, z]: [f32; 3],
        [w, h, d]: [f32; 3],
        color: u32,
    ) -> &mut Block {
        let c = self.car;
        self.out.push(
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
        );
        self.out.last_mut().unwrap()
    }
    fn slope(&mut self, at: [f32; 3], size: [f32; 3], color: u32, pitch: f32) {
        let c = self.car;
        orient(self.part(Bevel, at, size, color), c, 0., pitch);
    }
}

pub(in crate::city) fn vehicle(out: &mut Vec<Block>, c: &Car, id: usize, near: bool) {
    assembly(out, c, id, near, [c.spin; 4]);
}

pub(super) fn condition(out: &mut Vec<Block>, g: &Game, id: usize, near: bool) {
    let mut b = Builder {
        out,
        car: &g.cars[id],
    };
    effects::draw(
        &mut b,
        catalog::model(id),
        near,
        state::package(g, id, "service/damage/").clamp(0, 100),
        state::package(g, id, "service/door/").clamp(0, 18),
        state::package(g, id, "service/brake/") != 0,
    );
}

pub(super) fn livery(out: &mut Vec<Block>, c: &Car, id: usize, style: i32) {
    let (width, offsets, ink): (_, &[f32], _) = match style {
        1 => (0.21, &[-0.18, 0.18], 0xfff1c4),
        2 => (0.42, &[0.28], 0x181532),
        _ => return,
    };
    let m = catalog::model(id);
    let mut b = Builder { out, car: c };
    for &x in offsets {
        if m.class == Bike {
            b.part(
                Bevel,
                [x * 0.32, 0.973, 0.18],
                [width * 0.32, 0.016, 0.34],
                ink,
            );
            b.part(
                Bevel,
                [x * 0.32, 0.81, -m.spec.axle - 0.126],
                [width * 0.32, 0.12, 0.022],
                ink,
            );
            continue;
        }
        let l = m.spec.length;
        let nose = m.cabin + m.glass;
        if nose < l - 0.08 {
            b.part(
                Bevel,
                [x, body::belt(m) + 0.006, (nose + l - 0.08) / 2.],
                [width, 0.014, l - 0.08 - nose],
                ink,
            );
        }
        let (center, span) = body::canopy(m);
        b.part(
            Bevel,
            [x, m.roof + 0.012, center],
            [width, 0.026, span * 0.8],
            ink,
        );
        b.part(
            Bevel,
            [x, body::belt(m) - 0.13, -l],
            [width, 0.22, 0.022],
            ink,
        );
        if m.class == Van {
            let end = body::bulkhead(m);
            b.part(
                Bevel,
                [x, m.roof + 0.006, (end - l) / 2.],
                [width, 0.014, end + l],
                ink,
            );
            b.part(
                Bevel,
                [x, (m.roof + 1.) / 2., -l],
                [width, m.roof - 1., 0.022],
                ink,
            );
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
    let m = catalog::model(id);
    let s = m.spec;
    let bike = m.class == Bike;
    let mut b = Builder { out, car: c };
    if bike {
        bike::draw(&mut b, m, id, near)
    } else {
        body::draw(&mut b, m, id, near)
    }
    for (i, phase) in phases.into_iter().enumerate() {
        let (x, z) = s.arm(i);
        if bike && i % 2 == 1 {
            continue;
        }
        let side = x.signum();
        if near && !bike {
            // Fixed arch lip, independent of suspension stroke and rack angle.
            let trim = if matches!(m.class, Sport | Super) {
                c.color
            } else {
                DARK
            };
            for slope in [-1_f32, 0., 1.] {
                let mut lip = Block::part(
                    c.pos,
                    Pos::new(
                        x + side * 0.115,
                        0.79 - 0.13 * slope.abs(),
                        z + 0.31 * slope,
                    ),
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
            Pos::new(if bike { 0.22 } else { 0.30 }, 2. * R, 2. * R),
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
            let (diameter, alloy) = match m.class {
                Van | Truck | Utility | Suv => (0.36, 0x818997),
                Sport | Rally | Super | Bike => (0.48, m.accent),
                _ => (0.41, 0xb7c2ce),
            };
            // The two axles of a motorcycle each have one through-hub.
            let d = if bike { 0. } else { 0.16 * side };
            let mut hub = Block::part(
                tire.pos,
                Pos::new(d, 0., 0.),
                Pos::new(if bike { 0.24 } else { 0.04 }, diameter, diameter),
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
                    Pos::new(if bike { 0. } else { 0.024 * side }, offset, 0.),
                    Pos::new(if bike { 0.25 } else { 0.018 }, h, d),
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
    fn fleet_geometry_is_distinct_without_paint_or_wheels() {
        let c = Car::default();
        for near in [false, true] {
            let mut shapes = std::collections::HashSet::new();
            for id in 0..72 {
                let mut out = vec![];
                vehicle(&mut out, &c, id, near);
                let tires = if catalog::model(id).class == Bike {
                    2
                } else {
                    4
                };
                assert_eq!(
                    out.iter().filter(|p| p.wheel).count(),
                    tires * if near { 2 } else { 1 }
                );
                let mut geometry = Vec::new();
                for part in out.iter().take_while(|p| !p.wheel) {
                    let p = part.pos;
                    let s = part.size;
                    assert!(s.x > 0. && s.y > 0. && s.z > 0., "{id}: {part:?}");
                    // Compare bodywork at centimetre precision, independent of draw order.
                    geometry.push([p.x, p.y, p.z, s.x, s.y, s.z].map(|v| {
                        assert!(v.is_finite());
                        (100. * v).round() as i32
                    }));
                }
                geometry.sort_unstable();
                assert!(shapes.insert(geometry), "duplicate body {id}, near={near}");
            }
        }
    }

    #[test]
    fn service_overlays_follow_fleet_handle_not_model_id() {
        let mut g = Game {
            cars: vec![Car::default(); 73],
            ..Default::default()
        };
        let mut out = vec![];
        g.changes.insert("service/door/72".into(), 9);
        g.changes.insert("service/damage/72".into(), 100);
        g.changes.insert("service/brake/72".into(), 1);
        condition(&mut out, &g, 0, true);
        assert!(out.is_empty());
        condition(&mut out, &g, 72, true);
        assert!(out.iter().any(|p| p.pos.x < -1.4));
        assert!(out.iter().any(|p| p.color == 0xff3031));
        assert!(out.iter().any(|p| p.color == 0x685951));
        out.clear();
        g.changes.insert("service/door/3".into(), 9);
        condition(&mut out, &g, 3, true);
        assert!(out.is_empty());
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
