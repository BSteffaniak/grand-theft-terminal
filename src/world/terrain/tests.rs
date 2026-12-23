use super::*;

#[test]
fn vehicle_street_probes_match_unfiltered_fixtures() {
    use super::super::street;

    // Compare just the street stage so other solids cannot mask a mismatch.
    fn check(Pos { x, y, z }: Pos) {
        let mut expected = false;
        street(cell(x), cell(z), |Rect(u, v, w, d), dy, _| {
            expected |=
                (x - u).abs() <= w / 2. && (z - v).abs() <= d / 2. && y <= height(u, v) + dy;
        });
        assert_eq!(street_solid(Pos::new(x, y, z)), expected, "{x}, {y}, {z}");
    }

    for a in [-960., -480., -80., 0., 80., 480.] {
        for b in [0_f32.next_down(), 0., 0_f32.next_up()] {
            check(Pos::new(a, 0., b));
            check(Pos::new(b, 4., a));
        }
    }

    let mut origin = 0;
    let mut groves = 0;
    for (i, j) in [
        (0, 0),
        (-3, 3),
        (-2, 4),
        (-1, 5),
        (-9, -2),
        (9, 2),
        (0, -3),
        (4, 0),
    ] {
        street(i, j, |Rect(u, v, w, d), dy, _| {
            if (i, j) == (0, 0) {
                origin += 1;
            } else {
                groves += 1;
            }
            let top = height(u, v) + dy;
            for y in [top - 5., top.next_down(), top, top.next_up(), top + 5.] {
                check(Pos::new(u, y, v));
            }
            for x in [u - w / 2., u + w / 2.] {
                for a in [x.next_down(), x, x.next_up()] {
                    check(Pos::new(a, top, v));
                }
                for z in [v - d / 2., v + d / 2.] {
                    check(Pos::new(x, top, z));
                }
            }
            for z in [v - d / 2., v + d / 2.] {
                for b in [z.next_down(), z, z.next_up()] {
                    check(Pos::new(u, top, b));
                }
            }
        });
    }
    assert!(origin > 0 && groves > 0);
}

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
            let y = road_height(a.x, a.z);
            low = low.min(y);
            high = high.max(y);
            length += len;
            let slope = (road_height(b.x, b.z) - y).abs() / len;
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

#[test]
fn watershed_outlets_rank_by_backfall_and_depth() {
    // Follow three surveyed sections from the north slope down to the
    // head creek, then east to sea. Measure adverse grade, not just net
    // fall: a drowned sill is fine but a dry divide interrupts the cut.
    let mut routes = [(4488, 240), (4544, 250), (4600, 270)].map(|(head, axis)| {
        let mut last = height(head as f32, 2400.);
        let source = last;
        let mut uphill = 0_f32;
        for z in (axis..2400).rev() {
            let y = height(head as f32, z as f32);
            uphill = uphill.max(y - last);
            last = y;
        }
        let mut depth = f32::INFINITY;
        for x in head..=5000 {
            let bed = height(x as f32, axis as f32);
            depth = depth.min(-0.32 - bed);
            uphill = uphill.max(bed - last);
            last = bed;
        }
        assert!(source > last && uphill.is_finite());
        (axis, depth, uphill)
    });
    // Require a continuous two-metre draft before minimising the steepest cut.
    routes.sort_by(|a, b| {
        (a.1 < 2.)
            .cmp(&(b.1 < 2.))
            .then(a.2.total_cmp(&b.2))
            .then(b.1.total_cmp(&a.1))
    });
    println!("outlets (z, min depth m, max adverse m/m): {routes:?}");
    assert_eq!(routes[0].0, 240);
    assert!(routes[0].1 > 3.5);
    assert!(routes.iter().any(|&(z, d, _)| z == 250 && d < 2.));
    assert!(routes.iter().any(|&(z, d, _)| z == 270 && d < 0.));
}

#[test]
fn crossing_sites_rank_both_approaches_and_wet_clearance() {
    let [_, arch, harbor, _] = layers::SPANS;
    // Move the creek design downstream unchanged: at the basin it
    // would plant both abutments in water. Also test a shortened ramp.
    let candidates = [
        arch,
        layers::Span { x: 4752., ..arch },
        layers::Span {
            ramp: 64.,
            ..harbor
        },
        harbor,
    ];
    let mut sites = candidates.map(|s| {
        let mut slope = 0_f32;
        let mut clear = f32::INFINITY;
        for sign in [-1., 1.] {
            let mut last = height(s.x, s.z + sign * s.end());
            for i in (0..=s.end() as i32 * 2).rev() {
                let u = sign * i as f32 * 0.5;
                let z = s.z + u;
                let section = s.section(s.x, z, 0.).unwrap();
                slope = slope.max((section.top - last).abs() * 2.);
                last = section.top;
                if port::deep(s.x, z) {
                    clear = clear.min(if section.fill {
                        0.
                    } else {
                        section.soffit + 0.32
                    });
                }
            }
        }
        assert!(clear.is_finite());
        (s.x, slope, clear)
    });
    // This comparison is for a 4 m vessel and a 7% road, not a ban on
    // the existing low creek bridge for smaller craft.
    sites.sort_by(|a, b| {
        (a.2 < 4.)
            .cmp(&(b.2 < 4.))
            .then(a.1.total_cmp(&b.1))
            .then(b.2.total_cmp(&a.2))
    });
    println!("crossings (x, peak m/m, min air draft m): {sites:?}");
    assert!(sites[0].0 == 4880. && sites[0].1 < 0.07 && sites[0].2 > 5.);
    assert!(sites[1].1 > 0.07 && sites[1].2 > 5.);
    assert!(
        sites
            .iter()
            .any(|&(x, _, h)| x == 4544. && h > 0. && h < 4.)
    );
    assert!(sites.iter().any(|&(x, _, h)| x == 4752. && h == 0.));
}

#[test]
fn ridge_crossing_rejects_shallow_cut_and_tunnel_roof() {
    use crate::transit::{LEG, ridge_event, train_pos, trench};
    let span = layers::SPANS[3];
    let start = 5 * LEG;
    let (_, from, to, end) = ridge_event(start, 0).unwrap();
    assert_eq!((from, to), (2400., 2880.));
    // Sweep the passenger floor under the full bridge width, including
    // the car's ends. Reserve 3.5 m above it as in the tunnel survey.
    let train: Vec<_> = (start..end).map(|t| train_pos(t, 0)).collect();
    for x in [2480., span.x, 2575., 2640.] {
        let mut gap = f32::INFINITY;
        for p in &train {
            if (p.x - x).abs() <= span.half_width + 9. {
                gap = gap.min(span.top(0.) - span.thickness(0.) - p.y - 3.5);
            }
        }
        assert!(gap.is_finite());
        let open = (-5..=5).all(|i| trench(x + i as f32 * 0.5, 0.));
        println!("Ridge x={x}: open={open}, train margin={gap} m");
        if x == span.x {
            assert!(open && gap > 0.);
        } else if x == 2480. {
            assert!(open && gap < 0.);
        } else {
            // The first rejected footprint straddles the portal even
            // though its centre is still an open cut.
            assert_eq!(trench(x, 0.), x == 2575.);
            assert!(!open && gap > 0.);
        }
    }
}

// Identical plan coordinates on each stack. Heights and undersides are
// survey expectations, not inferred from the query under test.
fn stacks() -> [(Pos, Option<f32>); 5] {
    [
        (Pos::new(0., 0., 120.), Some(4.5)),
        (Pos::new(0., 5., 120.), None),
        (Pos::new(-84., -4., -36.), Some(-0.32)),
        (Pos::new(-84., 0., -36.), Some(3.68)),
        (Pos::new(-84., 4., -36.), None),
    ]
}

#[test]
fn moving_jumps_keep_launch_floor_across_stacks() {
    for (base, roof) in stacks() {
        for sign in [-1., 1.] {
            for offset in [-1., 0., 1.] {
                let mut p = crate::model::Player {
                    pos: Pos::new(base.x - sign * 1.5, base.y, base.z + offset),
                    ..Default::default()
                };
                let mut peak = base.y;
                for tick in 0..36 {
                    crate::world::motion(&mut p, sign * 0.1, 0., tick == 0, tick);
                    let q = p.pos;
                    assert!(q.y >= base.y && q.y < base.y + 1.5, "{base:?} → {q:?}");
                    peak = peak.max(q.y);
                    if let Some(h) = roof {
                        assert!(q.y + layers::BODY < h);
                        assert!((ceiling(q).unwrap() + layers::BODY - h).abs() < 0.001);
                    } else {
                        assert_eq!(ceiling(q), None);
                    }
                    assert_eq!(drive_height(q.x, q.z, base.y), base.y);
                }
                assert!(peak > base.y + 1. && (p.pos.x - base.x) * sign > 1.);
                assert!(!p.gait.airborne && !p.perched && p.pos.y == base.y);
                assert_eq!(crate::world::contact(p.pos, 36), Some(base.y));
            }
        }
    }
}

#[test]
fn legacy_abutments_stop_jumps_and_body_probes() {
    for sign in [-1., 1.] {
        for lane in -3..=3 {
            let z = 120. + lane as f32 * 0.5;
            let mut p = crate::model::Player {
                pos: Pos::new(sign * 7., 0., z),
                ..Default::default()
            };
            for tick in 0..40 {
                crate::world::motion(&mut p, sign * 0.2, 0., tick == 0, tick);
                assert!(p.pos.x.abs() + crate::world::R < 10. && p.pos.y < 1.5);
            }
            assert!(p.pos.x.abs() > 9.4 && p.pos.y == 0.);
            for i in 0..=20 {
                let x = sign * (9.5 + i as f32 * 0.05);
                let top = deck(x);
                assert_eq!(drive_height(x, z, 0.), 0.);
                assert_eq!(layers::blocked(Pos::new(x, 0.62, z)), x.abs() >= 9.94);
                assert!(layers::blocked(Pos::new(x, top - 0.04, z)));
                assert!(!layers::blocked(Pos::new(x, top + 0.62, z)));
            }
        }
    }
}

#[test]
fn live_wheels_cross_each_floor_and_stop_at_both_abutments() {
    use crate::model::{Car, Game, Input, Player};
    for (base, _) in stacks() {
        for sign in [-1., 1.] {
            let under = base.x == 0. && base.y == 0.;
            for into_wall in [false, true] {
                if into_wall && !under {
                    continue;
                }
                let (dx, dz) = if under && !into_wall {
                    (0., sign)
                } else {
                    (sign, 0.)
                };
                let yaw = f32::atan2(dx, dz);
                let pos = Pos::new(base.x - dx * 4., base.y, base.z - dz * 4.);
                let mut g = Game {
                    cars: vec![Car {
                        pos,
                        yaw,
                        ..Default::default()
                    }],
                    players: vec![Player {
                        pos,
                        car: Some(0),
                        hp: 100,
                        ..Default::default()
                    }],
                    ..Default::default()
                };
                let mut furthest = 0_f32;
                for _ in 0..180 {
                    let input = Input {
                        forward: if g.cars[0].speed < 5. { 1. } else { 0. },
                        ..Default::default()
                    };
                    crate::city::tick(&mut g, &[input]);
                    g.tick += 1;
                    let q = g.cars[0].pos;
                    assert!((q.y - base.y).abs() < 0.1, "{base:?} → {q:?}");
                    let travel = (q.x - base.x) * dx + (q.z - base.z) * dz;
                    furthest = furthest.max(travel);
                    if !into_wall && travel >= 4. {
                        break;
                    }
                    if into_wall {
                        // Car 0's front probes sit 2.05 m ahead of its origin.
                        assert!(travel + 2.05 < 10., "{base:?} → {q:?}");
                    }
                }
                let required = if into_wall { 6. } else { 4. };
                assert!(furthest >= required, "{base:?} {furthest}");
            }
        }
    }
}

#[cfg(feature = "client")]
#[test]
fn camera_boom_retracts_below_slabs_and_clears_upper_jumps() {
    use crate::{model::Look, render};
    use bmux_tui::{buffer::Buffer, frame::Frame, geometry::Rect, paint::PaintCx};
    let area = Rect::new(0, 0, 40, 16);
    let mut buf = Buffer::empty(area);
    let mut g = crate::fresh(1);
    for (base, roof) in stacks() {
        // At the legacy centreline the skin is recessed between girders.
        // Aim along the flange whose underside defines the survey limit.
        g.players[0].pos = Pos {
            z: if base.x == 0. { 120.75 } else { base.z },
            ..base
        };
        g.players[0].yaw = std::f32::consts::FRAC_PI_2;
        for tick in 0..=32 {
            crate::world::motion(&mut g.players[0], 0., 0., tick == 1, tick);
            if !matches!(tick, 0 | 14 | 32) {
                continue;
            }
            let feet = g.players[0].pos.y;
            assert_eq!(feet > base.y + 1., tick == 14);
            render::draw_look(
                &mut PaintCx::new(&mut Frame::new(&mut buf)),
                area,
                &g,
                0,
                false,
                false,
                Look {
                    pitch: -0.65,
                    ..Default::default()
                },
            );
            // LAST_POSE records horizontal reach, not slant length. This
            // upward orbit has no shoulder offset or ground correction.
            let (reach, hidden) = render::pose::LAST_POSE.get();
            if let Some(h) = roof {
                assert!(
                    feet + 1.63 + reach * 0.905_f32.tan() < h,
                    "{base:?} {reach}"
                );
                if tick == 0 {
                    assert!(!hidden && reach > 0.5);
                }
            } else {
                assert!(!hidden && reach > 2.6, "{base:?} {reach}");
            }
        }
    }
}

#[test]
fn box_girder_clearance_matches_both_render_lods_and_body_width() {
    for span in layers::SPANS
        .into_iter()
        .filter(|s| !s.girders().is_empty())
    {
        for distance in [0., 800.] {
            let mut blocks = Vec::new();
            structures::emit(span.point(distance, 0., 0.), &mut blocks);
            for i in -40..=40 {
                let v = i as f32 * 0.125;
                // Dry abutment shelf for Harbor: vehicles cannot enter water
                // even if they clear the steel overhead.
                let u = if span.kind == layers::Kind::Harbor {
                    56.
                } else {
                    0.
                };
                let p = span.point(u, 0., v);
                let underside = |pad: f32| {
                    blocks
                        .iter()
                        .filter(|b| {
                            b.pos.y > 4.
                                && b.pos.y <= span.rise
                                && (p.x - b.pos.x).abs() <= b.size.x / 2. + pad
                                && (p.z - b.pos.z).abs() <= b.size.z / 2. + pad
                        })
                        .map(|b| b.pos.y - b.size.y / 2.)
                        .fold(f32::INFINITY, f32::min)
                };
                let roof = underside(crate::world::R);
                assert!(
                    (ceiling(p).unwrap() + layers::BODY - roof).abs() < 0.001,
                    "{p:?}"
                );
                let probe = underside(0.06);
                assert!(!layers::blocked(Pos {
                    y: probe - 0.02,
                    ..p
                }));
                assert!(layers::blocked(Pos {
                    y: probe + 0.02,
                    ..p
                }));
            }
            // The gap between beams really is open, not a full-depth slab.
            let clear = |v| ceiling(span.point(0., 0., v)).unwrap();
            assert!(clear(1.) - clear(0.) > 0.4);
        }
    }
}

#[test]
fn repeated_height_and_corridor_are_bit_exact() {
    for x in [-7200., -1920., -480., -0., 0., 784., 1920., 4750., 5100.] {
        for z in [-9280., -960., -928., -100., 0., 180., 250., 1472., 7200.] {
            let north = (x + 480_f32).hypot(z - f32::clamp(z, -928., 1472.));
            let coast = (z + 960.).hypot((x.abs() - 1920.).max(0.));
            assert_eq!(
                corridor(x, z).to_bits(),
                z.abs().min(north).min(coast).to_bits()
            );
            let expected = bare_ground(x, z).to_bits();
            assert_eq!(height(x, z).to_bits(), expected);
            assert_eq!(height(x, z).to_bits(), expected);
            assert_eq!(
                height(x.next_up(), z).to_bits(),
                bare_ground(x.next_up(), z).to_bits()
            );
        }
    }
}
