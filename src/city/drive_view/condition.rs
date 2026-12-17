use super::*;

pub(super) fn draw(b: &mut Builder, m: Model, near: bool, damage: i32, door: i32, brake: bool) {
    let bike = m.class == Bike;
    let w = m.spec.track + 0.13;
    let l = m.spec.length;
    if brake {
        if bike {
            b.part(
                Bevel,
                [0., 0.78, -m.spec.axle - 0.13],
                [0.28, 0.12, 0.05],
                0xff3031,
            );
        } else {
            for x in [-0.66, 0.66] {
                b.part(
                    Bevel,
                    [x * w, 0.803, -l - 0.048],
                    [0.48, 0.15, 0.044],
                    0xff3031,
                );
            }
        }
    }
    if !bike && door > 0 {
        // Local +Z points forward. Swing the trailing edge out to the left.
        let c = b.car;
        let angle = 1.14 * ((19 - door).min(door) as f32 / 5.).min(1.);
        let depth = (m.glass * 1.12).min(1.21);
        let hinge = m.cabin + m.glass * 0.73;
        let y = body::belt(m);
        let h = m.roof - y;
        for (offset, height, size, color) in [
            (0.5, (y + 0.36) * 0.5, [0.09, y - 0.36, depth], c.color),
            (0.5, y + 0.43 * h, [0.045, h * 0.86, depth], WINDOW),
            (0.95, y + 0.43 * h, [0.085, h * 0.9, 0.07], c.color),
        ] {
            let z = depth * offset;
            let at = [-w - z * angle.sin(), height, hinge - z * angle.cos()];
            orient(b.part(Bevel, at, size, color), c, angle, 0.);
        }
    }
    if damage == 0 {
        return;
    }
    let wear = damage as f32 / 100.;
    let (x, y, z) = if bike {
        (0.21, 0.83, 0.18)
    } else {
        (w, body::belt(m) - 0.14, 0.)
    };
    for side in [-1., 1.] {
        b.slope(
            [side * x, y, z],
            [
                0.04,
                0.035 + 0.1 * wear,
                (0.09 + wear) * if bike { 0.38 } else { 1. },
            ],
            0x685951,
            side * 0.12,
        );
        if near && damage >= 25 {
            b.slope(
                [side * x, y - 0.085, z - 0.035],
                [0.047, 0.035, if bike { 0.31 } else { 0.63 }],
                STEEL,
                -0.08,
            );
        }
    }
    if damage >= 55 {
        let front = if bike { m.spec.axle } else { l };
        b.slope(
            [0., if bike { 0.8 } else { 0.53 }, front],
            [if bike { 0.23 } else { 1.42 * w }, 0.17, 0.19],
            DARK,
            -0.68 * wear,
        );
        if damage >= 80 && !bike {
            b.slope(
                [0., body::belt(m) + 0.07, l - 0.29],
                [1.46 * w, 0.09, 0.53],
                0x514849,
                0.35 * wear,
            );
        }
    }
}
