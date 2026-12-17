use super::*;
use crate::{model::Player, places};
use life::Activity::*;
use std::collections::BTreeSet;

mod rounds;

fn at(day: u64, m: u64) -> u64 {
    (day * 1440 + m - u64::from(env::minutes(0))) * 450
}
fn site(kind: Kind) -> Site {
    *SITES
        .iter()
        .find(|s| s.kind == kind)
        .unwrap_or_else(|| panic!("missing {kind:?}"))
}
fn scene(kind: Kind, tick: u64) -> Game {
    Game {
        tick,
        players: vec![Player {
            pos: site(kind).point(0., 3.),
            ..Default::default()
        }],
        ..Default::default()
    }
}
fn visits(p: &Program) -> Vec<Visit> {
    let mut v = Vec::new();
    p.visitors(|w| v.push(w));
    v
}
fn draw(g: &Game, i: usize) -> Vec<Block> {
    let mut out = Vec::new();
    blocks(g, i, &mut out);
    out
}

#[test]
fn actual_sale_and_market_receipts_drive_different_frontages() {
    let mut g = scene(Rise, at(0, 390));
    assert_eq!(Program::new(&g, site(Rise)).count(), 0);
    g.changes.insert(places::STOCK.into(), 1);
    assert_eq!(Program::new(&g, site(Rise)).count(), 3);
    g.players[0].pos = places::bakery();
    g.players[0].cash = 20;
    g.players[0].hp = 50;
    assert!(places::buy_breakfast(&mut g, 0));
    assert_eq!(Program::new(&g, site(Rise)).count(), 0);
    assert_eq!(Program::new(&g, site(Arcade)).activity(), Closed);
    g.changes.insert(places::STALL.into(), 0);
    assert_eq!(Program::new(&g, site(Arcade)).activity(), Trade);
    g.tick = at(1, 390);
    assert_eq!(Program::new(&g, site(Arcade)).activity(), Closed);
}
#[test]
fn fair_delays_collection_until_cleanup_and_empties() {
    let mut g = scene(Guild, at(5, 600));
    advance(&mut g);
    assert!(!Program::new(&g, site(Guild)).collected);
    g.tick = at(5, 606);
    assert!(prompt(&g, 0).unwrap().contains("busker"));
    assert_eq!(Program::new(&g, site(Guild)).count(), 10);
    g.tick = at(5, 963);
    assert_eq!(Program::new(&g, site(Guild)).activity(), Sweep);
    g.tick = at(5, 990);
    advance(&mut g);
    let p = Program::new(&g, site(Guild));
    assert!(p.collected);
    assert_eq!(p.count(), 0);
    g.tick = at(6, 351);
    assert!(!Program::new(&g, site(Guild)).collected);
    let mut weekday = scene(Guild, at(0, 600));
    advance(&mut weekday);
    let p = Program::new(&weekday, site(Guild));
    assert!(p.collected);
    assert_eq!(p.activity(), Bell);
}
#[cfg(feature = "client")]
#[test]
#[ignore = "regional frontage ledger; inspect reported runs and breaks serially with --nocapture"]
fn regional_frontage_ledger() {
    use world::urban::{self, Use};
    let mut fronts = Vec::new();
    let mut skyline = std::collections::BTreeMap::new();
    let mut blocks = std::collections::BTreeMap::new();
    let block = |p: Pos| ((p.x / 80.).floor() as i32, (p.z / 80.).floor() as i32);
    world::buildings(-5000., -4000., 5000., 4000., |p, floors, name| {
        let row = blocks.entry(block(p)).or_insert([0usize; 3]);
        row[0] += 1;
        row[1] += usize::from(floors >= 12);
        let floor = world::AtlasFloor::at(p).expect("missing ground floor");
        let door = floor.entry();
        if floors >= 12 {
            skyline
                .entry(block(p))
                .or_insert_with(BTreeSet::new)
                .insert(floors);
        }
        fronts.push((door, floor.yaw, name));
    });
    assert!(!fronts.is_empty());
    let mut report = std::collections::BTreeMap::new();
    for &(door, yaw, name) in &fronts {
        let district = world::quarter(door);
        let row = report.entry(district).or_insert([0usize; 4]);
        row[0] += 1;
        let (s, c) = yaw.sin_cos();
        let mut last = door;
        let mut connected = false;
        for step in 1..=96 {
            let d = step as f32 / 2.;
            let p = ground(door.x - s * d, door.z - c * d);
            let face = urban::ground(p.x, p.z);
            if (p.y - last.y).abs() > 0.1
                || world::solid(p)
                || matches!(
                    face.usage,
                    Use::Road | Use::RailCut | Use::ChannelBed | Use::Building | Use::Ditch
                )
            {
                break;
            }
            if face.usage == Use::Field && world::downtown(p.x, p.z) {
                row[1] += 1;
                break;
            }
            if matches!(face.usage, Use::Sidewalk | Use::Shoulder) {
                connected = true;
                break;
            }
            last = p;
        }
        if !connected {
            row[2] += 1;
            eprintln!("{district}: check approach {door:?} {name}");
            turns::verify(door);
        }
        // Three consecutive same-use doors along a frontage, not merely
        // three tenants anywhere in the same district.
        if [-1., 1.].into_iter().all(|side| {
            fronts.iter().any(|&(other, angle, tenant)| {
                if tenant != name || (yaw - angle).cos() < 0.95 {
                    return false;
                }
                let (x, z) = (other.x - door.x, other.z - door.z);
                (1.0..38.).contains(&(side * (x * c - z * s))) && (x * s + z * c).abs() < 5.
            })
        }) {
            row[3] += 1;
            eprintln!("{district}: repeated {name} at {door:?}");
        }
    }
    eprintln!("doors / field gaps / non-straight approaches / repeated runs: {report:?}");
    // Sample both backs of the verge along every surveyed route, not only
    // runs that already have a tenant. Report each gap once per contiguous
    // run, with an owner and a reproducible location for the next sweep.
    let mut breaks = std::collections::BTreeMap::new();
    let mut walked = 0;
    for (road, points) in world::road_routes() {
        for side in [-1., 1.] {
            let mut previous = None::<(Pos, Use)>;
            let mut gap = false;
            for pair in points.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let len = a.dist(b);
                if len < 0.01 {
                    continue;
                }
                let p = ground(
                    a.x + side * 14. * (b.z - a.z) / len,
                    a.z - side * 14. * (b.x - a.x) / len,
                );
                blocks.entry(block(p)).or_default()[2] += 1;
                let use_now = urban::ground(p.x, p.z).usage;
                let vacant =
                    world::downtown(p.x, p.z) && matches!(use_now, Use::Field | Use::Vacant);
                if vacant && !gap {
                    breaks.entry(world::quarter(p)).or_insert([0usize; 2])[0] += 1;
                    eprintln!("{}: {road} review {use_now:?} at {p:?}", world::quarter(p));
                }
                gap = vacant;
                if let Some((last, before)) = previous
                    && last.dist(p) < 5.
                    && matches!(
                        (before, use_now),
                        (Use::Field, Use::Forecourt | Use::Works | Use::Building)
                            | (Use::Forecourt | Use::Works | Use::Building, Use::Field)
                    )
                {
                    breaks.entry(world::quarter(p)).or_insert([0usize; 2])[1] += 1;
                    eprintln!(
                        "{}: {road} abrupt {before:?}/{use_now:?} at {p:?}",
                        world::quarter(p)
                    );
                }
                previous = Some((p, use_now));
                walked += 1;
            }
        }
    }
    assert!(walked > 0);
    assert!(
        breaks.is_empty(),
        "unbuffered regional frontage: {breaks:?}"
    );
    assert_eq!(
        report.values().map(|r| r[2]).sum::<usize>(),
        turns::RUNS.len()
    );
    // Include blocks without a single door or route. Empty hillside is not
    // a frontage defect; separate it from streets without a building centre.
    let mut inventory = std::collections::BTreeMap::new();
    for x in -63..63 {
        for z in -50..50 {
            let p = ground(
                (x as f32 * 80. + 40.).clamp(-4980., 4980.),
                z as f32 * 80. + 40.,
            );
            let owner = world::quarter(p);
            assert!(!owner.is_empty());
            let [doors, tall, samples] = blocks.get(&(x, z)).copied().unwrap_or_default();
            let row = inventory.entry(owner).or_insert([0usize; 5]);
            row[0] += 1;
            row[1] += doors;
            row[2] += usize::from(doors == 0 && samples == 0);
            row[3] += usize::from(doors == 0 && samples != 0);
            if tall >= 3 {
                row[4] += 1;
                let heights = &skyline[&(x, z)];
                eprintln!("{owner}: {tall} tall buildings near {p:?}: {heights:?} storeys");
                assert_eq!(heights.len(), tall, "repeated tower height near {p:?}");
            }
        }
    }
    assert_eq!(
        inventory.values().map(|r| r[1]).sum::<usize>(),
        fronts.len()
    );
    eprintln!("blocks / doors / open / verge only / tower clusters: {inventory:?}");
    eprintln!("vacant runs / abrupt boundaries: {breaks:?}");
    eprintln!("{walked} approach samples, {} doors", fronts.len());
}

#[test]
fn street_service_changes_in_the_composed_scene() {
    // Site-local sizes distinguish the service even in a frame containing
    // unrelated vehicles, people, interiors and neighboring sites.
    for (kind, open, closed, x, d, size) in [
        (Rise, 1110, 740, 4.85, 0.84, Pos::new(4.24, 0.16, 0.97)),
        (Lantern, 1110, 940, 4.85, 5.38, Pos::new(5.13, 0.1, 0.84)),
        (Guild, 603, 650, 4.85, 1.44, Pos::new(0.74, 0.76, 0.71)),
        (Marble, 730, 1110, 4.85, 5.38, Pos::new(1.17, 0.1, 0.82)),
        (Italy, 1110, 730, 4.85, 5.38, Pos::new(5.1, 0.1, 0.82)),
        (Exchange, 1230, 1300, 4.85, 0.09, Pos::new(4.8, 1.61, 0.08)),
        (Campus, 1150, 544, 4.85, 0.92, Pos::new(4.8, 0.14, 0.78)),
        (Works, 355, 380, -4.85, 0.78, Pos::new(4.51, 1.58, 0.98)),
        (Garden, 430, 905, 4.85, 0.92, Pos::new(0.86, 0.58, 0.7)),
        (Divide, 550, 730, 4.85, 0.8, Pos::new(2.23, 0.51, 0.79)),
    ] {
        let s = site(kind);
        let mut g = scene(kind, at(0, 365));
        advance(&mut g);
        g.changes.insert(places::STOCK.into(), 5);
        let saved = g.changes.clone();
        for (minute, expected) in [(open, true), (closed, false)] {
            // A quarter cycle shows the moving clapper off its rest line.
            g.tick = at(0, minute);
            if kind == Guild {
                g.tick = g.tick / 60 * 60 + 15;
            }
            let target = s.point(if kind == Guild { x + 0.31 } else { x }, d);
            let frame = crate::scene::blocks(&g, 0);
            let visible = frame.iter().any(|b| {
                b.size == size
                    && b.pos.dist(target) < 0.03
                    && (kind != Works || b.color == 0xecc376)
            });
            assert_eq!(visible, expected, "{kind:?} {minute}");
            assert_eq!(saved, g.changes);
        }
    }
}

#[test]
fn reading_places_and_dinner_are_reserved_and_released() {
    for (kind, minute, expected) in [
        (Campus, 1143, 3),
        (Lantern, 1023, 10),
        (Marble, 693, 8),
        (Italy, 1033, 9),
    ] {
        let mut g = scene(kind, at(0, 365));
        advance(&mut g);
        let s = site(kind);
        let mut checked = false;
        for m in minute..minute + 80 {
            g.tick = at(0, m);
            let party = visits(&Program::new(&g, s));
            if party.len() != expected || !party.iter().all(|v| v.seated) {
                continue;
            }
            let frame = crate::scene::blocks(&g, 0);
            for (index, v) in party.iter().enumerate() {
                assert!(party[..index].iter().all(|other| other.p.dist(v.p) > 0.65));
                assert!(
                    frame
                        .iter()
                        .any(|b| b.color == 0x894e35 && b.pos.dist(v.p) < 0.01)
                );
            }
            checked = true;
            break;
        }
        assert!(checked, "{kind:?}");
        g.tick = at(0, 1400);
        assert!(!draw(&g, 0).iter().any(|b| b.color == 0x894e35));
    }
}

#[test]
fn terrace_guests_walk_from_the_clear_aisle_to_service() {
    for (kind, minute) in [(Marble, 690), (Italy, 1030), (Garden, 900)] {
        let s = site(kind);
        let mut g = scene(kind, at(0, minute));
        let mut last = s.point(0., 5.8);
        for step in 0..=300 {
            g.tick = at(0, minute) + step;
            let first = visits(&Program::new(&g, s))[0];
            let next = first.p;
            let reached = world::walk(last, next.x - last.x, next.z - last.z, g.tick);
            assert!(
                reached.dist(next) < 0.02,
                "{kind:?}: {step} {last:?} {next:?}"
            );
            assert!(world::road_distance(next.x, next.z) > 12.);
            last = reached;
        }
        g.players[0].pos = last;
        assert!(prompt(&g, 0).is_some());
    }
}

#[test]
fn forecourt_inlays_leave_a_walkable_throat() {
    let mut pairs = 0;
    for &s in SITES.iter() {
        let mut marks = Vec::new();
        approaches::apron(s, &mut marks);
        assert_eq!(marks.len() % 2, 0);
        let mut last = s.point(0., 0.75);
        for pair in marks.as_chunks::<2>().0 {
            let (a, b) = (pair[0], pair[1]);
            assert!(a.pos.dist(b.pos) - a.size.x >= 1.8);
            let next = ground((a.pos.x + b.pos.x) * 0.5, (a.pos.z + b.pos.z) * 0.5);
            let reached = world::walk(last, next.x - last.x, next.z - last.z, 0);
            assert!(reached.dist(next) < 0.04, "{:?} {next:?}", s.kind);
            last = reached;
            pairs += 1;
        }
    }
    assert!(pairs > 0);
}

#[test]
fn clock_and_shift_controls() {
    for (kind, day, m, want) in [
        (Works, 0, 351, Shift),
        (Works, 0, 371, Closed),
        (Works, 0, 842, Shift),
        (Works, 0, 1311, Shift),
        (School, 0, 904, Pickup),
        (School, 6, 904, Games),
        (Exchange, 0, 1024, Shift),
        (Exchange, 6, 1024, Closed),
        (Exchange, 0, 1230, Clean),
        (Campus, 0, 1150, Study),
        (Campus, 0, 544, Class),
        (Marble, 0, 730, Lunch),
        (Italy, 0, 730, Closed),
        (Italy, 0, 1130, Dinner),
        (Divide, 0, 545, Load),
        (Garden, 0, 905, Pickup),
        (Rise, 0, 1432, Train),
    ] {
        let g = scene(kind, at(day, m));
        let p = Program::new(&g, site(kind));
        assert_eq!(p.activity(), want, "{kind:?} {day} {m}");
        assert_eq!(p.count(), visits(&p).len());
    }
}
#[test]
fn one_worker_both_thresholds_and_lunch() {
    let mut g = scene(Rise, 0);
    let mut worker = |t| {
        g.tick = t;
        visits(&Program::new(&g, site(Rise)))
            .into_iter()
            .find(|v| v.id == 315_000)
    };
    let home = worker(at(0, 370)).unwrap();
    let work = worker(at(0, 370) + 1808).unwrap();
    assert!(world::inside(home.p) && world::inside(work.p));
    assert!(home.p.dist(work.p) > 79.);
    assert!(worker(at(0, 400)).is_none());
    assert!(worker(at(0, 720)).unwrap().p.dist(work.p) < 0.001);
    assert!(!worker(at(0, 732)).unwrap().moving);
    assert_eq!(worker(at(0, 930) + 1808).unwrap().p, home.p);
    assert!(worker(at(5, 370)).is_none());
    let mut last = home.p;
    // A parallel walk into the facade rather than the door must fail.
    let wall = site(Rise).point(3., 1.);
    assert!(world::walk(wall, 0., 2., at(0, 370)).dist(site(Rise).point(3., -1.)) > 0.5);
    for step in 1..=1808 {
        let next = worker(at(0, 370) + step).unwrap().p;
        let reached = world::walk(last, next.x - last.x, next.z - last.z, at(0, 370) + step);
        assert!(reached.dist(next) < 0.01, "{step} {last:?} -> {next:?}");
        last = next;
    }
}
#[test]
fn pedestrian_alone_opens_the_rendered_leaf_on_both_sides() {
    let s = site(Rise);
    for (x, tick) in [
        (80., at(0, 370) + 24),
        (0., at(0, 370) + 1784),
        (0., at(0, 720) + 24),
        (0., at(0, 750) + 160),
        (0., at(0, 930) + 24),
        (80., at(0, 930) + 1784),
    ] {
        let mut g = scene(Rise, tick);
        let door = s.point(x, 0.);
        let closed = |blocks: &[Block]| {
            blocks.iter().any(|b| {
                b.pos.dist(door) < 0.1
                    && b.size.y > 2.
                    && b.size.z < 0.2
                    && (b.pos.y - door.y).abs() < 2.
            })
        };
        for d in [-5., 6.] {
            g.players[0].pos = s.point(x, d);
            let mut out = Vec::new();
            world::blocks(&g, 0, &mut out);
            assert!(closed(&out));
            let eye = g.players[0].pos;
            approach(&mut out, eye, door, s.point(x + 3., 0.));
            let upstairs = Pos::new(door.x, door.y + 3.6, door.z);
            approach(&mut out, eye, door, upstairs);
            assert!(!approach(&mut out, s.point(x, 30.), door, door));
            assert!(closed(&out));
            let before = out.len();
            blocks(&g, 0, &mut out);
            assert!(!closed(&out), "closed at {tick} from {d}");
            assert_eq!(
                out[before..]
                    .iter()
                    .filter(|b| b.shape == Shape::Face && b.pos.dist(door) < 0.5)
                    .count(),
                1
            );
        }
    }
}

#[test]
fn indoor_dwell_and_street_are_one_continuous_shift() {
    let mut g = scene(Rise, 0);
    let s = site(Rise);
    for (minute, duration) in [(370, 1808), (720, 184), (750, 184), (930, 1808)] {
        let start = at(0, minute);
        let mut last: Option<Pos> = None;
        for tick in start - 110..=start + duration + 110 {
            g.tick = tick;
            let program = Program::new(&g, s);
            let mut roster = visits(&program);
            roster.extend(program.indoor());
            let mut worker = roster.iter().filter(|v| v.id == 315_000);
            let p = worker.next().unwrap().p;
            assert!(worker.next().is_none());
            if let Some(q) = last {
                assert!(p.dist(q) < 0.051, "jump at {tick}");
                let reached = world::walk(q, p.x - q.x, p.z - q.z, tick);
                assert!(reached.dist(p) < 0.01, "blocked at {tick}: {q:?} -> {p:?}");
            }
            last = Some(p);
        }
    }
    g.tick = at(0, 400);
    let clerk = Program::new(&g, s).indoor().unwrap();
    assert!(world::inside(clerk.p) && !clerk.moving);
    g.tick = at(5, 400);
    assert!(Program::new(&g, s).indoor().is_none());
}

#[test]
fn evening_cleanup_uses_the_same_door_and_a_work_pass() {
    let s = site(Exchange);
    let mut g = scene(Exchange, at(0, 1220));
    let mut previous: Option<Pos> = None;
    for dt in 0..=800 {
        g.tick = at(0, 1220) + dt;
        let p = Program::new(&g, s);
        let v = visits(&p)[0];
        if dt == 0 {
            assert!(world::inside(v.p));
        }
        if dt == 50 {
            assert!(v.p.dist(s.door) < 0.001);
        }
        if dt > 500 {
            assert!(v.sweeping && !world::inside(v.p));
        }
        if let Some(last) = previous {
            assert!(last.dist(v.p) < 0.09);
            let next = world::walk(last, v.p.x - last.x, v.p.z - last.z, g.tick);
            assert!(next.dist(v.p) < 0.01, "{dt}: {last:?} -> {:?}", v.p);
        }
        previous = Some(v.p);
    }
}

#[test]
fn dry_wet_and_split_lod_keep_reservations() {
    let s = site(Guild);
    let mut g = scene(Guild, at(5, 602));
    let mut poses = [Vec::new(), Vec::new()];
    for dt in (0..26000).step_by(90) {
        g.tick = at(5, 602) + dt;
        let p = Program::new(&g, s);
        let v = visits(&p);
        if v.len() == 10 && v.iter().all(|w| !w.moving && w.sheltered == p.raining()) {
            poses[usize::from(p.raining())] = v;
        }
        if poses.iter().all(|v| !v.is_empty()) {
            break;
        }
    }
    assert!(poses.iter().all(|v| v.len() == 10));
    assert!(poses[0][0].p.dist(poses[1][0].p) > 2.);
    let roster = visits(&Program::new(&g, s));
    assert_eq!(
        roster.iter().map(|v| v.id).collect::<BTreeSet<_>>().len(),
        roster.len()
    );
    let snapshot = g.changes.clone();
    g.players.push(Player {
        pos: s.point(0., 400.),
        ..Default::default()
    });
    let faces = |g: &Game, i| {
        draw(g, i)
            .into_iter()
            .filter(|b| b.shape == Shape::Face)
            .count()
    };
    for _ in 0..4 {
        assert_eq!(faces(&g, 1), 0);
        assert_eq!(faces(&g, 0), roster.len());
        g.players[1].pos = g.players[0].pos;
        assert_eq!(faces(&g, 1), roster.len());
        g.players[1].pos = s.point(0., 400.);
    }
    assert_eq!(snapshot, g.changes);
    assert_eq!(visits(&Program::new(&g, s)), roster);
    g.players[0].pos.y += 4.;
    assert!(prompt(&g, 0).is_none());
    assert!(draw(&g, 3).is_empty());
}
#[test]
fn obstructed_drop_retries_on_ground_only() {
    let s = site(Lantern);
    let mut g = scene(Lantern, at(0, 365));
    g.cars.push(crate::model::Car {
        pos: s.point(8.35, 4.),
        ..Default::default()
    });
    advance(&mut g);
    assert_eq!(Program::new(&g, s).stock, 0);
    g.cars[0].pos.y += 5.;
    g.tick += 450;
    advance(&mut g);
    assert!(Program::new(&g, s).stock > 0);
    g.cars[0].pos.y -= 5.;
    for minute in 365..=375 {
        g.tick = at(1, minute);
        advance(&mut g);
    }
    assert_eq!(Program::new(&g, s).stock, 0);
}

#[test]
fn district_shift_walkups_return_with_one_receipt() {
    use crate::model::Input;
    for (kind, day, minute, name, pay) in [
        (Garden, 1, 425, "farm delivery", 5),
        (Divide, 1, 970, "quarry samples", 6),
        (Guild, 5, 580, "fair setup", 4),
        (Exchange, 1, 735, "lobby lunch", 0),
        (Arcade, 1, 660, "market dispatch", 4),
    ] {
        let s = site(kind);
        let mut g = crate::fresh(1);
        g.tick = at(day, minute);
        if kind == Arcade {
            g.changes.insert(crate::places::STALL.into(), day as i32);
        }
        let (x, d, steps) = if kind == Exchange {
            (2.25, 4.55, 44)
        } else {
            (3.2, 3.65, 62)
        };
        let start = s.point(-x, d);
        g.players[0].pos = start;
        g.players[0].yaw = s.yaw;
        let cash = g.players[0].cash;
        let score = g.players[0].score;
        let cue = prompt(&g, 0).unwrap();
        assert!(cue.contains(name), "{cue}");
        for (strafe, n) in [(0., 66), (1., steps), (0., 135), (-1., steps), (0., 66)] {
            for _ in 0..n {
                crate::advance(
                    &mut g,
                    &[Input {
                        strafe,
                        ..Default::default()
                    }],
                );
            }
        }
        assert!(
            start.dist(g.players[0].pos) < 0.1,
            "{name}: {:?}",
            g.players[0].pos
        );
        assert_eq!(g.players[0].cash, cash + pay, "{name}");
        assert_eq!(g.players[0].score, score + 1, "{name}");
        assert!(prompt(&g, 0).unwrap().contains("done today"));
        g.tick = at(day, 1365);
        assert!(!prompt(&g, 0).unwrap().contains(name));
    }
}

#[test]
fn terrace_lunch_with_normal_strafe_and_rest() {
    use crate::model::Input;
    let s = site(Marble);
    let mut g = crate::fresh(1);
    g.tick = at(1, 750);
    g.players[0].hp = 61;
    g.players[0].pos = s.point(-2.25, 4.55);
    g.players[0].yaw = s.yaw;
    for _ in 0..66 {
        crate::advance(&mut g, &[Input::default()]);
    }
    assert!(prompt(&g, 0).unwrap().contains("mint"));
    for _ in 0..44 {
        crate::advance(
            &mut g,
            &[Input {
                strafe: 1.,
                ..Default::default()
            }],
        );
    }
    assert!(g.players[0].pos.dist(s.point(2.25, 4.55)) < 0.9);
    for _ in 0..162 {
        crate::advance(&mut g, &[Input::default()]);
    }
    assert_eq!(g.players[0].hp, 61 + 9 * 2 + 15); // nine regen ticks, one lunch
    assert!(prompt(&g, 0).unwrap().contains("done today"));
}

#[test]
fn court_closed_occupied_released_and_paid_once() {
    let s = site(Garden);
    let mut g = scene(Garden, at(5, 800));
    let start = s.point(-6.9, 3.1);
    let goal = s.point(6.9, 3.1);
    g.players[0].pos = start;
    g.players.push(Player {
        pos: start,
        ..Default::default()
    });
    let wait = |g: &mut Game, ticks| {
        for _ in 0..ticks {
            g.tick += 1;
            advance(g);
        }
    };
    wait(&mut g, 66);
    assert!(!prompt(&g, 0).unwrap().contains("mint"));
    g.tick = at(5, 860);
    wait(&mut g, 66);
    assert!(prompt(&g, 1).unwrap().contains("occupied"));
    g.players[0].pos = s.point(0., 30.);
    wait(&mut g, 72);
    assert!(prompt(&g, 1).unwrap().contains("mint"));
    g.players[1].pos = goal;
    wait(&mut g, 36);
    assert_eq!((g.players[0].cash, g.players[1].cash), (0, 5));
    g.players[1].pos = start;
    wait(&mut g, 66);
    g.players[1].pos = goal;
    wait(&mut g, 36);
    assert_eq!(g.players[1].cash, 5);
    g.players[0].pos = start;
    g.tick = at(5, 1020) - 180;
    wait(&mut g, 66);
    assert!(prompt(&g, 0).unwrap().contains("mint"));
    wait(&mut g, 120);
    g.players[0].pos = goal;
    wait(&mut g, 36);
    assert_eq!(g.players[0].cash, 0);
}

#[test]
fn unloading_and_build_receipts_survive_replay() {
    let mut g = scene(Lantern, at(0, 1110));
    assert_eq!(Program::new(&g, site(Lantern)).activity(), Closed);
    g.tick = at(0, 365);
    advance(&mut g);
    g.tick = at(0, 1110);
    assert_eq!(Program::new(&g, site(Lantern)).activity(), Dinner);
    for day in 0..4 {
        for minute in 960..1020 {
            g.tick = at(day, minute);
            advance(&mut g);
            let saved = g.changes.clone();
            advance(&mut g);
            assert_eq!(g.changes, saved);
        }
        assert_eq!(
            Program::new(&g, site(Workshop)).stage,
            (day as i32 + 1).min(3)
        );
    }
}
