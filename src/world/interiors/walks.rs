//! Probe the same historic geometry that blocks movement and feeds the atlas.
use super::super::{nearby, spawn, support, walk};
use super::*;

fn row(x: f32) -> House {
    let h = nearby(Pos::new(x, 0., 27.)).unwrap();
    assert!(!h.modern());
    h
}

// Exercise the actual axis sweeps in both directions. An open destination
// alone wouldn't catch a sealed entrance or a trapped return path.
fn visit(h: House, f: i32, route: &[(f32, f32)]) {
    let mut p = h.at(route[0].0, h.y(f), route[0].1);
    assert_eq!(support(h, p, 0), Some(p.y));
    for &(x, z) in route.iter().skip(1).chain(route.iter().rev().skip(1)) {
        let q = h.at(x, h.y(f), z);
        p = walk(p, q.x - p.x, q.z - p.z, 0);
        assert!(
            p.dist(q) < 0.01 && (p.y - q.y).abs() < 0.01,
            "{h:?} floor {f}: {p:?} wanted {q:?}"
        );
    }
}

fn partition(h: House, f: i32, x: f32, z: f32) {
    let mut wall = false;
    rooms(h, f, |Rect(u, v, w, d), height, _| {
        wall |= height == STOREY && (x - u).abs() < w / 2. && (z - v).abs() < d / 2.;
    });
    assert!(
        wall,
        "missing full-height partition at {x},{z} on {h:?} F{f}"
    );
    assert_eq!(support(h, h.at(x, h.y(f), z), 0), None);
}

#[test]
fn opening_flat_is_self_contained_and_next_door_has_its_own_entry() {
    let h = row(24.);
    assert_eq!(h.at(0., h.y(5), 6.), spawn());
    for x in [0., 0.65] {
        visit(h, 5, &[(x, 6.), (x, 0.), (-6., 0.)]);
    }
    for f in 1..h.floors {
        visit(h, f, &[(0., 6.), (0., 3.72), (-3.45, 3.72), (3.6, 3.72)]);
        visit(h, f, &[(0., 6.), (0., 5.6), (3.15, 5.6)]);
        visit(h, f, &[(0., 6.), (-2.5, 6.), (-2.5, 6.5)]);
        // No shortcut from either wet area to the window rooms.
        for x in [-2.6, 3.] {
            partition(h, f, x, 4.98);
        }
        partition(h, f, -1.2, 2.8);
        partition(h, f, 1.56, 7.3);
        let mut fixtures = (false, false, false, false);
        layout(h, f, |Rect(x, z, w, d), height, _, finish| {
            if z < 2. || x > 5. {
                return;
            }
            match finish {
                Toilet => fixtures.0 = x < -1.2,
                Basin if x > 0. => fixtures.1 = z < 4.9,
                Hob => fixtures.2 = z < 4.9 && height <= 0.92,
                Coverlet => {
                    fixtures.3 = (1.4..=1.8).contains(&w) && (2.0..=2.15).contains(&d) && z > 6.
                }
                _ => (),
            }
        });
        assert_eq!(fixtures, (true, true, true, true), "floor {f}");
    }
    visit(
        h,
        5,
        &[
            (0., 0.),
            (6., 0.),
            (6., -4.),
            (6.55, -4.),
            (6.55, -7.15),
            (9., -7.15),
        ],
    );
    partition(h, 5, 5., -7.15);
    partition(h, 5, 9., -5.25);
    partition(h, 5, 7.18, -6.);
}

#[test]
fn dispatch_archives_have_distinct_return_routes() {
    let quay = row(-936.);
    let rail = row(-2856.);
    let link = nearby(Pos::new(984., 0., -933.)).unwrap();
    for h in [quay, rail, link] {
        assert_eq!(h.purpose(1), OFFICE.0);
        for f in 1..h.floors {
            assert!(super::super::verify_plan(h, f), "{h:?} floor {f}");
        }
    }
    visit(quay, 1, &[(0., 0.), (0., 7.4), (3., 7.4)]);
    partition(quay, 1, 3., 4.7);
    partition(quay, 1, 1.1, 5.6);
    visit(rail, 1, &[(0., 0.), (0., 3.5), (-2.6, 3.5)]);
    visit(rail, 1, &[(0., 0.), (0., 7.6), (3., 7.6)]);
    partition(rail, 1, -1.2, 5.6);
    partition(rail, 1, 1.3, 3.5);
    visit(
        link,
        1,
        &[
            (0., 0.),
            (0., 3.),
            (-2.1, 3.),
            (-2.1, 6.46),
            (-3., 6.46),
            (-3., 8.),
            (0., 8.),
        ],
    );
    partition(link, 1, -1.24, 5.5);
    partition(link, 1, -1.8, 7.04);
}

#[test]
fn bread_is_on_a_counter_not_in_the_walkway() {
    let h = row(24.);
    visit(
        h,
        0,
        &[
            (0., -9.),
            (0., -6.),
            (0., -4.75),
            (8.65, -4.75),
            (8.65, -7.3),
        ],
    );
    // Actual extents of all three loaves drawn separately by places.rs.
    for x in [2.42, 3., 3.58] {
        let mut supported = false;
        rooms(h, 0, |Rect(u, v, w, d), height, _| {
            supported |=
                height == 1. && (x - u).abs() + 0.28 <= w / 2. && (v + 6.5).abs() + 0.475 <= d / 2.;
        });
        assert!(supported, "unsupported loaf at {x}");
    }
}

#[test]
fn side_entries_are_real_and_separated_from_the_gallery() {
    let hotel = row(424.);
    let dorm = row(-56.);
    for side in [-1., 1.] {
        visit(
            hotel,
            1,
            &[
                (0., 0.),
                (0., -3.7),
                (side * 2.65, -3.7),
                (side * 2.65, -5.4),
            ],
        );
        partition(hotel, 1, side * 1.17, -5.4);
        visit(dorm, 1, &[(0., 0.), (0., 3.75), (side * 2.65, 3.75)]);
        partition(dorm, 1, side * 1.22, 5.);
    }
    let alley = row(104.);
    visit(alley, 1, &[(0., 0.), (0., -6.14), (-2.9, -6.14)]);
    partition(alley, 1, -2.9, -5.6);
    partition(alley, 1, -1.24, -7.5);
}

#[test]
fn arcade_crossing_ticket_loop_and_cold_airlock_are_not_interchangeable() {
    let market = row(504.);
    visit(market, 0, &[(-6., 0.), (-6., -5.), (9., -5.), (9., -4.)]);
    let hall = row(-456.);
    visit(
        hall,
        0,
        &[(0., 0.), (0., -2.8), (-4.6, -2.8), (-4.6, -7.9), (0., -7.9)],
    );
    partition(hall, 0, -2.83, -5.);
    let ice = row(-376.);
    visit(
        ice,
        0,
        &[
            (0., -9.),
            (0., -6.5),
            (3., -6.5),
            (0., -6.5),
            (0., -4.3),
            (3., -4.3),
        ],
    );
    for x in [-2.6, 3.] {
        partition(ice, 0, x, -5.6);
    }
    partition(ice, 0, 5., -6.5);
}
