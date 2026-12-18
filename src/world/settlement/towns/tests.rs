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
                assert!(contains(id, u, v), "{name}: outside at {u},{v}");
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
    for id in 0..NAMES.len() {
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
        assert!(high - low > 8., "{} lost its relief", NAMES[id]);
    }
}
