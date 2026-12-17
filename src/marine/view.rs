use super::*;
use crate::model::Shape::*;
const FOAM: u32 = 0xd4fbf5;
const INK: u32 = 0x142741;
const GOLD: u32 = 0xffaf29;
const RED: u32 = 0xf54b32;

pub(super) fn draw(g: &Game, i: usize, out: &mut Vec<Block>) {
    let eye = g.players[i].pos;
    if eye.x < 4800. && eye.z > -7900. {
        return;
    }
    for bay in BAYS {
        if eye.dist(bay.buoy()) < 320. {
            let marker = bay.buoy();
            out.push(Block::new(marker, 1.2, 0.8, 1.2, RED).shaped(Drum));
            out.push(Block::new(Pos { y: 1., ..marker }, 0.24, 1.7, 0.24, FOAM));
            out.push(Block::new(Pos { y: 2., ..marker }, 0.4, 0.4, 0.4, GOLD));
            if eye.dist(marker) < 90. {
                wreck(bay, out);
            }
            for j in -8..=8 {
                let x = j as f32;
                let mut p = bay.point(x, 85. - x.abs() * 0.4);
                p.y = 0.12 + 0.09 * (g.tick as f32 * 0.2 + x).sin();
                let mut b = Block::new(p, 1.2, 0.28, 0.8, FOAM).shaped(Bevel);
                b.yaw = bay.yaw;
                out.push(b);
            }
        }
    }
    for boat in Boat::all() {
        let dock = boat.dock();
        if dock.dist(eye) < 180. {
            let y = world::height(dock.x, dock.z);
            out.push(Block::new(Pos { y: y + 1.2, ..dock }, 0.2, 2.4, 0.2, INK));
            out.push(
                Block::new(
                    Pos { y: y + 2.4, ..dock },
                    0.7,
                    0.6,
                    0.7,
                    if boat.sail() { FOAM } else { GOLD },
                )
                .shaped(Bevel),
            );
        }
        if boat.stored(g) {
            continue;
        }
        let (p, yaw) = boat.pose(g);
        if eye.dist(p) > 220. {
            continue;
        }
        let sail = boat.sail();
        let aboard = boat.owner(g).is_some();
        let pitch = if p.y > 0. { 0.18 } else { 0. };
        let mut part = |shape, x, y, z, w, h, d, color| {
            out.push(
                Block::part(
                    p,
                    Pos::new(x, y, z),
                    Pos::new(w, h, d),
                    color,
                    yaw,
                    pitch,
                    0.,
                )
                .shaped(shape),
            )
        };
        if sail {
            part(Chassis, 0., 0., 0., 2.2, 0.92, 5.6, 0x166483);
            part(Roof, 0., 0.47, 0., 2.1, 0.14, 5.2, 0xbe7642);
            part(Column, 0., 3.85, 0.84, 0.12, 7., 0.12, INK);
            for n in 0..12 {
                let length = 2.9 - n as f32 * 0.23;
                part(
                    Bevel,
                    0.22 * length,
                    1.58 + n as f32 * 0.49,
                    0.84 - length * 0.5,
                    0.12,
                    0.51,
                    length,
                    if n == 3 || n == 4 { RED } else { FOAM },
                );
            }
        } else {
            part(Chassis, 0., 0.06, 0., 1.18, 0.46, 2.9, GOLD);
            part(Bevel, 0., 0.38, -0.44, 0.56, 0.36, 1.5, INK);
            part(Roof, 0., 0.47, 0.66, 0.9, 0.54, 1., RED);
            part(Bevel, 0., 0.77, 0.35, 0.85, 0.09, 0.1, INK);
        }
        if aboard {
            part(Jacket, 0., 0.86, -0.34, 0.48, 0.65, 0.32, RED);
            part(Face, 0., 1.34, -0.32, 0.32, 0.34, 0.34, 0xbd7547);
            for s in [-1., 1.] {
                part(Sleeve, s * 0.24, 0.91, -0.04, 0.15, 0.17, 0.62, INK);
            }
        }
        if boat.speed(g) > 2. && p.y <= 0. {
            for n in 2..10 {
                let t = n as f32 + (g.tick % 10) as f32 / 10.;
                for s in [-1., 1.] {
                    part(Bevel, s * t * 0.4, 0.04, -t, 0.44, 0.12, 0.94, FOAM);
                }
            }
        }
    }
    for (j, p) in g.players.iter().enumerate() {
        if eye.dist(p.pos) > 95. || !mounted(g, j) || Boat::rider(g, j).is_some() {
            continue;
        }
        let stroke = (g.tick as f32 * 0.29).sin();
        let mut limb = |shape, x, y, z, w, h, d, color| {
            out.push(
                Block::part(
                    p.pos,
                    Pos::new(x, y, z),
                    Pos::new(w, h, d),
                    color,
                    p.yaw,
                    0.,
                    0.,
                )
                .shaped(shape),
            )
        };
        limb(Jacket, 0., 1.04, 0., 0.48, 0.32, 0.8, RED);
        limb(Face, 0., 1.28, 0.45, 0.31, 0.34, 0.33, 0xbd7547);
        limb(Glass, 0., 1.31, 0.61, 0.34, 0.14, 0.06, 0x138db1);
        for s in [-1., 1.] {
            limb(
                Sleeve,
                0.34 * s,
                1.07 + stroke * s * 0.17,
                0.27 + stroke * s * 0.44,
                0.16,
                0.16,
                0.68,
                INK,
            );
            limb(
                Trousers,
                0.13 * s,
                0.94 - stroke * s * 0.11,
                -0.74,
                0.2,
                0.2,
                0.86,
                INK,
            );
        }
    }
}

fn wreck(b: Bay, out: &mut Vec<Block>) {
    let cache = b.cache();
    let mut part = |x, y, z, w, h, d, color| {
        out.push(
            Block::part(
                cache,
                Pos::new(x, y, z),
                Pos::new(w, h, d),
                color,
                b.yaw,
                0.04,
                -0.19,
            )
            .shaped(Bevel),
        )
    };
    for s in [-1., 1.] {
        part(s * 2., 0., 0., 0.35, 1.5, 12., 0x84442c);
        for j in -3..=3 {
            part(s * 1.7, 0.78, j as f32 * 1.55, 0.22, 2.5, 0.3, 0x583325);
        }
    }
    part(0., 0.45, -4., 3.5, 2., 3., 0x626b62);
    part(0., 2.4, 3., 0.23, 6., 0.23, 0x73482d);
    part(0., 0., 0., 1., 0.73, 0.66, GOLD);
    part(0., 0.31, 0., 1.04, 0.15, 0.7, INK);
}
