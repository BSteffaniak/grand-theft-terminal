//! Redstone survey: 12 metres per unit, north at v=0. Never ask the road
//! compiler or terrain for heights: the regional grade pass calls us first.
//!
//! Civil deck schedule (world x,z, west to east; level at y=110; leave
//! elevation under each span untouched for the river):
//!   Bullion Bridge    (-6636, 944) -> (-6144, 1016)
//!   Foundry Bridge    (-6828, 212) -> (-6348, 68)
//!   Switchback Bridge (-6684,-1060) -> (-6108,-1180)
//! Regional survey: leave |u - river| <= 12 clear for -3 < v < 363.
//! East Claim Road in particular must turn east of the head of the cut
//! before joining Lode Canyon, e.g. via (-5840,2680), not (-6100,2790).
//! The Assay Flyover datum is 110 at (-7200,-740), including both ramps.

mod relief;
pub(crate) use relief::{elevation, water};

type Point = (i16, i16);
const ROADS: &[(&str, &[Point])] = include!("../../../data/geography/redstone.in");

fn world(point: Point) -> (f32, f32) {
    // These editor handles are rounded to whole diagram units. Preserve
    // the fractional survey stakes exactly, including at shared junctions.
    match point {
        (29, 150) => (-8656., 800.),
        (271, 150) => (-5744., 800.),
        (150, 29) => (-7200., 2256.),
        (150, 271) => (-7200., -656.),
        (167, 278) => (-7000., -740.), // Assay East Ramp
        (u, v) => (-9000. + 12. * u as f32, 2600. - 12. * v as f32),
    }
}

fn diagram(x: f32, z: f32) -> (f32, f32) {
    ((x + 9000.) / 12., (2600. - z) / 12.)
}

pub(super) fn streets(out: &mut Vec<super::Street>) {
    out.extend(
        ROADS
            .iter()
            .map(|&(name, line)| (name, line.iter().copied().map(world).collect())),
    );
}

// District limits follow the valley breaks and stop at the two canyon rims.
// Roads outside these polygons are rural, even inside the old city radius.
const DISTRICTS: &[(&str, &[Point])] = &[
    (
        "Old Redstone",
        &[
            (18, 44),
            (85, 26),
            (158, 22),
            (171, 38),
            (164, 82),
            (154, 105),
            (105, 116),
            (72, 127),
            (31, 114),
        ],
    ),
    (
        "Assay",
        &[
            (72, 127),
            (105, 116),
            (154, 105),
            (182, 98),
            (207, 141),
            (199, 183),
            (152, 192),
            (113, 200),
            (76, 176),
        ],
    ),
    (
        "Copper Heights",
        &[
            (39, 204),
            (83, 211),
            (138, 206),
            (143, 234),
            (128, 275),
            (78, 259),
            (62, 237),
        ],
    ),
    (
        "Mill Flats",
        &[
            (23, 129),
            (72, 127),
            (76, 176),
            (113, 200),
            (152, 192),
            (181, 190),
            (164, 216),
            (138, 206),
            (83, 211),
            (39, 204),
            (20, 162),
        ],
    ),
    (
        "Eastbank",
        &[
            (257, 97),
            (286, 99),
            (298, 147),
            (309, 184),
            (276, 192),
            (224, 181),
            (228, 139),
        ],
    ),
    (
        "Freight Yards",
        &[
            (224, 181),
            (276, 192),
            (309, 184),
            (312, 237),
            (279, 256),
            (237, 254),
            (211, 224),
        ],
    ),
    (
        "South Valley",
        &[
            (138, 206),
            (164, 216),
            (174, 249),
            (204, 290),
            (196, 313),
            (145, 289),
            (128, 275),
            (143, 234),
        ],
    ),
    (
        "South Valley",
        &[
            (211, 224),
            (237, 254),
            (279, 256),
            (312, 237),
            (321, 279),
            (294, 331),
            (235, 341),
            (235, 298),
            (201, 254),
        ],
    ),
    (
        "Redstone Quarry",
        &[
            (164, 82),
            (171, 38),
            (197, 24),
            (219, 61),
            (207, 91),
            (182, 98),
            (154, 105),
        ],
    ),
    (
        "Chalk Mesa",
        &[(291, 75), (322, 67), (351, 116), (309, 134), (286, 99)],
    ),
];

pub(crate) fn district(x: f32, z: f32) -> Option<&'static str> {
    let (u, v) = diagram(x, z);
    if !(18. ..=351.).contains(&u)
        || !(22. ..=341.).contains(&v)
        || relief::offset(u, v).abs() < 10.
    {
        return None;
    }
    DISTRICTS.iter().find_map(|&(name, polygon)| {
        let mut inside = false;
        let mut a = polygon[polygon.len() - 1];
        for &b in polygon {
            let (y, next) = (a.1 as f32, b.1 as f32);
            if (y > v) != (next > v) && u < a.0 as f32 + (v - y) * (b.0 - a.0) as f32 / (next - y) {
                inside = !inside;
            }
            a = b;
        }
        inside.then_some(name)
    })
}

#[test]
fn redstone_roadbeds_and_decks() {
    let mut spans = 0;
    for &(name, line) in ROADS {
        let bridge = name.ends_with(" Bridge");
        if bridge {
            spans += 1;
            assert_eq!(line.len(), 2);
            for &point in line {
                let (x, z) = world(point);
                assert_eq!(elevation(x, z), 110., "{name}");
            }
        }
        let mut wet = false;
        for pair in line.windows(2) {
            let (x, z) = world(pair[0]);
            let (a, b) = world(pair[1]);
            let length = (a - x).hypot(b - z);
            let steps = (length / 2.).ceil() as usize;
            let mut last = elevation(x, z);
            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                let (u, v) = (x + (a - x) * t, z + (b - z) * t);
                let y = elevation(u, v);
                if let Some(surface) = water(u, v) {
                    wet = true;
                    assert!(y <= surface + 0.001);
                }
                if !bridge {
                    assert!(
                        (y - last).abs() <= 0.07 * length / steps as f32,
                        "{name}: {u},{v}"
                    );
                }
                last = y;
            }
        }
        assert_eq!(wet, bridge, "{name}");
    }
    assert_eq!(spans, 3);
}

#[test]
fn valley_benches_keep_the_flyover_level() {
    let height = |p| {
        let (x, z) = world(p);
        elevation(x, z)
    };
    let assay = height((150, 150));
    let mills = height((140, 215));
    assert!(height((140, 110)) > assay + 5.);
    assert!(assay > mills + 8. && mills > 115.);
    for dx in [-140., 0., 140.] {
        for dz in [-6., 0., 6.] {
            assert_eq!(elevation(-7200. + dx, -740. + dz), 110.);
        }
    }
}

#[test]
fn redstone_wheel_clearance() {
    use crate::model::Pos;
    use crate::world::{drive_height, height, road_distance, road_routes, solid, surface};

    let mut checked = 0;
    let mut probes = 0;
    let mut peak = 0_f32;
    let mut failures = Vec::new();
    for (name, path) in road_routes() {
        if !ROADS.iter().any(|&(local, _)| local == name) {
            continue;
        }
        checked += 1;
        let bridge = name.ends_with(" Bridge");
        let road_y = |x, z| {
            if bridge {
                drive_height(x, z, f32::MAX)
            } else {
                height(x, z)
            }
        };
        for pair in path.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let len = a.dist(b);
            assert!((0.1..=5.).contains(&len), "{name}: {len}");
            let (dx, dz) = ((b.x - a.x) / len, (b.z - a.z) / len);
            for d in [-5., -2., 0., 2., 5.] {
                let (x, z) = (a.x - d * dz, a.z + d * dx);
                let y = road_y(x, z);
                let slope =
                    (road_y(x + dx * 0.5, z + dz * 0.5) - road_y(x - dx * 0.5, z - dz * 0.5)).abs();
                peak = peak.max(slope);
                probes += 1;
                let blocked = solid(Pos::new(x, y + 0.6, z));
                let paved = road_distance(x, z) <= 5.01 && surface(x, z).0 == 1.;
                let clear = water(x, z).is_none_or(|level| bridge && y > level);
                // Master’s eastbank() replaces the survey grade with a 7.7%
                // freight approach. Apply verify_drive's limit only there.
                let limit = if x > -6340. { 0.08 } else { 0.07 };
                if !slope.is_finite() || slope > limit || blocked || !paved || !clear {
                    failures.push(format!("{name} {x},{z} offset={d} grade={slope} blocked={blocked} paved={paved} clear={clear}"));
                }
            }
        }
    }
    assert_eq!(checked, ROADS.len());
    eprintln!(
        "{checked} streets, {probes} probes, peak {peak}, {} issues",
        failures.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn redstone_map_labels() {
    for (p, name) in [
        ((85, 77), "Old Redstone"),
        ((150, 150), "Assay"),
        ((285, 155), "Eastbank"),
        ((280, 215), "Freight Yards"),
        ((95, 230), "Copper Heights"),
        ((260, 297), "South Valley"),
    ] {
        let (x, z) = world(p);
        assert_eq!(district(x, z), Some(name));
    }
    assert_eq!(district(0., 0.), None);
    assert_eq!(water(0., 0.), None);
}
