use super::*;
use crate::world::{contact, walk};

#[test]
fn side_stairs_link_both_banks_to_each_deck() {
    for span in layers::SPANS.into_iter().filter(|s| s.stairs() > 0) {
        for sign in [-1., 1.] {
            let u = sign * (span.opening + 1.5);
            let start = span.point(u, span.top(u), 0.);
            let length = span.half_width + span.stairs() as f32 * 0.5 + 1.;
            let bottom = walk(start, length, 0., 0);
            assert!(
                bottom.dist(span.point(u, 0., length)) < 0.03 && bottom.y.abs() < 0.02,
                "{start:?} → {bottom:?}"
            );
            let back = walk(bottom, -length, 0., 0);
            assert!(
                back.dist(start) < 0.03 && (back.y - start.y).abs() < 0.02,
                "{bottom:?} → {back:?}"
            );
        }
    }
}

#[test]
fn stair_landings_rejoin_the_step_free_route_on_both_banks() {
    for s in layers::SPANS.into_iter().filter(|s| s.stairs() > 0) {
        let outside = s.half_width + s.stairs() as f32 * 0.5 + 0.25;
        for sign in [-1., 1.] {
            let stair = sign * (s.opening + 1.5);
            let end = sign * (s.end() + 1.);
            let stripe = 1.25 - s.half_width;
            let start = s.point(stair, 0., outside);
            let mut p = start;
            // Climb once, follow the stripe to the far bank, reverse,
            // then reach the same stair foot around the retaining wall.
            for (u, v, y) in [
                (stair, stripe, s.top(stair)),
                (-end, stripe, 0.),
                (end, stripe, 0.),
                (end, outside, 0.),
                (stair, outside, 0.),
            ] {
                let goal = s.point(u, y, v);
                let steps = (p.dist(goal) * 8.).round() as usize;
                let dx = (goal.x - p.x) / steps as f32;
                let dz = (goal.z - p.z) / steps as f32;
                for _ in 0..steps {
                    let prev = p;
                    p = walk(p, dx, dz, 0);
                    if v == stripe && u != stair {
                        assert!((p.y - prev.y).abs() <= 0.125 / 12. + 0.0001);
                    }
                }
                assert!(
                    p.dist(goal) < 0.001 && (p.y - y).abs() < 0.001,
                    "{start:?}: {p:?} vs {goal:?}"
                );
            }
        }
    }
}

#[test]
fn freight_paths_clear_the_recessed_lamps() {
    let s = layers::SPANS[0];
    let mut blocks = Vec::new();
    structures::emit(s.point(0., 0., 0.), &mut blocks);
    for side in [-1., 1.] {
        let mut p = s.point(side * 9., 0., -9. * side);
        let mut lights = 0;
        for tick in 1..=144 {
            p = walk(p, 0., side * 0.125, tick);
            assert_eq!(p.y, 0.);
            for b in blocks
                .iter()
                .filter(|b| b.color == 0xffedbb && b.pos.dist(p) < 0.01)
            {
                let clear = ceiling(p).unwrap() + layers::BODY;
                assert!((b.pos.y - b.size.y / 2. - clear).abs() < 0.01);
                lights += 1;
            }
        }
        assert_eq!(lights, 2);
        assert_eq!(p.z, s.z + side * 9.);
    }
}

#[test]
fn crossings_preserve_the_approach_in_both_directions() {
    for span in layers::SPANS
        .into_iter()
        .chain([layers::LEGACY, hillside::RIDGE])
    {
        let end = span.end();
        let mut grade = 0f32;
        let mut joint = 0f32;
        for direction in [-1., 1.] {
            let mut p = span.point(-direction * (end + 1.), 0., 0.);
            p.y = height(p.x, p.z);
            let step = span.point(direction * 0.25, 0., 0.);
            let mut axle = p.y;
            let n = ((end + 1.) * 4.) as i32;
            for i in -n + 1..=n {
                // Quarter-metre support samples: 7.5 m/s at 30 Hz.
                let previous = p.y;
                p = walk(p, step.x - span.x, step.z - span.z, 0);
                grade = grade.max((p.y - previous).abs() * 4.);
                let expected =
                    span.point(direction * i as f32 * 0.25, span.top(i as f32 * 0.25), 0.);
                assert!(
                    (p.x - expected.x).abs() < 0.01
                        && (p.z - expected.z).abs() < 0.01
                        && (p.y - expected.y).abs() < 0.01,
                    "{p:?} vs {expected:?}"
                );
                joint = joint.max((p.y - expected.y).abs());
                if span.kind != layers::Kind::Rail {
                    axle = drive_height(p.x, p.z, axle);
                    joint = joint.max((axle - expected.y).abs());
                    assert!(
                        (axle - p.y).abs() < 0.01
                            && !solid(Pos {
                                y: axle + 0.62,
                                ..p
                            }),
                        "{p:?}"
                    );
                }
            }
        }
        use layers::Kind;
        let (lower, required) = match span.kind {
            Kind::Legacy => (span.point(0., height(span.x, span.z), 0.), 4.4),
            Kind::Freight => (span.point(0., 0., 0.), 4.9),
            Kind::Arch => (span.point(14., 0., 0.), 2.2),
            Kind::Harbor => (span.point(0., 0., 0.), 5.1),
            Kind::Ridge => (Pos::new(span.x, 0., hillside::BORE), 4.9),
            // The cut has no ground contact. Measure to the train below instead.
            Kind::Rail => (span.point(0., 0., 0.), 0.),
        };
        let clearance = if span.kind == Kind::Rail {
            rail_clearance(span)
        } else {
            ceiling(lower).unwrap() + layers::BODY - lower.y
        };
        eprintln!(
            "{},{}: headroom={clearance:.3}m grade={grade:.4} joint={joint:.5}m",
            span.x, span.z
        );
        let limit = if span.kind == Kind::Legacy {
            0.279
        } else {
            0.081
        };
        assert!(clearance > required && grade <= limit && joint < 0.01);
        let rail = span.point(0., span.rise, span.half_width);
        assert_eq!(contact(rail, 0), None);
        assert!(solid(Pos {
            y: rail.y + 0.62,
            ..rail
        }));
        let wall = span.point(span.opening + 1., 0., 0.);
        assert_eq!(contact(wall, 0), None);
        assert!(solid(Pos { y: 0.62, ..wall }));
        assert_eq!(drive_height(wall.x, wall.z, 0.), height(wall.x, wall.z));
    }
}

#[test]
fn stonecut_portals_stairs_and_roof_keep_their_layer() {
    let ridge = hillside::RIDGE;
    let floor = Pos::new(ridge.x, 0., hillside::BORE);
    let roof = Pos {
        y: ridge.rise,
        ..floor
    };
    assert_eq!(contact(floor, 0), Some(0.));
    assert_eq!(contact(roof, 0), Some(roof.y));
    assert_eq!(drive_height(floor.x, floor.z, 0.), 0.);
    assert_eq!(drive_height(roof.x, roof.z, roof.y), roof.y);
    assert_eq!(ceiling(floor), Some(5. - layers::BODY));
    assert_eq!(ceiling(roof), None);
    assert!(solid(Pos { y: 5.1, ..floor }));
    assert!(solid(Pos::new(ridge.x, 0.62, 416.)));
    assert!(solid(Pos::new(ridge.x, 0.62, 365.)));
    for sign in [-1., 1.] {
        let start = Pos::new(ridge.x - sign * 60., 0., floor.z + sign * 6.);
        let end = walk(start, sign * 120., 0., 0);
        assert!(
            (end.x - ridge.x - sign * 60.).abs() < 0.25 && end.y == 0.,
            "{end:?}"
        );
        let wall = walk(floor, 0., sign * 12., 0);
        assert!((7.4..7.7).contains(&((wall.z - floor.z) * sign)));
        let edge = walk(roof, sign * 55., 0., 0);
        assert!((edge.x - ridge.x).abs() < 48. && edge.y == roof.y);
    }
    let up = walk(Pos::new(ridge.x, 0., 354.), 0., 36., 0);
    assert!((up.z - floor.z).abs() < 0.1 && up.y == roof.y, "{up:?}");
    let down = walk(up, 0., -36., 0);
    assert!((down.z - 354.).abs() < 0.1 && down.y == 0., "{down:?}");
    let mut blocks = Vec::new();
    hillside::emit(floor, &mut blocks);
    assert!(blocks.iter().any(|b| {
        b.pos.x == ridge.x && b.size.x == 96. && (b.pos.y - b.size.y * 0.5 - 5.).abs() < 0.001
    }));
}

#[test]
fn port_stakes_follow_support_in_both_directions() {
    let roads: std::collections::BTreeMap<_, _> = port_routes().collect();
    for (name, road) in &roads {
        for reverse in [false, true] {
            let at = |i: usize| road[if reverse { road.len() - 1 - i } else { i }];
            let mut axle = at(0).y;
            for i in 0..road.len() {
                let p = at(i);
                axle = drive_height(p.x, p.z, axle);
                assert!((axle - p.y).abs() < 0.01, "{name}: {p:?} got {axle}");
                assert!(
                    !solid(Pos {
                        y: axle + 0.62,
                        ..p
                    }),
                    "{name}: {p:?}"
                );
                assert_eq!(surface(p.x, p.z).0, 1., "{name}: {p:?}");
                if i > 0 {
                    let q = at(i - 1);
                    assert!((p.y - q.y).abs() <= 0.08 * p.dist(q), "{name}: {p:?}");
                }
            }
        }
    }
    for (side, end) in [("West hairpin", 0), ("East hairpin", 144)] {
        assert_eq!(roads[side][0], roads["Stonecut tunnel"][end]);
        assert_eq!(roads[side][20], roads["Stonecut summit"][end]);
    }
    for (name, slip) in roads.iter().filter(|(name, _)| name.ends_with("slip")) {
        assert!(roads["Quay bypass"].contains(&slip[0]), "{name}");
        assert!(
            roads["Quay service"].contains(slip.last().unwrap()),
            "{name}"
        );
    }
}

#[test]
fn freight_walk_over_descend_return_under_and_stop_at_pier() {
    let p = walk(Pos::new(4538., 0., 100.), 284., 0., 0);
    assert!((p.x - 4822.).abs() < 0.5 && p.y.abs() < 0.01, "{p:?}");
    let p = walk(p, 0., -16., 0);
    let p = walk(p, -142., 0., 0);
    let p = walk(p, 0., 16., 0);
    assert!(
        (p.x - 4680.).abs() < 0.6 && (p.z - 100.).abs() < 0.1 && p.y.abs() < 0.01,
        "{p:?}"
    );
    assert_eq!(drive_height(p.x, p.z, p.y), p.y);
    assert!(!solid(Pos { y: 4.9, ..p }));
    assert!(solid(Pos { y: 5.1, ..p }));
    let mut g = crate::fresh(1);
    g.players[0].pos = p;
    let mut passed = [false; 2];
    for tick in 1..=260 {
        g.tick = tick;
        crate::city::tick(&mut g, &[]);
        let over = g.cars[135].pos;
        let harbor = g.cars[111].pos;
        if (over.x - p.x).abs() < 1. && (over.z - p.z).abs() < 6. {
            let under = walk(g.players[0].pos, 0., 0.125, tick);
            assert!(under.y.abs() < 0.01 && over.y > 5.4);
            assert!(ceiling(under).is_some());
            g.players[0].pos = under;
            passed[0] = true;
        }
        if (harbor.z - 240.).abs() < 1. && harbor.x < 4885. && harbor.x > 4871. {
            assert!((harbor.y - 6.).abs() < 0.4);
            passed[1] = true;
        }
    }
    assert!(passed == [true; 2] && g.players[0].pos.z > p.z);
    let stop = walk(p, 25., 0., 0);
    assert!((4696.5..4697.).contains(&stop.x), "{stop:?}");
    assert!(solid(Pos::new(4698., 0.6, 100.)));
}

fn rail_clearance(span: layers::Span) -> f32 {
    use crate::transit::{LEG, passenger, train_pos};
    // Ridge 0 leaves 2400 on leg five. Meet above it on opposite ramps.
    let pass = (5 * LEG..6 * LEG)
        .find(|&t| train_pos(t, 0).x >= span.x)
        .unwrap();
    let mut g = crate::fresh(2);
    g.players[0].pos = span.point(-17., 0., -1.);
    g.players[1].pos = span.point(17., 0., 1.);
    let mut gap = f32::INFINITY;
    for i in 0..272 {
        let tick = pass - 136 + i;
        for (p, dir) in g.players.iter_mut().zip([1., -1.]) {
            p.pos = walk(p.pos, 0., dir * 0.125, tick);
            let u = dir * ((i + 1) as f32 * 0.125 - 17.);
            assert!((p.pos.z - u).abs() < 0.01 && (p.pos.y - span.top(u)).abs() < 0.01);
        }
        // Sample the pitched carriage floor along its full length, adding
        // the outside vault height (3.10 m) vertically, conservatively.
        for j in -36..=36 {
            let floor = passenger(tick, 0, j as f32 * 0.25, 0.);
            if (floor.x - span.x).abs() <= span.half_width {
                let deck = span.section(floor.x, floor.z, 0.).unwrap();
                gap = gap.min(deck.soffit - floor.y - 3.1);
            }
        }
    }
    assert!(gap.is_finite() && train_pos(pass + 135, 0).x > span.x + 11.5);
    eprintln!("Ridge 0 at {pass}: minimum roof margin {gap:.3}m");
    gap
}

#[test]
fn footbridge_uses_an_open_cut_not_a_covered_piece_of_track() {
    assert!(crate::transit::trench(2568., 0.));
    assert_eq!(contact(Pos::new(2568., 0.8, 0.), 0), Some(0.8));
    assert_eq!(contact(Pos::new(2568., 0., 0.), 0), None);
    assert_eq!(contact(Pos::new(2572., 0., 0.), 0), None);
    assert!(solid(Pos::new(2568., 1.42, 0.)));
}

#[test]
fn harbor_rental_and_bus_envelope_stay_separated() {
    use crate::model::Input;
    let mut g = crate::fresh(1);
    g.cars.clear();
    g.tick = 433_000;
    g.players[0].pos = Pos::new(4887., 0., 44.);
    g.players[0].yaw = 0.;
    let rent = Input {
        action: 'e',
        ..Default::default()
    };
    assert!(crate::city::street_ride(&mut g, 0, rent));
    let mut axle = 0.;
    for _ in 0..1900 {
        g.tick += 1;
        let pedal = Input {
            forward: 1.,
            ..Default::default()
        };
        assert!(crate::city::street_ride(&mut g, 0, pedal));
        let p = g.players[0].pos;
        if p.z >= 436. - 0.2 {
            break;
        }
        // Sweep the 2.5 m bus body at the same chainage as the bike.
        axle = drive_height(4881., p.z, axle);
        if (56.0..=424.).contains(&p.z) {
            assert!(p.x > 4885. && (p.y - axle).abs() < 0.05, "{p:?}");
            assert!(solid(Pos::new(4885., axle + 0.62, p.z)));
            for x in [4879.75, 4882.25] {
                for h in [0.62, 3.06] {
                    assert!(!solid(Pos::new(x, axle + h, p.z)), "{p:?}");
                }
            }
        }
    }
    assert!((g.players[0].pos.z - 436.).abs() < 0.2);
}

#[test]
fn channel_stays_wet_and_deck_does_not_open_a_submerged_road() {
    for x in 4488..=5000 {
        let x = x as f32;
        assert!(height(x, 240.) < -3.9);
        assert!(solid(Pos::new(x, 0.62, 240.)));
        assert!(contact(Pos::new(x, 0., 240.), 0).is_none());
        assert!(road_distance(x, 240.) > 50.);
        assert!(nearby(Pos::new(x, 0., 240.)).is_none());
    }
    assert_eq!(drive_height(4880., 240., 6.), 6.);
    assert!(!solid(Pos::new(4880., 6.62, 240.)));
    assert!(solid(Pos::new(4885., 6.62, 240.)));
    let p = walk(Pos::new(4920., 0., 186.), 0., 25., 0);
    assert!((193.7..=194.).contains(&p.z) && p.y < -0.5, "{p:?}");
    let out = walk(p, 0., -10., 0);
    assert!(out.z < 185. && out.y.abs() < 0.01);
}

#[test]
fn pier_and_towpath_have_exits_but_do_not_admit_cars() {
    let p = walk(Pos::new(4940., 0., 295.), 0., -36., 0);
    assert!((264.0..264.3).contains(&p.z) && p.y == 0., "{p:?}");
    assert!(solid(Pos { y: 0.62, ..p }));
    assert!(walk(p, 0., 32., 0).z > 295.);
    for z in [226., 254.] {
        let p = walk(Pos::new(4534., 0., z), 20., 0., 0);
        assert!((p.x - 4554.).abs() < 0.1 && p.y == 0., "{p:?}");
        assert!(solid(Pos::new(4544., 0.62, z)));
        // Continue from the towpath around the stair foot; descend by
        // the opposite ramp and return without using either staircase.
        let dir = (z - 240.) / 14.;
        let p = walk(p, 5., 0., 0);
        let p = walk(p, 0., 7.5 * dir, 0);
        let p = walk(p, -15., 0., 0);
        assert!((p.x - 4544.).abs() < 0.1 && p.y > 3.5, "{p:?}");
        let far = walk(p, 0., -106.5 * dir, 0);
        assert!(
            (far.z - (240. - 85. * dir)).abs() < 0.1 && far.y == 0.,
            "{far:?}"
        );
        let back = walk(far, 0., 170. * dir, 0);
        assert!((back.z - (240. + 85. * dir)).abs() < 0.1 && back.y == 0.);
        // A taller load clears the crown but not the towpath haunch.
        let load = Pos::new(4544., 2.5, z);
        assert!(layers::blocked(load));
        assert!(ceiling(Pos::new(4544., 0., z)).unwrap() + layers::BODY < load.y);
        assert!(ceiling(Pos::new(4544., 0., 240.)).unwrap() + layers::BODY > load.y);
    }
}

#[test]
fn legacy_jumps_land_on_the_launch_layer_and_stop_at_the_fill() {
    let mut g = crate::fresh(1);
    let p = &mut g.players[0];
    for y in [0., 5.] {
        p.pos = Pos::new(0., y, 120.);
        for t in 0..42 {
            crate::world::motion(p, 0., 0., t == 0, t);
            assert!(p.pos.y >= y && p.pos.y < y + 1.5);
        }
        assert!(!p.gait.airborne && !p.perched && p.pos.y == y);
    }
    p.pos = Pos::new(9., 0., 120.);
    for t in 0..42 {
        crate::world::motion(p, 0.2, 0., t == 0, t);
        assert!(p.pos.x < 9.7 && p.pos.y < 1.5);
    }
    assert_eq!(drive_height(10.1, 120., 0.), 0.);
    assert!(solid(Pos::new(10.1, 0.62, 120.)));
    assert!(!solid(Pos::new(9., 0.62, 120.)));
}

#[test]
fn jump_under_arch_hits_soffit_not_upper_road() {
    let mut g = crate::fresh(1);
    let p = &mut g.players[0];
    p.pos = Pos::new(4544., 0., 226.);
    let limit = ceiling(p.pos).unwrap();
    assert!((0.4..1.).contains(&limit));
    let mut peak = 0_f32;
    for t in 0..45 {
        crate::world::motion(p, 0., 0., t == 0, t);
        peak = peak.max(p.pos.y);
    }
    assert!((peak - limit).abs() < 0.001 && p.pos.y == 0. && !p.gait.airborne && !p.perched);
    p.pos = Pos::new(4920., 0., 190.);
    for t in 0..45 {
        crate::world::motion(p, 0., 0.2, t == 0, t);
        if t > 0 && !p.gait.airborne {
            break;
        }
    }
    assert!(
        p.pos.z < 192. && !p.gait.airborne && !p.perched,
        "{:?}",
        p.pos
    );
    assert_eq!(contact(p.pos, 0), Some(p.pos.y));
}
