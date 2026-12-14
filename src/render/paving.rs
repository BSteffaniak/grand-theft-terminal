//! Cut paint and curbs into the terrain triangles at signed road offsets.
//! The inserted vertices lie on the original planes, so no decals can float.
use super::{Mesh, rgb};

pub(super) fn country(mesh: &mut Mesh, offsets: &[f32], ids: [u32; 4], x: f32, z: f32, d: f32) {
    let [p, q, r, s] = ids.map(|i| mesh.vertices()[i as usize].position);
    let slope = ((q.y - p.y + r.y - s.y) / (2. * (q.x - p.x)))
        .hypot((s.y - p.y + r.y - q.y) / (2. * (s.z - p.z)));
    let land =
        super::horizon::material(x, z, ((p.y + q.y + r.y + s.y) * 0.25) as f32, slope as f32);
    if d <= 11. && curve(mesh, offsets, ids, land, false) {
        return;
    }
    // Discontinuous signed offsets at route joins: fall back to continuous
    // unsigned distance, never to a phantom straight street or intersection.
    let color = if d <= 6. {
        0x464e59
    } else if d < 8. {
        0x978568
    } else {
        land
    };
    let [a, b, c, d] = ids;
    mesh.push_triangle([a, b, c], rgb(color).rgb());
    mesh.push_triangle([a, c, d], rgb(color).rgb());
}

pub(super) fn curve(
    mesh: &mut Mesh,
    offsets: &[f32],
    ids: [u32; 4],
    shoulder: u32,
    urban: bool,
) -> bool {
    let values = ids.map(|id| offsets[id as usize]);
    let lo = values.into_iter().fold(f32::INFINITY, f32::min);
    let hi = values.into_iter().fold(f32::NEG_INFINITY, f32::max);
    // A discontinuity means different nearest alignments or an end cap.
    if hi - lo > 3. || lo > 9. || hi < -9. {
        return false;
    }
    let verge = if urban {
        0xaaa398
    } else {
        super::mix(shoulder, 0xa08b71, 0.72)
    };
    let bands = [
        (-9., shoulder),
        (-6., verge),
        (-5.62, 0x343b47),
        (-5.42, 0xdcd6bf),
        (-0.16, 0x464e59),
        (0.16, 0xffbf54),
        (5.42, 0x464e59),
        (5.62, 0xdcd6bf),
        (6., 0x343b47),
        (9., verge),
        (f32::INFINITY, shoulder),
    ];
    let [a, b, c, d] = ids;
    for tri in [[a, b, c], [a, c, d]] {
        let mut poly = tri.map(|id| (id, offsets[id as usize])).to_vec();
        for (limit, color) in bands {
            if limit <= lo {
                continue;
            }
            let paint = rgb(color).rgb();
            let mut inner = Vec::with_capacity(5);
            let mut outer = Vec::with_capacity(5);
            let mut prev = *poly.last().unwrap();
            for &cur in &poly {
                if (cur.1 < limit && prev.1 > limit) || (cur.1 > limit && prev.1 < limit) {
                    let p = mesh.vertices()[prev.0 as usize].position;
                    let q = mesh.vertices()[cur.0 as usize].position;
                    let fraction = f64::from(limit - prev.1) / f64::from(cur.1 - prev.1);
                    let id = mesh.push_vertex(p.add_scaled(q - p, fraction), paint.unwrap());
                    inner.push(id);
                    outer.push((id, limit));
                }
                if cur.1 <= limit {
                    inner.push(cur.0);
                }
                if cur.1 >= limit {
                    outer.push(cur);
                }
                prev = cur;
            }
            for i in 2..inner.len() {
                mesh.push_triangle([inner[0], inner[i - 1], inner[i]], paint);
            }
            if outer.len() < 3 || outer.iter().all(|p| p.1 == limit) {
                break;
            }
            poly = outer;
        }
    }
    true
}
