//! Cut paint and curbs into the terrain triangles at signed road offsets.
//! The inserted vertices lie on the original planes, so no decals can float.
use super::{Mesh, rgb};

pub(super) fn curve(mesh: &mut Mesh, offsets: &[f32], ids: [u32; 4], shoulder: u32) -> bool {
    let values = ids.map(|id| offsets[id as usize]);
    let lo = values.into_iter().fold(f32::INFINITY, f32::min);
    let hi = values.into_iter().fold(f32::NEG_INFINITY, f32::max);
    // A discontinuity means different nearest alignments or an end cap.
    if hi - lo > 3. || lo > 9. || hi < -9. {
        return false;
    }
    let bands = [
        (-9., shoulder),
        (-6., 0xaaa398),
        (-5.62, 0x343b47),
        (-5.42, 0xdcd6bf),
        (-0.16, 0x464e59),
        (0.16, 0xffbf54),
        (5.42, 0x464e59),
        (5.62, 0xdcd6bf),
        (6., 0x343b47),
        (9., 0xaaa398),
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
