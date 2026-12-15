//! Street silhouettes survive the furniture cut at 43 m. All moving parts
//! read the same program as the visitors; no additional service windows.
use super::*;

pub(super) fn draw(p: &Program, lamp: u32, close: bool, out: &mut Vec<Block>) {
    let site = p.site;
    let paint = site.paint;
    let a = p.activity();
    for side in [-1., 1.] {
        let x = 4.85 * side;
        // One level frame per bay. Only its posts and the crane start at
        // terrain height: re-sampling each joist makes gaps on a grade.
        let mut base = site.point(x, 0.48);
        if matches!(site.kind, Exchange | Lantern) {
            base.y = site.door.y;
        }
        let mut put = |u: f32, y, d: f32, w, h, b, color| {
            out.push(Block::part(
                base,
                Pos::new(u - x, y, 0.48 - d),
                Pos::new(w, h, b),
                color,
                site.yaw,
                0.,
                0.,
            ));
        };
        let hood = match site.kind {
            Exchange => 0x80b2bd,
            Guild => 0x846053,
            Works | Workshop => DARK,
            _ => paint,
        };
        // The canopy is visible before the tables or the crowd. Span only
        // above head height; even the covered lane has a clear central exit.
        match site.kind {
            Rise => {
                // Railway valance and a single street-facing station clock.
                put(x, 2.98, 1.55, 5.76, 0.2, 2.86, DARK);
                for j in -3..=3 {
                    put(x + j as f32 * 0.8, 2.76, 2.89, 0.74, 0.28, 0.17, LINEN);
                }
                if side < 0. {
                    put(x, 3.87, 2.8, 1.74, 1.74, 0.32, DARK);
                    put(x, 3.87, 2.98, 1.53, 1.53, 0.07, 0xffefb6);
                }
            }
            Lantern => {
                // Dinner drops the paper shades. At wholesale the lamps
                // are furled above the bales; closed stalls stay dark.
                let drop = if a == Dinner { 0.31 } else { 0. };
                for j in 0..4 {
                    let u = x - 1.8 + j as f32 * 1.2;
                    put(u, 3.07 - drop * 0.5, 2.55, 0.04, 0.12 + drop, 0.04, DARK);
                    put(
                        u,
                        if a == Dinner { 2.49 } else { 2.93 },
                        2.55,
                        0.37,
                        if a == Dinner { 0.44 } else { 0.18 },
                        0.37,
                        if a == Dinner { GLOW } else { paint },
                    );
                }
                for j in 0..3 {
                    put(
                        side * 7.4,
                        3.55 + j as f32 * 0.59,
                        1.,
                        0.68,
                        0.6,
                        0.36,
                        if j == 1 { BRASS } else { paint },
                    );
                }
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
                put(x, 3.67, 0.95, 0.29, 1.43, 0.29, DARK);
                put(x, 4.31, 1.2, 1.92, 0.25, 0.77, WOOD);
                put(x, 4.14, 1.44, 1.24, 0.18, 0.2, DARK);
                let arc = if a == Bell {
                    ((p.tick % 60) as f32 * TAU / 60.).sin() * 0.31
                } else {
                    0.
                };
                put(x + arc, 3.73, 1.44, 0.74, 0.76, 0.71, BRASS);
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
                // Retract the striped awning to its wall roller at dawn.
                let reach = if a == Dinner { 2.5 } else { 0.63 };
                for j in 0..7 {
                    let u = x - 2.4 + j as f32 * 0.8;
                    let stripe = if j % 2 == 0 { paint } else { LINEN };
                    put(u, 2.96, 0.18 + reach * 0.5, 0.8, 0.13, reach, stripe);
                    put(u, 2.74, 0.13 + reach, 0.79, 0.4, 0.11, stripe);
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
                if a == Shift {
                    // Open mail slots below the glass lip at both changeovers.
                    for j in -2..=2 {
                        put(x + j as f32, 2.98, 3.54, 0.87, 0.56, 0.14, DARK);
                        put(x + j as f32, 3.05, 3.63, 0.67, 0.14, 0.06, LINEN);
                    }
                }
                if a == Clean {
                    let bay = (p.tick / 450) % 4;
                    put(x, 4.7 + bay as f32 * 3.6, 0.09, 4.8, 1.61, 0.08, 0xffe2a6);
                }
            }
            Works => {
                let mast = side * 10.;
                let lift = 1. - ((p.tick % 900) as f32 / 450. - 1.).abs();
                let foot = site.point(mast, 2.).y - base.y;
                put(
                    mast,
                    (11.3 + foot) * 0.5,
                    2.,
                    0.65,
                    11.3 - foot,
                    0.74,
                    paint,
                );
                if a == Shift {
                    put(mast, 11.64, 2., 0.76, 0.68, 0.77, 0xffbd27);
                }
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
            Campus => {
                // Raised library lights, clerestories facing the spine.
                put(x, 2.96, 1.55, 5.76, 0.17, 2.84, DARK);
                for j in -1..=1 {
                    let u = x + j as f32 * 1.84;
                    put(
                        u,
                        3.33,
                        1.59,
                        1.59,
                        0.59,
                        2.34,
                        if a == Study { 0xffe2a6 } else { 0x517a86 },
                    );
                    put(u, 3.68, 1.59, 1.77, 0.14, 2.62, TILE);
                }
            }
            School | Garden => {
                for u in [2.18, 7.5] {
                    put(side * u, 2.85, 1.51, 0.15, 0.15, 2.6, WOOD);
                }
                if a == Pickup {
                    // Paired amber crossing paddles deploy from the outer
                    // eave, not on a curb or in the queue.
                    put(side * 7.5, 2.78, 2.77, 1.79, 0.14, 0.14, DARK);
                    put(side * 8.24, 2.78, 2.84, 0.78, 0.78, 0.19, 0xffbd27);
                }
                if site.kind == School {
                    put(x, 3.06, 1.48, 5.65, 0.33, 2.67, paint);
                    put(x, 3.4, 1.48, 3.33, 0.38, 2.32, LINEN);
                } else {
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
            Workshop | Arcade => {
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
            let foot = site.point(post * side, 0.48).y - base.y;
            put(
                post * side,
                (roof + foot) * 0.5,
                0.48,
                0.13,
                roof - foot,
                0.14,
                hood,
            );
        }
        let (depth, top) = match site.kind {
            Italy => (0.48, 2.91),
            Divide => (1.83, 2.98),
            _ => (1.86, roof),
        };
        put(x, top - 0.11, depth, 1.1, 0.22, 0.29, lamp);
        if site.kind == Rise && side < 0. {
            let m = p.time.minute as f32;
            for (period, len, depth) in [(720., 0.44, 3.04), (60., 0.67, 3.09)] {
                let angle = (m % period) * TAU / period;
                let mut pivot = site.point(x, depth);
                pivot.y = base.y + 3.87;
                out.push(Block::part(
                    pivot,
                    Pos::new(0., len * 0.5, 0.),
                    Pos::new(0.09, len, 0.05),
                    DARK,
                    site.yaw,
                    0.,
                    -angle,
                ));
            }
        }
        if site.kind == Campus && close && !matches!(a, Study | Games | Practice) {
            cycle_rack(site, side, a == Class, out);
        }
    }
}

// Behind the rain queue, parallel to the facade, inside the old rack bay.
fn cycle_rack(site: Site, side: f32, occupied: bool, out: &mut Vec<Block>) {
    for offset in [-1.14, 1.14] {
        let x = side * 4.85 + offset;
        let at = site.point(x, 0.74);
        let mut bar = |dx, y, d, w, h, b, tint| {
            out.push(Block::part(
                at,
                Pos::new(dx, y, d),
                Pos::new(w, h, b),
                tint,
                site.yaw,
                0.,
                0.,
            ));
        };
        for u in [-0.42, 0.42] {
            bar(u, 0.37, 0., 0.08, 0.74, 0.09, TILE);
        }
        bar(0., 0.74, 0., 0.92, 0.08, 0.09, TILE);
        if !occupied {
            continue;
        }
        bar(0., 0.59, -0.15, 1.13, 0.09, 0.11, site.paint);
        bar(-0.54, 0.61, -0.15, 0.09, 0.56, 0.1, site.paint);
        bar(-0.54, 0.91, -0.15, 0.35, 0.1, 0.15, DARK);
        bar(0.54, 0.68, -0.15, 0.09, 0.7, 0.1, site.paint);
        bar(0.54, 1.05, -0.15, 0.12, 0.09, 0.56, DARK);
        for u in [-0.54, 0.54] {
            let mut wheel = Block::part(
                site.point(x + u, 0.89),
                Pos::new(0., 0.33, 0.),
                Pos::new(0.09, 0.66, 0.66),
                DARK,
                site.yaw + FRAC_PI_2,
                0.,
                0.,
            );
            wheel.wheel = true;
            out.push(wheel);
        }
    }
}
