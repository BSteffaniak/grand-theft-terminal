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

// The city has dropped junction tables. Outside it, stop a little way
// back from the fork, where both gravel shoulders have regained their
// width. Never join two asphalt endpoints or paint across a rail cut.
pub(super) static FORKS: LazyLock<Vec<[Point; 2]>> = LazyLock::new(|| crossings(true));
pub(super) static OUTER: LazyLock<Vec<[Point; 2]>> = LazyLock::new(|| crossings(false));

fn crossings(suburban: bool) -> Vec<[Point; 2]> {
    terrain::junction_arms(suburban)
        .into_iter()
        .filter_map(|(route, mut i, step)| {
            let node = route[i];
            // Keep the Basalt Pass saddle unmarked. Set all four arms
            // (including both Belts) back onto the separate approaches.
            let setback: f32 = if (node.x, node.z) == (-1185., 1515.) {
                45.
            } else {
                // Start just beyond the 7.7 m pedestrian line. The landing
                // checks below still reject paint that ends in a travel lane.
                8.
            };
            loop {
                let a = route[i];
                i = i.checked_add_signed(step)?;
                let b = *route.get(i)?;
                let x = (a.x + b.x) * 0.5;
                let z = (a.z + b.z) * 0.5;
                let run = (node.x - x).hypot(node.z - z);
                // Keep the full 32 m approach available at acute forks.
                if run > (setback + 23.).max(32.) {
                    return None;
                }
                if run < setback || a.dist(b) < 0.01 {
                    continue;
                }
                let (dx, dz) = ((b.z - a.z) / a.dist(b), (a.x - b.x) / a.dist(b));
                let landings = [-7., 7.].map(|d| (x + d * dx, z + d * dz));
                if landings
                    .iter()
                    .all(|&(u, v)| road_distance(u, v) > 6.98 && !terrain::downtown(u, v))
                    && (-8..=8)
                        .all(|k| !crate::transit::trench(x + k as f32 * dx, z + k as f32 * dz))
                {
                    return Some(landings);
                }
            }
        })
        .collect()
}

static INDEX: LazyLock<BTreeMap<Bin, Vec<Run>>> = LazyLock::new(|| {
    let mut index = BTreeMap::<Bin, Vec<Run>>::new();
    // Restrict extra junction paint to the carriageway. A transverse
    // crossing joins the shoulders, not a new culvert into the ditch.
    let crossings = FORKS
        .iter()
        .chain(OUTER.iter())
        .chain(detours::TABLES.iter())
        .map(|&[(x, z), (u, v)]| {
            let dx = (u - x) * (1.2 / 14.);
            let dz = (v - z) * (1.2 / 14.);
            [(x + dx, z + dz), (u - dx, v - dz)]
        })
        .collect::<Vec<_>>();
    for path in PATHS
        .iter()
        .chain(APRONS)
        .copied()
        .chain(crossings.iter().map(|p| p.as_slice()))
    {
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
