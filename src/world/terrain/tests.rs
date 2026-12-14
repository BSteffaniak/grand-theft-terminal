use super::*;

#[test]
fn finite_downtown_and_country_chords() {
    for sign in [-1., 1.] {
        assert!(downtown(sign * 720., sign * 160.));
        assert!(!downtown(sign * 720.01, 0.) && !downtown(0., sign * 160.01));
        assert_eq!(road_distance(sign * 720., sign * 160.), 0.);
        assert!(road_distance(sign * 4000., sign * 3840.) > 40.);
    }
    for i in -12..=12 {
        for j in -9..=9 {
            let (x, z) = (i as f32 * 399., j as f32 * 421.);
            let expected = network::brute(x, z);
            assert!((expected - curve_distance(x, z)).abs() < 0.002);
            assert!((road_distance(x, z) - expected.min(town_offset(x, z).abs())).abs() < 0.002);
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
            let expected = network::brute(x, z).min(town_offset(x, z).abs());
            assert!((curve_offset(x, z).abs() - expected).abs() < 0.002);
        }
    }
}

#[test]
fn routes_reach_downtown_by_shared_stakes() {
    use std::collections::BTreeSet;
    let mut reachable = BTreeSet::new();
    let mut pending: Vec<_> = road_routes().collect();
    let key = |p: &Pos| (p.x.to_bits(), p.z.to_bits());
    loop {
        let n = pending.len();
        pending.retain(|(_, route)| {
            if route
                .iter()
                .any(|p| downtown(p.x, p.z) || reachable.contains(&key(p)))
            {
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
