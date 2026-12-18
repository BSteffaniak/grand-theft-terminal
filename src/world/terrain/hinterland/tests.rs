use super::*;
use crate::world::terrain::{drive_height, height, ocean, outdoor_support, solid};

#[test]
fn shared_chunk_edges_and_original_border() {
    for x in (-9600..=9600).step_by(128) {
        let x = x as f32;
        for z in [-4000., 4000., -8192., 5120.] {
            let y = height(x, z);
            assert!((height(x, z + 0.01) - y).abs() < 0.3, "{x},{z}");
            assert!((height(x, z - 0.01) - y).abs() < 0.3, "{x},{z}");
            assert_eq!(height(x, z).to_bits(), y.to_bits());
        }
    }
    for z in (-4000..=4000).step_by(20) {
        for x in [-5000., 5000.] {
            let z = z as f32;
            assert!(
                (height(x, z) - height(x * 1.000002, z)).abs() < 0.1,
                "{x},{z}"
            );
        }
    }
}

#[test]
fn urban_relief_and_supports() {
    for (cx, cz) in [(-7200., 800.), (3200., -6500.)] {
        let mut low = f32::MAX;
        let mut high = f32::MIN;
        for i in -36..=36 {
            for j in -36..=36 {
                let (x, z) = (cx + 50. * i as f32, cz + 50. * j as f32);
                if crate::world::settlement::district_at(Pos::new(x, 0., z)).is_some() {
                    let y = grade(x, z);
                    low = low.min(y);
                    high = high.max(y);
                }
            }
        }
        assert!(high - low > 40., "{cx} {low}..{high}");
    }
    for &(_, x, z) in &CENTERS[2..] {
        assert!(grade(x, z).is_finite());
        assert!((grade(x + 1., z) - grade(x, z)).abs() < 0.08);
    }
    for (x, z) in [
        (-5800., -6000.),
        (9200., 240.),
        (6720., 4350.),
        (-610., 7890.),
    ] {
        let y = height(x, z);
        assert_eq!(drive_height(x, z, y), y);
        assert_eq!(outdoor_support(Pos::new(x, y, z), false), Some(y));
        #[cfg(feature = "client")]
        assert_eq!(crate::world::mesh_height(x, z), y);
    }
    assert!(solid(Pos::new(10001., 0., 0.)) && solid(Pos::new(0., 0., -9001.)));
}

#[test]
fn sea_does_not_extend_the_mill_cut_or_flood_the_interior() {
    let p = Pos::new(9200., -36., 240.);
    assert!(!solid(p));
    assert_eq!(super::super::rescue(p), None);
    assert_eq!(super::super::stranded(p), None);
    for (x, z) in [(5401., 0.), (9000., 240.), (3200., -8685.), (5426., -6500.)] {
        assert!(ocean(x, z) && height(x, z) <= -8.);
    }
    for (x, z) in [
        (4808., 240.),
        (6720., 4350.),
        (-3500., -6200.),
        (5241., -6500.),
        (3200., -8383.),
    ] {
        assert!(!ocean(x, z));
    }
}

#[test]
fn forest_anchors_match_vehicle_and_foot_contacts() {
    let mut out = Vec::new();
    emit(Pos::new(-8000., 100., 6800.), &mut out);
    let p = out.iter().find(|b| b.shape == Shape::Column).unwrap().pos;
    let foot = Pos::new(p.x, height(p.x, p.z), p.z);
    assert!(solid(foot));
    assert_eq!(outdoor_support(foot, false), None);
    assert!(out.len() < 900);
}
