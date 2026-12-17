//! Upper carriageways are not survey roads: a crossing has no turn onto
//! the street below. Work in local deck coordinates, translating the
//! drawing, lane samples and support by the same city bench elevation.
use super::{Block, Kind, Pos, Span};
use crate::world::terrain::layers::Section;
use std::sync::LazyLock;

const fn bridge(x: f32, z: f32) -> Span {
    Span {
        kind: Kind::Freight,
        x,
        z,
        opening: 28.,
        ramp: 112.,
        half_width: 6.,
        rise: 5.8,
    }
}

// All four approaches stay inside the 1600 m flat settlement benches.
const DECKS: [(&str, Span, f32); 2] = [
    ("Assay Flyover", bridge(-7200., -740.), 24.),
    ("Gilders Flyover", bridge(3200., -4960.), 12.),
];

pub(in crate::world::terrain) fn flyover_section(x: f32, z: f32, pad: f32) -> Option<Section> {
    for (_, span, datum) in DECKS {
        if let Some(mut s) = span.section(x, z, pad) {
            s.top += datum;
            s.soffit += datum;
            return Some(s);
        }
    }
    None
}

pub(in crate::world::terrain) fn flyovers() -> impl Iterator<Item = (&'static str, &'static [Pos])>
{
    static ROUTES: LazyLock<[(&str, Vec<Pos>); 2]> = LazyLock::new(|| {
        DECKS.map(|(name, span, datum)| {
            let end = span.end() as i32;
            let points = (-end..=end)
                .step_by(2)
                .map(|u| {
                    let u = u as f32;
                    span.point(u, datum + span.top(u), 0.)
                })
                .collect();
            (name, points)
        })
    });
    ROUTES
        .iter()
        .map(|(name, points)| (*name, points.as_slice()))
}

pub(super) fn emit(eye: Pos, out: &mut Vec<Block>) {
    for (_, span, datum) in DECKS {
        let range = (eye.x - span.x).hypot(eye.z - span.z) - span.end();
        if range < 1200. {
            let start = out.len();
            span.draw(out, range < 180.);
            for part in &mut out[start..] {
                part.pos.y += datum;
            }
        }
    }
}

#[test]
fn upper_lanes_match_both_toes_and_clear_the_lower_street() {
    use crate::world::terrain::road_distance;
    for ((_, span, datum), (_, points)) in DECKS.into_iter().zip(flyovers()) {
        for end in [points[0], *points.last().unwrap()] {
            assert_eq!(end.y, datum);
            assert!(road_distance(end.x, end.z) < 0.001);
        }
        for p in points {
            let s = flyover_section(p.x, p.z, 0.).unwrap();
            assert_eq!(p.y, s.top);
            assert_eq!(s.rail, 0.);
        }
        for i in -6..=6 {
            let s = flyover_section(span.x + i as f32, span.z, 0.5).unwrap();
            assert!(!s.fill && s.soffit - datum >= 4.99);
        }
        assert!(road_distance(span.x, span.z) < 0.001);
    }
}

#[test]
fn regional_survey_keeps_city_gates_and_mileage() {
    use crate::world::{road_routes, settlement::local_streets};
    use std::collections::BTreeMap;

    // Measure each named route once, including local streets when the
    // settlement survey hasn't yet been appended to the terrain index.
    let roads: BTreeMap<_, _> = road_routes().collect();
    let mut metres = 0_f64;
    for points in roads.values() {
        for pair in points.windows(2) {
            metres += pair[0].dist(pair[1]) as f64;
        }
    }
    for (name, points) in local_streets() {
        if !roads.contains_key(name) {
            for pair in points.windows(2) {
                metres += (pair[0].0 - pair[1].0).hypot(pair[0].1 - pair[1].1) as f64;
            }
        }
    }
    assert!(metres >= 800_000., "{metres} survey metres");
    for (name, gate) in [
        ("Redstone Highway", (-5744., 800.)),
        ("Sundown Freight Road", (-8656., 800.)),
        ("Lode Canyon", (-7200., 2256.)),
        ("Ore Highway", (-7200., -656.)),
        ("Sunhaven Highway", (3200., -5090.)),
        ("South Lantern Way", (3200., -7915.)),
        ("Sunwake Highway", (4657., -6500.)),
        ("Clockmarket Pike", (1743., -6500.)),
    ] {
        assert!(roads[name].iter().any(|p| (p.x, p.z) == gate), "{name}");
        assert!(
            local_streets().iter().any(|(_, r)| r.contains(&gate)),
            "{name}"
        );
    }
}
