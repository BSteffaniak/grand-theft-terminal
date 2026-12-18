//! Sunhaven survey. Civil handoff for ../geo-civil: straight Bridge routes,
//! abutments inclusive in WORLD (x,z), all at 12 m, main channel first three:
//! Bellfounders Bridge (2864,-6668) -> (2864,-6992) [172,194..221]
//! Golden Span Bridge (3440,-6584) -> (3440,-6908) [220,187..214]
//! Wren Bridge (2192,-6692) -> (2192,-7028) [116,196..224]
//! Houseboat Bridge (2864,-7112) -> (2864,-7376) [172,231..253]
//! Petrel Bridge (3440,-6992) -> (3440,-7256) [220,221..243]
//! Lock Bridge (3056,-7040) -> (3344,-7040) [188..212,225]

mod north;
mod relief;
mod south;

pub(crate) use relief::{district, elevation};

type Route = (&'static str, &'static [(i16, i16)]);

// Separate, two-stake surveys keep the bridge axes straight through the
// road compiler's Hermite interpolation. No deck samples in the bed survey.
#[rustfmt::skip]
const TIDAL: &[Route] = &[
    ("Bellfounders Bridge", &[(172,194),(172,221)]),
    ("Golden Span Bridge", &[(220,187),(220,214)]),
    ("Wren Bridge", &[(116,196),(116,224)]),
    ("Houseboat Bridge", &[(172,231),(172,253)]),
    ("Petrel Bridge", &[(220,221),(220,243)]),
    ("Lock Bridge", &[(188,225),(212,225)]),
    // Two low islands; long front gardens back directly onto the millrace.
    ("Chime Island Road", &[(172,221),(172,231),(181,233),(188,225),(182,219),(172,221)]),
    ("Basket Pier", &[(172,221),(163,223),(164,230),(172,231)]),
    ("Osier Court", &[(172,231),(180,226),(188,225)]),
    ("Petrel Garden Row", &[(212,225),(220,221),(220,214),(230,209),(239,205),(247,201)]),
    ("Cormorant Mews", &[(220,221),(231,217),(242,212),(247,201)]),
    ("Skiff Passage", &[(231,217),(230,209)]),
];

// The four approach monuments predate the diagram; retain their exact
// surveyed coordinates rather than rounding the highway ends to pixels.
fn world(&(u, v): &(i16, i16)) -> (f32, f32) {
    match (u, v) {
        (79, 180) => (1743., -6500.),
        (321, 180) => (4657., -6500.),
        (200, 63) => (3200., -5090.),
        (200, 298) => (3200., -7915.),
        _ => (
            3200. + (u as f32 - 200.) * 12.,
            -6500. + (180. - v as f32) * 12.,
        ),
    }
}

pub(super) fn streets(out: &mut Vec<super::Street>) {
    for &(name, path) in north::ROADS.iter().chain(TIDAL).chain(south::ROADS) {
        out.push((name, path.iter().map(world).collect()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landings_and_launch_drafts() {
        let mut roads = Vec::new();
        streets(&mut roads);
        for (name, points) in roads {
            for &(x, z) in &points {
                assert!(district(x, z).is_some(), "{name} at {x},{z}");
            }
            if name.ends_with(" Bridge") {
                let [(x, z), (a, b)] = points[..] else {
                    panic!("bent span: {name}")
                };
                assert_eq!(elevation(x, z), 12., "{name}");
                assert_eq!(elevation(a, b), 12., "{name}");
                assert!(elevation((x + a) / 2., (z + b) / 2.) < -3., "{name}");
            }
        }
        for side in [0., 12.] {
            for (x, z, dx, dz) in [
                (5241., -6500. - side, 1., 0.),
                (3200. - side, -8383., 0., -1.),
            ] {
                assert!(elevation(x, z).abs() < 0.01);
                for out in 16..=185 {
                    assert!(elevation(x + dx * out as f32, z + dz * out as f32) < -1.2);
                }
            }
        }
    }
}
