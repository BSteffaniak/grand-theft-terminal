use super::alignment::{AXLE, Frame, GAUGE, RADIUS};
use super::*;

pub(super) fn covered(x: f32) -> bool {
    (176.0..304.).contains(&x.rem_euclid(SPACING)) && alignment::ridge(x) < 0.
}

pub(super) fn bogies(out: &mut Vec<Block>, run: Run, pivots: [f32; 2]) {
    for x in pivots {
        let (truck, axles) = run.chord(x, AXLE);
        out.push(truck.part(Pos::new(0., 0.41, 0.), Pos::new(1.16, 0.30, 2.86), IRON));
        out.push(truck.part(Pos::new(0., 0.60, 0.), Pos::new(1., 0.18, 1.35), 0x222930));
        for a in axles {
            let (mut axle, _) = run.chord(a, 0.5);
            // Sample the actual rail head rather than the chord midpoint.
            axle.origin = run
                .line
                .world(a, run.line.head(a), run.dir * run.line.track(a));
            out.push(axle.part(Pos::new(0., RADIUS, 0.), Pos::new(1.78, 0.13, 0.13), IRON));
            for side in [-1., 1.] {
                let mut wheel = axle.part(
                    Pos::new(side * GAUGE / 2., RADIUS, 0.),
                    Pos::new(0.18, 2. * RADIUS, 2. * RADIUS),
                    0x70808c,
                );
                wheel.wheel = true;
                out.push(wheel);
            }
        }
    }
}

// Each end of each rail meets the next at the same surveyed point. Use
// finer chords near the camera; 4 m sagitta at peak curvature is <2 mm.
pub(super) fn span(line: Line, a: f32, b: f32, out: &mut Vec<Block>) {
    let y0 = line.head(a);
    let y1 = line.head(b);
    let deck = Frame::between(line.world(a, y0, 0.), line.world(b, y1, 0.));
    let length = (b - a).hypot(y1 - y0);
    out.push(deck.part(
        Pos::new(0., -0.4, 0.),
        Pos::new(8.2, 0.56, length + 0.03),
        IRON,
    ));
    for side in [-1., 1.] {
        let p = line.world(a, y0, side * line.track(a));
        let q = line.world(b, y1, side * line.track(b));
        if side < 0. && line.track(a) == 0. && line.track(b) == 0. {
            continue;
        }
        let track = Frame::between(p, q);
        let run = p.dist(q).hypot(q.y - p.y);
        for sign in [-1., 1.] {
            out.push(track.part(
                Pos::new(sign * GAUGE / 2., -0.06, 0.),
                Pos::new(0.12, 0.12, run + 0.02),
                0xacbcc6,
            ));
        }
    }
}

pub(super) fn draw(line: Line, eye: f32, out: &mut Vec<Block>) {
    let center = (eye / 8.).floor() as i32;
    // Extend the stub beyond the terminal so even the outermost axle has rail.
    for k in (center - 30).max(line.start() as i32 / 8 - 2)
        ..=(center + 30).min(line.end() as i32 / 8 + 1)
    {
        let a = k as f32 * 8.;
        let x = a + 4.;
        if (x - eye).abs() < 60. {
            span(line, a, x, out);
            span(line, x, a + 8., out);
        } else {
            span(line, a, a + 8., out);
        }
        let head = line.head(x);
        let ground = line.ground(x, 0.);
        let mut add =
            |y, z, w, h, d, color| out.push(line.block(Pos::new(x, y, z), w, h, d, color));
        if head - ground > 1. && k.rem_euclid(3) == 0 && (x - (x / 80.).round() * 80.).abs() > 10. {
            let h = head - ground - 0.5;
            add(ground + h / 2., 0., 1.8, h, 4., 0x747981);
        }
        if head < ground {
            let roof = line == Line::Ridge && covered(x);
            if roof {
                add(-0.30, 0., 8.02, 0.40, 10., 0x393f50);
            }
            let top = if roof { -0.1 } else { ground + 0.55 };
            let low = head - 0.85;
            for sign in [-1., 1.] {
                add((top + low) / 2., sign * 5., 8.02, top - low, 1., IRON);
                if low + 4. < top {
                    add(head + 2.3, sign * 4.4, 1.6, 0.25, 0.18, LIGHT);
                }
            }
        }
    }
}
