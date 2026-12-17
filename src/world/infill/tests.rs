use super::*;
use std::collections::{BTreeMap, BTreeSet};

fn fitted() -> Vec<House> {
    (-19..=18)
        .flat_map(|i| (-6..=5).flat_map(move |j| settlement::lots(i, j).iter().copied()))
        .collect()
}

#[test]
fn infill_occupancy_and_thresholds() {
    let mut census = BTreeMap::new();
    let proposals = houses();
    let ids: BTreeSet<_> = proposals.iter().map(|h| h.seed).collect();
    assert_eq!(ids.len(), proposals.len());
    let mut accepted = BTreeSet::new();
    for h in fitted() {
        let row = census.entry(neighborhood(h.c)).or_insert((0, 0, 0., 0));
        row.0 += 1;
        if !h.downtown() {
            continue;
        }
        assert!(ids.contains(&h.seed) && accepted.insert(h.seed));
        assert!(sound(h));
        row.1 += 1;
        row.2 += h.w() * h.d();
        row.3 += h.floors;
        let door = h.point(h.layout().entry, h.c.y, -h.d() * 0.5);
        assert_eq!(nearby(door).unwrap().seed, h.seed);
        let curb = h.point(h.layout().entry, h.c.y, -h.d() * 0.5 - 2.);
        let p = walk(door, curb.x - door.x, curb.z - door.z, 0);
        assert!(p.dist(curb) < 0.01, "{:08x}: {door:?} -> {p:?}", h.seed);
        assert!(walk(p, door.x - p.x, door.z - p.z, 0).dist(door) < 0.01);
    }
    eprintln!(
        "Core: {}/{} fitted; (all lots, additions, added footprint m², storeys) {census:?}",
        accepted.len(),
        proposals.len()
    );
    assert!(accepted.len() >= 80);
}

#[test]
fn folded_market_roofs_keep_a_kilometre_of_clear_crossings() {
    let lots = fitted();
    let mut previous: Option<House> = None;
    let mut length = 0.;
    for (i, z) in [28.75, 49.75, 70.75, 91.75].into_iter().enumerate() {
        let mut row: Vec<_> = lots
            .iter()
            .copied()
            .filter(|h| h.downtown() && h.c.z == z && h.c.x < -1040.)
            .collect();
        row.sort_by(|a, b| a.c.x.total_cmp(&b.c.x));
        assert_eq!(row.len(), 11, "row {i}");
        if i % 2 == 1 {
            row.reverse();
        }
        for h in row {
            let deck = h.y(h.floors);
            // At the rear of the stair opening, out of the +X ladder lane.
            for s in [-1., 1.] {
                let lip = h.point(s * (h.w() * 0.5 - 1.), deck, 6.5);
                assert_eq!(support(h, lip, 0), Some(deck));
            }
            if let Some(a) = previous {
                let along = a.c.z == h.c.z;
                let gap = if along {
                    (h.c.x - a.c.x).abs() - (h.w() + a.w()) * 0.5
                } else {
                    (h.c.z - a.c.z).abs() - (h.d() + a.d()) * 0.5
                };
                assert!((3.4..=3.6).contains(&gap));
                assert!((a.y(a.floors) - deck).abs() < 0.1);
                // Replay each crossing from a running start. The turn goes
                // through the middle of the end bay, clear of the stair.
                let dir = (h.c.x - a.c.x).signum();
                let (x, z, dx, dz) = if along {
                    (dir * (a.w() * 0.5 - 1.25), 6.5, dir * 0.2, 0.)
                } else {
                    (0., a.d() * 0.5 - 1.25, 0., 0.2)
                };
                let mut runner = crate::model::Player {
                    pos: a.point(x, a.y(a.floors), z),
                    hp: 100,
                    ..Default::default()
                };
                for tick in 0..45 {
                    motion(&mut runner, dx, dz, tick == 0, tick);
                    if !runner.gait.airborne && !runner.perched && h.contains(runner.pos, -0.4) {
                        break;
                    }
                }
                assert!(
                    h.contains(runner.pos, -0.4)
                        && (runner.pos.y - deck).abs() < 0.01
                        && runner.hp == 100,
                    "{a:?} -> {h:?}: {:?}",
                    runner.pos
                );
                length += a.c.dist(h.c);
            }
            previous = Some(h);
        }
    }
    assert!(length > 1000., "{length} m");
}

#[test]
fn market_escape_climbs_from_the_public_side_to_the_roof() {
    let h = fitted()
        .into_iter()
        .find(|h| h.downtown() && h.c.z == 28.75 && h.c.x < -1300.)
        .unwrap();
    let foot = h.point(h.w() * 0.5 + 0.7, h.c.y, -0.9);
    let mut p = crate::model::Player {
        pos: foot,
        hp: 100,
        ..Default::default()
    };
    for t in 0..240 {
        motion(&mut p, -0.1, 0., true, t);
        if !p.gait.airborne && !p.perched && h.on_roof(p.pos) {
            break;
        }
    }
    assert!(
        h.on_roof(p.pos) && h.contains(p.pos, -0.4) && p.hp == 100,
        "{p:?}"
    );
}
