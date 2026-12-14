use super::*;
use crate::{model::Player, places};
use life::Activity::*;
use std::collections::BTreeSet;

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
    world::buildings(-5000., -4000., 5000., 4000., |p, _, name| {
        let floor = world::AtlasFloor::at(p).expect("missing ground floor");
        let door = floor.entry();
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
