use super::*;
const DARK: u32 = 0x26323a;
const AMBER: u32 = 0xffb331;
const GLASS: u32 = 0x51879b;
fn body(out: &mut Vec<Block>, t: Pose, local: [f32; 3], size: [f32; 3], c: u32) {
    let [x, y, z] = local;
    let [w, h, d] = size;
    out.push(Block::part(
        t.p,
        Pos::new(x, y, z),
        Pos::new(w, h, d),
        c,
        t.yaw,
        0.,
        0.,
    ))
}
pub fn blocks(g: &Game, i: usize, out: &mut Vec<Block>) {
    let Some(p) = g.players.get(i) else { return };
    let eye = p.pos;
    for (n, (x, z)) in STOPS.into_iter().enumerate() {
        let a = ground(x, z);
        if eye.dist(a) < 140. {
            out.push(Block::new(Pos::new(x, a.y + 1., z), 0.12, 2., 0.12, DARK));
            out.push(Block::new(
                Pos::new(x, a.y + 2., z),
                0.7,
                0.6,
                0.2,
                if n == Bus.stop(g) { AMBER } else { 0xcc642e },
            ))
        }
    }
    for r in ALL {
        if matches!(r, Fork | Blade | Tractor | Launch) {
            let a = r.cargo(g);
            if eye.dist(a.p) < 150. {
                let mut add = |x, s, c| body(out, a, x, s, c);
                match r {
                    Fork => {
                        add([0., 0.1, 0.], [1.5, 0.2, 1.3], 0x865635);
                        for x in [-0.33, 0.33] {
                            add([x, 0.6, 0.], [0.61, 0.8, 1.1], 0xd79e64)
                        }
                    }
                    Blade => {
                        for (x, h) in [(-0.5, 0.5), (0., 0.9), (0.5, 0.65)] {
                            add([x, h / 2., 0.], [0.55, h, 0.9], 0x877d70)
                        }
                    }
                    _ => {
                        add([0., 0.46, 0.], [1.8, 0.23, 3.6], 0x88989c);
                        add([0., 0.43, 2.25], [0.16, 0.15, 1.3], DARK);
                        for x in [-0.95, 0.95] {
                            add([x, 0.33, 0.], [0.2, 0.66, 0.7], DARK)
                        }
                        if r == Tractor {
                            for z in [-1., 0., 1.] {
                                add([0., 1., z], [1.6, 0.9, 0.95], 0xdbab4c)
                            }
                        } else if r.ski(g) {
                            add([0., 0.82, 0.], [1., 0.48, 2.9], 0xe85635);
                            add([0., 1.18, 0.], [0.55, 0.32, 1.6], DARK)
                        }
                    }
                }
            }
        }
        let t = r.pose(g);
        if eye.dist(t.p) > 150. {
            continue;
        }
        let mut add = |x, s, c| body(out, t, x, s, c);
        let l = r.length();
        let paint = [
            0xd54833, 0x337bbc, AMBER, 0xeb9526, 0x599544, 0x168a84, 0xf37243,
        ][r as usize];
        add(
            [0., 0.51, 0.],
            [2., 0.28, l * 2.],
            if r == Bed { DARK } else { paint },
        );
        for x in [-1., 1.] {
            for z in [0.65 * l, -0.65 * l] {
                let h = if r == Tractor && z < 0. { 1.4 } else { 0.78 };
                add([x, h / 2., z], [0.28, h, h], DARK)
            }
            add([x * 0.8, 0.66, l], [0.27, 0.18, 0.09], 0xffedbd)
        }
        let cab = match r {
            Bus => 0.,
            Bed => 2.5,
            Hook | Launch => 1.,
            _ => -0.35,
        };
        let d = if r == Bus { 7.9 } else { 1.65 };
        add([0., 1., cab], [1.92, 0.79, d], paint);
        add([0., 1.75, cab], [1.82, 0.8, d - 0.08], GLASS);
        add([0., 2.21, cab], [2., 0.17, d], 0xf1edd8);
        if r.driver(g).is_some() {
            add([0., 2.38, cab], [0.7, 0.18, 0.24], AMBER)
        }
        match r {
            Bus => {
                for j in 0..7 {
                    let z = j as f32 - 3.;
                    add([0., 1.76, z], [1.9, 0.85, 0.1], DARK);
                    if j < r.get(g, "load") {
                        add([0.92, 1.67, z + 0.4], [0.12, 0.4, 0.32], 0xe7b484)
                    }
                }
            }
            Hook => {
                add([0., 1., -1.], [0.3, 1., 0.3], DARK);
                add([0., 1.5, -1.8], [0.24, 0.21, 2.], AMBER);
                if r.active(g) {
                    add([0., 1., -2.9], [0.1, 1., 0.1], DARK)
                }
            }
            Fork => {
                for x in [-0.5, 0.5] {
                    add([x, 1.4, 1.25], [0.12, 2.8, 0.18], DARK);
                    add(
                        [x, if r.active(g) { 0.86 } else { 0.1 }, 2.],
                        [0.16, 0.1, 1.6],
                        DARK,
                    )
                }
            }
            Blade => {
                for x in [-1., 1.] {
                    add([x, 0.49, 0.], [0.45, 0.94, 4.], DARK)
                }
                add(
                    [0., if r.active(g) { 0.49 } else { 1.1 }, 2.42],
                    [2.9, 0.96, 0.32],
                    AMBER,
                )
            }
            Tractor => add([0., 1., 1.4], [1.2, 0.85, 1.65], paint),
            Bed => {
                for x in [-0.99, 0.99] {
                    add([x, 0.74, -1.], [0.14, 0.2, 5.2], AMBER)
                }
            }
            Launch => add([0., 0.84, -1.], [1.9, 0.42, 2.], paint),
        }
    }
}
