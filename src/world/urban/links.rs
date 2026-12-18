//! Public walks between historic courtyards and the station roads. The
//! road survey diverts around cuttings; the old doors still face the rail.

fn strip(x: f32, z: f32, a: f32, b: f32, c: f32, d: f32) -> bool {
    let dx = x - x.clamp(a.min(c), a.max(c));
    if dx.abs() > 1.85 {
        return false;
    }
    let dz = z - z.clamp(b.min(d), b.max(d));
    dz.abs() <= 1.85 && dx.hypot(dz) <= 1.85
}

pub(super) fn path(x: f32, z: f32) -> bool {
    // North Line station paving replaces two slivers of the rear parking
    // and garden margins; parcel interiors are excluded by the caller.
    if strip(x, z, -460., -945., -460., -971.)
        || strip(x, z, -474., 32., -474., 4.)
        || strip(x, z, -474., -928., -474., -945.)
        || strip(x, z, -474., -945., -460., -945.)
    {
        return true;
    }
    if (-32.0..=95.).contains(&z) {
        // Boxcar's public receiving apron joins the central aisle outside
        // the moving scaffold. The live route also checks the current fence.
        if (x + 2856.).abs() < 7.
            && (strip(x, z, -2860.85, 12., -2856., 12.)
                || strip(x, z, -2860.85, 12., -2860.85, 15.75))
        {
            return true;
        }
        // Mid-block walks between rows. Skirt the courtyard seat wall.
        if x.abs() < 65. && (strip(x, z, -59., 39., -7., 39.) || strip(x, z, 7., 38., 59., 38.)) {
            return true;
        }
        if (-489.0..=601.).contains(&x)
            && (strip(x, z, -481., 13., -7., 13.)
                || strip(x, z, 563., 13., 589., 13.)
                || strip(x, z, 565., 13., 565., 90.))
        {
            return true;
        }
        // Station approaches on the outer lines use the level ends of
        // the excavation, not the unsupported surface of the open cut.
        for station in [-4320., -2400., 2400.] {
            let u = x - station;
            if strip(u, z, 17.5, 13., 24., 13.) || strip(u, z, 17.5, 13., 17.5, -26.) {
                return true;
            }
        }
    }
    // East terminal: turn around the end, clear of both platform and track.
    if (x - 1944.).abs() < 32.
        && (strip(x, z, 1944., -946., 1944., -979.) || strip(x, z, 1944., -979., 1920., -979.))
    {
        return true;
    }
    false
}

#[cfg(test)]
mod survey {
    use super::super::*;

    fn open(x: f32, z: f32, level: f32) -> bool {
        let p = Pos::new(x, height(x, z) + level, z);
        !solid(p) && furniture::top(p).is_none_or(|top| top < p.y)
    }

    // A 12 x 2.5 m rigid body turning from Meridian onto Jade. Sample the
    // interior as well as the overhangs: an island can miss all four corners.
    fn turn(radius: f32, island: Option<Pos>) -> bool {
        for step in 0..=90 {
            let (s, c) = (step as f32).to_radians().sin_cos();
            let x = 2.2 + radius * (1. - c);
            let z = 77.8 - radius * (1. - s);
            for i in -12..=12 {
                for j in -3..=3 {
                    let u = i as f32 * 0.5;
                    let v = j as f32 * (1.25 / 3.);
                    let a = x + s * u + c * v;
                    let b = z + c * u - s * v;
                    if !matches!(ground(a, b).usage, Use::Road | Use::Crossing)
                        || !open(a, b, 0.6)
                        || island.is_some_and(|p| (p.x - a).hypot(p.z - b) < 0.5)
                    {
                        return false;
                    }
                }
            }
        }
        true
    }

    #[test]
    fn meridian_sight_triangle_and_long_body() {
        // Driver to the entire dropped landing, not just the paint centre.
        for i in 0..=60 {
            let t = i as f32 / 60.;
            for j in -4..=4 {
                let x = 2.2 + 5.5 * t;
                let z = 56. + (15. + j as f32 * 0.25) * t;
                assert!(open(x, z, 1.2), "blocked sight at {x},{z}");
            }
        }
        assert!(!open(24., 27., 1.2));
        assert!(turn(8., None));
        assert!(!turn(8., Some(Pos::new(4.5, 0., 75.5))));
        assert!(!turn(20., None), "cut through the real corner sidewalk");
    }

    #[test]
    fn dry_and_wet_contacts_by_finish() {
        use Finish::*;
        let finishes = [
            Walk, Brick, Stone, Yard, Square, Asphalt, Setts, Patch, Timber, Gravel, Soil, Grass,
            Tactile,
        ];
        for m in finishes {
            let (dry, drag) = m.grip();
            let (damp, rolling) = m.contact(0.5);
            let (wet, soaked) = m.contact(1.);
            assert!(0. < wet && wet < damp && damp < dry, "{m:?}");
            assert_eq!((rolling, soaked), (drag, drag));
            assert_eq!(m.contact(-1.), m.grip());
            assert_eq!(m.contact(2.), m.contact(1.));
            eprintln!("B06 {m:?} dry={dry:.3} wet={wet:.3} drag={drag:.3}");
        }
        // Exercise actual tyre queries on surveyed ground as well. A paved
        // structure can override the substrate; count those separately.
        let mut samples = [0_usize; 13];
        let mut overrides = 0;
        // Sample across actual ground, not just the material table.
        let mut crossing = Vec::new();
        for step in -60..=60 {
            let x = step as f32 * 0.25;
            let use_at = ground(x, 40.).usage;
            if crossing.last() != Some(&use_at) {
                crossing.push(use_at);
            }
        }
        assert!(crossing.contains(&Use::Road) && crossing.contains(&Use::Curb));
        for (_, road) in road_routes() {
            for pair in road.windows(2).step_by(17) {
                let (a, b) = (pair[0], pair[1]);
                let length = a.dist(b);
                if length < 0.01 {
                    continue;
                }
                for d in [0., 5.8, 6.2, 6.8, 7.7, 9., 11., 14.] {
                    let x = a.x + (b.z - a.z) * d / length;
                    let z = a.z - (b.x - a.x) * d / length;
                    let m = ground(x, z).material;
                    let actual = [wet_surface(x, z, 0.), wet_surface(x, z, 1.)];
                    if actual == [m.grip(), m.contact(1.)] {
                        samples[finishes.iter().position(|&f| f == m).unwrap()] += 1;
                    } else {
                        assert_eq!(actual, [Asphalt.grip(), Asphalt.contact(1.)]);
                        overrides += 1;
                    }
                }
            }
        }
        eprintln!("B06 {finishes:?} ground samples={samples:?} paving overrides={overrides}");
        assert!(samples.iter().filter(|&&n| n > 0).count() >= 6);
        eprintln!("B06 Meridian transect={crossing:?}");
        assert_eq!(ground(-80., 400.).usage, Use::Park);
        assert_eq!(wet_surface(40., 40., 1.), Grass.contact(1.));
        assert_ne!(Grass.contact(1.), Asphalt.contact(1.));
    }

    // A tangent cannot continue over an open cut, a crossing road, or
    // a returning arm of its own loop. Require an independent geometric
    // witness, not just the sampler's label. This does NOT grant passage.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Interruption {
        RailCut,
        ReturningArm,
        Parallel,
        Transverse,
    }

    fn interruption(
        name: &str,
        tangent: (f32, f32),
        x: f32,
        z: f32,
        edge: Use,
    ) -> Option<Interruption> {
        if edge == Use::RailCut {
            return crate::transit::trench(x, z).then_some(Interruption::RailCut);
        }
        // Require the right physical band as well as a second arm.
        let band = match edge {
            Use::Road => 0. ..=6.001,
            Use::Gutter => streets::LANE_EDGE - 0.001..=6.001,
            Use::Curb => 5.999..=6.451,
            _ => return None,
        };
        let mut best = 6.451;
        let mut reason = None;
        for (other, route) in road_routes() {
            for seg in route.windows(2) {
                let (p, q) = (seg[0], seg[1]);
                if (p.x - x).abs() > 12. || (p.z - z).abs() > 12. {
                    continue;
                }
                let (dx, dz) = (q.x - p.x, q.z - p.z);
                let t = (((x - p.x) * dx + (z - p.z) * dz) / (dx * dx + dz * dz)).clamp(0., 1.);
                let d = (x - p.x - t * dx).hypot(z - p.z - t * dz);
                if d < best {
                    best = d;
                    let dot = ((tangent.0 * dx + tangent.1 * dz) / p.dist(q)).abs();
                    reason = match (name == other, dot > 0.94) {
                        (true, true) => None, // a gap on our own alignment
                        (true, false) => Some(Interruption::ReturningArm),
                        (false, true) => Some(Interruption::Parallel),
                        (false, false) => Some(Interruption::Transverse),
                    };
                }
            }
        }
        reason.filter(|_| band.contains(&best))
    }

    #[test]
    fn interruption_needs_an_actual_cut_or_competing_arm() {
        for fake in [Use::Road, Use::Curb, Use::RailCut, Use::Ditch] {
            assert_eq!(
                interruption("Meridian Street", (0., 1.), 7.7, 40., fake),
                None
            );
        }
        assert_eq!(
            interruption("Meridian Street", (0., 1.), 0., 40., Use::Road),
            None
        );
        assert_eq!(
            interruption("Meridian Street", (0., 1.), 7.7, 80., Use::Road),
            Some(Interruption::Transverse)
        );
        assert_eq!(
            interruption("Ridge", (1., 0.), -360., 0., Use::RailCut),
            Some(Interruption::RailCut)
        );
    }

    #[test]
    #[ignore = "regional bend and margin census; run serially with --nocapture"]
    fn bend_strips_and_margin_breaks() {
        let mut bends = 0;
        let mut lost = 0;
        let mut runs = Vec::new();
        let mut issues = BTreeMap::new();
        let mut center_obstructions = 0;
        let mut median_samples = BTreeMap::new();
        let mut strips = BTreeMap::new();
        let mut margins = BTreeMap::new();
        let mut breaks = BTreeMap::new();
        for (name, road) in road_routes() {
            for side in [-1., 1.] {
                let mut hits = Vec::new();
                let mut previous = None;
                for (i, triple) in road.windows(3).enumerate() {
                    let (a, b, c) = (triple[0], triple[1], triple[2]);
                    let (l, r) = (a.dist(b), b.dist(c));
                    if l.min(r) < 0.01 {
                        previous = None;
                        continue;
                    }
                    let u = ((b.x - a.x) / l, (b.z - a.z) / l);
                    let v = ((c.x - b.x) / r, (c.z - b.z) / r);
                    let dot = u.0 * v.0 + u.1 * v.1;
                    if dot < -0.99 {
                        previous = None;
                        continue;
                    }
                    // Intersect the two offset tangents, not either chord's
                    // end normal. Query the winning land use at the seam.
                    let at = |d: f32| {
                        let k = side * d / (1. + dot);
                        ground(b.x + k * (u.1 + v.1), b.z - k * (u.0 + v.0)).usage
                    };
                    let margin = at(9.5);
                    *margins.entry(margin).or_insert(0_usize) += 1;
                    if let Some(old @ (Use::Ditch | Use::TreePit | Use::Cycle)) = previous
                        && margin != old
                    {
                        *breaks.entry((old, margin)).or_insert(0_usize) += 1;
                    }
                    previous = Some(margin);
                    if (u.0 * v.1 - u.1 * v.0).abs() < 0.001 {
                        continue;
                    }
                    bends += 1;
                    if side > 0. {
                        *median_samples.entry(at(0.)).or_insert(0_usize) += 1;
                        if !open(b.x, b.z, 0.6) {
                            center_obstructions += 1;
                        }
                    }
                    for (band, d) in [5.8, 6.2, 6.8, 7.7, 9.5, 11.].into_iter().enumerate() {
                        *strips.entry((band, at(d))).or_insert(0_usize) += 1;
                    }
                    let edge = at(7.7);
                    if !matches!(
                        edge,
                        Use::Sidewalk | Use::Shoulder | Use::Drop | Use::Crossing
                    ) {
                        let k = side * 7.7 / (1. + dot);
                        let x = b.x + k * (u.1 + v.1);
                        let z = b.z - k * (u.0 + v.0);
                        let reason = interruption(name, u, x, z, edge).unwrap_or_else(|| {
                            panic!("unexplained {name} ({x},{z}) side={side} edge={edge:?}")
                        });
                        *issues.entry((reason, edge)).or_insert(0usize) += 1;
                        lost += 1;
                        hits.push(i + 1);
                    }
                }
                runs.push((name, road, side, hits));
            }
        }
        let detours: usize =
            crate::world::tests::survey_ordered(&runs, |(name, road, side, hits)| {
                detours::verify(name, road, *side, hits)
            })
            .into_iter()
            .sum();
        eprintln!(
            "B04/09 bend sides={bends} interrupted={lost} replayed_runs={detours} \
             center obstructions={center_obstructions} \
             margins={margins:?} transitions={breaks:?}"
        );
        eprintln!("B04 center uses={median_samples:?} bend strip samples={strips:?}");
        eprintln!("B04 flags={issues:?}");
        assert_eq!(strips.values().sum::<usize>(), 6 * bends);
        // Preserve the raw tally: a crossing displaced from the tangent
        // is not a pass at this sample. Count legal replays separately.
        assert_eq!((bends, center_obstructions), (91690, 0));
        assert_eq!(issues.values().sum::<usize>(), lost);
        assert_eq!(issues[&(Interruption::RailCut, Use::RailCut)], 88);
        assert_eq!(issues[&(Interruption::ReturningArm, Use::Road)], 6);
        assert!(lost <= 2796);
        assert!(margins[&Use::Ditch] > 0);
        assert!(breaks.keys().any(|&(from, _)| from == Use::Ditch));
    }
}
