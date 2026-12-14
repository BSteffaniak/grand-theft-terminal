//! Clip the same cross-section used for ground contact into graded triangles.
use super::{Mesh, horizon, rgb};
use crate::world::urban::{self, Finish, Use, streets::LANE_EDGE};

const ZEBRA: u32 = 0xddd8c7;
const CENTRE: u32 = 0xffbf54;

// At a nearest-road bisector the sign can jump but the distance is continuous.
// Fold only edge panels: never infer a direction for stop or centre paint.
fn fold(values: [f32; 4]) -> bool {
    values.iter().all(|v| v.abs() >= 5.)
        && values.iter().any(|v| *v < 0.)
        && values.iter().any(|v| *v > 0.)
}

fn border(finish: Finish, x: f32, z: f32) -> (f32, u32) {
    // Header courses follow the surveyed footway, not a world-axis grid.
    match finish {
        Finish::Brick => (0.42, 0x763e34),
        Finish::Stone => (0.32, 0x575d64),
        _ => match crate::world::neighborhood(super::Pos::new(x, 0., z)) {
            "Old Town" => (0.38, 0x796956),
            "University" => (0.32, 0x965548),
            "Exchange" => (0.26, 0x627381),
            _ => (0.21, 0x92897c),
        },
    }
}

pub(super) fn panel(mesh: &mut Mesh, offsets: &[f32], ids: [u32; 4], x: f32, z: f32, d: f32) {
    let (face, section) = urban::paving(x, z, d);
    if face.usage == Use::RailCut {
        return;
    }
    let natural = || {
        let [p, q, r, s] = ids.map(|i| mesh.vertices()[i as usize].position);
        let height = ((p.y + q.y + r.y + s.y) * 0.25) as f32;
        let slope = ((q.y - p.y + r.y - s.y) / (2. * (q.x - p.x)))
            .hypot((s.y - p.y + r.y - q.y) / (2. * (s.z - p.z)));
        horizon::material(x, z, height, slope as f32)
    };
    let color = |g: urban::Ground| match g.usage {
        Use::Field | Use::Park => natural(),
        Use::Curb => 0xd1c7b4,
        Use::Cycle => 0x97554a,
        Use::Ditch => 0x675c40,
        _ => g.material.color(x, z),
    };
    let [a, b, c, e] = ids;
    if let Some(section) = section {
        let values = ids.map(|i| offsets[i as usize]);
        let folded = fold(values);
        let values = if folded { values.map(f32::abs) } else { values };
        let lo = values.into_iter().fold(f32::INFINITY, f32::min);
        let hi = values.into_iter().fold(f32::NEG_INFINITY, f32::max);
        // Signed offsets jump at the bisector of unrelated alignments.
        // Do not interpolate a stripe or a phantom road across that jump.
        if hi - lo <= 3. {
            let road = color(section.lanes);
            let bar = if section.lanes.usage == Use::Crossing {
                ZEBRA
            } else {
                road
            };
            let stop = if section.stop { 0xece5cf } else { road };
            let inbound = if section.stop { stop } else { bar };
            let center = if section.center { CENTRE } else { road };
            let line = if section.lanes.material == Finish::Setts {
                road
            } else {
                0xdcd6bf
            };
            let [(g, gutter), (k, curb), (t, touch), (w, walk), (m, margin)] =
                section.strips.map(|(r, g)| (r, color(g)));
            let land = if lo < -m || hi >= m {
                color(urban::hinterland(x, z, d))
            } else {
                margin
            };
            let (width, trim) = if section.strips[3].1.usage == Use::Sidewalk
                && section.strips[2].1.usage != Use::Drop
            {
                border(section.strips[3].1.material, x, z)
            } else {
                (0.25, walk)
            };
            let bands = [
                (-m, land),
                (-w, margin),
                (-t - width, walk),
                (-t, trim),
                (-k, touch),
                (-g, curb),
                (-LANE_EDGE, gutter),
                (-5.42, line),
                (-5., stop),
                (-4., inbound),
                (-3., stop),
                (-2., inbound),
                (-1., stop),
                (-0.16, inbound),
                (0.16, center),
                (1., bar),
                (2., road),
                (3., bar),
                (4., road),
                (5., bar),
                (5.42, road),
                (LANE_EDGE, line),
                (g, gutter),
                (k, curb),
                (t, touch),
                (t + width, trim),
                (w, walk),
                (m, margin),
                (f32::INFINITY, land),
            ];
            let start = bands.partition_point(|&(limit, _)| limit <= lo);
            if hi > bands[start].0 {
                for tri in [[a, b, c], [a, c, e]] {
                    cut(mesh, offsets, folded, tri, &bands[start..]);
                }
                return;
            }
            let paint = rgb(bands[start].1).rgb();
            mesh.push_triangle([a, b, c], paint);
            mesh.push_triangle([a, c, e], paint);
            return;
        }
    }
    let paint = rgb(color(face)).rgb();
    mesh.push_triangle([a, b, c], paint);
    mesh.push_triangle([a, c, e], paint);
}

// Clipping a triangle by parallel bands leaves at most five vertices. Keep
// both sides of a cut on the same plane and reuse the intersection vertices.
fn cut(mesh: &mut Mesh, offsets: &[f32], folded: bool, tri: [u32; 3], bands: &[(f32, u32)]) {
    let mut poly = [(0, 0.); 5];
    poly[..3].copy_from_slice(&tri.map(|id| {
        let v = offsets[id as usize];
        (id, if folded { v.abs() } else { v })
    }));
    let mut n = 3;
    for (index, &(limit, color)) in bands.iter().enumerate() {
        // Country shoulders and unmarked junctions share adjacent colors.
        // Avoid cutting geometry where there is no visible material change.
        if bands.get(index + 1).is_some_and(|next| next.1 == color) {
            continue;
        }
        let paint = rgb(color).rgb();
        let mut inner = [0; 5];
        let mut outer = [(0, 0.); 5];
        let (mut inside, mut outside) = (0, 0);
        let mut prev = poly[n - 1];
        for &cur in &poly[..n] {
            if (cur.1 < limit && prev.1 > limit) || (cur.1 > limit && prev.1 < limit) {
                let p = mesh.vertices()[prev.0 as usize].position;
                let q = mesh.vertices()[cur.0 as usize].position;
                let t =
                    (f64::from(limit) - f64::from(prev.1)) / (f64::from(cur.1) - f64::from(prev.1));
                let id = mesh.push_vertex(p.add_scaled(q - p, t), paint.unwrap());
                inner[inside] = id;
                inside += 1;
                outer[outside] = (id, limit);
                outside += 1;
            }
            if cur.1 <= limit {
                inner[inside] = cur.0;
                inside += 1;
            }
            if cur.1 >= limit {
                outer[outside] = cur;
                outside += 1;
            }
            prev = cur;
        }
        for i in 2..inside {
            mesh.push_triangle([inner[0], inner[i - 1], inner[i]], paint);
        }
        if outside < 3 || outer[..outside].iter().all(|p| p.1 == limit) {
            break;
        }
        poly = outer;
        n = outside;
    }
}

#[test]
fn bisector_preserves_edges_but_not_directional_paint() {
    assert!(fold([-6., 6.5, 7., -7.]));
    assert!(!fold([-1., 1., 1., -1.]));
    assert!(!fold([-6., -7., -7., -6.]));
    assert_ne!(
        border(Finish::Brick, -260., 100.),
        border(Finish::Stone, -720., -130.)
    );
}
