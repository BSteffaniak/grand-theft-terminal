use super::*;

#[test]
fn only_surveyed_roads_have_pavement() {
    assert!(downtown(-260., 100.) && downtown(200., -130.));
    assert!(!downtown(720., 160.) && !downtown(-720., -160.));
    for (x, z) in [(0., 0.), (0., 120.), (160., 0.), (-480., 80.), (0., -160.)] {
        assert!(road_distance(x, z) < 0.001);
    }
    for (x, z) in [
        (40., 40.),
        (4000., 3840.),
        (-4000., -3840.),
        (720., 160.),
        (-720., -160.),
    ] {
        assert!(road_distance(x, z) > 10., "{x},{z}");
    }
    for i in -12..=12 {
        for j in -9..=9 {
            let (x, z) = (i as f32 * 399., j as f32 * 421.);
            let expected = network::brute(x, z);
            assert!((expected - curve_distance(x, z)).abs() < 0.002);
            assert!((road_distance(x, z) - expected).abs() < 0.002);
            assert!((curve_offset(x, z).abs() - road_distance(x, z)).abs() < 0.002);
        }
    }
    for (_, route) in road_routes() {
        let last = route.len() - 1;
        for (end, inside) in [(route[0], route[1]), (route[last], route[last - 1])] {
            let (x, z) = (
                end.x + (end.x - inside.x) * 2.,
                end.z + (end.z - inside.z) * 2.,
            );
            let expected = network::brute(x, z);
            assert!((curve_offset(x, z).abs() - expected).abs() < 0.002);
        }
    }
}

#[test]
fn protected_frontages_and_belt_junctions() {
    // Measure the centreline against the actual 24 x 18 m shells, not
    // just their centres. Pavement extends six metres either side.
    let mut lots: Vec<_> = (-7..=8).map(|i| (80. * i as f32 + 24., 27.)).collect();
    for x in [-56., -24., 24., 56.] {
        for z in [-53., -27., 27., 53.] {
            lots.push((x, z));
        }
    }
    for (name, points) in road_routes() {
        for p in points
            .iter()
            .filter(|p| p.z.abs() < 75. && p.x.abs() < 720.)
        {
            for &(x, z) in &lots {
                let gap = ((p.x - x).abs() - 12.)
                    .max(0.)
                    .hypot(((p.z - z).abs() - 9.).max(0.));
                assert!(gap >= 6.2, "{name} at {p:?}, lot {x},{z} clearance {gap}");
            }
        }
    }
    let belts = ["North Belt", "East Belt", "South Belt", "West Belt"]
        .map(|n| road_routes().find(|(name, _)| *name == n).unwrap().1);
    for i in 0..4 {
        assert_eq!(belts[i].last(), belts[(i + 1) % 4].first());
    }
    for i in -1000..=1000 {
        for z in [-64., -60., 0., 60., 64.] {
            assert_eq!(height(i as f32 * 5., z), 0., "rail apron at {i}, {z}");
        }
    }
}

#[test]
fn routes_reach_downtown_by_shared_stakes() {
    use std::collections::BTreeSet;
    let mut reachable = BTreeSet::from([(0_u32, 0_u32)]);
    let mut pending: Vec<_> = road_routes().collect();
    let key = |p: &Pos| (p.x.to_bits(), p.z.to_bits());
    loop {
        let n = pending.len();
        pending.retain(|(_, route)| {
            if route.iter().any(|p| reachable.contains(&key(p))) {
                reachable.extend(route.iter().map(key));
                false
            } else {
                true
            }
        });
        if pending.len() == n {
            break;
        }
    }
    assert!(
        pending.is_empty(),
        "unconnected: {:?}",
        pending.iter().map(|p| p.0).collect::<Vec<_>>()
    );
    for i in -10..=10 {
        assert!(road_distance(i as f32 * 480., 0.) <= 20.)
    }
    for i in -4..=4 {
        assert!(road_distance(i as f32 * 480., -960.) <= 20.)
    }
    for i in 0..6 {
        assert!(road_distance(-480., -928. + i as f32 * 480.) <= 21.)
    }
}

#[test]
fn all_passes_and_station_roads() {
    let mut length = 0.;
    let mut low = f32::MAX;
    let mut high = f32::MIN;
    let mut peak = 0_f32;
    for (name, route) in road_routes() {
        let mut worst = 0_f32;
        let mut point = route[0];
        for pair in route.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let len = a.dist(b);
            let y = height(a.x, a.z);
            low = low.min(y);
            high = high.max(y);
            length += len;
            let slope = (height(b.x, b.z) - y).abs() / len;
            if slope > worst {
                worst = slope;
                point = a;
            }
            peak = peak.max(slope);
            assert!(road_distance(a.x, a.z) < 0.002);
        }
        if worst > 0.075 {
            println!("{name}: {worst:.4} at {point:?}")
        }
    }
    println!(
        "{} roads, {length:.1} m; elevation {low:.1}..{high:.1}, max centre grade {peak:.5}",
        road_routes().count()
    );
    assert!(length > 65000. && high > 125. && peak < 0.085);
    verify_drive().unwrap();
}

#[test]
fn cliff_frontages() {
    for &(x, z, nx, nz, _, _) in SCARPS {
        let y = grade(x, z);
        let len = nx.hypot(nz);
        let (u, v) = (nx / len, nz / len);
        let mut spread = 0_f32;
        for a in [-12., 12.] {
            for b in [-10., 10.] {
                spread = spread.max((grade(x + a * v + b * u, z - a * u + b * v) - y).abs());
            }
        }
        let fall = y - grade(x + 110. * u, z + 110. * v);
        let distance = road_distance(x, z);
        println!(
            "{x},{z} height {y:.1} road {distance:.1} yaw {:.3} corner error {spread:.2} fall {fall:.1}",
            u.atan2(v)
        );
        assert!(spread < 2. && fall > 100. && (30.0..40.).contains(&distance));
    }
}
#[test]
fn high_country_and_valleys() {
    let mut top = f32::MIN;
    let mut bottom = f32::MAX;
    let mut cliff = 0_f32;
    for x in (-4900..4900).step_by(40) {
        for z in (-3900..3900).step_by(40) {
            let (x, z) = (x as f32, z as f32);
            let y = grade(x, z);
            top = top.max(y);
            bottom = bottom.min(y);
            cliff = cliff.max((grade(x + 40., z) - y).abs());
        }
    }
    println!("40m survey: {bottom:.1}..{top:.1}m; max 40m rise {cliff:.1}");
    assert!(top > 400. && top - bottom > 500. && cliff > 55.);
}
