//! Static silhouettes between the individual elevations and the terrain horizon.
//! Compile once from the same lots and road survey, never from camera-relative
//! noise. Split seats share the cache; neither needs to walk the region index.
use super::*;
use std::sync::LazyLock;

pub(super) const DETAIL: f32 = 1050.;
const REACH: f32 = 3400.;

pub(super) fn detail_radius(h: House) -> f32 {
    if h.modern() {
        // Beyond the street elevations, only the pavilion changes at this
        // handoff. Its span scales with the lot, not the tower height. Keep
        // the 392 m minimum and give wide roofs more time in full section.
        // Both skyline traversal and the cache use this same centre radius.
        (392. + 6. * (h.w().max(h.d()) - 24.).max(0.)).min(DETAIL)
    } else {
        (340. + h.floors as f32 * 52.).min(DETAIL)
    }
}

// The last landmark sections are view-independent beyond the tower fins
// (950 m). Keep them through the renderer's far plane: the former 4 km cut
// could remove an entire tower while still in view from the high divide.
pub(super) fn landmarks(eye: Pos, out: &mut Vec<Block>) {
    const STATIC: f32 = 1000.;
    static PROFILES: LazyLock<Vec<(House, Vec<Block>)>> = LazyLock::new(|| {
        sites()
            .iter()
            .map(|&h| {
                let mut blocks = Vec::new();
                monuments::emit(h, h.point(0., h.c.y, -h.d() * 0.5 - STATIC), &mut blocks);
                (h, blocks)
            })
            .collect()
    });
    for (h, profile) in PROFILES.iter() {
        let d = h.distance_to_edge(eye);
        if d >= STATIC {
            out.extend_from_slice(profile);
        } else if d >= 110. {
            monuments::emit(*h, eye, out);
        }
    }
}

struct Mass {
    block: Block,
    roof: Option<Block>,
    start: f32,
    end: f32,
}

// Sloped roof sheets carry most of their rise on the local X axis.
fn peak(b: &Block) -> f32 {
    let (s, c) = b.roll.sin_cos();
    let (p, q) = b.pitch.sin_cos();
    b.pos.y + 0.5 * ((s.abs() * b.size.x + c.abs() * b.size.y) * q.abs() + p.abs() * b.size.z)
}

fn mass(h: House, parts: &mut Vec<Block>) -> Mass {
    // Sample the actual last elevation once. This includes address variants,
    // quarter overrides and the occupied terrace above the last floor.
    parts.clear();
    let start = detail_radius(h);
    if h.modern() {
        frontages::emit(h, h.point(0., h.c.y, -start), parts);
    } else {
        architecture::silhouette(h, parts);
    }
    let deck = h.y(h.floors);
    let ridge = parts.iter().map(peak).fold(deck, f32::max);
    // Keep the largest shaped section (including its orientation and offset).
    // For sheet-built roofs use a single transverse ridge instead of a flat box.
    let area = |b: &Block| b.size.x * b.size.z;
    let mut roof = parts
        .iter()
        .filter(|b| b.shape != Shape::Box && b.pos.y > deck)
        .max_by(|a, b| area(a).total_cmp(&area(b)))
        .copied();
    let eaves = if let Some(b) = &roof {
        (b.pos.y - b.size.y * 0.5).max(deck)
    } else if h.modern() {
        let mut cap = Block::new(h.c, h.d() + 1., 1., h.w() + 1., parts.last().unwrap().color)
            .shaped(Shape::Hip);
        cap.yaw = h.yaw + std::f32::consts::FRAC_PI_2;
        roof = Some(cap);
        // The upright end screens terminate at the spring line.
        parts
            .iter()
            .filter(|b| b.pos.y > deck && b.pos.y - b.size.y * 0.5 <= deck && b.roll == 0.)
            .map(peak)
            .fold(deck, f32::max)
    } else {
        ridge
    };
    if let Some(cap) = &mut roof {
        cap.size.y = ridge - eaves;
        cap.pos.y = (ridge + eaves) * 0.5;
    }
    let foot = h.c.y - 3.;
    let mut block = Block::new(
        Pos::new(h.c.x, (foot + eaves) * 0.5, h.c.z),
        h.w(),
        eaves - foot,
        h.d(),
        parts[0].color,
    );
    block.yaw = h.yaw;
    let end = REACH - 700. + (h.seed % 700) as f32 + (h.floors.min(10) as f32 * 45.);
    Mass {
        block,
        roof,
        start,
        end,
    }
}

static CITY: LazyLock<Vec<Mass>> = LazyLock::new(|| {
    let mut city = Vec::new();
    let mut parts = Vec::new();
    for i in -63..63 {
        for j in -50..50 {
            for &h in settlement::lots(i, j) {
                if h.landmark().is_some() {
                    continue;
                }
                city.push(mass(h, &mut parts));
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
        // Use the same hypot as skyline at the inclusive boundary, not a
        // separately rounded squared comparison. Reject distant lots cheaply.
        if d2 >= m.end * m.end {
            continue;
        }
        const BAND: f32 = 240.;
        let d = if d2 > (m.start + BAND).powi(2) {
            m.start + BAND
        } else {
            x.hypot(z)
        };
        if d < m.start {
            continue;
        }
        let mut body = m.block;
        if let Some(mut roof) = m.roof {
            // Converge on one volume halfway between eaves and ridge. Only
            // a narrow annulus pays for a second block; no abrupt roof loss.
            let fold = ((d - m.start) / BAND).min(1.);
            let lift = roof.size.y * 0.5 * fold;
            body.size.y += lift;
            body.pos.y += lift * 0.5;
            roof.size.y *= 1. - fold;
            if roof.size.y > 0.01 {
                out.push(roof);
            }
        }
        out.push(body);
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
fn ordinary_pavilion_lod_tracks_span_instead_of_storeys() {
    let lot = House {
        c: Pos::new(410., 0., 95.),
        yaw: 0.5,
        sx: 1.,
        sz: 1.,
        floors: 2,
        seed: 22,
    };
    let tower = House { floors: 27, ..lot };
    let wide = House { sx: 1.6, ..tower };
    assert_eq!(detail_radius(lot), detail_radius(tower));
    assert!(detail_radius(wide) > detail_radius(tower));
    let mut parts = Vec::new();
    for h in [lot, tower, wide] {
        let m = mass(h, &mut parts);
        assert_eq!(m.start, detail_radius(h));
        assert!((392. ..500.).contains(&m.start));
        assert!(m.roof.is_some());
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
            } else if b.shape == Shape::Box {
                // Only the body is centred on the lot; a ridge can be offset.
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

#[test]
fn landmark_profiles_cross_cache_and_old_horizon_once() {
    let mut expected = Vec::new();
    let mut sky = Vec::new();
    for &h in sites() {
        for range in [999., 1001., 3999., 4001.] {
            let eye = h.point(h.w() * 0.5 + range, h.c.y, 0.);
            expected.clear();
            sky.clear();
            monuments::emit(h, eye, &mut expected);
            super::skyline(eye, &mut sky);
            assert!(!expected.is_empty());
            let same = |a: &Block, b: &Block| {
                a.pos == b.pos
                    && a.size == b.size
                    && a.shape == b.shape
                    && a.color == b.color
                    && a.yaw == b.yaw
                    && a.pitch == b.pitch
                    && a.roll == b.roll
            };
            for part in &expected {
                let count = |blocks: &[Block]| blocks.iter().filter(|b| same(b, part)).count();
                assert_eq!(count(&sky), count(&expected), "{h:?} {range} {part:?}");
            }
        }
    }
}

#[test]
fn ordinary_profiles_keep_their_wall_and_ridge_at_handoff() {
    let mut sections = Vec::new();
    let mut shapes = std::collections::BTreeSet::new();
    for m in CITY.iter() {
        let p = m.block.pos;
        let h = settlement::lots(cell(p.x), cell(p.z))
            .iter()
            .copied()
            .find(|h| h.c.x == p.x && h.c.z == p.z)
            .unwrap();
        assert!(h.landmark().is_none());
        if !h.modern() {
            continue;
        }
        sections.clear();
        frontages::emit(h, h.point(m.start - 1., h.c.y, 0.), &mut sections);
        assert_eq!(m.block.color, sections[0].color);
        let roof = m.roof.unwrap();
        assert!(roof.size.y > 0.);
        assert!((peak(&m.block) - (roof.pos.y - roof.size.y * 0.5)).abs() < 0.001);
        let high = sections.iter().map(peak).fold(h.c.y, f32::max);
        assert!((peak(&roof) - high).abs() < 0.001, "{h:?}");
        shapes.insert(roof.shape as u8);
    }
    for shape in [Shape::Hip, Shape::Vault, Shape::Bevel] {
        assert!(shapes.contains(&(shape as u8)), "{shape:?}");
    }
}
