//! Body stations are in the sprung frame. Keep the silhouette parts at both LODs.
use super::*;

pub(super) fn belt(m: Model) -> f32 {
    match m.class {
        Super => 0.85,
        Sport => 0.91,
        Truck | Utility | Van | Suv => 1.13,
        Muscle => 1.03,
        _ => 0.98,
    }
}
fn upright(m: Model) -> bool {
    matches!(m.class, Van | Truck | Utility | Suv)
}
pub(super) fn canopy(m: Model) -> (f32, f32) {
    if upright(m) {
        (m.cabin, 1.94 * m.glass)
    } else {
        (m.cabin - 0.09 * m.glass, 1.22 * m.glass)
    }
}
pub(super) fn bulkhead(m: Model) -> f32 {
    m.cabin + 0.31 * m.glass
}

pub(super) fn draw(b: &mut Builder, m: Model, id: usize, near: bool) {
    let paint = b.car.color;
    let s = m.spec;
    let w = s.track + 0.13;
    let l = s.length;
    let y = belt(m);
    let gap = R + 0.09;
    let end = l - s.axle - gap;
    let sill = s.axle - gap;
    // The narrow spine leaves real daylight in the four wheel wells.
    b.part(
        Chassis,
        [0., (y + 0.74) / 2., 0.],
        [2. * w, y - 0.74, 2. * l],
        paint,
    );
    b.part(Bevel, [0., 0.56, 0.], [w, 0.48, 2. * l - 0.4], DARK);
    b.part(Bevel, [0., 0.54, 0.], [1.95 * w, 0.5, 2. * sill], paint);
    for side in [-1., 1.] {
        b.part(
            Bevel,
            [0., 0.59, side * (l - end / 2.)],
            [1.94 * w, 0.41, end],
            paint,
        );
    }
    let (z, d) = canopy(m);
    let h = m.roof - y;
    b.part(
        if upright(m) { Bevel } else { Glass },
        [0., y + h / 2. - 0.04, m.cabin],
        [1.84 * w, h, 2. * m.glass],
        WINDOW,
    );
    b.part(
        Roof,
        [0., m.roof - 0.05, z],
        [if upright(m) { 1.94 } else { 1.60 } * w, 0.10, d],
        paint,
    );
    let id = id % 72;
    match m.class {
        Compact | Suv => {
            let back = m.cabin - m.glass;
            b.part(
                Bevel,
                [0., y + 0.4 * h, back + 0.21],
                [1.74 * w, 0.87 * h, 0.55],
                paint,
            );
            b.part(
                Bevel,
                [0., y + 0.45 * h, back - 0.07],
                [1.49 * w, 0.55 * h, 0.055],
                WINDOW,
            );
            if m.class == Suv {
                for x in [-0.69, 0.69] {
                    b.part(
                        Bevel,
                        [x * w, m.roof + 0.025, z],
                        [0.075, 0.11, d * 0.86],
                        DARK,
                    );
                }
            }
        }
        Sport | Super => {
            let rear = m.cabin - m.glass;
            let run = l + rear;
            b.part(
                Roof,
                [0., y + 0.018, -l + run / 2.],
                [1.7 * w, 0.1, run],
                DARK,
            );
            if m.class == Super {
                for sign in [-1., 1.] {
                    b.slope(
                        [sign * w * 0.69, y + 0.085, rear - 0.19],
                        [0.2, 0.18, run * 0.85],
                        paint,
                        0.15,
                    );
                    b.part(
                        Bevel,
                        [sign * w * 0.977, 0.55, -0.43],
                        [0.085, 0.32, 0.46],
                        DARK,
                    );
                }
            }
        }
        Muscle => {
            b.part(Chassis, [0., y + 0.045, s.axle], [0.67, 0.17, 0.87], paint);
            b.part(
                Bevel,
                [0., y + 0.06, s.axle + 0.42],
                [0.52, 0.09, 0.07],
                DARK,
            );
        }
        Luxury => {
            b.part(Bevel, [0., 0.76, l], [0.66, 0.39, 0.075], STEEL);
            b.part(Bevel, [0., 0.76, l + 0.04], [0.54, 0.32, 0.034], DARK);
            for x in [-w, w] {
                b.part(Bevel, [x, y - 0.14, 0.], [0.035, 0.055, 1.84 * l], STEEL);
            }
        }
        Classic => {
            for x in [-s.track, s.track] {
                for z in [-s.axle, s.axle] {
                    b.part(Roof, [x, 0.87, z], [0.47, 0.26, 1.17], m.accent);
                }
            }
            b.part(Bevel, [0., 0.79, l], [0.46, 0.56, 0.12], STEEL);
        }
        Rally => {
            for x in [-0.33, -0.11, 0.11, 0.33] {
                b.part(Bevel, [x, 0.9, l + 0.04], [0.19, 0.19, 0.13], 0xffdf85);
            }
            b.part(
                Roof,
                [0., m.roof + 0.034, z + 0.22],
                [0.49, 0.13, 0.39],
                m.accent,
            );
        }
        Van => {
            let front = bulkhead(m);
            b.part(
                Bevel,
                [0., y + h / 2. - 0.02, (front - l) / 2.],
                [1.96 * w, h + 0.04, l + front],
                paint,
            );
            b.part(Bevel, [0., y + h / 2., -l], [0.035, h, 0.033], DARK);
            for x in [-0.8, 0.8] {
                b.part(Bevel, [x * w, y + 0.23, -l], [0.12, 0.6, 0.067], 0xaa2435);
            }
        }
        Utility | Truck => {
            let back = m.cabin - m.glass;
            let bed = (back - l) / 2.;
            let depth = l + back;
            b.part(Bevel, [0., y + 0.01, bed], [1.75 * w, 0.07, depth], DARK);
            for x in [-0.90, 0.90] {
                b.part(Bevel, [x * w, y + 0.13, bed], [0.16, 0.33, depth], paint);
            }
            b.part(
                Bevel,
                [0., y + 0.13, -l + 0.07],
                [1.83 * w, 0.33, 0.14],
                paint,
            );
            if m.class == Utility {
                b.part(Bevel, [0., m.roof + 0.056, z], [1.22, 0.14, 0.24], 0xff971b);
                b.part(
                    Bevel,
                    [0., y + 0.23, back - 0.28],
                    [1.62 * w, 0.47, 0.56],
                    STEEL,
                );
            }
        }
        Bike => unreachable!(),
    }
    signature(b, m, id);
    for x in [-0.66 * w, 0.66 * w] {
        b.part(Bevel, [x, 0.807, l - 0.01], [0.44, 0.13, 0.09], 0xfff1b2);
        b.part(Bevel, [x, 0.803, -l + 0.01], [0.46, 0.134, 0.09], 0xb52936);
    }
    if !near {
        return;
    }
    let trim = if matches!(m.class, Classic | Luxury) {
        STEEL
    } else {
        DARK
    };
    if !matches!(m.class, Classic | Luxury) {
        b.part(Bevel, [0., 0.65, l], [0.83, 0.17, 0.06], DARK);
    }
    b.part(Bevel, [0., 0.65, -l], [0.37, 0.135, 0.055], 0xeedab4);
    for side in [-1., 1.] {
        let x = w * side;
        b.part(
            Bevel,
            [0., 0.46, side * (l - 0.085)],
            [1.85 * w, 0.18, 0.23],
            trim,
        );
        b.part(
            Bevel,
            [x, y + 0.015, m.cabin + m.glass * 0.58],
            [0.265, 0.11, 0.16],
            paint,
        );
        b.part(
            Bevel,
            [x * 0.86, y + h * 0.44, m.cabin - 0.14],
            [0.15, h * 0.92, 0.105],
            trim,
        );
        b.part(Bevel, [x, 0.373, 0.], [0.085, 0.095, 2. * sill], m.accent);
        b.part(
            Bevel,
            [x, y - 0.146, m.cabin - 0.19],
            [0.06, 0.055, 0.19],
            STEEL,
        );
        if b.car.speed < 0. {
            b.part(Bevel, [x * 0.34, 0.8, -l], [0.15, 0.1, 0.09], 0xffeece);
        }
    }
}

// Keep these coachwork options visible even when the wheels lose their spokes.
fn signature(b: &mut Builder, m: Model, id: usize) {
    let w = m.spec.track + 0.13;
    let l = m.spec.length;
    let y = belt(m);
    let (z, d) = canopy(m);
    let ink = m.accent;
    match id {
        // Twin-pylon rear wing.
        9 | 17 | 23 | 32 | 42 | 53 | 60 | 71 => {
            for x in [-0.55, 0.55] {
                b.part(
                    Bevel,
                    [x * w, y + 0.17, -l + 0.18],
                    [0.08, 0.33, 0.12],
                    DARK,
                );
            }
            b.slope([0., y + 0.35, -l + 0.18], [2. * w, 0.09, 0.35], ink, -0.19);
        }
        // Parcel pod.
        1 | 13 | 24 | 40 | 46 | 55 | 70 => {
            b.part(
                Chassis,
                [0., m.roof + 0.115, z],
                [1.18 * w, 0.27, d * 0.8],
                ink,
            );
        }
        // Wraparound rub strip and contrasting end caps.
        0 | 5 | 10 | 16 | 20 | 27 | 31 | 36 | 41 | 52 | 66 => {
            for side in [-1., 1.] {
                b.part(
                    Bevel,
                    [side * w, y - 0.07, 0.],
                    [0.052, 0.105, l * 1.94],
                    ink,
                );
                b.part(Bevel, [0., 0.53, side * l], [1.89 * w, 0.14, 0.12], ink);
            }
        }
        // Offset sun panel and matching visor.
        4 | 12 | 14 | 22 | 29 | 37 | 48 | 58 | 67 => {
            b.part(
                Roof,
                [0., m.roof + 0.008, z + d * 0.14],
                [1.19 * w, 0.031, d * 0.43],
                WINDOW,
            );
            b.part(
                Bevel,
                [0., m.roof - 0.04, z + d / 2.],
                [1.66 * w, 0.08, 0.31],
                ink,
            );
        }
        // Forward chin and swept side blades.
        2 | 8 | 21 | 26 | 38 | 44 | 49 | 56 | 62 | 65 => {
            b.part(Bevel, [0., 0.346, l - 0.02], [2. * w, 0.09, 0.29], ink);
            for x in [-w, w] {
                b.slope([x, 0.54, -0.11], [0.085, 0.14, m.spec.axle], ink, -0.18);
            }
        }
        // External cargo cage.
        7 | 19 | 25 | 28 | 34 | 43 | 61 | 64 => {
            for k in [-0.38, 0.38] {
                b.part(
                    Bevel,
                    [0., m.roof + 0.06, z + k * d],
                    [1.87 * w, 0.14, 0.105],
                    STEEL,
                );
                b.part(Bevel, [k * 2. * w, m.roof + 0.15, z], [0.09, 0.1, d], ink);
            }
        }
        // Split rear deck vents.
        11 | 30 | 35 | 47 | 50 | 57 | 68 => {
            for i in 0..3 {
                b.part(
                    Bevel,
                    [0., y + 0.08, -l + 0.13 + i as f32 * 0.16],
                    [1.24 * w, 0.078, 0.085],
                    ink,
                );
            }
        }
        // Two-tone roof and upright bumper guards.
        _ => {
            b.part(Roof, [0., m.roof - 0.025, z], [1.62 * w, 0.094, d], ink);
            for x in [-0.4, 0.4] {
                b.part(Bevel, [x * w, 0.6, l + 0.04], [0.1, 0.38, 0.14], STEEL);
            }
        }
    }
}
