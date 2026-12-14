//! Run `urban::audit` with --nocapture to inspect the ledger. The slow
//! regional audit is separate so a pilot failure stays cheap to reproduce.
use super::*;

fn approach(plot: &Plot, d: f32, side: f32) -> Pos {
    let h = plot.house;
    let mut p = h.point(plot.entry + side, 0., -h.d() * 0.5 - d);
    p.y = height(p.x, p.z);
    p
}

fn step(a: Pos, b: Pos, usage: Use) -> bool {
    let run = (b.x - a.x).hypot(b.z - a.z);
    run <= 0.51
        && (b.y - a.y).abs() <= run / 12. + 0.001
        && matches!(
            usage,
            Use::Approach
                | Use::Threshold
                | Use::Sidewalk
                | Use::Passage
                | Use::Forecourt
                | Use::Drop
                | Use::Shoulder
        )
}

#[test]
fn rejects_gaps_stairs_private_and_wrong_layer() {
    let a = Pos::new(0., 0., 0.);
    let b = Pos::new(0.5, 0., 0.);
    assert!(step(a, b, Use::Approach));
    for bad in [
        Use::ChannelBed,
        Use::RailCut,
        Use::Building,
        Use::Road,
        Use::Ditch,
        Use::TreePit,
    ] {
        assert!(!step(a, b, bad));
    }
    for bad in [
        Pos::new(1., 0., 0.),
        Pos::new(0.5, 0.1, 0.),
        Pos::new(0.5, 5., 0.),
    ] {
        assert!(!step(a, bad, Use::Approach));
    }
    assert_eq!(ground(4750., 240.).usage, Use::ChannelBed);
    assert_eq!(ground(4750., 196.).usage, Use::Quay);
    assert_eq!(ground(-360., 0.).usage, Use::RailCut);
    assert_eq!(ground(0., 120.).usage, Use::Road);
    assert_ne!(ground(9., 120.).usage, Use::Crossing);
}

#[test]
fn three_front_doors_keep_their_clear_width() {
    let mut seen = 0;
    for plot in &LAND.plots {
        let h = plot.house;
        if !matches!(h.landmark(), Some(Landmark::Court | Landmark::Works))
            && (h.c.x, h.c.z) != (24., 27.)
        {
            continue;
        }
        seen += 1;
        let mut reached = false;
        for i in 1..=96 {
            for side in [-0.9, 0., 0.9] {
                let d = i as f32 * 0.5;
                let a = approach(plot, d - 0.5, side);
                let b = approach(plot, d, side);
                let g = ground(b.x, b.z);
                assert!(
                    step(a, b, g.usage) && step(b, a, g.usage),
                    "{:?} {a:?} -> {b:?} {g:?}",
                    h.c
                );
                if i == 1 {
                    assert_eq!(g.owner, Some(h.seed));
                    assert_eq!(g.usage, Use::Threshold);
                }
                if side == 0. && g.usage == Use::Sidewalk {
                    reached = true;
                }
            }
            if reached {
                break;
            }
        }
        assert!(reached, "no walk from {:?}", h.c);
    }
    assert_eq!(seen, 3);
}

#[test]
fn continuous_avenue_and_dropped_crossing() {
    for i in 0..=90 {
        let z = 19. + i as f32 * 0.5;
        for x in [7., 7.9, 8.8] {
            assert_eq!(ground(x, z).usage, Use::Sidewalk, "{x},{z}");
        }
    }
    assert_eq!(ground(0., 71.).usage, Use::Crossing);
    assert_eq!(ground(6.2, 71.).usage, Use::Drop);
    assert_eq!(ground(6.8, 71.).material, Finish::Tactile);
    assert_eq!(ground(6.2, 40.).usage, Use::Curb);
    assert_eq!(ground(40., 40.).material, Finish::Grass);
    assert_eq!(ground(-80., 400.).usage, Use::Park);
}

#[test]
fn rural_control_has_a_ditch_not_a_city_curb() {
    let (_, route) = road_routes()
        .find(|(name, _)| *name == "Basalt Pass")
        .unwrap();
    let mut checked = 0;
    // Stay clear of the High Divide and Cloud Road junctions: they have
    // their own one-sided mountain paths, unlike this rural section.
    for pair in route
        .windows(2)
        .take_while(|pair| pair[0].z < 2850.)
        .step_by(13)
    {
        let (a, b) = (pair[0], pair[1]);
        let len = a.dist(b);
        if len < 0.1 {
            continue;
        }
        for side in [-1., 1.] {
            let sample = |d: f32| {
                ground(
                    a.x + side * d * (b.z - a.z) / len,
                    a.z - side * d * (b.x - a.x) / len,
                )
            };
            assert_eq!(sample(0.).usage, Use::Road);
            let shoulder = sample(7.);
            let edge = sample(9.);
            for g in [shoulder, edge] {
                assert!(
                    !matches!(
                        g.usage,
                        Use::Curb
                            | Use::Drop
                            | Use::Cycle
                            | Use::Sidewalk
                            | Use::TreePit
                            | Use::Crossing
                    ),
                    "{a:?} {g:?}"
                );
            }
            if shoulder.usage == Use::Shoulder && edge.usage == Use::Ditch {
                assert_eq!(shoulder.material, Finish::Gravel);
                assert!(
                    sample(0.).material.grip().0 > shoulder.material.grip().0
                        && shoulder.material.grip().0 > edge.material.grip().0
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 10);
}

#[test]
fn wet_material_response_is_bounded() {
    for m in [
        Finish::Asphalt,
        Finish::Setts,
        Finish::Timber,
        Finish::Walk,
        Finish::Grass,
        Finish::Gravel,
    ] {
        let (dry, drag) = m.grip();
        let (wet, rolling) = m.contact(1.);
        assert!(wet > 0. && wet < dry && drag == rolling);
        assert_eq!(m.contact(2.), m.contact(1.));
    }
    assert!(Finish::Setts.contact(1.).0 < Finish::Asphalt.contact(1.).0);
}

#[test]
fn pilot_square_metre_ledger() {
    for (name, x0, z0, w, h) in [
        ("exchange", -180, -20, 260, 210),
        ("works", -940, -260, 240, 200),
    ] {
        let mut counts = BTreeMap::new();
        for i in x0..x0 + w {
            for j in z0..z0 + h {
                let (x, z) = (i as f32 + 0.5, j as f32 + 0.5);
                let face = ground(x, z);
                *counts.entry(face.usage).or_insert(0) += 1;
                if terrain::downtown(x, z) {
                    assert_ne!(face.usage, Use::Field, "{name} {x},{z}");
                }
                if matches!(face.usage, Use::Threshold | Use::Building) {
                    assert!(face.owner.is_some());
                }
            }
        }
        assert_eq!(counts.values().sum::<i32>(), w * h);
        assert!(counts.contains_key(&Use::Threshold) && counts.contains_key(&Use::Sidewalk));
        eprintln!("{name} m² {counts:?}");
    }
}

#[test]
#[ignore = "regional doorway and clearance survey; run serially with --nocapture"]
fn regional_approaches() {
    let mut rejected = 0;
    for plot in &LAND.plots {
        let result = (1..=96).find_map(|i| {
            let d = i as f32 * 0.5;
            let mut verge = true;
            for side in [-0.9, 0., 0.9] {
                let a = approach(plot, d - 0.5, side);
                let b = approach(plot, d, side);
                let g = ground(b.x, b.z);
                if !step(a, b, g.usage)
                    || [0.3, 1.9]
                        .into_iter()
                        .any(|dy| solid(Pos::new(b.x, b.y + dy, b.z)))
                {
                    return Some(Err((b, g)));
                }
                verge &= matches!(g.usage, Use::Sidewalk | Use::Shoulder);
            }
            verge.then_some(Ok(()))
        });
        if !matches!(result, Some(Ok(()))) {
            rejected += 1;
            eprintln!("{:08x} {:?} {result:?}", plot.house.seed, plot.house.c);
        }
    }
    eprintln!(
        "straight approaches rejected {rejected}/{} (not a pathfinding proof)",
        LAND.plots.len()
    );
}
