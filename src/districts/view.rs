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
    if v.id == life::REPAIRER {
        // Leather apron and a bright moving tool over the parts tray.
        for (offset, size, paint) in [
            (Pos::new(0., 0.92, 0.19), Pos::new(0.41, 0.62, 0.05), WOOD),
            (Pos::new(0., 0.94, 0.4), Pos::new(0.49, 0.08, 0.27), DARK),
            (
                Pos::new(0.12, 1.1 + 0.07 * phase.sin(), 0.39),
                Pos::new(0.08, 0.23, 0.08),
                BRASS,
            ),
        ] {
            out.push(Block::part(v.p, offset, size, paint, v.yaw, 0., 0.));
        }
    }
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
    if r < 27. && v.seated {
        let reading = program.activity() == Study;
        let tint = if reading { LINEN } else { 0xffce83 };
        // Books stay tilted toward the reader; diners lift their mugs in turn.
        let sip = if reading {
            0.
        } else {
            0.24 * phase.sin().max(0.)
        };
        out.push(Block::part(
            v.p,
            Pos::new(0.1, 0.94 + sip, 0.46 - sip),
            if reading {
                Pos::new(0.39, 0.06, 0.27)
            } else {
                Pos::new(0.14, 0.18, 0.14)
            },
            tint,
            v.yaw,
            if reading { 0.42 } else { 0. },
            0.,
        ));
    }
    if r < 32. && program.activity() == Shift {
        let dock = program.site.kind == Works;
        out.push(Block::part(
            v.p,
            if dock {
                Pos::new(0., 1.8, 0.04)
            } else {
                Pos::new(0.34, 0.67, 0.)
            },
            if dock {
                Pos::new(0.35, 0.14, 0.4)
            } else {
                Pos::new(0.14, 0.31, 0.43)
            },
            if dock { 0xffb22f } else { 0x523935 },
            v.yaw,
            0.,
            0.,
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
    if close {
        approaches::apron(site, out);
    }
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
        // The canopy is visible before the tables or the crowd. Span only
        // above head height; even the covered lane has a clear central exit.
        match site.kind {
            Lantern => {
                put(side * 3.85, 3.17, 1.65, 7.7, 0.21, 3.15, 0x383d42);
                for j in 0..4 {
                    put(
                        side * (0.95 + j as f32 * 1.9),
                        3.,
                        1.65,
                        0.13,
                        0.25,
                        3.23,
                        paint,
                    );
                }
                put(side * 3.85, 2.92, 3.17, 7.7, 0.14, 0.1, WOOD);
            }
            Guild => {
                // Stepped stone voussoirs, pale repairs on the east bay.
                let stone = if side < 0. { 0x846053 } else { 0xbaa58b };
                put(x, 3.36, 1.36, 5.65, 0.24, 2.45, stone);
                for j in -3_i32..=3 {
                    let h = 0.17 + 0.075 * (j * j) as f32;
                    put(
                        x + j as f32 * 0.79,
                        3.24 - h * 0.5,
                        2.47,
                        0.78,
                        h,
                        0.34,
                        stone,
                    );
                }
            }
            Marble => {
                put(x, 3.04, 2.96, 5.91, 0.19, 5.8, LINEN);
                for j in 0..5 {
                    put(x - 2.4 + j as f32 * 1.2, 2.88, 2.96, 0.13, 0.14, 5.8, paint);
                }
            }
            Italy => {
                for j in 0..7 {
                    let u = x - 2.4 + j as f32 * 0.8;
                    let stripe = if j % 2 == 0 { paint } else { LINEN };
                    put(u, 2.96, 1.43, 0.8, 0.11, 2.5, stripe);
                    put(u, 2.74, 2.63, 0.79, 0.4, 0.11, stripe);
                }
            }
            Exchange => {
                put(side * 3.85, 3.3, 1.89, 7.7, 0.08, 3.58, hood);
                for j in 0..4 {
                    put(
                        side * (0.98 + j as f32 * 1.9),
                        3.17,
                        1.89,
                        0.07,
                        0.18,
                        3.65,
                        DARK,
                    );
                }
                if a == Clean {
                    let bay = (p.tick / 450) % 4;
                    put(x, 4.7 + bay as f32 * 3.6, 0.09, 4.8, 1.61, 0.08, 0xffe2a6);
                }
            }
            Works => {
                put(x, 3.12, 1.58, 5.65, 0.33, 2.9, DARK);
                for j in 0..9 {
                    put(
                        x - 2.5 + j as f32 * 0.625,
                        2.91,
                        2.99,
                        0.62,
                        0.33,
                        0.11,
                        if j % 2 == 0 { paint } else { DARK },
                    );
                }
            }
            Campus | Garden => {
                for j in 0..6 {
                    put(
                        x,
                        2.96,
                        0.38 + j as f32 * 0.44,
                        5.65,
                        0.16,
                        0.37,
                        if j % 2 == 0 { WOOD } else { LEAF },
                    );
                }
            }
            Divide => {
                for j in 0..4 {
                    put(
                        x,
                        3.33 - j as f32 * 0.14,
                        0.47 + j as f32 * 0.68,
                        5.85,
                        0.18,
                        0.73,
                        WOOD,
                    );
                }
            }
            _ => {
                put(x, 2.94, 1.45, 5.65, 0.14, 2.44, hood);
                put(x, 2.8, 2.61, 5.65, 0.2, 0.12, LINEN);
            }
        }
        let roof = match site.kind {
            Guild | Exchange => 3.26,
            Divide => 3.25,
            Lantern => 3.08,
            Works | Marble => 2.95,
            _ => 2.9,
        };
        for post in [2.18, 7.5] {
            put(post * side, roof / 2., 0.48, 0.13, roof, 0.14, hood);
        }
        put(x, roof - 0.11, 1.86, 1.1, 0.22, 0.29, lamp);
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
                if site.kind == Rise && a == Dinner {
                    // Hot cart in the counter bay, not the platform walk.
                    for u in [-1.55, 1.55] {
                        put(x + u, 0.26, 1.32, 0.51, 0.51, 0.11, DARK);
                    }
                    put(x, 1.06, 0.84, 4.24, 0.16, 0.97, BRASS);
                }
                if site.kind == Lantern {
                    if matches!(a, Lunch | Dinner) {
                        put(x, 0.77, 5.38, 5.13, 0.1, 0.84, WOOD);
                        for offset in [-1.9, 1.9] {
                            put(x + offset, 0.36, 5.38, 0.2, 0.72, 0.56, DARK);
                        }
                        for j in 0..5 {
                            let u = side * (6.8 - j as f32 * 1.05);
                            put(
                                u,
                                0.9,
                                5.35,
                                0.23,
                                0.16,
                                0.23,
                                if a == Lunch { LINEN } else { 0x4d9289 },
                            );
                        }
                    }
                    for j in 0..4 {
                        let u = x - 1.8 + j as f32 * 1.2;
                        put(u, 2.76, 2.55, 0.04, 0.28, 0.04, DARK);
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
                    if a == Dinner {
                        put(x, 0.5, 0.82, 4.69, 1., 0.85, WOOD);
                        for j in 0..6 {
                            put(
                                x - 1.8 + j as f32 * 0.72,
                                1.12,
                                0.84,
                                0.59,
                                0.24,
                                0.32,
                                0xcb8d42,
                            );
                        }
                    } else {
                        for j in 0..2 {
                            put(
                                x - 1.13 + j as f32 * 2.26,
                                1.29,
                                0.33,
                                2.23,
                                2.58,
                                0.12,
                                LEAF,
                            );
                        }
                    }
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
                if site.kind == Campus && a == Study {
                    put(x, 0.73, 0.92, 4.8, 0.14, 0.78, WOOD);
                    for u in [-1.8, 1.8] {
                        put(x + u, 0.36, 0.92, 0.12, 0.72, 0.66, DARK);
                        put(x + u, 1.04, 0.72, 0.06, 0.48, 0.06, DARK);
                        put(x + u, 1.29, 0.91, 0.51, 0.1, 0.47, GLOW);
                        put(x + u, 0.83, 1.04, 0.49, 0.06, 0.29, LINEN);
                    }
                } else if a == Games {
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
                    if a == Load {
                        for j in 0..3 {
                            put(
                                x - 1.45 + 1.45 * j as f32,
                                0.87,
                                0.92,
                                0.86,
                                0.58,
                                0.7,
                                WOOD,
                            );
                        }
                    } else if a != Games {
                        for j in 0..5 {
                            put(
                                x - 1.75 + j as f32 * 0.85,
                                0.9,
                                0.82,
                                0.32,
                                0.19,
                                0.32,
                                if j % 2 == 0 { 0xe99859 } else { LINEN },
                            );
                        }
                    }
                }
            }
            Works => {
                let mast = side * 10.;
                if side < 0. {
                    put(x, 0.52, 0.78, 4.51, 1.04, 1.02, DARK);
                    put(
                        x,
                        1.83,
                        0.78,
                        4.51,
                        1.58,
                        0.98,
                        if a == Shift { 0xecc376 } else { 0x415967 },
                    );
                    for u in [-2., 0., 2.] {
                        put(x + u, 1.99, 1.29, 0.11, 1.94, 0.09, DARK);
                    }
                }
                for j in 0..3 {
                    put(
                        x + j as f32 * 0.52,
                        0.01,
                        1.58 + j as f32 * 0.21,
                        1.23,
                        0.012,
                        0.53,
                        0x514f48,
                    );
                }
                for u in [-1.39, 1.39] {
                    put(mast + u, 0.52, 4., 0.19, 1.04, 0.21, DARK);
                }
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
                for j in 0..if a == Load {
                    3
                } else if a == Trade {
                    1
                } else {
                    0
                } {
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
