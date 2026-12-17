use super::*;

// West end of Head Creek, a dry walk from the bend on Creek approach.
// The first four metres beyond the coping are a wading shelf.
pub(super) const SHORE: (f32, f32) = (4479., 240.);
pub(super) const START: (f32, f32) = (4488., 240.);
pub(super) const YAW: f32 = PI / 2.;
pub(super) const SURFACE: f32 = -0.32; // Controlled port datum, before residual tide.

// Thread the Mill arch, straighten through the weir, then open up the
// turns in the wider canal. Leave braking room before the turning basin.
pub(super) const GATES: &[(f32, f32)] = &[
    (4510., 243.5),
    (4533., 236.5),
    (4558., 243.5),
    (4580., 236.),
    (4601., 244.),
    (4624., 240.),
    (4644., 231.),
    (4668., 249.),
    (4692., 234.),
];

pub(super) fn safe(x: f32, z: f32, yaw: f32) -> bool {
    // Project the whole 4 x 1.8 m hull onto the banks. Use the narrower
    // reach until the stern clears the return, even on a diagonal.
    let (s, c) = yaw.sin_cos();
    let dx = 2. * s.abs() + 0.9 * c.abs();
    let dz = 2. * c.abs() + 0.9 * s.abs();
    let (west, east) = (x - dx, x + dx);
    // terrain/port: stay a metre inside the dredged edge (12/20 m
    // half-width less 4 m shelf), upstream of ferry traffic and piers.
    let half_width = if west < 4629. { 7. } else { 15. };
    let offset = (z - 240.).abs() + dz;
    west >= 4485.
        && east <= 4704.
        && offset <= half_width
        // The drowned sill's side bays leave only the central 8 m open.
        && (east < 4623. || west > 4625. || offset < 4.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creek_approach_reaches_dry_boarding_and_exit() {
        let shore = ground(SHORE.0, SHORE.1);
        assert!(shore.y > SURFACE && !world::solid(shore));
        let bend = ground(4500., 144.);
        let bank = world::walk(bend, shore.x - bend.x, 0., 0);
        let arrival = world::walk(bank, 0., shore.z - bank.z, 0);
        assert!(arrival.dist(shore) < 0.25, "{arrival:?}");
        assert_eq!(world::walk(shore, 0., 0., 0), shore);
    }

    #[test]
    fn hull_cannot_clip_shelf_sill_or_basin() {
        assert!(!safe(SHORE.0, SHORE.1, YAW));
        assert!(safe(4500., 246., YAW));
        assert!(!safe(4500., 246., 0.));
        assert!(!safe(4622., 243.5, YAW));
        assert!(!safe(4629., 250., YAW));
        assert!(safe(4632., 250., YAW));
        assert!(!safe(4703., 240., YAW));
    }

    #[test]
    fn every_leg_keeps_the_hull_over_dredged_ground() {
        let mut from = START;
        assert!(safe(from.0, from.1, YAW));
        for &to in GATES {
            let (dx, dz) = (to.0 - from.0, to.1 - from.1);
            let yaw = dx.atan2(dz);
            let (s, c) = yaw.sin_cos();
            let steps = (dx.hypot(dz) * 4.).ceil() as usize;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let (x, z) = (from.0 + t * dx, from.1 + t * dz);
                assert!(safe(x, z, yaw), "{x}, {z} toward {to:?}");
                for fore in [-2., 2.] {
                    for side in [-0.9, 0.9] {
                        let bed = world::height(x + fore * s + side * c, z + fore * c - side * s);
                        assert!(bed < SURFACE - 0.5, "shallow at {x}, {z}: {bed}");
                    }
                }
            }
            from = to;
        }
    }
}
