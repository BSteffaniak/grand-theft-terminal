//! Needle Highway between the two high switchbacks. The road retains its
//! surveyed longitudinal grade. Add the mountain ABOVE it in eight-metre
//! courses, so driving under the ridge never samples the roof as ground.
use super::{Axis, Block, Pos, STONE, Section};
use crate::world::terrain::grade;

fn bore() -> Axis {
    Axis::new((-2645.36, 7648.63), (-2594.03, 7815.52))
}

const BAYS: usize = 22;
const WALL: f32 = 9.5;
const ROCK: [(f32, f32, u32); 4] = [
    (13., 1., 0x646467),
    (22., 0.75, 0x797678),
    (33., 0.49, 0x8c8680),
    (44., 0.26, 0x77736c),
];

struct Course {
    a: f32,
    b: f32,
    ceiling: f32,
    rise: f32,
}
impl Course {
    fn new(axis: Axis, i: usize) -> Self {
        let step = axis.len / BAYS as f32;
        let a = i as f32 * step;
        let p = axis.point(a + step * 0.5, 0., 0.);
        let t = (i as f32 + 0.5) / BAYS as f32;
        Self {
            a,
            b: a + step,
            ceiling: grade(p.x, p.z) + 6.,
            rise: 3. + 35. * (4. * t * (1. - t)).powi(2),
        }
    }
}

pub(super) fn section(x: f32, z: f32, pad: f32) -> Option<Section> {
    if !(7600. ..=7860.).contains(&z) || !(-2700. ..=-2540.).contains(&x) {
        return None;
    }
    let axis = bore();
    let (u, v) = axis.local(x, z);
    if u < -pad || u > axis.len + pad {
        return None;
    }
    let &(_, factor, _) = ROCK.iter().find(|(edge, _, _)| v.abs() <= edge + pad)?;
    let i = ((u / axis.len * BAYS as f32) as usize).min(BAYS - 1);
    let bay = Course::new(axis, i);
    Some(Section {
        top: bay.ceiling + factor * bay.rise,
        soffit: bay.ceiling - 0.03,
        fill: v.abs() >= WALL - 0.09 - pad,
        rail: 0.,
        foot_only: false,
    })
}

pub(super) fn emit(eye: Pos, out: &mut Vec<Block>) {
    let axis = bore();
    if eye.dist(axis.point(axis.len * 0.5, 0., 0.)) > 1250. {
        return;
    }
    for i in 0..BAYS {
        let Course {
            a,
            b,
            ceiling,
            rise,
        } = Course::new(axis, i);
        let portal = i == 0 || i == BAYS - 1;
        axis.beam(
            out,
            (a, ceiling + rise),
            (b, ceiling + rise),
            0.,
            (WALL * 2., rise),
            ROCK[0].2,
        );
        for sign in [-1., 1.] {
            let mut inner = WALL;
            for (edge, factor, color) in ROCK {
                let y = ceiling + factor * rise;
                axis.beam(
                    out,
                    (a, y),
                    (b, y),
                    sign * (inner + edge) * 0.5,
                    (edge - inner, y - ceiling + 16.),
                    color,
                );
                inner = edge;
            }
            // A pale lining at the mouths, dark further inside. The stripe
            // and amber wayfinding markers sit flush with the traffic face.
            let v = sign * (WALL + 0.47);
            axis.beam(
                out,
                (a, ceiling),
                (b, ceiling),
                v,
                (1., 9.),
                if portal { STONE } else { 0x343c44 },
            );
            axis.beam(
                out,
                (a, ceiling - 4.),
                (b, ceiling - 4.),
                v,
                (1.08, 0.35),
                0xd5b26a,
            );
            axis.beam(
                out,
                (a + 1., ceiling - 1.),
                (a + 3., ceiling - 1.),
                v,
                (1.12, 0.22),
                0xffd671,
            );
        }
        axis.beam(
            out,
            (a, ceiling + 0.9),
            (b, ceiling + 0.9),
            0.,
            (WALL * 2. + 1., 0.93),
            if portal { STONE } else { 0x28343d },
        );
    }
}
