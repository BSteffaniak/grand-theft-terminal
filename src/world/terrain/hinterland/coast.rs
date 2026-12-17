//! East and south survey margins. Heights describe the ground beneath a y=0 sea.
use super::smooth;

const DEEP: f32 = -8.;
const FLOOR: f32 = -36.;

// Centre, footprint radii (including submerged shelf), summit. Overlapping
// lobes form a long northern ridge and a sheltered pair of southern keys.
const ISLANDS: &[(f32, f32, f32, f32, f32)] = &[
    (6720., 4350., 510., 920., 86.),
    (6950., 3800., 390., 530., 43.),
    (7480., 3150., 220., 300., 21.),
    (6260., -4750., 470., 320., 28.),
    (6880., -4900., 280., 190., 12.),
    (-3450., -8720., 420., 170., 19.),
];

fn seabed(x: f32, z: f32) -> f32 {
    let mut bed = FLOOR;
    for &(cx, cz, rx, rz, summit) in ISLANDS {
        let dx = (x - cx) / rx;
        let dz = (z - cz) / rz;
        let r2 = dx * dx + dz * dz;
        if r2 < 1. {
            bed = bed.max(FLOOR + (summit - FLOOR) * smooth(1. - r2));
        }
    }
    bed
}

// Positive distance runs seaward. The headlands push the tide line out
// and raise a steep lip just above the gently sloping beach profile.
fn shore(distance: f32, along: f32, cliff: f32) -> f32 {
    let run = 240. + 33. * (along / 410.).sin() + 14. * (along / 83.).sin() + 40. * cliff;
    let dry = run - distance;
    let beach = 0.065 * dry + 0.12 * dry.min(0.);
    beach + 58. * cliff * smooth((dry - 4.) / 42.)
}

pub(super) fn height(x: f32, z: f32, inland: f32) -> f32 {
    let east = x - 5000.;
    let south = -8100. - z;
    let distance = east.max(south);
    if distance <= 0. {
        return inland;
    }
    if distance >= 540. {
        return seabed(x, z);
    }

    // Extend each profile inland past the maximum shoreline variation
    // so the two meet continuously at the southeast cape.
    let mut ground = f32::INFINITY;
    if east > -150. {
        let cliff = smooth((1800. - (z - 4800.).abs()) / 750.)
            .max(smooth((1150. - (z + 2650.).abs()) / 550.));
        ground = shore(east, z, cliff);
    }
    if south > -150. {
        let cliff = smooth((2100. - (x + 6700.).abs()) / 900.);
        ground = ground.min(shore(south, x, cliff));
    }
    ground = ground.max(seabed(x, z));
    if distance >= 140. {
        ground
    } else {
        inland + (ground - inland) * smooth(distance / 140.)
    }
}

/// Only classify deep water where the inland contribution has ended.
pub(super) fn ocean(x: f32, z: f32) -> bool {
    (x >= 5140. || z <= -8240.) && height(x, z, 0.) <= DEEP
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_survey_includes_both_town_discs() {
        for (x, z) in [
            (5000., -8100.),
            (-7200., 800.),
            (3200., -6500.),
            (4800., -8100.),
        ] {
            assert_eq!(height(x, z, -17.), -17.);
            assert!(!ocean(x, z));
        }
    }

    #[test]
    fn beaches_cross_zero_before_deep_water() {
        for (x, z) in [(5240., 0.), (0., -8340.)] {
            assert_eq!(height(x, z, 70.), 0.);
            assert!(!ocean(x, z));
        }
        assert!(height(5220., 0., 70.) > 0.);
        assert!(height(5260., 0., 70.) < 0.);
        assert!(!ocean(5260., 0.));
        assert!(height(5140., 4800., 0.) > 50.);
    }

    #[test]
    fn islands_are_separated_from_the_mainland_by_deep_channels() {
        for &(x, z, _, _, summit) in ISLANDS {
            assert!(height(x, z, 0.) >= summit);
            assert!(!ocean(x, z));
        }
        for (x, z) in [(5401., 4350.), (-3450., -8501.), (10000., -9000.)] {
            assert!(height(x, z, 500.) <= DEEP);
            assert!(ocean(x, z));
        }
    }
}
