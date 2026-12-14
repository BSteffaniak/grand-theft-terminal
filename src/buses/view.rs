use super::*;

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let eye = g.players[seat].pos;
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
            let light = if r.doors(k, g.tick).is_some() {
                0x7affbe
            } else {
                0xffbc4f
            };
            part(-0.8, 2.35, 1.8, 0.15, 0.12, 1.24, light);
            if eye.dist(s.p) < 42. {
                let number = bay(r, k);
                let masks = [63, 6, 91, 79, 102, 109, 125, 7, 127, 111];
                for (j, digit) in [number / 100, number / 10 % 10, number % 10]
                    .into_iter()
                    .enumerate()
                {
                    if (j == 0 && number < 100) || (j == 1 && number < 10) {
                        continue;
                    }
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
                        if masks[digit] & (1 << bit) == 0 {
                            continue;
                        }
                        part(
                            -0.875,
                            2.95 + y * 0.27,
                            2.16 - j as f32 * 0.36 - x * 0.12,
                            0.03,
                            if x == 0. { 0.045 } else { 0.23 },
                            if x == 0. { 0.26 } else { 0.045 },
                            0xfff4de,
                        );
                    }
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
                vehicle(out, r, &b, g.tick % DAY < c.close);
            }
        }
    }
    transfers::draw(g, eye, out);
    if let Some((r, b, open, n)) = shift::bus(g)
        && eye.dist(b.p) < 145.
    {
        vehicle(out, r, &b, open);
        for j in 0..shift::PARTY {
            let (mut p, yaw) = if j < n {
                (b.local(0.68, 0.47, -(j as f32)), b.yaw)
            } else {
                let s = &r.stops[0];
                (offset(s.p, s.yaw, 0., -0.8 * j as f32), s.yaw - 1.57)
            };
            if j >= n {
                p.y = world::height(p.x, p.z);
            }
            crate::people::person(out, p, yaw, 29000 + j as u32, 0., false, true);
        }
    }
}

fn vehicle(out: &mut Vec<Block>, r: &Route, b: &Pose, open: bool) {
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
    for side in [-1., 1.] {
        for j in -4..=4 {
            if open && side > 0. && j == 3 {
                continue;
            }
            let z = j as f32 * 1.3;
            part(side * 1.17, 0.84, z, 0.13, 0.78, 1.3, r.color);
            part(side * 1.17, 2., z, 0.12, 1.58, 1.2, 0x284653);
        }
        part(side * 0.85, 0.8, 5.93, 0.49, 0.22, 0.06, 0xffefb6);
        part(side * 0.85, 0.8, -5.93, 0.49, 0.22, 0.06, 0xfa5454);
    }
    part(0., 2.58, 5.83, 2.36, 0.4, 0.14, 0x243239);
    part(0., 2.61, 5.92, 1.35, 0.12, 0.05, 0xffb440);
    for (i, y) in b.wheels.iter().enumerate() {
        let x = if i % 2 == 0 { -1.1 } else { 1.1 };
        let z = if i < 2 { -3.4 } else { 3.4 };
        let mut p = b.local(x, 0., z);
        p.y = y + 0.45;
        out.push(Block::part(
            p,
            Pos::default(),
            Pos::new(0.32, 0.9, 0.96),
            0x252935,
            b.yaw,
            0.,
            0.,
        ));
    }
    if open {
        let mut p = b.local(2.25, 0.47, 3.75);
        let ground = world::height(p.x, p.z);
        let drop = p.y - ground;
        p.y -= drop / 2.;
        out.push(Block::part(
            p,
            Pos::default(),
            Pos::new(2.15, 0.06, 1.25),
            0xe2bf70,
            b.yaw,
            0.,
            (-drop / 2.15).atan(),
        ));
    }
}
