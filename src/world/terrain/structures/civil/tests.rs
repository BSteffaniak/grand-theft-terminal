use super::*;
use crate::world::terrain::{
    ceiling, drive_height, layers, outdoor_support, road_routes, solid, water_level,
};

#[test]
fn surveyed_channels_pass_below_every_deck() {
    for bridge in BRIDGES.iter() {
        let axis = bridge.axis;
        // The river meanders: the deepest point isn't necessarily midspan.
        let (depth, p) = (0..axis.len as usize)
            .filter_map(|i| {
                let mut p = axis.point(i as f32, 0., 0.);
                p.y = water_level(p.x, p.z)?;
                Some((p.y - height(p.x, p.z), p))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or_else(|| panic!("No channel at {},{}", axis.x, axis.z));
        assert!(depth >= 7., "{p:?}: {depth}");
        assert_eq!(p.y, if bridge.form == Form::Arch { 40. } else { 0. });
        assert!(ceiling(p).is_some_and(|limit| limit > p.y + 5.), "{p:?}");
        assert!(!solid(p), "{p:?}");
        assert_eq!(drive_height(p.x, p.z, p.y), height(p.x, p.z));
    }
}

#[test]
fn all_nine_survey_crossings_have_two_levels_and_clear_approaches() {
    assert_eq!(BRIDGES.len(), 9);
    for bridge in BRIDGES.iter() {
        let axis = bridge.axis;
        let (name, route) = road_routes()
            .find(|(_, r)| {
                r[0].dist(axis.point(0., 0., 0.)) < 0.01
                    && r.last().unwrap().dist(axis.point(axis.len, 0., 0.)) < 0.01
            })
            .unwrap();
        for v in [-5., 0., 5.] {
            let mut last = bridge.datum;
            for stake in route {
                let (u, offset) = axis.local(stake.x, stake.z);
                assert!(offset.abs() < 0.01, "{name}");
                let mut p = axis.point(u, bridge.top(u), v);
                if u < TOE || u > axis.len - TOE {
                    p.y = height(p.x, p.z);
                }
                let y = drive_height(p.x, p.z, last);
                assert!((y - last).abs() < 0.3, "{name} {p:?}: {last}");
                assert!((y - p.y).abs() < 0.02, "{name} {p:?}: {y}");
                assert!(!solid(Pos { y: y + 0.62, ..p }), "{name} {p:?}");
                assert!(
                    (outdoor_support(p, false).unwrap() - p.y).abs() < 0.02,
                    "{name} {p:?}"
                );
                last = y;
            }
        }
        let u = axis.len * 0.5;
        let p = axis.point(u, bridge.top(u), 0.);
        let bed = height(p.x, p.z);
        assert!(bed < p.y - 9., "{name}: {bed}");
        assert_eq!(drive_height(p.x, p.z, bed), bed);
        assert!(ceiling(Pos { y: bed, ..p }).unwrap() > bed + 3.);
        assert!(ceiling(p).is_none());
        assert!((bridge_height(p.x, p.z).unwrap() - p.y).abs() < 0.001);
        let guard = axis.point(u, p.y, HALF);
        assert!(layers::blocked(Pos {
            y: p.y + 0.62,
            ..guard
        }));
        assert_eq!(layers::support(guard, false), None);
        for t in bridge.piers() {
            let pier = axis.point(axis.len * t, bed, 0.);
            assert!(layers::blocked(pier));
            assert_eq!(layers::support(pier, false), None);
        }
    }
}

#[test]
fn drawn_spans_include_bearings_and_open_waterways() {
    for bridge in BRIDGES.iter() {
        let mut blocks = vec![];
        bridge.draw(&mut blocks, true);
        let axis = bridge.axis;
        assert!(
            blocks
                .iter()
                .all(|b| b.size.y > 0. && b.size.z > 0. && b.pos.y.is_finite())
        );
        for t in bridge.piers() {
            let u = axis.len * t;
            let p = axis.point(u, 0., 0.);
            assert!(
                blocks
                    .iter()
                    .any(|b| b.pos.dist(p) < 0.01 && b.pos.y - b.size.y * 0.5 <= height(p.x, p.z))
            );
        }
        let center = axis.point(axis.len * 0.5, 0., 0.);
        let bed = height(center.x, center.z);
        assert!(blocks.iter().all(
            |b| b.pos.dist(center) > 1. + b.size.z * 0.5 || b.pos.y - b.size.y * 0.5 > bed + 3.
        ));
        match bridge.form {
            Form::Suspension => assert!(blocks.iter().any(|b| b.color == GOLD && b.size.y > 40.)),
            Form::Arch => assert!(blocks.iter().any(|b| b.color == MASONRY && b.size.y > 40.)),
            Form::Viaduct => {}
        }
    }
}

#[test]
fn needle_highway_passes_between_portals_below_a_solid_ridge() {
    let (_, route) = road_routes()
        .find(|(name, _)| *name == "Needle Highway")
        .unwrap();
    let mut covered = 0;
    for stake in route.iter().filter(|p| (7600. ..7860.).contains(&p.z)) {
        let p = Pos {
            y: height(stake.x, stake.z),
            ..*stake
        };
        assert_eq!(drive_height(p.x, p.z, p.y), p.y);
        assert_eq!(outdoor_support(p, false), Some(p.y));
        assert!(!solid(Pos { y: p.y + 0.62, ..p }));
        if let Some(limit) = ceiling(p) {
            assert!(limit > p.y + 3.);
            let crest = drive_height(p.x, p.z, f32::MAX);
            assert!(crest > limit + 3.);
            assert_eq!(outdoor_support(Pos { y: crest, ..p }, false), Some(crest));
            assert!(layers::blocked(Pos {
                y: limit + layers::BODY + 0.05,
                ..p
            }));
            let wall = Pos { x: p.x + 14., ..p };
            if civil_section(wall.x, wall.z, 0.).is_none() {
                continue;
            }
            assert!(layers::blocked(wall));
            assert_eq!(layers::support(wall, false), None);
            covered += 1;
        }
    }
    assert!(covered > 45);
}
