//! Called once from view::blocks alongside the near modern shell. The
//! ordinary two-metre terrain grid cannot resolve individual risers.
use super::*;
use settlement::foundations::{HALF, LANDING, get};

pub(super) fn emit(h: House, out: &mut Vec<Block>) {
    let Some(pad) = get(h) else { return };
    let walls = pad.walls(h);
    if walls.is_empty() && pad.steps.is_none() {
        return;
    }
    let trim = h.style().trim;
    let mut slab = |x, z, w, d, bottom: f32, top: f32, color| {
        let mut b = Block::new(
            h.point(x, (bottom + top) * 0.5, z),
            w,
            top - bottom,
            d,
            color,
        );
        b.yaw = h.yaw;
        out.push(b);
    };
    for wall in walls {
        let top = h.c.y.max(wall.soil);
        let foot = h.c.y.min(wall.soil) - 0.18;
        let stone = if wall.soil > h.c.y {
            0x766f63
        } else {
            0x817d74
        };
        slab(wall.x, wall.z, wall.w, wall.d, foot, top - 0.07, stone);
        slab(
            wall.x,
            wall.z,
            wall.w,
            wall.d,
            top - 0.07,
            top + 0.015,
            trim,
        );
    }
    if let Some(f) = pad.steps {
        let front = -h.d() * 0.5;
        for i in 0..f.count {
            let z = front - LANDING - (i as f32 + 0.5) * f.run;
            let y = h.c.y + (i + 1) as f32 * f.rise;
            let p = h.point(f.x, y, z);
            let foot = terrain::grade(p.x, p.z).min(y - f.rise.abs()) - 0.12;
            slab(f.x, z, HALF * 2., f.run, foot, y + 0.015, 0xaca79a);
            let lip = z + f.rise.signum() * (f.run - 0.065) * 0.5;
            slab(f.x, lip, HALF * 2., 0.065, y + 0.015, y + 0.023, trim);
        }
    }
}

#[test]
fn hillside_masonry_and_treads_reach_the_ground() {
    let mut blocks = Vec::new();
    let mut stairs = false;
    let mut retaining = false;
    for i in settlement::CELLS {
        for j in settlement::CELLS {
            for &h in settlement::lots(i, j) {
                let Some(pad) = get(h) else { continue };
                blocks.clear();
                emit(h, &mut blocks);
                let walls = pad.walls(h);
                assert_eq!(
                    blocks.len(),
                    2 * (walls.len() + pad.steps.map_or(0, |f| f.count))
                );
                for (i, pair) in blocks.as_chunks::<2>().0.iter().enumerate() {
                    let [base, cap] = [pair[0], pair[1]];
                    assert_eq!(base.yaw, h.yaw);
                    let bottom = base.pos.y - base.size.y * 0.5;
                    let top = cap.pos.y + cap.size.y * 0.5;
                    if let Some(wall) = walls.get(i) {
                        assert!(bottom < wall.soil.min(h.c.y));
                        assert!(top >= wall.soil.max(h.c.y));
                        retaining = true;
                    } else {
                        let y = height(base.pos.x, base.pos.z);
                        assert!(bottom < y && (top - y).abs() < 0.03);
                        stairs = true;
                    }
                }
                if stairs && retaining {
                    return;
                }
            }
        }
    }
    panic!("expected both retaining walls and hillside access");
}
