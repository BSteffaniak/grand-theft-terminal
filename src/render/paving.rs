//! Cut paving into the graded triangles rather than raising decals above them.
use super::{Mesh, Pos, horizon, mix, rgb, world};
use std::{collections::BTreeMap, sync::OnceLock};

// Only shared survey stakes are junctions. Do not connect neighbouring routes
// by proximity: the end of one polyline may be on a different street.
pub(super) fn junctions(tx: i32, tz: i32) -> Vec<Pos> {
    static STAKES: OnceLock<Vec<Pos>> = OnceLock::new();
    let all = STAKES.get_or_init(|| {
        let mut seen = BTreeMap::new();
        let mut nodes = Vec::new();
        for (id, (_, route)) in world::road_routes().enumerate() {
            for &p in route {
                if !world::downtown(p.x, p.z) {
                    continue;
                }
                let key = ((p.x * 100.).round() as i32, (p.z * 100.).round() as i32);
                let (first, added) = seen.entry(key).or_insert((id, false));
                if *first != id && !*added {
                    nodes.push(p);
                    *added = true;
                }
            }
        }
        nodes
    });
    let cx = (tx * 40 + 20) as f32;
    let cz = (tz * 40 + 20) as f32;
    all.iter()
        .copied()
        .filter(|p| (p.x - cx).abs() < 32. && (p.z - cz).abs() < 32.)
        .collect()
}

const ASPHALT: u32 = 0x464e59;
const ZEBRA: u32 = 0xddd8c7;
const CENTRE: u32 = 0xffbf54;

pub(super) fn panel(
    mesh: &mut Mesh,
    offsets: &[f32],
    ids: [u32; 4],
    x: f32,
    z: f32,
    d: f32,
    nodes: &[Pos],
) {
    let urban = world::downtown(x, z);
    let [p, q, r, s] = ids.map(|i| mesh.vertices()[i as usize].position);
    let height = ((p.y + q.y + r.y + s.y) * 0.25) as f32;
    let land = if let Some(finish) = world::finish(x, z, d) {
        finish.color(x, z)
    } else if urban {
        if d < 12. {
            0x978568
        } else {
            mix(0x497960, 0xa0ad6f, ((height + 12.) / 104.).clamp(0., 1.))
        }
    } else {
        let slope = ((q.y - p.y + r.y - s.y) / (2. * (q.x - p.x)))
            .hypot((s.y - p.y + r.y - q.y) / (2. * (s.z - p.z)));
        horizon::material(x, z, height, slope as f32)
    };
    let verge = if urban {
        0xaaa398
    } else {
        mix(land, 0xa08b71, 0.72)
    };
    let mut color = land;
    if d <= 11. {
        let distance2 = nodes
            .iter()
            .map(|p| (p.x - x).powi(2) + (p.z - z).powi(2))
            .fold(f32::INFINITY, f32::min);
        // Reserve the intersection box; at each approach, zebra bars follow
        // signed cross-street offsets, not world X/Z or an assumed compass heading.
        let along2 = distance2 - d * d;
        let cross = urban && (64.0..100.).contains(&along2);
        let center = if along2 < 100. { ASPHALT } else { CENTRE };
        let wear = if cross {
            ZEBRA
        } else if urban {
            0x404752
        } else {
            ASPHALT
        };
        let curb = if urban { 0xd1c7b4 } else { verge };
        let bands = [
            (-9., land),
            (-6.6, verge),
            (-6., curb),
            (-5.62, 0x343b47),
            (-5.42, 0xdcd6bf),
            (-4., ASPHALT),
            (-3., wear),
            (-2., ASPHALT),
            (-1., wear),
            (-0.16, ASPHALT),
            (0.16, center),
            (1., ASPHALT),
            (2., wear),
            (3., ASPHALT),
            (4., wear),
            (5.42, ASPHALT),
            (5.62, 0xdcd6bf),
            (6., 0x343b47),
            (6.6, curb),
            (9., verge),
            (f32::INFINITY, land),
        ];
        let values = ids.map(|i| offsets[i as usize]);
        let lo = values.into_iter().fold(f32::INFINITY, f32::min);
        let hi = values.into_iter().fold(f32::NEG_INFINITY, f32::max);
        // Signed distances can flip abruptly where two different roads win.
        // The unsigned survey is still continuous: never stripe that boundary.
        color = if d <= 6. {
            ASPHALT
        } else if d <= 9. {
            verge
        } else {
            land
        };
        if hi - lo <= 3. && lo < 9. && hi > -9. {
            let start = bands.partition_point(|&(limit, _)| limit <= lo);
            color = bands[start].1;
            if hi > bands[start].0 {
                let [a, b, c, d] = ids;
                for tri in [[a, b, c], [a, c, d]] {
                    cut(mesh, offsets, tri, &bands[start..]);
                }
                return;
            }
        }
    }
    let [a, b, c, d] = ids;
    let paint = rgb(color).rgb();
    mesh.push_triangle([a, b, c], paint);
    mesh.push_triangle([a, c, d], paint);
}

// Clipping a triangle by parallel bands leaves at most five vertices. Keep
// both sides of a cut on the same plane and reuse the intersection vertices.
fn cut(mesh: &mut Mesh, offsets: &[f32], tri: [u32; 3], bands: &[(f32, u32)]) {
    let mut poly = [(0, 0.); 5];
    poly[..3].copy_from_slice(&tri.map(|id| (id, offsets[id as usize])));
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
