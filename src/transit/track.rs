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

// Endpoints are surveyed separately for both rails: simply translating
// the centre chord would leave wedge gaps on the outside of every bend.
fn rail(line: Line, x: f32, y: f32, side: f32, sign: f32) -> Pos {
    let point = |u: f32| line.world(u, y, side * line.track(u));
    let mut axis = Frame::between(point(x - 0.5), point(x + 0.5));
    axis.origin = point(x);
    axis.world(Pos::new(sign * GAUGE / 2., 0., 0.))
}

pub(super) fn span(line: Line, a: f32, b: f32, out: &mut Vec<Block>) {
    let y0 = line.head(a);
    let y1 = line.head(b);
    let mut beam = |p: Pos, q: Pos, width: f32, height: f32, color: u32| {
        let length = p.dist(q).hypot(q.y - p.y);
        // Overlap by the edge displacement at maximum curvature.
        let overlap = width * length * 0.002 + 0.01;
        out.push(Frame::between(p, q).part(
            Pos::new(0., -height / 2., 0.),
            Pos::new(width, height, length + overlap),
            color,
        ));
    };
    beam(
        line.world(a, y0 - HEAD, 0.),
        line.world(b, y1 - HEAD, 0.),
        8.2,
        0.56,
        IRON,
    );
    for side in [-1., 1.] {
        if side < 0. && line.track(a) == 0. && line.track(b) == 0. {
            continue;
        }
        for sign in [-1., 1.] {
            beam(
                rail(line, a, y0, side, sign),
                rail(line, b, y1, side, sign),
                0.12,
                HEAD,
                0xacbcc6,
            );
        }
    }
}

pub(super) fn pier(line: Line, k: i32, x: f32, head: f32, ground: f32) -> bool {
    if head - ground <= 1. || k.rem_euclid(3) != 0 {
        return false;
    }
    // The old chainage grid missed oblique crossings on the curved route.
    // Leave the full carriageway and the pier's diagonal clear of each other.
    let p = line.world(x, ground, 0.);
    crate::world::road_distance(p.x, p.z) > 8.5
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
        if pier(line, k, x, head, ground) {
            let h = head - ground - 0.5;
            add(ground + h / 2., 0., 1.8, h, 4., 0x747981);
        }
        if head < ground {
            let span_length = line.world(a, 0., 0.).dist(line.world(a + 8., 0., 0.)) + 0.16;
            let roof = line == Line::Ridge && covered(x);
            if roof {
                add(-0.30, 0., span_length, 0.40, 10., 0x393f50);
            }
            let top = if roof { -0.1 } else { ground + 0.55 };
            let low = head - 0.85;
            for sign in [-1., 1.] {
                add(
                    (top + low) / 2.,
                    sign * 5.,
                    span_length,
                    top - low,
                    1.,
                    IRON,
                );
                if low + 4. < top {
                    add(head + 2.3, sign * 4.4, 1.6, 0.25, 0.18, LIGHT);
                }
            }
        }
    }
}
