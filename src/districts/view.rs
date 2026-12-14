//! Small-scale furniture only. Leave the centre line of each entrance and
//! the continuous through-walk between counter and tables free.
use super::*;
use life::Activity::*;

pub(super) fn actor(program: &Program, v: Visit, eye: Pos, out: &mut Vec<Block>) {
    let r = eye.dist(v.p);
    if r > 62. || (eye.y - v.p.y).abs() > 40. {
        return;
    }
    if matches!(program.site.kind, Rise | School | Workshop | Arcade) {
        let mut door = program.site.door;
        if program.site.kind == Rise && v.p.x > door.x + 40. {
            door = program.site.point(80., 0.);
        }
        if !approach(out, eye, door, v.p) {
            return;
        }
    }
    let phase = (program.tick % 30) as f32 * TAU / 30. + (v.id % 31) as f32;
    let first = out.len();
    people::person(out, v.p, v.yaw, v.id, phase, v.moving, r < 22. || v.seated);
    if v.seated {
        // Bend at hip and knee. Leave soles on the pavement, not under it.
        let (s, c) = v.yaw.sin_cos();
        for b in &mut out[first..] {
            let y = b.pos.y - v.p.y;
            let forward = match b.shape {
                Shape::Thigh => {
                    b.pitch = FRAC_PI_2;
                    b.pos.y = v.p.y + 0.53;
                    0.16
                }
                Shape::Shin | Shape::Sneaker | Shape::Sole | Shape::Knuckle if y < 0.6 => {
                    b.pitch = 0.;
                    0.38
                }
                _ => {
                    b.pos.y -= 0.42;
                    0.
                }
            };
            b.pos.x += s * forward;
            b.pos.z += c * forward;
        }
        out.push(Block::part(
            v.p,
            Pos::new(0., 0.41, 0.),
            Pos::new(0.48, 0.08, 0.5),
            0x894e35,
            v.yaw,
            0.,
            0.,
        ));
    }
    if v.performs {
        let sway = phase.sin() * 0.09;
        out.push(
            Block::part(
                v.p,
                Pos::new(-0.11, 1.06 + sway, 0.27),
                Pos::new(0.49, 0.43, 0.14),
                BRASS,
                v.yaw,
                0.,
                0.4,
            )
            .shaped(Shape::Bevel),
        );
        out.push(Block::part(
            v.p,
            Pos::new(0.34, 1.24 + sway, 0.27),
            Pos::new(0.64, 0.1, 0.08),
            WOOD,
            v.yaw,
            0.,
            0.4,
        ));
    }
    if v.sweeping {
        let sweep = 0.32 * phase.sin();
        out.push(Block::part(
            v.p,
            Pos::new(sweep * 0.5, 0.72, 0.37),
            Pos::new(0.055, 1.4, 0.055),
            WOOD,
            v.yaw,
            0.,
            sweep / 1.4,
        ));
        out.push(Block::part(
            v.p,
            Pos::new(sweep, 0.08, 0.37),
            Pos::new(0.46, 0.15, 0.12),
            BRASS,
            v.yaw,
            0.,
            0.,
        ));
    }
    if v.goods {
        out.push(Block::part(
            v.p,
            Pos::new(0.35, 0.68, 0.08),
            Pos::new(0.24, 0.36, 0.29),
            0xdfb868,
            v.yaw,
            0.,
            0.,
        ));
    }
    if !v.sheltered && env::rain_at(program.tick, v.p.x, v.p.z) && !world::inside(v.p) {
        out.push(
            Block::part(
                v.p,
                Pos::new(0., 1.99, 0.),
                Pos::new(0.96, 0.22, 0.96),
                program.site.paint,
                v.yaw,
                0.,
                0.,
            )
            .shaped(Shape::Dome),
        );
    }
}

const DARK: u32 = 0x33373d;
const LINEN: u32 = 0xe2dac2;
const BRASS: u32 = 0xc88b39;
const GLOW: u32 = 0xffcb6a;
const TILE: u32 = 0x9fa9aa;
const LEAF: u32 = 0x50724b;
const WOOD: u32 = 0x855238;

pub(super) fn street(p: &Program, eye: Pos, out: &mut Vec<Block>) {
    let site = p.site;
    let a = p.activity();
    let close = eye.dist(site.door) < 43.;
    let night = env::light(p.tick) < 0.44;
    let paint = site.paint;
    let swing = (p.tick % 900) as f32 / 450.;
    let lift = 1. - (swing - 1.).abs();
    let count = p.count();
    let lamp = if night && (count > 0 || site.kind == Works) {
        GLOW
    } else {
        DARK
    };
    let mut put = |x, y, d, w, h, b, color| {
        out.push(Block::part(
            site.point(x, d),
            Pos::new(0., y, 0.),
            Pos::new(w, h, b),
            color,
            site.yaw,
            0.,
            0.,
        ));
    };
    for side in [-1., 1.] {
        let x = 4.85 * side;
        let hood = match site.kind {
            Exchange => 0x80b2bd,
            Guild => 0x846053,
            Works | Workshop => DARK,
            _ => paint,
        };
        put(x, 2.94, 1.45, 5.65, 0.14, 2.44, hood);
        put(
            x,
            2.8,
            2.61,
            5.65,
            0.2,
            0.12,
            if site.kind == Italy { LEAF } else { LINEN },
        );
        for post in [2.18, 7.5] {
            put(post * side, 1.45, 0.48, 0.13, 2.9, 0.14, hood);
        }
        put(x, 2.77, 1.86, 1.1, 0.09, 0.29, lamp);
        if !close {
            continue;
        }
        match site.kind {
            Rise if side < 0. => {
                // Newsprint racks facing the plaza, off the bakery queue.
                put(x, 0.66, 0.28, 2.35, 1.32, 0.38, 0x325360);
                for i in 0..3 {
                    put(
                        x - 0.72 + i as f32 * 0.72,
                        1.43,
                        0.3,
                        0.65,
                        0.22,
                        0.33,
                        LINEN,
                    );
                }
            }
            Rise | Lantern | Arcade => {
                put(x, 0.49, 0.82, 4.2, 0.98, 0.94, WOOD);
                if a == Closed || a == Sweep {
                    put(x, 1.82, 1.22, 4.25, 1.67, 0.08, TILE);
                } else {
                    for i in 0..p.stock.min(12) {
                        put(
                            x - 1.63 + (i % 6) as f32 * 0.65,
                            1.11 + (i / 6) as f32 * 0.23,
                            0.89,
                            0.58,
                            0.22,
                            0.55,
                            [BRASS, LEAF, paint][i as usize % 3],
                        );
                    }
                }
                if site.kind == Lantern {
                    for j in 0..4 {
                        put(
                            x - 1.8 + j as f32 * 1.2,
                            2.38,
                            2.55,
                            0.37,
                            0.56,
                            0.37,
                            if a == Dinner { GLOW } else { paint },
                        );
                    }
                    for j in 0..3 {
                        put(
                            side * 7.4,
                            3.22 + j as f32 * 0.69,
                            1.,
                            0.68,
                            0.6,
                            0.36,
                            if j == 1 { BRASS } else { paint },
                        );
                    }
                }
            }
            Guild => {
                put(x, 3.67, 0.95, 0.29, 1.43, 0.29, DARK);
                put(x, 4.31, 1., 1.92, 0.25, 0.44, WOOD);
                let arc = if a == Bell {
                    ((p.tick % 60) as f32 * TAU / 60.).sin() * 0.31
                } else {
                    0.
                };
                put(x + arc, 3.73, 1.44, 0.74, 0.76, 0.71, BRASS);
                if matches!(a, Fair | Load | Sweep) {
                    put(x, 0.84, 0.89, 3.43, 0.14, 0.82, WOOD);
                    for j in 0..3 {
                        put(
                            side * (7.9 + j as f32 * 0.45),
                            0.32,
                            4.,
                            0.26,
                            0.64,
                            0.28,
                            0xec6c23,
                        );
                    }
                }
                if !p.collected {
                    let travel = if a == Sweep { lift * 3. } else { 0. };
                    put(
                        side * 8.35,
                        0.46,
                        1. + travel,
                        0.68,
                        0.92,
                        0.68,
                        if side < 0. { LEAF } else { DARK },
                    );
                    put(side * 8.35, 0.95, 1. + travel, 0.77, 0.1, 0.77, TILE);
                }
                if a == Fair && side < 0. {
                    put(x, 1.43, 1.14, 0.81, 1.01, 0.4, DARK);
                    put(x, 1.63, 1.38, 0.52, 0.49, 0.07, BRASS);
                }
            }
            Italy | Marble => {
                let italy = site.kind == Italy;
                if matches!(a, Lunch | Dinner) {
                    for j in 0..if italy { 1 } else { 3 } {
                        let u = if italy { x } else { x + 1.6 * (j as f32 - 1.) };
                        put(
                            u,
                            0.77,
                            5.38,
                            if italy { 5.1 } else { 1.17 },
                            0.1,
                            0.82,
                            if italy { LINEN } else { paint },
                        );
                        put(u, 0.36, 5.38, 0.2, 0.72, 0.3, WOOD);
                    }
                } else {
                    for j in 0..5 {
                        put(x, 0.46 + 0.19 * j as f32, 1., 0.6, 0.1, 0.65, WOOD);
                    }
                }
                if italy {
                    put(side * 8., 0.36, 2., 0.85, 0.72, 0.87, paint);
                    put(side * 8., 1.13, 2., 1.04, 0.83, 1., LEAF);
                } else {
                    put(side * 7.65, 1.47, 2., 0.41, 2.93, 0.41, LINEN);
                    put(side * 7.65, 2.7, 2., 0.71, 0.19, 0.71, LINEN);
                }
            }
            Exchange => {
                for i in 0..4 {
                    put(
                        x - 1.8 + i as f32 * 1.18,
                        1.69,
                        0.21,
                        1.1,
                        2.02,
                        0.07,
                        if i < count { lamp } else { 0x396073 },
                    );
                }
                if a == Clean {
                    put(x, 0.47, 1., 1.22, 0.91, 0.7, BRASS);
                }
            }
            Campus | School | Garden => {
                if a == Games {
                    for u in [-0.95, 0.95] {
                        put(side * 8., 0.81, 4.53 + u, 0.12, 1.62, 0.12, LINEN);
                    }
                    put(side * 8., 1.62, 4.53, 0.12, 0.12, 2.02, LINEN);
                    if side > 0. && !p.raining() {
                        put(11. * lift - 5.5, 0.2, 5.48, 0.33, 0.33, 0.33, BRASS);
                    }
                } else {
                    for j in 0..5 {
                        put(
                            x - 1.75 + j as f32 * 0.85,
                            0.42,
                            0.82,
                            0.1,
                            0.84,
                            0.68,
                            if site.kind == Garden { LEAF } else { TILE },
                        );
                    }
                }
                if site.kind == Garden {
                    put(x, 0.29, 0.92, 4.67, 0.58, 0.75, LEAF);
                }
            }
            Works => {
                let mast = side * 10.;
                put(mast, 5.65, 2., 0.65, 11.3, 0.74, paint);
                put(mast + side * 2.3, 11., 2., 7.73, 0.55, 0.61, paint);
                put(mast, 9., 2.5, 1.36, 0.58, 0.4, lamp);
                let hook = 2.1 + 6. * lift;
                put(
                    mast + side * 4.,
                    (hook + 11.) / 2.,
                    2.,
                    0.09,
                    11. - hook,
                    0.1,
                    DARK,
                );
                put(mast + side * 4., hook, 2., 2.2, 1.3, 1.4, 0xa94d35);
                put(mast, 1., 4., 3., 0.18, 0.23, BRASS);
            }
            Workshop => {
                if p.stage < 3 {
                    put(x, 0.72, 0.98, 4.8, 1.44, 0.13, BRASS);
                }
                if matches!(p.stage, 1 | 2) {
                    for i in 0..4 {
                        put(x - 2.1 + i as f32 * 1.4, 3.4, 1., 0.13, 6.8, 0.18, TILE);
                    }
                    for i in 1..=p.stage + 1 {
                        put(x, 2. * i as f32, 1., 5., 0.17, 1.25, WOOD);
                    }
                } else if p.stage == 3 {
                    put(x, 1., 0.92, 3.2, 2., 0.14, paint);
                }
            }
            Divide => {
                for j in 0..3 {
                    put(
                        x,
                        0.26 + j as f32 * 0.52,
                        0.8,
                        2.23 - j as f32 * 0.55,
                        0.51,
                        0.79,
                        WOOD,
                    );
                }
            }
        }
    }
    if close {
        drains(p, out);
    }
}

fn drains(p: &Program, out: &mut Vec<Block>) {
    // Sample the actual grade along both sides of the apron. Wet stone is
    // continuous; only troughs hold water after the front has moved on.
    let site = p.site;
    for i in -8..=8 {
        let x = i as f32;
        let q = site.point(x, 5.94);
        let wet = env::wet(p.tick, q.x, q.z);
        if wet <= 0. {
            continue;
        }
        let l = site.point(x - 1., 5.94);
        let r = site.point(x + 1., 5.94);
        let low = q.y <= l.y && q.y <= r.y;
        let flow = (l.y - r.y).signum();
        let u = if low {
            0.
        } else {
            flow * ((p.tick % 30) as f32 / 30. - 0.5)
        };
        let at = site.point(x + u, 5.94);
        out.push(Block::part(
            at,
            Pos::new(0., 0.019, 0.),
            Pos::new(
                if low { 0.84 } else { 0.3 },
                0.012,
                wet * if low { 0.35 } else { 0.09 },
            ),
            if low { 0x577588 } else { 0x88a6af },
            site.yaw,
            0.,
            0.,
        ));
    }
}
