use super::*;
use crate::model::Player;

// Detours vary greatly in cost. Hand out independent work on demand, but
// consume results in survey order (including diagnostics and f32 sums).
pub(super) fn survey_ordered<T: Sync, R: Send>(
    items: &[T],
    check: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(6);
    if workers == 1 {
        return items.iter().map(check).collect();
    }
    let mut results: Vec<_> = items.iter().map(|_| None).collect();
    let jobs = std::sync::Mutex::new(items.iter().zip(&mut results));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let job = jobs.lock().unwrap().next();
                    let Some((item, slot)) = job else { break };
                    *slot = Some(check(item));
                }
            });
        }
    });
    results.into_iter().map(Option::unwrap).collect()
}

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

// K02: keep the proposed layer. walk() alone can silently settle a stale
// origin onto a different floor, and Pos::dist deliberately ignores Y.
fn cart_edge(a: Pos, b: Pos) -> Result<f32, &'static str> {
    let run = a.dist(b);
    if !(0.001..=0.72).contains(&run) {
        return Err("disconnect");
    }
    let rise = (a.y - b.y).abs();
    if rise > run / 12. + 0.0001 {
        return Err("grade");
    }
    for (p, q) in [(a, b), (b, a)] {
        if !contact(p, 0).is_some_and(|y| (y - p.y).abs() < 0.002) {
            return Err("layer");
        }
        let end = walk(p, q.x - p.x, q.z - p.z, 0);
        if end.dist(q) > 0.002 || (end.y - q.y).abs() > 0.002 {
            return Err("clearance");
        }
    }
    Ok(rise / run)
}

#[test]
fn k02_rejects_deleted_link_steep_edge_and_shifted_layer() {
    let at = |z| Pos::new(8., height(8., z), z);
    let (a, b, c) = (at(29.), at(29.5), at(30.));
    assert!(cart_edge(a, b).is_ok() && cart_edge(b, c).is_ok());
    assert_eq!(cart_edge(a, c), Err("disconnect"));
    let shelf = |x, z| Pos::new(x, height(x, z), z);
    assert!(cart_edge(shelf(4664., 259.), shelf(4664., 258.5)).is_ok());
    assert_eq!(
        cart_edge(shelf(4650., 259.), shelf(4650., 258.5)),
        Err("grade")
    );
    let up = |p: Pos| Pos {
        y: p.y + STOREY,
        ..p
    };
    assert_eq!(cart_edge(up(a), up(b)), Err("layer"));
}

// Measure successive pairs of wheel tracks. Contact already expands obstacles
// by R; report only the contiguous width proved, capped at the 1.8 m target.
#[derive(Default)]
struct CartSurvey {
    count: usize,
    joined: usize,
    min_width: Option<f32>,
    max_grade: f32,
    max_observed: f32,
    examples: Vec<(Pos, &'static str)>,
    turns: usize,
    failures: std::collections::BTreeMap<&'static str, usize>,
}

impl CartSurvey {
    fn sweep(&mut self, path: &[Pos], offset: f32, platform: bool) -> Result<(), &'static str> {
        use urban::Use::*;
        let mut last = None;
        for pair in path.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let run = a.dist(b);
            if !(0.001..=0.72).contains(&run) {
                return Err("disconnect");
            }
            let (nx, nz) = ((b.z - a.z) / run, (a.x - b.x) / run);
            let wheel = |p: Pos| {
                if offset == 0. {
                    return p;
                }
                let (x, z) = (p.x + nx * offset, p.z + nz * offset);
                Pos::new(x, height(x, z), z)
            };
            let (p, q) = (wheel(a), wheel(b));
            if let Some(prev) = last
                && p.dist(prev) > 0.002
            {
                // Sweep the wheel between headings, not just the two straights.
                let n = (prev.dist(p) / 0.2).ceil() as usize;
                let mut from = prev;
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let x = prev.x + (p.x - prev.x) * t;
                    let z = prev.z + (p.z - prev.z) * t;
                    let to = Pos::new(x, height(x, z), z);
                    let grade = cart_edge(from, to).map_err(|_| "turn")?;
                    self.max_grade = self.max_grade.max(grade);
                    from = to;
                }
                self.turns += 1;
            }
            last = Some(q);
            for point in [p, q] {
                // Platform aprons are outside the street ledger. The onward
                // section must be public even when ordinary feet can cross.
                if !(platform && point.dist(path[0]) <= 8.5
                    || matches!(
                        urban::ground(point.x, point.z).usage,
                        Sidewalk | Shoulder | Drop | Crossing | Passage | Approach | Forecourt
                    ))
                {
                    return Err("land");
                }
            }
            self.max_observed = self.max_observed.max((q.y - p.y).abs() / p.dist(q));
            let grade = cart_edge(p, q)?;
            self.max_grade = self.max_grade.max(grade);
        }
        Ok(())
    }

    fn record(&mut self, path: &[Pos], platform: bool) {
        self.count += 1;
        let mut width = 0.;
        for offset in [0., 0.29, 0.9 - R] {
            let result = self.sweep(path, offset, platform).and_then(|()| {
                if offset == 0. {
                    Ok(())
                } else {
                    self.sweep(path, -offset, platform)
                }
            });
            if let Err(reason) = result {
                if self.examples.len() < 5 {
                    self.examples.push((path[0], reason));
                }
                *self.failures.entry(reason).or_default() += 1;
                break;
            }
            width = 2. * (offset + R);
        }
        if width > 0. {
            self.min_width = Some(self.min_width.map_or(width, |old| old.min(width)));
        }
        self.joined += usize::from(width >= 1.799);
    }

    fn report(&self, label: &str, expected: usize) {
        eprintln!(
            "K02 {label}: full-width={}/{} min traversable tested width={:.2}m max accepted grade={:.3}% max sampled straight grade={:.3}% wheel turns={} first failures={:?} origins={:?}",
            self.joined,
            self.count,
            self.min_width.unwrap_or_default(),
            100. * self.max_grade,
            100. * self.max_observed,
            self.turns,
            self.failures,
            self.examples
        );
        assert_eq!(self.count, expected);
        assert_eq!(
            self.joined + self.failures.values().sum::<usize>(),
            expected
        );
    }
}

#[test]
#[ignore = "regional fixed onward walks; run serially with --nocapture"]
fn k02_regional_verge_continuations() {
    let mut survey = CartSurvey::default();
    let doors: Vec<_> = urban::door_inventory().collect();
    let routes = survey_ordered(&doors, |&(id, door)| {
        let path = urban::street_exit(door).unwrap_or_else(|| panic!("door {id:08x}"));
        // Keep the arrival, the turn and the existing 3 m verge run. Extend
        // that exact heading another 12 m, without searching for a door pair.
        let b = *path.last().unwrap();
        // ceil(length / grid) can add a sample on oblique runs.
        let start = path
            .iter()
            .rposition(|p| (p.dist(b) - 3.).abs() < 0.002)
            .unwrap_or_else(|| panic!("missing verge run at {id:08x}"));
        let a = path[start];
        let mut route = path[start.saturating_sub(1)..].to_vec();
        for i in 1..=48 {
            let x = b.x + (b.x - a.x) * i as f32 / 12.;
            let z = b.z + (b.z - a.z) * i as f32 / 12.;
            route.push(Pos::new(x, height(x, z), z));
        }
        route
    });
    for route in routes {
        survey.record(&route, false);
    }
    survey.report("door tangents", 1601);
    assert!(survey.joined > 0);
}

#[cfg(feature = "client")]
#[test]
fn k02_rail_platforms_to_frontage() {
    let mut survey = CartSurvey::default();
    for (station, _) in crate::transit::stations() {
        let north = station.z != 0. && station.z != -960.;
        for side in [-1., 1.] {
            for direction in [-1., 1.] {
                let point = |along: f32, across: f32| {
                    let (u, v) = (direction * along, side * across);
                    let (x, z) = if north {
                        (station.x - v, station.z + u)
                    } else {
                        (station.x + u, station.z + v)
                    };
                    Pos::new(x, height(x, z), z)
                };
                let mut route: Vec<_> = (0..=38).map(|i| point(i as f32 * 0.2, 6.)).collect();
                route.extend((1..=60).map(|i| point(7.6, 6. + i as f32 * 0.25)));
                survey.record(&route, true);
            }
        }
    }
    survey.report("rail side/direction", 36 * 4);
    assert!(survey.joined > 0);
}

#[test]
fn k02_rail_platform_exit_replay_census() {
    use urban::Use::{Shoulder, Sidewalk};

    let mut survey = CartSurvey::default();
    let mut missed = Vec::new();
    let mut metres = 0.;
    for (station, name) in crate::transit::stations() {
        for side in [-6., 6.] {
            // Independent reconstruction of transit::ride's alighting point.
            let (x, z) = if station.z == 0. || station.z == -960. {
                (station.x, station.z + side)
            } else {
                (station.x - side, station.z)
            };
            let feet = Pos::new(x, height(x, z), z);
            assert!(
                platform_walk::street_exit(Pos {
                    y: feet.y + STOREY,
                    ..feet
                })
                .is_none()
            );
            assert!(
                platform_walk::street_exit(Pos {
                    x: x + 0.25,
                    ..feet
                })
                .is_none()
            );
            let Some(path) = platform_walk::street_exit(feet) else {
                missed.push((name, x, z));
                continue;
            };
            assert_eq!(path[0], feet);
            let tail = &path[path.len() - 13..];
            assert!(tail[0].dist(tail[12]) >= 2.998);
            assert!(tail.iter().all(|p| p.dist(feet) > 8.5
                && matches!(urban::ground(p.x, p.z).usage, Sidewalk | Shoulder)));
            // Use the fixed-probe sweep, including turns and both directions,
            // rather than asking the planner to validate its own result.
            survey.record(&path, true);
            metres += path.windows(2).map(|w| w[0].dist(w[1])).sum::<f32>();
            // Replay actual returned feet, never assigning the next waypoint
            // or silently correcting Y. Walk all the way out and back.
            let mut actual = feet;
            for &goal in path.iter().skip(1).chain(path.iter().rev().skip(1)) {
                actual = walk(actual, goal.x - actual.x, goal.z - actual.z, 0);
                assert!(
                    actual.dist(goal) <= 0.002 && (actual.y - goal.y).abs() <= 0.002,
                    "{name} {side}: {actual:?} != {goal:?}"
                );
            }
        }
    }
    eprintln!(
        "K02 rail sides: {}/72 returned, {metres:.1} m one way; unresolved={missed:?}",
        survey.count
    );
    assert_eq!(survey.count + missed.len(), 36 * 2);
    survey.report("rail exit replays", survey.count);
    assert_eq!(survey.joined, survey.count);
    assert_eq!(survey.joined, 72);
}

#[test]
fn k02_water_boundary_quarter_metre_clearance() {
    // Independent survey of the four dredged reaches (4 m shelf inset).
    // Probe 12.5 cm either side, including returns and pier corners. At
    // bridges we want the lower contact, not a snap to the upper road.
    let open = |x: f32, z: f32| {
        let half = if x > 4804. {
            46.
        } else if x > 4708. {
            36.
        } else if x > 4628. {
            16.
        } else {
            8.
        };
        x > 4484.
            && (z - 240.).abs() < half
            && !(((x - 4736.).abs() <= 2. || (x - 4780.).abs() <= 2.) && z >= 262.
                || (x - 4940.).abs() <= 4. && z >= 264.)
    };
    let mut edges = 0;
    let mut failures = Vec::new();
    for i in 0..2064 {
        let x = 4484.125 + i as f32 * 0.25;
        for j in 0..368 {
            let z = 194.125 + j as f32 * 0.25;
            if !open(x, z) {
                continue;
            }
            for (dx, dz) in [(0.25, 0.), (-0.25, 0.), (0., 0.25), (0., -0.25)] {
                let (u, v) = (x + dx, z + dz);
                if u > 5000. || open(u, v) {
                    continue;
                }
                edges += 1;
                let wet = Pos::new(x, height(x, z), z);
                // The final half-step can land exactly on a closed pier edge.
                let mut bank = Pos::new(u, height(u, v), v);
                if let Some(y) = contact(bank, 0) {
                    bank.y = y;
                    let end = walk(bank, -dx, -dz, 0);
                    if contact(wet, 0).is_none() && !open(end.x, end.z) && end.dist(bank) <= 0.126 {
                        continue;
                    }
                }
                failures.push((bank, wet));
            }
        }
    }
    eprintln!(
        "K02 water failures={}/{edges} first={:?}",
        failures.len(),
        failures.first()
    );
    assert_eq!(edges, 1224 * 4);
    assert!(failures.is_empty());
}
