//! Branching divides, combes and coastal spits above the transport benches.
//! Stations are monotone along one world axis, not necessarily along a road.
use super::smooth;
use Axis::*;

enum Axis {
    East,
    North,
}
type Section = (f32, f32, f32, f32, f32);
const DIVIDES: &[(Axis, &[Section])] = &include!("../../../data/terrain-divides.in");

// Both toes interpolate with the same eased weight as the center, so their
// extrema occur at stations. Pad by a metre for f32 rounding at survey scale.
const CROSS_BOUNDS: [(f32, f32); DIVIDES.len()] = {
    let mut bounds = [(0., 0.); DIVIDES.len()];
    let mut i = 0;
    while i < DIVIDES.len() {
        let line = DIVIDES[i].1;
        let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut j = 0;
        while j < line.len() {
            let (_, center, left, right, _) = line[j];
            low = low.min(center - left);
            high = high.max(center + right);
            j += 1;
        }
        bounds[i] = (low - 1., high + 1.);
        i += 1;
    }
    bounds
};

fn loft(chain: f32, cross: f32, line: &[Section]) -> f32 {
    if chain <= line[0].0 || chain >= line[line.len() - 1].0 {
        return 0.;
    }
    let i = line.partition_point(|p| p.0 < chain);
    let (a, b) = (line[i - 1], line[i]);
    // Ease the axis, both toes and the crest through every section. The
    // transverse quartic has zero slope at the crest AND the toes, so the
    // short scarp joins the longer dip slope without a crease at the divide.
    let t = smooth((chain - a.0) / (b.0 - a.0));
    let mix = |u: f32, v: f32| u + (v - u) * t;
    let offset = cross - mix(a.1, b.1);
    let width = if offset < 0. {
        mix(a.2, b.2)
    } else {
        mix(a.3, b.3)
    };
    let u = offset / width;
    mix(a.4, b.4) * (1. - u * u).max(0.).powi(2)
}

pub(super) fn relief(x: f32, z: f32) -> f32 {
    DIVIDES
        .iter()
        .zip(CROSS_BOUNDS.iter())
        .map(|((axis, line), &(low, high))| {
            let (chain, cross) = match axis {
                East => (x, z),
                North => (z, x),
            };
            if cross < low || cross > high {
                0.
            } else {
                loft(chain, cross, line)
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::terrain::{grade, height};

    fn check_parity(x: f32, z: f32) {
        let unbounded: f32 = DIVIDES
            .iter()
            .map(|(axis, line)| match axis {
                East => loft(x, z, line),
                North => loft(z, x, line),
            })
            .sum();
        assert_eq!(relief(x, z).to_bits(), unbounded.to_bits(), "{x}, {z}");
    }

    #[test]
    fn transverse_culling_matches_unculled_relief() {
        for ((axis, line), &(low, high)) in DIVIDES.iter().zip(CROSS_BOUNDS.iter()) {
            for pair in line.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                for fraction in [0., 0.25, 0.5, 0.75, 1.] {
                    let chain = a.0 + (b.0 - a.0) * fraction;
                    let mix = |u: f32, v: f32| u + (v - u) * smooth(fraction);
                    let center = mix(a.1, b.1);
                    let left = center - mix(a.2, b.2);
                    let right = center + mix(a.3, b.3);
                    for edge in [low, left, center, right, high] {
                        for cross in [edge - 0.25, edge, edge + 0.25] {
                            match axis {
                                East => check_parity(chain, cross),
                                North => check_parity(cross, chain),
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn surveyed_crests_and_toes_join_without_steps() {
        for &(_, line) in DIVIDES {
            assert!(line.windows(2).all(|pair| pair[0].0 < pair[1].0));
            assert_eq!(line.first().unwrap().4, 0.);
            assert_eq!(line.last().unwrap().4, 0.);
            for &(s, center, left, right, rise) in line {
                assert!(left > 0. && right > 0.);
                for (x, y) in [(center, rise), (center - left, 0.), (center + right, 0.)] {
                    assert_eq!(loft(s, x, line), y);
                    for d in [-0.25, 0.25] {
                        assert!((loft(s + d, x, line) - y).abs() < 0.01);
                        assert!((loft(s, x + d, line) - y).abs() < 0.01);
                    }
                }
            }
        }
    }

    #[test]
    fn skyline_sections_survive_the_road_and_quay_cuts() {
        // Sample the actual support rather than only the design loft.
        for (crest, hollow, min_rise) in [
            ((-3860., 2330.), (-3420., 2470.), 150.),
            ((3190., 2030.), (3090., 1480.), 160.),
            ((3070., -2930.), (2750., -2760.), 140.),
            ((4910., 635.), (4910., 436.), 10.),
        ] {
            let top = height(crest.0, crest.1);
            let bottom = height(hollow.0, hollow.1);
            println!("{crest:?} {top:.1} to {hollow:?} {bottom:.1}");
            assert!(top - bottom > min_rise);
            assert_eq!(grade(crest.0, crest.1), top);
        }
    }
}
