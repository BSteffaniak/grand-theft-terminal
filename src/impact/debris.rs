//! Pure replay of the throw: the same saved strike drives both split views.
use super::*;
use crate::model::Shape;

pub(crate) fn wreckage(g: &Game, f: &Fixture, out: &mut Vec<Block>) -> bool {
    let Some(material) = f.material() else {
        return false;
    };
    let Some(&packed) = g.changes.get(&key(f)) else {
        return false;
    };
    let strike = Strike::read(packed);
    let centre = strike.position(f.foot, g.tick);
    let age = strike.age(g.tick);
    let t = age.min(SLIDE) as f32 / SLIDE as f32;
    let lift = 0.68 * t * (1. - t);
    let yaw = f.yaw + t * 1.24;
    let iron = 0x34444a;
    let mut part = |x, y, z, w, h, d, color, turn| {
        out.push(
            Block::part(
                centre,
                Pos::new(x, y + lift, z),
                Pos::new(w, h, d),
                color,
                yaw + turn,
                0.,
                0.,
            )
            .shaped(Shape::Bevel),
        );
    };
    match material {
        Material::Glass => {
            for i in 0..9 {
                let r = (0.12 + (i % 3) as f32 * 0.11) * (0.3 + 0.7 * t);
                part(
                    r,
                    0.035,
                    0.,
                    0.16,
                    0.045,
                    0.09,
                    if i % 2 == 0 { 0xb6f7ff } else { 0x5caabb },
                    i as f32 * 2.4,
                );
            }
            part(0., 0.055, 0., 0.75, 0.08, 0.06, iron, 0.);
        }
        Material::Sign => {
            part(0., 0.06, 0., 0.085, 0.09, 0.88, iron, 0.);
            part(0., 0.115, 0.21, 0.34, 0.035, 0.38, 0x166987, 0.16);
            part(0., 0.14, 0.24, 0.22, 0.02, 0.05, 0xffefcd, 0.16);
        }
        Material::Fence | Material::Wood => {
            for i in -1..=1 {
                let n = i as f32;
                part(
                    0.,
                    0.07,
                    0.19 * n,
                    0.74,
                    0.11,
                    0.13,
                    if i == 0 { iron } else { 0xc37a44 },
                    n * 0.42,
                );
            }
        }
        Material::Bin | Material::Metal => {
            part(0., 0.095, 0., 0.63, 0.18, 0.58, iron, 0.);
            part(
                0.,
                0.195,
                0.16,
                0.61,
                0.04,
                0.12,
                if material == Material::Bin {
                    0x198677
                } else {
                    0xffbf52
                },
                0.12,
            );
        }
        Material::Pot => {
            part(0., 0.07, 0., 0.55, 0.12, 0.45, 0x604334, 0.);
            for i in 0..5 {
                part(0.3, 0.085, 0., 0.16, 0.13, 0.21, 0xb37451, i as f32 * 1.26);
            }
            part(0., 0.16, 0., 0.38, 0.09, 0.36, 0x608733, 0.);
        }
    }
    // Mark a work order in the final thirty seconds without obstructing the walk.
    if age >= REPAIR - 900 {
        for x in [-0.12, 0., 0.12] {
            out.push(Block::part(
                f.foot,
                Pos::new(x, 0.025, 0.),
                Pos::new(0.1, 0.04, 0.32),
                if x == 0. { iron } else { 0xffa218 },
                f.yaw,
                0.,
                0.,
            ));
        }
    }
    true
}
