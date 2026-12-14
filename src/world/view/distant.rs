//! Static silhouettes between the individual elevations and the terrain horizon.
//! Compile once from the same lots and road survey, never from camera-relative
//! noise. Split seats share the cache; neither needs to walk the region index.
use super::*;
use std::sync::LazyLock;

pub(super) const DETAIL: f32 = 1050.;
const REACH: f32 = 3400.;

pub(super) fn detail_radius(h: House) -> f32 {
    (340. + h.floors as f32 * 52.).min(DETAIL)
}

struct Mass {
    block: Block,
    start: f32,
    end: f32,
}

static CITY: LazyLock<Vec<Mass>> = LazyLock::new(|| {
    let mut city = Vec::new();
    for i in -63..63 {
        for j in -50..50 {
            for &h in settlement::lots(i, j) {
                if h.landmark().is_some() {
                    continue;
                }
                let color = match neighborhood(h.c) {
                    "Old Town" => 0xb47c5c,
                    "Chinatown" => 0xbd8b67,
                    "Exchange" => 0x61818e,
                    "University" => 0x985948,
                    "Docklands" => 0x824e42,
                    "Hill Country" => 0x99775e,
                    _ if h.seed & 1 == 0 => 0xbd906d,
                    _ => 0x9a9083,
                };
                // Fold the pitched roof into the volume. Embed a short skirt
                // in the coarser terrain so the uphill edge cannot show sky.
                let top = h.y(h.floors) + 1.8;
                let foot = h.c.y - 3.;
                let mut b = Block::new(
                    Pos::new(h.c.x, (top + foot) * 0.5, h.c.z),
                    h.w() + 1.,
                    top - foot,
                    h.d() + 1.,
                    color,
                );
                b.yaw = h.yaw;
                // Stagger the final loss of small roofs, retain the significant
                // profiles past the last inspection distance.
                let end = REACH - 700. + (h.seed % 700) as f32 + (h.floors.min(10) as f32 * 45.);
                city.push(Mass {
                    block: b,
                    start: detail_radius(h),
                    end,
                });
            }
        }
    }
    city
});

// The renderer lays nine 40m tiles across. Clip to that same square, not a
// player-centred circle which would draw asphalt across the detailed corners.
const EDGE: f32 = 180.;
static ROADS: LazyLock<Vec<Block>> = LazyLock::new(|| {
    let mut strips = Vec::new();
    for (_, route) in road_routes() {
        let Some(&first) = route.first() else {
            continue;
        };
        let mut a = first;
        a.y = height(a.x, a.z);
        for (i, &p) in route.iter().enumerate().skip(1) {
            let run = a.dist(p);
            if run < 1. {
                continue;
            }
            // Keep long chords on straights, shorten them in bends before
            // they can cut through frontage lots. The survey spacing is ~3m.
            if run < 68. && i + 1 < route.len() {
                let next = route[i + 1];
                let dx = next.x - p.x;
                let dz = next.z - p.z;
                let cross = (p.x - a.x) * dz - (p.z - a.z) * dx;
                if cross.abs() < 7. * dx.hypot(dz) || run < 16. {
                    continue;
                }
            }
            let b = Pos::new(p.x, height(p.x, p.z), p.z);
            let dy = b.y - a.y;
            let mut strip = Block::new(
                Pos::new(
                    (a.x + b.x) * 0.5,
                    (a.y + b.y) * 0.5 - 0.33,
                    (a.z + b.z) * 0.5,
                ),
                13.,
                1.2,
                run.hypot(dy) + 2.,
                0x464e59,
            );
            strip.pitch = dy.atan2(run);
            strip.yaw = (b.x - a.x).atan2(b.z - a.z);
            strips.push(strip);
            a = b;
        }
    }
    strips
});

pub(super) fn emit(eye: Pos, out: &mut Vec<Block>) {
    for m in CITY.iter() {
        let x = m.block.pos.x - eye.x;
        let z = m.block.pos.z - eye.z;
        let d2 = x * x + z * z;
        if d2 >= m.start * m.start && d2 < m.end * m.end {
            out.push(m.block);
        }
    }
    let tile = |v: f32| (v / 40.).floor() * 40. + 20.;
    let (cx, cz) = (tile(eye.x), tile(eye.z));
    for &road in ROADS.iter() {
        let x = road.pos.x - cx;
        let z = road.pos.z - cz;
        if x * x + z * z > REACH * REACH {
            continue;
        }
        let range = x.abs().max(z.abs());
        if range > EDGE + road.size.z * 0.5 {
            out.push(road);
            continue;
        }
        if range < EDGE - road.size.z * 0.5 {
            continue;
        }
        let axis = Pos::new(0., 0., 1.).rotated(road.yaw, road.pitch, 0.);
        // Intersect the segment with both tile-square slabs. Only the two
        // disjoint tails outside that interval belong to the horizon.
        let half = road.size.z * 0.5;
        let mut lo = -half;
        let mut hi = half;
        for (p, v) in [(x, axis.x), (z, axis.z)] {
            if v.abs() < 0.0001 {
                if p.abs() > EDGE {
                    lo = half;
                }
            } else {
                let a = (-EDGE - p) / v;
                let b = (EDGE - p) / v;
                lo = lo.max(a.min(b));
                hi = hi.min(a.max(b));
            }
        }
        if lo >= hi {
            out.push(road);
            continue;
        }
        for (a, b) in [(-half, lo), (hi, half)] {
            if b - a > 0.1 {
                let mut cut = road;
                let shift = (a + b) * 0.5;
                cut.pos.x += axis.x * shift;
                cut.pos.y += axis.y * shift;
                cut.pos.z += axis.z * shift;
                cut.size.z = b - a;
                out.push(cut);
            }
        }
    }
}

#[test]
fn skyline_cache_budget_and_tile_handoff() {
    let mut blocks = Vec::new();
    let mut peak = 0;
    for h in sites() {
        blocks.clear();
        emit(h.c, &mut blocks);
        peak = peak.max(blocks.len());
        let relative = |v: f32, c: f32| (v - (c / 40.).floor() * 40. - 20.).abs();
        for b in &blocks {
            let p = b.pos;
            if b.color == 0x464e59 {
                for t in [-0.5, 0., 0.5] {
                    let v = Pos::new(0., 0., b.size.z * t).rotated(b.yaw, b.pitch, 0.);
                    assert!(
                        relative(p.x + v.x, h.c.x).max(relative(p.z + v.z, h.c.z)) >= EDGE - 0.01
                    );
                }
            } else {
                assert!(p.dist(h.c) >= 392.);
            }
        }
    }
    eprintln!(
        "{} lots, {} strips; peak {peak} distant blocks at landmarks",
        CITY.len(),
        ROADS.len()
    );
    assert!(peak > 0 && CITY.len() + ROADS.len() < 5000);
}
