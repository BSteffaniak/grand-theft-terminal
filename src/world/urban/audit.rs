//! Run `urban::audit` with --nocapture to inspect the ledger. The slow
//! regional audit is separate so a pilot failure stays cheap to reproduce.
use super::*;
use crate::world::tests::survey_ordered;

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
    let results = survey_ordered(&LAND.plots, |plot| {
        (1..=96).find_map(|i| {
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
        })
    });
    for (plot, result) in LAND.plots.iter().zip(results) {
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

// Replay from the actual preceding result, not a reset to each waypoint.
fn replay(path: &[Pos]) -> bool {
    let mut p = path[0];
    for &q in &path[1..] {
        if p.dist(q) > 0.72 || (q.y - p.y).abs() > p.dist(q) / 12. + 0.001 {
            return false;
        }
        p = walk(p, q.x - p.x, q.z - p.z, 0);
        if p.dist(q) > 0.002 || (p.y - q.y).abs() > 0.002 {
            return false;
        }
    }
    true
}

#[test]
fn player_walk_uses_drop_not_traffic() {
    let at = |x, z| Pos::new(x, height(x, z), z);
    let a = at(7.7, 71.);
    let b = at(-7.7, 71.);
    let mut path = accessible_walk(a, b).expect("marked crossing");
    assert!(path.iter().any(|p| ground(p.x, p.z).usage == Use::Drop));
    assert!(path.iter().any(|p| ground(p.x, p.z).usage == Use::Crossing));
    assert!(replay(&path));
    path.reverse();
    assert!(replay(&path));
    for bad in [
        at(0., 40.),
        at(6.2, 40.),
        at(24., 27.),
        at(-360., 0.),
        at(4750., 240.),
        Pos { y: a.y + 5., ..a },
    ] {
        assert!(accessible_walk(a, bad).is_none(), "{bad:?}");
    }
}

#[test]
fn regional_ridge_street_between_station_doors() {
    // Two historic ground-floor entrances along the north side of Ridge.
    // A straight bearing would clip the other buildings' front walls.
    let a = Pos::new(24., 0., 18.);
    let b = Pos::new(184., 0., 18.);
    assert!(a.dist(b) > 150.);
    let mut path = accessible_walk(a, b).expect("Ridge Street north walk");
    assert_eq!(path.first(), Some(&a));
    assert_eq!(path.last(), Some(&b));
    assert!(path.iter().any(|p| ground(p.x, p.z).usage == Use::Sidewalk));
    assert!(replay(&path));
    path.reverse();
    assert!(replay(&path));
}

#[test]
fn player_turns_from_first_rise_onto_avenue() {
    let door = Pos::new(24., 0., 18.);
    let mut path = accessible_walk(door, Pos::new(7.7, 0., 40.)).expect("via front walk");
    assert!(replay(&path));
    path.reverse();
    assert!(replay(&path));
}

#[test]
#[ignore = "regional bidirectional player sweep; run serially with --nocapture"]
fn regional_accessible_walks() {
    let mut counts = BTreeMap::new();
    let mut failed = 0;
    let mut metres = 0.;
    let mut longest = 0_f32;
    let mut detours = 0;
    let mut repaired = 0;
    let walks = survey_ordered(&LAND.plots, |plot| {
        let h = plot.house;
        let door = approach(plot, 0., 0.);
        let mut path = street_exit(door)?;
        assert!(path[0].dist(door) < 0.002);
        let end = *path.last().unwrap();
        let usage = ground(end.x, end.z).usage;
        let mut before_verge = path
            .iter()
            .take_while(|p| !matches!(ground(p.x, p.z).usage, Use::Sidewalk | Use::Shoulder));
        let detour = before_verge
            .clone()
            .any(|&p| (h.metric(p).0 - plot.entry).abs() > 0.1);
        let repaired = before_verge.any(|&p| {
            let (u, v) = h.metric(p);
            (u - plot.entry).abs() > 1.6 && plot.bypass(u, -v - h.d() * 0.5)
        });
        assert!(matches!(usage, Use::Sidewalk | Use::Shoulder));
        assert!(replay(&path), "outbound {:08x} {door:?}", h.seed);
        path.reverse();
        assert!(replay(&path), "inbound {:08x} {door:?}", h.seed);
        let length = path.windows(2).map(|w| w[0].dist(w[1])).sum::<f32>();
        Some((usage, length, detour, repaired))
    });
    for (plot, walk) in LAND.plots.iter().zip(walks) {
        let Some((usage, length, detour, repair)) = walk else {
            let h = plot.house;
            let door = approach(plot, 0., 0.);
            failed += 1;
            eprintln!(
                "no verified connection {:08x} {} door={door:?} face={:?} run={:.1}",
                h.seed,
                plot.district,
                ground(door.x, door.z),
                plot.run
            );
            continue;
        };
        detours += usize::from(detour);
        repaired += usize::from(repair);
        metres += length;
        longest = longest.max(length);
        *counts.entry(usage).or_insert(0_usize) += 1;
    }
    let total = LAND.plots.len();
    eprintln!(
        "verified {}/{total} by destination {counts:?}; failed={failed}; one-way metres={metres:.1} max={longest:.1}",
        total - failed
    );
    eprintln!("pre-verge detours={detours}; using widened reservation={repaired}");
    assert_eq!(total, 1601);
    assert!(counts.contains_key(&Use::Sidewalk));
    assert!(counts.contains_key(&Use::Shoulder));
    let verified = counts.values().sum::<usize>();
    assert_eq!(verified + failed, total);
    assert_eq!(
        verified, total,
        "every surveyed door must reach a public verge"
    );
}

// A02. Count horizontal square metres once per finding, not once per
// approach ray. Keep the first cell centre and both addresses in the ledger.
// Different findings can cover the same cell, so their areas are not additive.
type LandConflict = (&'static str, u32, Option<u32>, Use);

#[derive(Default)]
struct LandAudit {
    area: BTreeMap<Use, usize>,
    findings: BTreeMap<LandConflict, (usize, f32, f32)>,
}

impl LandAudit {
    fn cell(&mut self, x: f32, z: f32, plots: &[&Plot]) {
        let d = road_distance(x, z);
        let face = survey(x, z, d).0;
        *self.area.entry(face.usage).or_default() += 1;
        let mut record = |kind, seed, other| {
            self.findings
                .entry((kind, seed, other, face.usage))
                .or_insert((0, x, z))
                .0 += 1;
        };
        // Read claims BEFORE park, road, trench and nearest-plot precedence.
        // Gardens and other rank-4 fallbacks are not exclusive reservations.
        for (i, plot) in plots.iter().enumerate() {
            let h = plot.house;
            let (u, v) = h.metric(Pos::new(x, 0., z));
            let front = -v - h.d() * 0.5;
            let setback = front > 0. && front <= plot.run && u.abs() <= h.w() * 0.5;
            if setback && matches!(face.usage, Use::RailCut | Use::ChannelBed) {
                record("cut in setback", h.seed, None);
            }
            if setback && d <= streets::LANE_EDGE {
                record("lane in setback", h.seed, None);
            }
            if setback && face.material == Finish::Grass {
                record("grass in setback", h.seed, face.owner);
            }
            let Some((rank, _, claim)) = plot.sample(x, z) else {
                continue;
            };
            if rank >= 4 {
                continue;
            }
            for other in &plots[..i] {
                if let Some((r, _, _)) = other.sample(x, z)
                    && r < 4
                {
                    let kind = if rank == 0 && r == 0 {
                        "footprint overlap"
                    } else if rank <= 1 && r <= 1 {
                        "access overlap"
                    } else {
                        "competing yards/walks"
                    };
                    record(kind, h.seed, Some(other.house.seed));
                }
            }
            if face.owner.is_some() && face.owner != claim.owner {
                record("other owner", h.seed, face.owner);
            }
            if matches!(face.usage, Use::RailCut | Use::ChannelBed) {
                record("cut through claim", h.seed, None);
            }
            if d <= streets::LANE_EDGE {
                record("lane over claim", h.seed, None);
            }
            if rank <= 1 && face.material == Finish::Grass {
                record("grass gap", h.seed, face.owner);
            }
        }
    }
}

// Probe the opening itself, then replay the actual connection: a rejected
// straight setback is not proof that the door is stranded.
// Inject the support query so the control can remove the aperture without
// mutating shared world state. Vehicle solid() includes even the open door.
fn blocked_opening(plot: &Plot, support_at: impl Fn(Pos, u64) -> Option<f32>) -> Option<Pos> {
    let door = approach(plot, 0., 0.);
    if support_at(door, 0).is_none_or(|y| (y - door.y).abs() > 0.002) {
        return Some(door);
    }
    let Some(mut path) = street_exit(door) else {
        return Some(door);
    };
    if path.first().is_none_or(|p| p.dist(door) > 0.002)
        || !path
            .last()
            .is_some_and(|p| matches!(ground(p.x, p.z).usage, Use::Sidewalk | Use::Shoulder))
        || !replay(&path)
    {
        return Some(door);
    }
    path.reverse();
    (!replay(&path)).then_some(door)
}

#[test]
fn land_overlay_detects_overlap_and_blocked_threshold() {
    let plot = LAND
        .plots
        .iter()
        .find(|p| (p.house.c.x, p.house.c.z) == (24., 27.))
        .unwrap();
    let h = plot.house;
    let mut audit = LandAudit::default();
    audit.cell(24.5, 27.5, &[plot]);
    assert!(audit.findings.is_empty());
    let second = Plot::new(House {
        seed: h.seed ^ 1,
        ..h
    });
    audit.cell(24.5, 27.5, &[plot, &second]);
    assert_eq!(
        audit.findings.get(&(
            "footprint overlap",
            second.house.seed,
            Some(h.seed),
            Use::Building,
        )),
        Some(&(1, 24.5, 27.5))
    );
    assert_eq!(blocked_opening(plot, contact), None);
    let door = approach(plot, 0., 0.);
    let barrier = |p: Pos, t| contact(p, t).filter(|_| p.dist(door) >= 0.5);
    assert_eq!(blocked_opening(plot, barrier), Some(door));
}

fn land_anchor(kind: &str, name: &str, p: Pos) {
    let g = ground(p.x, p.z);
    let dy = p.y - height(p.x, p.z);
    let road = road_distance(p.x, p.z);
    let cut = crate::transit::trench(p.x, p.z);
    let mut claims = Vec::new();
    for &id in LAND.index.get(&bin(p.x, p.z)).into_iter().flatten() {
        let plot = &LAND.plots[id];
        if let Some((_, _, claim)) = plot.sample(p.x, p.z) {
            claims.push((plot.house.seed, claim.usage));
        }
    }
    // A roof goal or underground train is not a surface collision.
    eprintln!("{kind} {name} {p:?} dy={dy:.2} road={road:.2} trench={cut} {g:?} claims={claims:?}");
}

#[test]
#[ignore = "regional square-metre overlay and door replay; run serially with --nocapture"]
fn regional_land_overlay() {
    let mut audit = LandAudit::default();
    // LAND indexes rotated footprints, their margins and long door runs.
    // Traverse disjoint bins, including unclaimed ground between neighbours.
    let bins: Vec<_> = LAND.index.iter().collect();
    let batches: Vec<_> = bins.chunks(128).collect();
    let ledgers = survey_ordered(&batches, |batch| {
        let mut audit = LandAudit::default();
        for &(&(i, j), ids) in *batch {
            let plots: Vec<_> = ids.iter().map(|&id| &LAND.plots[id]).collect();
            for x in i * 20..i * 20 + 20 {
                for z in j * 20..j * 20 + 20 {
                    audit.cell(x as f32 + 0.5, z as f32 + 0.5, &plots);
                }
            }
        }
        audit
    });
    // Contiguous batches in index order preserve each finding's first cell.
    for ledger in ledgers {
        for (usage, area) in ledger.area {
            *audit.area.entry(usage).or_default() += area;
        }
        for (key, (area, x, z)) in ledger.findings {
            audit.findings.entry(key).or_insert((0, x, z)).0 += area;
        }
    }
    let mut overlaps = 0;
    for (&(kind, owner, other, usage), &(area, x, z)) in &audit.findings {
        eprintln!(
            "{kind} owner={owner:08x} other={other:?} use={usage:?} first=({x},{z}) area={area}m²"
        );
        if kind == "footprint overlap" {
            overlaps += area;
        }
    }
    let mut blocked = 0;
    let openings = survey_ordered(&LAND.plots, |plot| blocked_opening(plot, contact));
    for (plot, opening) in LAND.plots.iter().zip(openings) {
        if let Some(p) = opening {
            blocked += 1;
            eprintln!(
                "blocked {:08x} {} {p:?} setback={:.2}m",
                plot.house.seed, plot.district, plot.run
            );
        }
    }
    // Cycle the real menu at every station, including location-dependent
    // starts. Jobs without a spatial goal have no footprint to overlay.
    let mut stations = 0;
    let mut goals = 0;
    for (pos, name) in crate::transit::stations() {
        stations += 1;
        land_anchor("station", name, pos);
        let mut game = Game {
            players: vec![crate::model::Player {
                pos,
                hp: 100,
                ..Default::default()
            }],
            pvp: true,
            ..Default::default()
        };
        let mut seen = std::collections::BTreeSet::new();
        loop {
            crate::jobs::act(&mut game, 0, 'j');
            let player = &game.players[0];
            if !seen.insert(player.job.clone()) {
                break;
            }
            if let Some(goal) = player.goal {
                goals += 1;
                land_anchor("job", &player.job, goal);
            }
        }
        assert_eq!(seen.len(), 17, "incomplete job menu at {name}");
    }
    eprintln!(
        "regional m² {:?}; stations={stations} goals={goals} blocked={blocked} footprint overlap={overlaps}m²",
        audit.area
    );
    assert_eq!(audit.area.values().sum::<usize>(), LAND.index.len() * 400);
    assert_eq!(LAND.plots.len(), 1601);
    assert!(stations > 0);
    assert_eq!(goals, stations * 14);
    assert_eq!((overlaps, blocked), (0, 0));
}

#[test]
fn deep_arrival_square_respects_the_door_and_rear_garden() {
    let mut h = LAND
        .plots
        .iter()
        .find(|p| p.house.c.x == 24. && p.house.c.z == 27.)
        .unwrap()
        .house;
    h.yaw = 0.73;
    let mut plot = Plot::new(h);
    plot.entry = -2.;
    plot.run = 32.;
    plot.bypass.set(None).unwrap();
    let sample = |plot: &Plot, u, front: f32| {
        let p = h.point(u, h.c.y, -h.d() * 0.5 - front);
        plot.sample(p.x, p.z)
            .map(|(rank, _, g)| (rank, g.usage, g.material))
    };
    let side = 4.;
    assert_eq!(
        sample(&plot, plot.entry, 24.),
        Some((1, Use::Approach, Finish::Walk))
    );
    assert_eq!(
        sample(&plot, plot.entry + side, 24.),
        Some((4, Use::Forecourt, Finish::Square))
    );
    assert_eq!(sample(&plot, plot.entry + side, 19.), None);
    assert_eq!(sample(&plot, plot.entry + side, 33.), None);
    plot.developed = false;
    assert_eq!(sample(&plot, plot.entry + side, 24.), None);
    for (u, depth, finish) in [
        (0., 4., Finish::Gravel),
        (3., 4., Finish::Soil),
        (3., 7., Finish::Grass),
    ] {
        assert_eq!(
            sample(&plot, u, -h.d() - depth),
            Some((4, Use::Garden, finish))
        );
    }
}
