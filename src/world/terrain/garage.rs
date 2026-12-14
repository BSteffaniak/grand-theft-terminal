//! Copper Quay municipal garage. Looking north from the street: basement
//! ramp on the left, through aisle in the middle, roof ramp on the right.
//! Three coincident parking floors at the back, not three overlapping lots.
use super::layers::BODY;
use crate::{
    model::{Block, Pos},
    world::R,
};
const X: f32 = -84.;
const Z: f32 = -68.;
const RISE: f32 = 4.;
const RUN: f32 = 24.;
const END: f32 = 40.;
const SLAB: f32 = 0.32;
const EDGE: f32 = 12.;
const DIV: f32 = 4.;
const WALL: f32 = 0.34;

pub(super) fn apron(x: f32, z: f32) -> bool {
    (x - X).abs() <= EDGE + 2. && (-6.0..=END + 2.).contains(&(z - Z))
}
// Excavate through the full outer grid line (2 m terrain mesh). The
// pavement collar covers the last sloping triangle outside the wall.
pub(super) fn cut(x: f32, z: f32) -> Option<f32> {
    ((x - X).abs() <= EDGE && (0.0..=END).contains(&(z - Z))).then_some(-RISE - SLAB)
}
pub(super) struct Court {
    x: f32,
    z: f32,
}
pub(super) fn section(x: f32, z: f32) -> Option<Court> {
    cut(x, z).map(|_| Court { x: x - X, z: z - Z })
}
impl Court {
    fn ramp(&self) -> f32 {
        if self.x.abs() < DIV {
            0.
        } else {
            self.x.signum() * RISE * self.z.min(RUN) / RUN
        }
    }
    pub(super) fn floor(&self, y: f32, step: f32) -> f32 {
        if self.z < RUN {
            self.ramp()
        } else if y >= RISE - step {
            RISE
        } else if y >= -step {
            0.
        } else {
            -RISE
        }
    }
    pub(super) fn ceiling(&self, y: f32) -> Option<f32> {
        if self.z < RUN {
            return None;
        }
        let above = if y < -0.3 {
            0.
        } else if y < RISE - 0.3 {
            RISE
        } else {
            return None;
        };
        Some(above - SLAB - BODY)
    }
    pub(super) fn blocked(&self, y: f32, pad: f32) -> bool {
        let edge = WALL + pad;
        if self.x.abs() >= EDGE - edge {
            return true;
        }
        if self.z < RUN {
            return (self.x.abs() - DIV).abs() < edge || y < self.ramp() - 0.42;
        }
        // At the head of each ramp only its own level opens into the
        // deck. The ground aisle exits onto Station Row at the back.
        let level = self.floor(y, 0.3);
        (self.z < RUN + edge
            && ((level - self.ramp()).abs() > 0.1 || (self.x.abs() - DIV).abs() < edge))
            || (self.z > END - edge && (level != 0. || self.x.abs() > DIV - edge))
            || self.ceiling(y).is_some_and(|limit| y > limit + 0.0001)
    }
    pub(super) fn support(&self, y: f32, airborne: bool) -> Option<f32> {
        if self.blocked(y, R) {
            return None;
        }
        Some(self.floor(y, if airborne { 0.01 } else { 0.3 }))
    }
}

pub(super) fn emit(eye: Pos, out: &mut Vec<Block>) {
    if (eye.x - X).abs() > 235. || (eye.z - Z - 20.).abs() > 245. {
        return;
    }
    let detail = eye.dist(Pos::new(X, 0., Z + 20.)) < 88.;
    const CONCRETE: u32 = 0x928e88;
    const IRON: u32 = 0x354451;
    const PAINT: u32 = 0xffdf89;
    // Same signed rise, width and run as the contact profile.
    for side in [-1_f32, 0., 1.] {
        let dy = side * RISE;
        out.push(Block::part(
            Pos::new(X + side * 8., dy * 0.5, Z + RUN * 0.5),
            Pos::new(0., -SLAB * 0.5, 0.),
            Pos::new(8., SLAB, RUN.hypot(dy)),
            0x696b70,
            0.,
            dy.atan2(RUN),
            0.,
        ));
        for x in [DIV, EDGE - WALL * 0.5] {
            if side == 0. {
                continue;
            }
            let h = 1.2;
            out.push(Block::part(
                Pos::new(X + side * x, 1.2 + dy.max(0.) * 0.5, Z + RUN * 0.5),
                Pos::new(0., -h * 0.5, 0.),
                Pos::new(WALL, h, RUN.hypot(dy.max(0.))),
                CONCRETE,
                0.,
                dy.max(0.).atan2(RUN),
                0.,
            ));
        }
    }
    let mut part =
        |x, y, z, w, h, d, c| out.push(Block::new(Pos::new(X + x, y, Z + z), w, h, d, c));
    for s in [-1., 1.] {
        part(s * 13., -SLAB * 0.5, 20., 2., SLAB, 40., CONCRETE);
        part(0., -SLAB * 0.5, 20. + s * 21., 28., SLAB, 2., CONCRETE);
        // Full retaining wall either side of the excavation, and ramp
        // infill on the uphill side.
        for x in [DIV, EDGE - WALL * 0.5] {
            part(s * x, -2., 12., WALL, 4., 24., CONCRETE);
        }
        part(s * (EDGE - WALL * 0.5), 0.6, 32., WALL, 9.2, 16., CONCRETE);
    }
    for (level, color) in [(-1., 0x31929b), (0., 0xdd923e), (1., 0xb04e3c)] {
        let y = level * RISE;
        part(0., y - SLAB * 0.5, 32., 24., SLAB, 16., 0x77797c);
        let h = if level == 1. { 1.2 } else { RISE - SLAB };
        for bay in [-1., 0., 1.] {
            if bay != level {
                part(
                    bay * 8.,
                    y + h * 0.5,
                    RUN + WALL * 0.5,
                    8.,
                    h,
                    WALL,
                    CONCRETE,
                );
            }
            if level != 0. || bay != 0. {
                part(
                    bay * 8.,
                    y + h * 0.5,
                    END - WALL * 0.5,
                    8.,
                    h,
                    WALL,
                    CONCRETE,
                );
            }
        }
        // Open clearance portals, not a boom across the driveway.
        for sign in [-1., 1.] {
            part(level * 8. + sign * 3.83, 1.85, 0.2, 0.28, 3.7, 0.28, IRON);
        }
        part(level * 8., 3.7, 0.2, 7.95, 0.36, 0.32, color);
        if level == 1. {
            for i in 0..24 {
                let rise = (i as f32 + 0.5) / 6.;
                for x in [DIV, EDGE - WALL * 0.5] {
                    part(
                        x,
                        rise * 0.5,
                        i as f32 + 0.5,
                        WALL,
                        rise + 0.2,
                        1.,
                        CONCRETE,
                    );
                }
            }
        }
        if detail {
            for side in [-1., 1.] {
                part(side * 11.8, y + 0.85, 32., 0.14, 0.32, 15.8, color);
                for x in [4.5, 7.8, 11.1] {
                    part(side * x, y + 0.012, 36., 0.11, 0.024, 6., PAINT);
                }
                if level < 1. {
                    part(side * 6., y + 3.6, 30., 4., 0.1, 0.24, 0xffedbb);
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{Car, Game, Input, Player},
        world::{drive_height, solid, walk},
    };
    #[test]
    fn stacked_walks() {
        for side in [-1., 0., 1.] {
            let start = Pos::new(X + side * 8., 0., Z - 9.);
            let p = walk(start, 0., 41., 0);
            assert!(
                p.dist(Pos::new(start.x, 0., Z + 32.)) < 0.02 && (p.y - side * RISE).abs() < 0.01,
                "{start:?} → {p:?}"
            );
            let middle = walk(p, -side * 8., 0., 0);
            assert!((middle.x - X).abs() < 0.01 && middle.y == p.y, "{middle:?}");
            assert_eq!(drive_height(X, Z + 32., middle.y), middle.y);
            let back = walk(walk(middle, side * 8., 0., 0), 0., -41., 0);
            assert!(back.dist(start) < 0.02 && back.y == 0., "{back:?}");
            if side == 0. {
                assert!(walk(p, 0., 13., 0).z > Z + 44.9);
            } else {
                assert!(walk(middle, 0., 13., 0).z < Z + END);
            }
            assert!(solid(Pos::new(X + EDGE - 0.15, p.y + 0.62, p.z)));
        }
    }
    #[test]
    fn copper_full_retries_then_parks_and_exits_on_live_wheels() {
        for side in [-1., 0., 1.] {
            let mut g = crate::fresh(1);
            g.tick = (480 - 350) * 450;
            // Retain a real unclaimed traffic handle; isolate the three
            // approach stalls from unrelated through traffic.
            for (id, c) in g.cars.iter_mut().enumerate() {
                if id != 137 {
                    *c = Car {
                        pos: Pos::new(1000. + id as f32 * 8., 0., 0.),
                        ..Default::default()
                    };
                }
            }
            for id in 0..3 {
                let level = id as f32 - 1.;
                g.cars[id].pos = Pos::new(X + level * 8., level * RISE, Z + 32.);
            }
            // Dispatch outside both view bubbles, then follow the car
            // from the pedestrian exit once it has taken the reservation.
            let mut observer = g.players.pop().unwrap();
            observer.pos = Pos::new(X + 15., 0., Z + 32.);
            let count = |g: &Game, key: &str| g.changes.get(key).copied().unwrap_or(0);
            crate::city::tick(&mut g, &[]);
            assert_eq!(count(&g, "service/copper/retries"), 1);
            assert_eq!(count(&g, "service/copper/done"), 0);
            assert_eq!(count(&g, "service/copper/parked"), 0);
            g.cars[(side + 1.) as usize].pos = Pos::new(400., 0., 0.);
            let mut stopped = 0;
            let mut entered = false;
            for _ in 0..1500 {
                g.tick += 1;
                crate::city::tick(&mut g, &[]);
                if g.players.is_empty() && count(&g, "service/copper/gate") != 0 {
                    g.players.push(observer.clone());
                }
                let c = &g.cars[137];
                if (c.pos.x - (X + side * 8.)).abs() < 0.5 && c.pos.z > Z {
                    entered = true;
                    let h = drive_height(c.pos.x, c.pos.z, c.pos.y);
                    assert!((h - c.pos.y).abs() < 0.32, "{c:?}");
                    if c.pos.z > Z + 30. && c.speed.abs() < 0.05 {
                        assert!((c.pos.y - side * RISE).abs() < 0.08);
                        stopped += 1;
                    }
                }
                if count(&g, "service/copper/done") > 0 {
                    assert!(c.pos.z < Z - 2. && c.pos.y.abs() < 0.1);
                    break;
                }
            }
            assert!(entered && stopped >= 90, "{side}: {:?}", g.cars[137]);
            assert_eq!(count(&g, "service/copper/parked"), 1);
            assert_eq!(count(&g, "service/copper/done"), 1);
        }
    }

    #[test]
    fn garage_drive_park_and_retrieve() {
        for side in [-1., 0., 1.] {
            let pos = Pos::new(X + side * 8., 0., Z - 9.);
            let mut g = Game {
                cars: vec![Car {
                    pos,
                    ..Default::default()
                }],
                players: vec![Player {
                    pos,
                    hp: 100,
                    car: Some(0),
                    ..Default::default()
                }],
                ..Default::default()
            };
            for forward in [1., -1.] {
                for _ in 0..620 {
                    let c = &g.cars[0];
                    let reached = if forward > 0. {
                        c.pos.z > Z + 32.
                    } else {
                        c.pos.z < Z - 4.
                    };
                    if reached && c.speed.abs() < 0.05 {
                        break;
                    }
                    let input = Input {
                        forward: if reached || c.speed.abs() > 5. {
                            0.
                        } else {
                            forward
                        },
                        handbrake: reached,
                        ..Default::default()
                    };
                    crate::city::tick(&mut g, &[input]);
                    g.tick += 1;
                    let p = g.cars[0].pos;
                    assert!((p.y - drive_height(p.x, p.z, p.y)).abs() < 0.32, "{p:?}");
                }
                let c = &g.cars[0];
                if forward < 0. {
                    assert!(c.pos.z < Z && c.pos.y.abs() < 0.05, "{c:?}");
                    break;
                }
                assert!(
                    c.pos.z > Z + 31. && c.pos.z < Z + 39. && (c.pos.y - side * RISE).abs() < 0.05,
                    "{c:?}"
                );
                crate::jobs::act(&mut g, 0, 'e');
                assert_eq!(g.players[0].car, None);
                let exit = g.players[0].pos;
                assert_eq!(exit.y, side * RISE);
                g.players[0].pos = walk(exit, 0., -39., 0);
                assert!(
                    g.players[0].pos.z < Z && g.players[0].pos.y == 0.,
                    "{:?}",
                    g.players[0].pos
                );
                g.players[0].pos = walk(g.players[0].pos, 0., 39., 0);
                crate::jobs::act(&mut g, 0, 'e');
                assert_eq!(g.players[0].car, Some(0));
            }
        }
    }
}
