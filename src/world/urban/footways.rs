//! Public cut-throughs and marked crossings. The same metre survey drives
//! paving, road markings and waypoint proposals. Never grant motion here.
use super::*;

type Point = (f32, f32);
pub(super) const PATHS: &[&[Point]] = include!("../../../data/footways.in");
pub(in crate::world) const APRONS: &[&[Point]] = include!("../../../data/platforms.in");
const RADIUS: f32 = 1.6;

struct Run {
    x: f32,
    z: f32,
    dx: f32,
    dz: f32,
    length: f32,
}

static INDEX: LazyLock<BTreeMap<Bin, Vec<Run>>> = LazyLock::new(|| {
    let mut index = BTreeMap::<Bin, Vec<Run>>::new();
    for path in PATHS.iter().chain(APRONS) {
        for pair in path.windows(2) {
            let [(x, z), (u, v)] = [pair[0], pair[1]];
            let length = (u - x).hypot(v - z);
            for b in bins(
                (x + u) * 0.5,
                (z + v) * 0.5,
                (x - u).abs() * 0.5 + RADIUS,
                (z - v).abs() * 0.5 + RADIUS,
            ) {
                index.entry(b).or_default().push(Run {
                    x,
                    z,
                    dx: (u - x) / length,
                    dz: (v - z) / length,
                    length,
                });
            }
        }
    }
    index
});

pub(super) fn contains(x: f32, z: f32) -> bool {
    INDEX.get(&bin(x, z)).is_some_and(|runs| {
        runs.iter().any(|r| {
            let (u, v) = (x - r.x, z - r.z);
            let along = (u * r.dx + v * r.dz).clamp(0., r.length);
            (u - along * r.dx).powi(2) + (v - along * r.dz).powi(2) <= RADIUS * RADIUS
        })
    })
}
