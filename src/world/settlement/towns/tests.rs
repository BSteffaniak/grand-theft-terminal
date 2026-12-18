use super::*;
use crate::world::{settlement::CENTERS, terrain};

#[test]
fn survey_fits_its_parish_and_the_regional_grade() {
    let routes: std::collections::BTreeMap<_, _> = terrain::road_routes().collect();
    for (id, &(_, x, z)) in CENTERS[2..].iter().enumerate() {
        assert!(contains(id, 0., 0.));
        let mut outer = false;
        for name in ROADS[id] {
            let road = routes[name];
            for p in road {
                let (u, v) = (p.x - x, p.z - z);
                assert_eq!(
                    crate::world::settlement::district_at(*p),
                    Some(NAMES[id]),
                    "{name}: district at {u},{v}"
                );
                outer |= u.hypot(v) > 600.;
            }
            // Check the full regional grade, not just the local contribution:
            // in particular the ascent out of Larkspindle starts inside town.
            for pair in road.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let rise = terrain::grade(b.x, b.z) - terrain::grade(a.x, a.z);
                assert!(rise.abs() <= 0.07 * a.dist(b), "{name}: {a:?}");
            }
        }
        assert!(outer, "{} lost its outlying roads", NAMES[id]);
    }
}

#[test]
fn relief_returns_to_the_datum() {
    for (id, name) in NAMES.iter().enumerate() {
        assert_eq!(elevation(id, 0., 0.), 0.);
        let mut low = 0_f32;
        let mut high = 0_f32;
        for x in (-950..=950).step_by(20) {
            for z in (-950..=950).step_by(20) {
                let (x, z) = (x as f32, z as f32);
                let h = elevation(id, x, z);
                if x.hypot(z) >= 900. {
                    assert_eq!(h, 0.);
                    assert!(!contains(id, x, z));
                }
                low = low.min(h);
                high = high.max(h);
            }
        }
        assert!(high - low > 8., "{name} lost its relief");
    }
}

#[test]
fn working_land_survives_between_carriageways() {
    // Probe the cut or fill itself, not an unrelated regional slope.
    for (id, (u, v, minimum)) in [
        (-60., 480., -4_f32), // log slide
        (-510., -58., -18.),  // inlet
        (-160., -180., 6.),   // drying terrace
        (100., 660., 9.),     // upper seating bank
        (-310., -285., -24.), // pit floor
        (20., 460., 2.5),     // orchard bank
        (60., -120., -6.),    // mill forebay
        (52., 164., 2.2),     // rail bed
        (403., -456., -6.),   // east slip
        (-15., -420., 3.5),   // paddock bank
    ]
    .into_iter()
    .enumerate()
    {
        let (_, x, z) = CENTERS[id + 2];
        let h = relief::earthworks(id, u, v);
        assert!(h * minimum.signum() >= minimum.abs(), "{}: {h}", NAMES[id]);
        assert!(terrain::road_distance(x + u, z + v) > 30., "{}", NAMES[id]);
    }
}
