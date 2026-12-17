use super::*;
const INK: u32 = 0x183449;
const MINT: u32 = 0x38eac4;
const GOLD: u32 = 0xffb52d;
const WHITE: u32 = 0xf9f6de;
fn craft(out: &mut Vec<Block>, m: Mode, p: Pos, yaw: f32, tick: u64) {
    let spin = (tick % 120) as f32 * std::f32::consts::TAU / 12.;
    let mut part = |x, y, z, w, h, d, color| {
        out.push(Block::part(
            p,
            Pos::new(x, y, z),
            Pos::new(w, h, d),
            color,
            yaw,
            0.,
            0.,
        ));
    };
    match m {
        Heli => {
            part(0., 1., 0., 1.8, 1.35, 2.9, GOLD);
            part(0., 1.42, 0.55, 1.86, 0.8, 2., INK);
            part(0., 1.25, -2.4, 0.38, 0.4, 2.5, GOLD);
            part(0., 1.7, -3.45, 0.18, 1.2, 0.5, INK);
            for x in [-0.76, 0.76] {
                part(x, 0.1, 0., 0.14, 0.15, 3.1, INK);
                for z in [-0.8, 0.8] {
                    part(x, 0.32, z, 0.1, 0.44, 0.12, WHITE);
                }
            }
            part(0., 2., 0., 0.22, 0.75, 0.22, INK);
            for a in [0., std::f32::consts::FRAC_PI_2] {
                out.push(Block::part(
                    p,
                    Pos::new(0., 2.38, 0.),
                    Pos::new(6.7, 0.07, 0.16),
                    INK,
                    yaw + spin + a,
                    0.,
                    0.,
                ));
            }
        }
        Plane => {
            part(0., 1., 0., 1.16, 0.95, 5.6, WHITE);
            part(0., 1.54, 0.5, 1., 0.6, 1.65, INK);
            part(0., 0.86, 0.45, 9., 0.22, 1.28, 0xee6036);
            part(0., 1.15, -2.48, 3., 0.16, 0.76, INK);
            part(0., 1.66, -2.48, 0.18, 1.3, 0.7, 0xee6036);
            for x in [-1., 1.] {
                part(
                    x * 4.45,
                    1.,
                    0.45,
                    0.14,
                    0.36,
                    1.28,
                    if x < 0. { 0xff3246 } else { MINT },
                );
                part(x, 0.38, 0.5, 0.22, 0.75, 0.48, INK);
            }
            out.push(Block::part(
                p,
                Pos::new(0., 1., 2.9),
                Pos::new(1.94, 0.13, 0.1),
                INK,
                yaw,
                0.,
                spin,
            ));
        }
        Suit => {
            part(0., 1., 0., 0.56, 0.5, 1.9, INK);
            part(0., 1., 0.26, 2.25, 0.13, 0.68, GOLD);
            part(0., 1., -0.35, 1.38, 0.16, 0.68, GOLD);
            part(0., 1.08, 1., 0.46, 0.44, 0.48, MINT);
        }
        Chute => {
            part(0., 1., 0., 0.5, 1., 0.4, INK);
            part(0., 1.68, 0., 0.43, 0.43, 0.43, GOLD);
            for j in -4..=4 {
                let x = j as f32 * 0.65;
                part(
                    x,
                    5. - 0.16 * x * x,
                    0.,
                    0.68,
                    0.57,
                    2.,
                    if j % 2 == 0 { MINT } else { WHITE },
                );
            }
            for s in [-1., 1.] {
                out.push(Block::part(
                    p,
                    Pos::new(s * 1.35, 2.6, 0.),
                    Pos::new(0.045, 3.55, 0.045),
                    INK,
                    yaw,
                    0.,
                    -s * 0.74,
                ));
            }
        }
    }
}
fn field(out: &mut Vec<Block>, f: Field, tick: u64) {
    let p = f.pad;
    let mut mark = |x, y, z, w, h, d, color| {
        out.push(Block::new(
            Pos::new(p.x + x, p.y + y, p.z + z),
            w,
            h,
            d,
            color,
        ))
    };
    mark(0., 0.04, 0., 9., 0.08, 9., INK);
    mark(0., 0.1, 0., 3., 0.04, 0.52, WHITE);
    for side in [-1., 1.] {
        mark(1.56 * side, 0.1, 0., 0.52, 0.04, 5., WHITE);
        for end in [-1., 1.] {
            mark(
                4. * side,
                0.19,
                4. * end,
                0.43,
                0.24,
                0.43,
                if tick % 40 < 20 { MINT } else { GOLD },
            );
        }
    }
    if let Some(start) = f.plane {
        for j in -1..11 {
            let q = ground(start.x, start.z + j as f32 * 6.);
            let mut stripe = |x, y, w, h, d, color| {
                out.push(Block::new(Pos::new(q.x + x, q.y + y, q.z), w, h, d, color))
            };
            stripe(0., 0., 12., 0.16, 6.05, 0x384955);
            stripe(0., 0.1, 0.26, 0.04, 3., WHITE);
            for s in [-1., 1.] {
                stripe(
                    s * 5.85,
                    0.16,
                    0.28,
                    0.2,
                    0.55,
                    if j < 1 { GOLD } else { MINT },
                );
            }
        }
    }
}
pub fn blocks(g: &Game, i: usize, out: &mut Vec<Block>) {
    let eye = g.players[i].pos;
    for (n, &f) in fields().iter().enumerate() {
        if eye.dist(f.pad) > 520. {
            continue;
        }
        field(out, f, g.tick);
        for (kind, p) in berths(f) {
            if !busy(g, n, kind) {
                craft(out, kind, p, 0., 0);
            }
        }
    }
    for (j, b) in g.players.iter().enumerate() {
        if let Some(m) = mode(g, j)
            && eye.dist(b.pos) < 380.
        {
            craft(out, m, b.pos, b.yaw, g.tick);
        }
    }
}
