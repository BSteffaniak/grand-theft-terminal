use super::*;

// A dwell is not a boarding opportunity when the vehicle is full.
// Use the same dispatch and transfer-inclusive load for map and street.
pub(super) fn dwell_load(g: &Game, r: &Route, k: usize) -> Option<usize> {
    let (id, _) = r.doors(k, g.tick)?;
    (!closed(g, r.stops[k].p)).then(|| load(g, id))
}

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let eye = g.players[seat].pos;
    let aboard = g.changes.get(&key(seat)).copied();
    for r in ROUTES.iter() {
        for (k, s) in r.stops.iter().enumerate() {
            if eye.dist(s.p) > 115. {
                continue;
            }
            let mut part = |x, y, z, w, h, d, color| {
                out.push(Block::part(
                    s.p,
                    Pos::new(x, y, z),
                    Pos::new(w, h, d),
                    color,
                    s.yaw,
                    0.,
                    0.,
                ))
            };
            part(0., 0.01, -0.8, 2.65, 0.04, 6., 0xbdb6a1);
            part(-1.1, 0.04, -0.8, 0.25, 0.03, 6., 0xffce67);
            for z in [-3.3, 1.7] {
                part(1.12, 1.3, z, 0.1, 2.6, 0.1, 0x263747);
            }
            part(0.1, 2.65, -0.8, 2.6, 0.18, 5.4, r.color);
            part(0.9, 0.48, -1.9, 0.48, 0.12, 2.4, 0xb48652);
            part(0.9, 0.23, -1.9, 0.28, 0.46, 1.9, 0x455258);
            part(0., 2.53, -0.8, 0.3, 0.06, 2.4, 0xffedc6);
            part(-0.8, 1.4, 1.8, 0.09, 2.8, 0.09, 0x34414a);
            part(-0.8, 2.95, 1.8, 0.12, 0.9, 1.24, r.color);
            let cut = closed(g, s.p);
            let light = if cut {
                CLOSED
            } else {
                match dwell_load(g, r, k) {
                    Some(n) if n >= CAPACITY => 0xff5946,
                    Some(_) => 0x7affbe,
                    None => 0xffbc4f,
                }
            };
            part(-0.8, 2.35, 1.8, 0.15, 0.12, 1.24, light);
            // Cantilever fascia, rear windbreak and illuminated route strip.
            part(-1.18, 2.58, -0.8, 0.1, 0.12, 5.4, 0x243239);
            part(1.15, 1.36, -0.8, 0.06, 1.92, 5., 0x476777);
            if eye.dist(s.p) < 42. {
                part(1.06, 0.86, -1.9, 0.08, 0.48, 2.4, 0xbc8552);
                part(1.04, 1.52, 0.65, 0.1, 1.28, 1.2, 0xffedc6);
                part(0.97, 1.52, 0.96, 0.05, 1., 0.09, r.color);
                for j in 0..4 {
                    let y = 1.1 + j as f32 * 0.27;
                    part(0.93, y, 0.96, 0.05, 0.13, 0.13, 0x243239);
                    part(0.96, y, 0.53, 0.05, 0.06, 0.51, 0x476777);
                }
                for j in -2..=2 {
                    part(-0.77, 0.045, j as f32 * 0.28, 0.35, 0.025, 0.14, light);
                    part(0.1, 2.78, -0.8 + j as f32 * 1.04, 2.45, 0.1, 0.92, 0x304758);
                }
                let number = bay(r, k);
                for (j, digit) in [number / 100, number / 10 % 10, number % 10]
                    .into_iter()
                    .enumerate()
                {
                    if (j == 0 && number < 100) || (j == 1 && number < 10) {
                        continue;
                    }
                    segments(digit, |x, y, w, h| {
                        part(
                            -0.875,
                            2.95 + y,
                            2.16 - j as f32 * 0.36 - x,
                            0.03,
                            h,
                            w,
                            0xfff4de,
                        )
                    });
                }
            }
        }
        for id in r.first..r.first + r.fleet {
            let Some(c) = r.call(id, g.tick) else {
                continue;
            };
            let c = r.live(g, id, c);
            if eye.dist(r.horizontal(c, g.tick % DAY).0) < 145. {
                let b = r.pose(c, g.tick % DAY);
                let open = g.tick % DAY < c.close;
                let near = eye.dist(b.p) < 42.;
                vehicle(out, r, &b, open, near);
                if aboard == Some(id as i32) {
                    let lamp = if exit_only(g, r, c) {
                        CLOSED
                    } else if open {
                        0x7affbe
                    } else if read(g, seat, "bell") > 0 {
                        REQUEST
                    } else if !movement_hint(r, c, g.tick).is_empty() {
                        0xffb440
                    } else {
                        r.color
                    };
                    for end in [-1., 1.] {
                        out.push(Block::part(
                            b.p,
                            Pos::new(0., 2.57, 5.71 * end),
                            Pos::new(1.46, 0.15, 0.06),
                            lamp,
                            b.yaw,
                            b.pitch,
                            b.roll,
                        ));
                    }
                }
            }
        }
    }
    transfers::draw(g, eye, out);
    if let Some((r, b, open, n)) = shift::bus(g)
        && eye.dist(b.p) < 145.
    {
        vehicle(out, r, &b, open, eye.dist(b.p) < 42.);
        for j in 0..shift::PARTY {
            let (mut p, yaw) = if j < n {
                (b.local(0.68, 0.47, -(j as f32)), b.yaw)
            } else {
                let s = &r.stops[shift::leg(g, r)];
                (offset(s.p, s.yaw, 0., -0.8 * j as f32), s.yaw - 1.57)
            };
            if j >= n {
                p.y = world::height(p.x, p.z);
            }
            crate::people::person(out, p, yaw, 29000 + j as u32, 0., false, true);
        }
    }
}

#[test]
fn ramp_joins_door_and_curb_on_grades_and_retracts() {
    for r in ROUTES.iter() {
        for call in r.calls[0].iter().take(r.stops.len()) {
            let b = r.pose(*call, call.start);
            let s = &r.stops[call.k];
            let mut out = Vec::new();
            vehicle(&mut out, r, &b, true, true);
            let ramp = out.iter().find(|p| p.color == 0xe2bf70).unwrap();
            for (side, target) in [
                (-1., b.local(1.2, 0.47, 3.75)),
                (1., Pos::new(s.p.x, s.p.y + 0.03, s.p.z)),
            ] {
                let d = Pos::new(side * ramp.size.x * 0.5, 0., 0.)
                    .rotated(ramp.yaw, ramp.pitch, ramp.roll);
                let end = Pos::new(ramp.pos.x + d.x, ramp.pos.y + d.y + 0.03, ramp.pos.z + d.z);
                assert!(
                    end.dist(target) < 0.01 && (end.y - target.y).abs() < 0.01,
                    "{} {}",
                    r.name,
                    s.name
                );
            }
            out.clear();
            vehicle(&mut out, r, &b, false, true);
            assert!(!out.iter().any(|p| p.color == 0xe2bf70));
        }
    }
}

const CLOSED: u32 = 0xff365e;
const REQUEST: u32 = 0xff7345;

fn segments(digit: usize, mut draw: impl FnMut(f32, f32, f32, f32)) {
    let masks = [63, 6, 91, 79, 102, 109, 125, 7, 127, 111];
    for (bit, (x, y)) in [
        (0., 1.),
        (1., 0.5),
        (1., -0.5),
        (0., -1.),
        (-1., -0.5),
        (-1., 0.5),
        (0., 0.),
    ]
    .into_iter()
    .enumerate()
    {
        if masks[digit] & (1 << bit) != 0 {
            let (w, h) = if x == 0. {
                (0.26, 0.045)
            } else {
                (0.045, 0.23)
            };
            draw(x * 0.12, y * 0.27, w, h);
        }
    }
}

fn vehicle(out: &mut Vec<Block>, r: &Route, b: &Pose, open: bool, near: bool) {
    let mut part = |x, y, z, w, h, d, color| {
        out.push(Block::part(
            b.p,
            Pos::new(x, y, z),
            Pos::new(w, h, d),
            color,
            b.yaw,
            b.pitch,
            b.roll,
        ))
    };
    part(0., 0.34, 0., 2.46, 0.26, 11.8, r.color);
    part(0., 2.94, 0., 2.5, 0.24, 11.8, 0xf0e5c8);
    part(0., 1.64, -5.84, 2.45, 2.38, 0.12, 0x264152);
    part(0., 0.85, 5.84, 2.45, 0.82, 0.12, r.color);
    // Leave the sight lines open: opaque window blocks blind aisle riders.
    part(0., 3.18, -1.8, 1.75, 0.28, 3.2, 0x97a6a8);
    part(0., 2.51, 5.83, 2.42, 0.62, 0.14, 0x243239);
    part(0., 0.43, 5.93, 2.46, 0.2, 0.13, 0x243239);
    part(0., 0.85, -5.93, 2.45, 0.86, 0.08, r.color);
    for side in [-1., 1.] {
        let x = side * 1.17;
        part(x, 2.63, 0., 0.14, 0.39, 11.8, r.color);
        part(x, 0.85, -1.36, 0.14, 0.8, 8.94, r.color);
        part(x, 0.85, 5.13, 0.14, 0.8, 1.42, r.color);
        if side < 0. || !open {
            part(
                x,
                0.85,
                3.765,
                0.14,
                0.8,
                1.31,
                if side < 0. { r.color } else { 0x243239 },
            );
            if side > 0. {
                part(x, 1.84, 3.765, 0.15, 1.2, 0.07, 0x243239);
            }
        }
        for z in [-5.79, -4.34, -2.85, -1.36, 0.13, 1.62, 3.08, 4.45, 5.79] {
            part(x, 1.84, z, 0.13, 1.2, 0.09, 0x243239);
        }
        part(x, 2.37, 0., 0.13, 0.15, 11.7, 0x426576);
        part(x, 1.19, -1.36, 0.16, 0.09, 8.94, 0xffedc6);
        part(side * 0.85, 0.8, 5.93, 0.49, 0.22, 0.06, 0xffefb6);
        part(side * 0.85, 0.8, -6., 0.49, 0.22, 0.06, 0xfa5454);
        if near {
            part(side * 1.29, 2.22, 5.59, 0.38, 0.07, 0.08, 0x243239);
            part(side * 1.45, 2.04, 5.59, 0.14, 0.39, 0.17, 0x243239);
            part(side * 0.43, 2.74, 0., 0.1, 0.08, 10.7, 0xffedc6);
            part(side * 0.61, 2.44, 0., 0.06, 0.06, 9.3, 0xffbf55);
            for z in [-4.6, -1.45, 1.15, 2.45] {
                part(side * 0.61, 1.46, z, 0.055, 2., 0.055, 0xffbf55);
            }
            for row in 0..6 {
                let z = 3.1 - row as f32 * 1.3;
                part(side * 0.82, 0.85, z, 0.55, 0.14, 0.55, 0x31495b);
                part(side * 0.82, 1.15, z - 0.29, 0.55, 0.69, 0.12, r.color);
            }
        }
    }
    if near {
        let digit = r.name.chars().find_map(|ch| ch.to_digit(10)).unwrap_or(0);
        segments(digit as usize, |x, y, w, h| {
            part(0.82 - x, 2.51 + y, 5.93, w, h, 0.05, 0xffb440)
        });
        for j in 0..3 {
            part(
                -0.22,
                2.39 + j as f32 * 0.12,
                5.93,
                1.38,
                0.045,
                0.05,
                0xffb440,
            );
            part(0., 0.69 + j as f32 * 0.14, -6., 1.02, 0.07, 0.05, 0x243239);
        }
        // Express double flash distinguishes Garden 3X from its local.
        if r.name.ends_with('X') {
            for x in [-0.3, 0.3] {
                part(x, 0.85, 5.92, 0.15, 0.58, 0.04, 0xffedc6);
            }
        }
        part(-0.54, 1.24, 5.41, 1., 0.23, 0.54, 0x243239);
        part(0.9, 1.12, 4.66, 0.24, 1.3, 0.25, 0x243239);
        part(
            0.9,
            1.79,
            4.66,
            0.2,
            0.06,
            0.21,
            if open { 0x7affbe } else { 0xffb440 },
        );
    }
    for (i, y) in b.wheels.iter().enumerate() {
        let x = if i % 2 == 0 { -1.1 } else { 1.1 };
        let z = if i < 2 { -3.4 } else { 3.4 };
        let mut p = b.local(x, 0., z);
        p.y = y + 0.45;
        let mut tire = Block::part(
            p,
            Pos::default(),
            Pos::new(0.32, 0.9, 0.9),
            0x252935,
            b.yaw,
            0.,
            0.,
        );
        tire.wheel = true;
        out.push(tire);
        if near {
            let mut hub = Block::part(
                p,
                Pos::new(x.signum() * 0.17, 0., 0.),
                Pos::new(0.05, 0.49, 0.49),
                0xb6bdba,
                b.yaw,
                0.,
                0.,
            );
            hub.wheel = true;
            out.push(hub);
        }
    }
    if open {
        // Fit both ends, not the height below the midpoint: the sill
        // inherits wheel roll and the far end lands on the raised pad.
        let sill = b.local(1.2, 0.47, 3.75);
        let mut toe = offset(b.p, b.yaw, 3.3, 3.75);
        toe.y = world::height(toe.x, toe.z) + 0.03;
        let rise = toe.y - sill.y;
        let run = sill.dist(toe);
        let yaw = (sill.z - toe.z).atan2(toe.x - sill.x);
        out.push(Block::part(
            Pos::new(
                (sill.x + toe.x) * 0.5,
                (sill.y + toe.y) * 0.5 - 0.03,
                (sill.z + toe.z) * 0.5,
            ),
            Pos::default(),
            Pos::new(run.hypot(rise), 0.06, 1.25),
            0xe2bf70,
            yaw,
            0.,
            rise.atan2(run),
        ));
    }
}
