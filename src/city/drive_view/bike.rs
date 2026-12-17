use super::*;

pub(super) fn draw(b: &mut Builder, m: Model, id: usize, near: bool) {
    let paint = b.car.color;
    let a = m.spec.axle;
    let bar = m.roof - 0.12;
    let fork = a - 0.19;
    let seat = m.cabin - 0.16;
    b.part(Bevel, [0., 0.49, 0.], [0.4, 0.43, 0.64], DARK);
    b.slope([0., 0.66, 0.20], [0.35, 0.17, 0.91], paint, 0.57);
    b.part(Chassis, [0., 0.84, 0.18], [0.42, 0.26, 0.48], paint);
    b.part(Roof, [0., 0.8, seat], [0.4, 0.15, 2. * m.glass], DARK);
    b.part(Bevel, [0., 0.77, -a + 0.08], [0.35, 0.13, 0.36], paint);
    b.part(Bevel, [0., 0.78, -a - 0.10], [0.25, 0.09, 0.04], 0xb52936);
    b.part(Bevel, [0., bar, fork], [0.78, 0.055, 0.078], STEEL);
    b.part(
        Bevel,
        [0., bar - 0.09, fork + 0.10],
        [0.24, 0.16, 0.16],
        0xfff1b2,
    );
    for side in [-1., 1.] {
        let rise = bar - R - b.car.suspension[0];
        b.slope(
            [side * 0.145, bar - rise / 2., a - 0.095],
            [0.06, 0.065, rise.hypot(0.19)],
            STEEL,
            rise.atan2(-0.19),
        );
        b.part(
            Bevel,
            [side * 0.143, R + b.car.suspension[2], -a / 2.],
            [0.065, 0.09, a + 0.1],
            DARK,
        );
    }
    match id % 72 {
        3 => {
            // scooter leg shield and top case
            b.slope([0., 0.68, fork], [0.52, 0.14, 0.69], paint, 1.74);
            b.part(Bevel, [0., 0.99, -a], [0.51, 0.31, 0.38], m.accent);
        }
        18 => {
            b.part(Roof, [0., 0.79, a], [0.30, 0.12, 0.55], m.accent);
            b.slope([0., 0.86, -0.51], [0.33, 0.12, 0.54], paint, -0.33);
        }
        33 => {
            b.slope([0., 0.88, -0.53], [0.42, 0.14, 0.46], DARK, -0.54);
            for y in [0.28, 0.4] {
                b.slope([0.26, y, -0.35], [0.11, 0.1, 1.04], STEEL, -0.09);
            }
        }
        39 => {
            b.slope([0., 0.91, a], [0.26, 0.085, 0.71], paint, 0.16);
            b.part(Bevel, [0., bar - 0.07, fork], [0.45, 0.29, 0.13], m.accent);
        }
        54 => {
            b.slope([0., 0.99, 0.47], [0.44, 0.13, 0.49], WINDOW, -0.45);
            for x in [-0.22, 0.22] {
                b.slope([x, 0.62, 0.16], [0.1, 0.52, 0.69], paint, 0.37);
            }
        }
        _ => {
            b.slope([0., bar - 0.1, fork], [0.54, 0.09, 0.52], WINDOW, 1.91);
            for x in [-0.29, 0.29] {
                b.part(Bevel, [x, 0.67, -0.61], [0.28, 0.43, 0.59], paint);
            }
        }
    }
    if near {
        for side in [-1., 1.] {
            b.part(Bevel, [side * 0.34, bar, fork], [0.17, 0.08, 0.09], DARK);
            for y in [0.44, 0.51, 0.58] {
                b.part(Bevel, [side * 0.2, y, 0.], [0.05, 0.03, 0.38], STEEL);
            }
        }
    }
}
