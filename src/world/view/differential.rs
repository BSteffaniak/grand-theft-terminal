use super::*;

#[cfg(feature = "client")]
fn original_detail(eye: Pos, near: f32, out: &mut Vec<Block>) {
    let radius = distant::DETAIL;
    for i in cell(eye.x - radius)..=cell(eye.x + radius) {
        for j in cell(eye.z - radius)..=cell(eye.z + radius) {
            houses(i, j, |h| {
                let d = eye.dist(h.c);
                if h.modern() {
                    if h.landmark().is_none()
                        && d < distant::detail_radius(h)
                        && h.distance_to_edge(eye) >= 110.
                    {
                        frontages::emit(h, eye, out);
                    }
                    return;
                }
                if d > near && d < distant::detail_radius(h) {
                    architecture::silhouette(h, out);
                }
            });
        }
    }
}

use crate::scene::assert_same_blocks;

#[cfg(feature = "client")]
#[test]
fn skyline_order_and_profile_handoffs() {
    let h = *sites().first().unwrap();
    for eye in [
        spawn(),
        Pos::new(25., 0., 34.),
        Pos::new(-80., 90., -80.),
        Pos::new(0., 0., 0.),
        h.c,
        h.point(185., h.c.y + 20., 0.),
        Pos::new(4750., 1., 280.),
        spawn(),
    ] {
        let near = if inside(eye) { 110. } else { 160. };
        let mut expected = Vec::new();
        original_detail(eye, near, &mut expected);
        let mut actual = Vec::new();
        detail(eye, near, &mut actual);
        assert_same_blocks(&actual, &expected);
    }
}

#[test]
fn frames_preserve_room_lift_and_soffit_order() {
    let mut g = Game::default();
    for &h in sites() {
        for (f, offset, tick) in [
            (0, 0., 0),
            (1, 14., 93),
            (h.floors - 1, 13.99, 136),
            (0, 49., 271),
            (0, 0., 400),
        ] {
            let eye = h.point(h.w() / 2. + offset, h.y(f), 0.);
            g.tick = tick;
            g.changes.insert(h.light(f, 1), (tick != 0) as i32);
            let mut expected = Vec::new();
            let mut actual = Vec::new();
            modern::reference(&g, h, eye, &mut expected);
            modern::emit(&g, h, eye, &mut actual);
            assert_same_blocks(&actual, &expected);
        }
    }
}

#[test]
fn proxies_match_at_face_and_detail_boundaries() {
    let first = nearby(spawn()).unwrap();
    for h in [
        first,
        House {
            yaw: 0.35,
            sx: 1.2,
            ..first
        },
    ] {
        for d in [44.99, 45., 75.99, 76., 95., 95.01, 160.] {
            for local in [
                (-13., -10.),
                (-12., -9.),
                (12., -8.),
                (0., 9.),
                (13., 10.),
                (-14., -11.),
            ] {
                let mut expected = Vec::new();
                let mut actual = Vec::new();
                architecture::exterior(h, local, d, false, &mut expected);
                architecture::proxy(h, local, d, &mut actual);
                assert_same_blocks(&actual, &expected);
            }
        }
    }
}

#[test]
fn street_survey_and_bridge_match_after_revisits() {
    for i in (0..140).chain([0, 0, -13, -13]) {
        let mut expected = Vec::new();
        let mut actual = Vec::new();
        street(i, 0, |r, dy, c| {
            expected.push((r, dy, c, height(r.0, r.1).to_bits()))
        });
        fixtures(i, 0, |r, dy, c, y| actual.push((r, dy, c, y.to_bits())));
        assert_eq!(actual, expected);
    }
    for d in [0., 55., 114., 115., 1.] {
        let mut expected = Vec::new();
        let mut actual = Vec::new();
        if d < 115. {
            bridge(&mut expected);
        }
        if d < 55. {
            bridge_detail(&mut expected);
        }
        bridge_view(Pos::new(d, 0., 120.), &mut actual);
        assert_same_blocks(&actual, &expected);
    }
}
