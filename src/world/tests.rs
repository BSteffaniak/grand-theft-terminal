use super::*;
use crate::model::Player;
fn game(pos: Pos) -> Game {
    Game {
        players: vec![Player {
            pos,
            ..Default::default()
        }],
        ..Default::default()
    }
}
fn go(p: &mut Pos, x: f32, z: f32) {
    *p = walk(*p, x - p.x, z - p.z, 0);
    assert!(p.dist(Pos::new(x, 0., z)) < 0.01, "{p:?} expected {x},{z}")
}
#[test]
fn sixth_floor_to_station_and_back() {
    let mut p = spawn();
    go(&mut p, 24., 27.);
    for f in (0..5).rev() {
        go(&mut p, 18., 27.);
        go(&mut p, 18., 34.);
        go(&mut p, 14., 34.);
        go(&mut p, 14., 20.);
        go(&mut p, 18., 20.);
        go(&mut p, 18., 27.);
        assert!((p.y - f as f32 * STOREY).abs() < 0.01);
    }
    go(&mut p, 24., 27.);
    go(&mut p, 24., 0.);
    go(&mut p, 0., 0.);
    assert!(!inside(p));
    go(&mut p, 24., 0.);
    go(&mut p, 24., 27.);
    for _ in 0..5 {
        go(&mut p, 18., 27.);
        go(&mut p, 18., 20.);
        go(&mut p, 14., 20.);
        go(&mut p, 14., 34.);
        go(&mut p, 18., 34.);
        go(&mut p, 18., 27.);
    }
    go(&mut p, 24., 27.);
    go(&mut p, 24., 33.);
    assert!((p.y - spawn().y).abs() < 0.01);
}
#[test]
fn lift_interlocked_and_idle() {
    let mut g = game(Pos::new(33., 0., 23.));
    assert!(interact(&mut g, 0));
    for t in 1..=LEG {
        g.tick = t;
        g.players[0].pos = walk(g.players[0].pos, 0., 0., t);
        if t == 100 {
            let p = g.players[0].pos;
            assert!(p.y > 0. && p.y < STOREY);
            assert!(walk(p, 0., -6., t).z > 24.);
        }
    }
    assert!(interact(&mut g, 0));
    assert_eq!(g.players[0].pos, Pos::new(33., STOREY, 23.));
    assert!(walk(Pos::new(33., 0., 23.), 0., 4., LEG).z < 24.);
}
#[test]
fn room_is_persistent_and_walls_stop_motion() {
    let mut g = game(spawn());
    assert!(interact(&mut g, 0));
    assert!(inside(walk(spawn(), 0., -60., 0)));
    let saved = serde_json::to_vec(&g).unwrap();
    let mut restored: Game = serde_json::from_slice(&saved).unwrap();
    assert!(interact(&mut restored, 0));
    assert_eq!(restored.changes.values().copied().next(), Some(0));
}
#[test]
fn over_and_under() {
    let mut high = Pos::new(-32., height(-32., 120.), 120.);
    let mut low = Pos::new(0., height(0., 110.), 110.);
    go(&mut high, 0., 120.);
    go(&mut low, 0., 120.);
    assert!((high.y - low.y - 5.).abs() < 0.01);
    go(&mut high, 32., 120.);
    go(&mut low, 0., 130.);
}
#[test]
fn rooftop_walk_both_ways_and_no_lift_capture() {
    for x in [24., 504.] {
        let h = nearby(Pos::new(x, 0., 27.)).unwrap();
        let y = roof(h.c).unwrap();
        let mut p = Pos::new(x - 10., h.y(h.floors - 1), 21.);
        go(&mut p, x - 10., 33.);
        assert!(!inside(p));
        assert_eq!(p.y, y);
        go(&mut p, x, 33.);
        go(&mut p, x, 21.);
        assert_eq!(roof(p), Some(y));
        assert!(walk(p, 0., -50., 0).z > 18.);
        go(&mut p, x + 9., 21.);
        go(&mut p, x + 9., 26.);
        assert_eq!(walk(p, 0., 0., 99).y, y);
        assert!(!interact(&mut game(p), 0));
        assert!(walk(p, 0., 8., 0).z < 32.);
        go(&mut p, x, 26.);
        go(&mut p, x, 33.);
        go(&mut p, x - 10., 33.);
        go(&mut p, x - 10., 21.);
        assert_eq!(p.y, h.y(h.floors - 1));
    }
    assert_eq!(roof(Pos::default()), None);
}
#[test]
fn lock_survives_reload_and_never_traps_occupants() {
    let h = nearby(spawn()).unwrap();
    let f = (0..h.floors).find(|&f| h.service(f)).unwrap();
    let mut g = game(Pos::new(33., h.y(f), 30.6));
    assert!(walk(g.players[0].pos, 0., 6., 0).z < 31.5);
    assert!(interact(&mut g, 0));
    assert_eq!(g.changes.get(&h.lock(f)), Some(&1));
    let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    assert!(interact(&mut g, 0));
    assert!(g.players[0].pos.z > 31.5);
    go(&mut g.players[0].pos, 33., 33.);
    go(&mut g.players[0].pos, 30.5, 33.);
    assert!(interact(&mut g, 0));
    assert!(!g.changes.contains_key(&h.lock(f)));
    go(&mut g.players[0].pos, 33., 33.);
    go(&mut g.players[0].pos, 33., 32.4);
    assert!(interact(&mut g, 0));
    assert!(g.players[0].pos.z < 31.5);
}
#[test]
fn sliding_panels_follow_the_approach_on_the_correct_floor() {
    // Probe rendered leaves as well as the collision route. An observer on
    // a different storey must not open the door below them.
    let panel = |p: Pos, z: f32| {
        let mut out = Vec::new();
        blocks(&game(p), 0, &mut out);
        out.iter().any(|b| {
            b.pos.x == 24. && b.pos.z == z && b.pos.y < 2. && b.size.y > 2. && b.size.z < 0.2
        })
    };
    assert!(panel(Pos::new(24., 0., 13.), 18.));
    assert!(!panel(Pos::new(24., 0., 17.), 18.));
    for z in [25., 29.] {
        assert!(panel(Pos::new(24., STOREY, z), z));
        assert!(!panel(Pos::new(24., 0., z), z));
    }
    assert!(walk(Pos::new(27., 0., 14.), 0., 10., 0).z < 18.);
    assert!(walk(Pos::new(24., 0., 14.), 0., 10., 0).z > 23.9);
}

#[test]
fn car_crossing_resolves_each_layer_and_rails() {
    let y = height(0., 120.);
    assert!(!solid(Pos::new(0., y + 0.6, 117.5)));
    assert!(solid(Pos::new(0., y + 5.6, 117.5)));
    assert!(solid(Pos::new(15., y + 0.6, 120.)));
    let mut upper = height(-32., 120.);
    for k in -128..=128 {
        let x = k as f32 / 4.;
        let next = drive_height(x, 120., upper);
        assert!((next - upper).abs() < 0.08);
        assert!(!solid(Pos::new(x, next + 0.6, 120.)));
        if k == 0 {
            assert_eq!(next, y + 5.)
        }
        upper = next;
    }
    assert_eq!(upper, height(32., 120.));
    for z in 110..130 {
        assert_eq!(drive_height(0., z as f32, y), y)
    }
}
#[test]
fn obstacle_not_road_membership() {
    assert!(solid(Pos::new(24., 0.6, 27.)));
    assert!(solid(Pos::new(10., 0.6, 24.)));
    assert!(solid(Pos::new(70., 0.5, 32.)));
    assert!(!solid(Pos::new(40., 0.6, 40.)));
    assert!(road_distance(40., 40.) > 12.);
    let asphalt = surface(0., 40.);
    let gravel = surface(11., 40.);
    let grass = surface(40., 40.);
    assert!(
        grass.0 < gravel.0 && gravel.0 < asphalt.0 && asphalt.1 < gravel.1 && gravel.1 < grass.1
    );
    assert!(road_distance(123., 356.) < 0.001);
    assert_eq!(surface(123., 356.), asphalt);
}
#[test]
fn no_terrace_steps_or_inaccessible_approaches() {
    let mut nonflat = 0;
    for z in (300..900).step_by(5) {
        let z = z as f32;
        let grade = height(640., z + 0.5) - height(640., z - 0.5);
        assert!(grade.abs() < 0.1);
        if grade.abs() > 0.003 {
            nonflat += 1
        }
    }
    assert!(nonflat > 80);
    for (i, j) in [(-18, -16), (2, 4), (10, 8), (27, 18), (40, -30)] {
        houses(i, j, |h| {
            let y = h.c.y;
            let entry = if h.modern() { h.layout().entry } else { 0. };
            let mut start = h.point(entry, y, -h.d() / 2. - 4.);
            start.y = height(start.x, start.z);
            let (s, c) = h.yaw.sin_cos();
            let at = walk(start, s * 8., c * 8., 0);
            assert!(inside(at) && (at.y - y).abs() < 0.001, "{at:?} {h:?}");
            let end = walk(at, -s * 8., -c * 8., 0);
            assert!(end.dist(start) < 0.02 && (end.y - start.y).abs() < 0.02);
        });
    }
}
#[test]
fn park_retires_parcels_and_old_perimeter_streets() {
    // Switchback common includes a formerly guaranteed southwest lot.
    assert!(house(-2, 4, 0).is_none());
    assert!(roof(Pos::new(-136., 0., 347.)).is_none());
    assert!(road_distance(-80., 400.) > 40.);
    assert!(road_distance(-80., 480.) > 40., "retired perimeter road");
    assert_eq!(surface(-80., 400.), (0.51, 1.05));
    let mut trees = 0;
    for i in -3..1 {
        for j in 3..6 {
            street(i, j, |Rect(x, z, _, _), _, _| {
                trees += 1;
                assert!(solid(Pos::new(x, height(x, z) + 0.6, z)));
                assert!(road_distance(x, z) > 12.);
            });
            for (u, v) in [(0., 0.), (10., 0.), (-10., 24.), (0., 28.), (0., -22.)] {
                let x = i as f32 * 80. + u;
                let z = j as f32 * 80. + v;
                if terrain::park(x, z) && nearby(Pos::new(x, 0., z)).is_none() {
                    assert!(!solid(Pos::new(x, height(x, z) + 0.5, z)), "{x},{z}");
                }
            }
        }
    }
    assert!(trees > 12);
}
#[test]
fn routes_are_separate_and_keep_station_frontages() {
    let mut names = std::collections::BTreeSet::new();
    for (name, points) in road_routes() {
        assert!(names.insert(name));
        for p in points {
            assert!(road_distance(p.x, p.z) < 0.001, "{name} {p:?}");
        }
        if name == "Lantern Drive" {
            let gates: &[(f32, f32, f32, f32)] = &include!("../../data/terrain-lantern.in");
            for &(x, z, _, _) in gates {
                assert!(points.iter().any(|p| p.x == x && p.z == z))
            }
        }
    }
    assert!(names.contains("Lantern Drive") && names.len() >= 6);
    for i in -10..=10 {
        let x = i as f32 * 480. + 24.;
        assert!(roof(Pos::new(x, 0., 27.)).is_some());
    }
    for x in [-1896., -456., 984., 1944.] {
        assert!(roof(Pos::new(x, 0., -933.)).is_some());
    }
}
#[test]
fn cliff_benches_have_walkable_frontages_and_clear_rear_drops() {
    let mut names = std::collections::BTreeSet::new();
    for &(x, z, _, _, _, _) in terrain::SCARPS {
        let h = nearby(Pos::new(x, 0., z)).unwrap();
        assert!(names.insert(h.purpose(0)));
        let mut p = h.at(0., 0., -34.);
        assert!(road_distance(p.x, p.z) < 2.);
        p.y = height(p.x, p.z);
        let (s, c) = h.yaw.sin_cos();
        let inside_point = walk(p, s * 29., c * 29., 0);
        assert!(inside(inside_point), "{}: {inside_point:?}", h.purpose(0));
        let mut session = game(inside_point);
        session.players[0].cash = 50;
        session.players[0].hp = 70;
        assert!(interact(&mut session, 0));
        if matches!(h.purpose(0), "Cloudline Inn" | "Gorge Rescue Lodge") {
            assert_eq!(session.players[0].hp, 100);
            let paid = session.players[0].cash;
            assert!(paid < 50);
            assert!(interact(&mut session, 0));
            assert_eq!(session.players[0].cash, paid);
        } else {
            assert!(session.players[0].msg.contains("Local:"));
        }
        let back = h.at(0., 0., 110.);
        assert!(h.c.y - height(back.x, back.z) > 100.);
        let exit = walk(inside_point, -s * 29., -c * 29., 0);
        assert!(exit.dist(p) < 0.1);
    }
}
#[test]
fn parcels_and_stream_budget() {
    validate().unwrap();
    for i in -10..=10 {
        let x = i as f32 * 480.;
        assert_eq!(height(x, -16.), 0.);
        assert_eq!(height(x, 16.), 0.);
    }
    for p in [spawn(), Pos::default(), Pos::new(480., 0., 120.)] {
        let mut b = vec![];
        blocks(&game(p), 0, &mut b);
        let radius = b.iter().map(|v| v.pos.dist(p)).fold(0., f32::max);
        eprintln!("near stream {p:?}: {} blocks within {radius} m", b.len());
        assert!(!b.is_empty() && b.len() < 7500, "{}", b.len());
        // A 150 m elevation can begin just inside the 110 m detail boundary.
        assert!(radius < 280.);
    }
}

#[test]
fn districts_have_real_frontage_and_a_range_of_scales() {
    let mut counts = std::collections::BTreeMap::new();
    for i in -62..62 {
        for j in -50..50 {
            houses(i, j, |h| {
                let t = counts.entry(neighborhood(h.c)).or_insert((0, 0, 0, 0));
                t.0 += 1;
                t.1 += i32::from(h.yaw.sin().abs().min(h.yaw.cos().abs()) > 0.05);
                t.2 += i32::from(h.sx >= 1.4);
                t.3 = t.3.max(h.floors);
                let door = h.at(0., h.c.y, -9.);
                assert_eq!(nearby(door).unwrap().seed, h.seed);
            });
        }
    }
    eprintln!("district: (lots, oblique, broad, tallest) {counts:?}");
    for &(district, _, _) in neighborhood_centers() {
        let (total, oblique, _, _) = counts[district];
        assert!(total >= 5 && oblique >= 3, "{district}");
    }
    assert!(counts["Exchange"].2 > 0 && counts["Exchange"].3 > 15);
}
