use super::*;
const IRON: u32 = 0x344851;
const GOLD: u32 = 0xf6b938;
const TEAL: u32 = 0x198974;
fn bike(out: &mut Vec<Block>, p: Pos, yaw: f32) {
    let mut part = |y, z, w, h, d, color| {
        out.push(Block::part(
            p,
            Pos::new(0., y, z),
            Pos::new(w, h, d),
            color,
            yaw,
            0.,
            0.,
        ))
    };
    for z in [-0.52, 0.52] {
        part(0.32, z, 0.08, 0.58, 0.55, IRON);
        part(0.58, z, 0.07, 0.54, 0.07, TEAL);
    }
    part(0.59, 0., 0.11, 0.18, 1.02, TEAL);
    part(0.88, -0.42, 0.24, 0.09, 0.35, IRON);
    part(0.94, 0.52, 0.58, 0.06, 0.08, IRON);
}
fn services(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    let [taxi, flour, parked, medic, collector] = vehicles(g);
    if let Some((c, class)) = medic {
        drive::vehicle(out, &c, class, eye.dist(c.pos) < 55.);
        for x in [-0.5, 0.5] {
            let lit = (g.tick % 18 < 9) == (x < 0.);
            let color = if !lit {
                IRON
            } else if x < 0. {
                0xff372a
            } else {
                0x42caff
            };
            out.push(Block::part(
                c.pos,
                Pos::new(x, 2.36, 0.7),
                Pos::new(0.77, 0.2, 0.33),
                color,
                c.yaw,
                0.,
                0.,
            ));
            for (y, h, d) in [(0.77, 0.22, 4.6), (1.54, 0.22, 0.87), (1.54, 0.87, 0.22)] {
                out.push(Block::part(
                    c.pos,
                    Pos::new(x * 1.92, y, if y > 1. { -1.15 } else { 0. }),
                    Pos::new(0.06, h, d),
                    0xdc392b,
                    c.yaw,
                    0.,
                    0.,
                ));
            }
        }
        if response::treating(g) {
            let p = ground(-0.65, c.pos.z);
            let w = Walker {
                x: p.x,
                z: p.z,
                yaw: PI / 2.,
                walking: false,
            };
            draw_person(out, p, w, 103, g.tick, true, true);
        }
    }
    if let Some((c, class)) = collector {
        drive::vehicle(out, &c, class, eye.dist(c.pos) < 55.);
        out.push(Block::part(
            c.pos,
            Pos::new(0., 2.36, 0.6),
            Pos::new(1.3, 0.23, 0.35),
            if g.tick % 30 < 15 { GOLD } else { IRON },
            c.yaw,
            0.,
            0.,
        ));
    }
    if let Some((mut c, class)) = flour {
        let n = get(g, VAN);
        c.color = 0xf0cf91;
        drive::vehicle(out, &c, class, eye.dist(c.pos) < 55.);
        if (80..=260).contains(&n) {
            // Unload on the sidewalk side and take the apron to the bakery.
            let u = (n - 80) as f32 / 180.;
            let path = [(6.4, 23.), (8., 21.), (10., 17.), (24., 17.)];
            if let Some(w) = trip(&path, u * 20.) {
                let p = ground(w.x, w.z);
                draw_person(out, p, w, 97, g.tick, true, true);
                out.push(Block::part(
                    p,
                    Pos::new(0., 1., 0.4),
                    Pos::new(0.55, 0.5, 0.36),
                    0xd4b082,
                    w.yaw,
                    0.,
                    0.,
                ));
            }
        }
    }
    if let Some((mut c, class)) = taxi {
        let n = get(g, TAXI);
        c.color = GOLD;
        drive::vehicle(out, &c, class, eye.dist(c.pos) < 55.);
        out.push(Block::part(
            c.pos,
            Pos::new(0., 1.61, 0.),
            Pos::new(0.69, 0.2, 0.27),
            if n == 0 { 0xfff4bd } else { IRON },
            c.yaw,
            0.,
            0.,
        ));
    }
    if let Some((mut c, class)) = parked {
        c.color = 0x993b45;
        drive::vehicle(out, &c, class, eye.dist(c.pos) < 55.);
    }
}
pub(in crate::city) fn blocks(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    for (i, p) in g.players.iter().enumerate() {
        if get(g, &mode(i)) == BIKE && p.pos.dist(eye) < 55. {
            bike(out, p.pos, p.yaw);
        }
        if let Some(q) = locked(g, i)
            && q.dist(eye) < 55.
        {
            bike(out, q, 0.);
        }
    }
    curb::draw(g, eye, out);
    response::draw(g, eye, out);
    if eye.dist(Pos::new(8., 0., 47.)) > 125. {
        return;
    }
    services(g, eye, out);
    for (k, &(x, z)) in RACKS.iter().enumerate() {
        for j in 0..3 {
            let p = ground(x, z + (j - 1) as f32 * 0.73);
            if j < bikes(g, k) {
                bike(out, p, PI / 2.);
            }
            out.push(Block::new(
                Pos::new(p.x, p.y + 0.35, p.z),
                0.09,
                0.7,
                0.11,
                TEAL,
            ));
        }
    }
    // All vertical offsets are from the local pavement, including the gutter.
    let mut add = |x, z, y, w, h, d, color| {
        let p = ground(x, z);
        out.push(Block::new(Pos::new(x, p.y + y, z), w, h, d, color));
    };
    for b in bays().iter().filter(|b| b.active(env::minutes(g.tick))) {
        let color = match b.role {
            Use::Accessible => 0x478bd6,
            Use::Taxi | Use::Loading => GOLD,
            Use::Hydrant | Use::Bins => 0xbd4938,
            _ => 0xe0dbcd,
        };
        for dz in [-3., 3.] {
            add(b.x, b.z + dz, 0.035, 1.72, 0.03, 0.12, color);
        }
        if b.role == Use::Bins {
            let lift = if b.x < 0. { response::lifting(g) } else { 0. };
            add(
                b.x.signum() * (6.65 - lift * 0.65),
                b.z,
                0.43 + lift * 1.6,
                0.48,
                0.86,
                0.68,
                TEAL,
            );
        }
    }
    for (x, z) in [METER, RANK, ARCADE, CALL] {
        add(x, z, 0.73, 0.09, 1.46, 0.09, IRON);
    }
    add(
        METER.0,
        METER.1,
        1.44,
        0.29,
        0.36,
        0.24,
        if get(g, "service/street/meter") > (g.tick / 450) as i32 {
            TEAL
        } else {
            IRON
        },
    );
    add(ARCADE.0, ARCADE.1, 1.7, 0.57, 0.6, 0.18, GOLD);
    add(RANK.0, RANK.1, 1.7, 0.18, 0.6, 0.57, GOLD);
    add(
        CALL.0,
        CALL.1,
        1.5,
        0.28,
        0.35,
        0.26,
        if walk_now(g) { 0x62ffad } else { 0xe64d34 },
    );
    add(PAPER.0, PAPER.1, 0.56, 0.46, 1.12, 0.68, 0xa02f26);
    add(PAPER.0 - 0.24, PAPER.1, 0.85, 0.04, 0.33, 0.52, 0xf4ebca);
    add(9.6, 48., 0.42, 0.64, 0.13, 2.2, 0xb87942);
    add(9.87, 48., 0.72, 0.13, 0.65, 2.2, 0x96603d);
    for z in [47.2, 48.8] {
        add(9.6, z, 0.19, 0.3, 0.38, 0.12, IRON);
    }
    for z in [42., 52.] {
        add(9.5, z, 0.29, 0.83, 0.58, 1., 0xa56545);
        add(9.5, z, 0.7, 0.74, 0.35, 0.9, 0x597e46);
    }
    add(6.65, 56., 0.39, 0.28, 0.78, 0.28, 0xc94229);
    add(6.65, 56., 0.52, 0.46, 0.15, 0.15, IRON);
    add(-6.7, 54., 0.6, 0.42, 1.2, 0.82, 0x657575);
    let lamp = if env::light(g.tick) < 0.5 {
        0xffe3a0
    } else {
        0xa9b5b7
    };
    for z in [26., 44., 62.] {
        add(-6.65, z, 2.5, 0.11, 5., 0.11, IRON);
        add(-6.3, z, 5., 0.85, 0.15, 0.34, lamp);
        if z < 62. {
            add(-6.65, z + 9., 4.5, 0.04, 0.04, 18., IRON);
        }
        add(-5.8, z, 0.03, 0.37, 0.025, 0.64, IRON);
        add(-1., z, 0.025, 0.64, 0.025, 0.64, 0x484b4c);
    }
    for j in 0..11 {
        let z = 18. + 4. * j as f32;
        add(10., z, 0.24, 0.13, 0.48, 0.13, TEAL);
    }
    // Mark the protected crossing through the junction without a fence
    // across either dropped curb. The stop bars sit behind the tactile strip.
    for j in 0..9 {
        let z = 72. + 2. * j as f32;
        for x in [10.35, 11.65] {
            add(x, z, 0.025, 0.11, 0.025, 0.86, TEAL);
        }
    }
    for (x, z) in [(2.6, 68.), (-2.6, 92.)] {
        add(x, z, 0.03, 4.9, 0.02, 0.24, 0xe8dfc4);
    }
    let age = get(g, INCIDENT);
    if age > 0 {
        let z = get(g, SITE) as f32;
        if age <= 540 {
            for d in -2..=2 {
                add(2.9, z + d as f32 * 1.6, 0.25, 0.27, 0.5, 0.27, 0xf36527);
            }
        }
        add(
            6.6,
            z,
            1.5,
            0.24,
            0.35,
            0.65,
            if g.tick % 30 < 15 { GOLD } else { IRON },
        );
    }
    if pickup(g, ground(PICKUP.0, PICKUP.1)) {
        add(PICKUP.0, PICKUP.1, 1.7, 0.18, 0.6, 0.57, GOLD);
    }
    if let Some((p, yaw)) = cyclist(g) {
        bike(out, p, yaw);
        draw_person(
            out,
            p,
            Walker {
                x: p.x,
                z: p.z,
                yaw,
                walking: false,
            },
            68,
            g.tick,
            true,
            true,
        );
    }
}
