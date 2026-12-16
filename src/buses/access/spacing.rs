use super::*;

// Replay the complete chain, including any splice, without resetting to the
// survey between steps. A partial route must never count as a short walk.
fn replay(from: Pos, to: Pos, path: &[Pos]) -> Option<f32> {
    if path.first() != Some(&from) || path.last() != Some(&to) || from == to {
        return None;
    }
    let mut feet = from;
    let mut metres = 0.;
    for &q in &path[1..] {
        let next = world::walk(feet, q.x - feet.x, q.z - feet.z, 0);
        if next.dist(q) > 0.002 || (next.y - q.y).abs() > 0.002 {
            return None;
        }
        metres += feet.dist(next);
        feet = next;
    }
    Some(metres)
}

pub(super) fn walked(a: Pos, b: Pos, mut path: Vec<Pos>) -> Option<f32> {
    let metres = replay(a, b, &path)?;
    path.reverse();
    replay(b, a, &path)?;
    Some(metres)
}

fn curb(r: &Route, k: usize) -> Option<Vec<Pos>> {
    // At a turnback the arrival flag is across the street. Route to it
    // through a marked crossing instead of following the coach's U-turn.
    if r.turning(k) {
        return None;
    }
    let d = r.distance(k);
    let n = (d * 2.).ceil() as usize;
    let mut path = vec![r.stops[k].p];
    for i in 1..=n {
        let q = if i == n {
            r.stops[r.next(k)].p
        } else {
            let p = r.curb(k, d * i as f32 / n as f32).0;
            ground(p.x, p.z)
        };
        use world::urban::Use;
        if matches!(
            world::urban::ground(q.x, q.z).usage,
            Use::Road | Use::RailCut
        ) || !clear(*path.last()?, q)
        {
            return None;
        }
        path.push(q);
    }
    Some(path)
}

// Jade is the close-stop local serving Chinatown Gate in both directions.
// Pin its six directed pairs, not a blanket waiver for future Jade stops.
const JADE_INFILL: [(usize, usize); 6] = [(1, 2), (2, 3), (3, 4), (4, 5), (5, 6), (6, 1)];

fn spacing_ok(line: &str, bays: (usize, usize), metres: f32) -> bool {
    (250.0..=450.0).contains(&metres)
        || (line == "Jade 1" && JADE_INFILL.contains(&bays) && (100.0..250.0).contains(&metres))
}

#[test]
fn only_surveyed_jade_pairs_can_run_short() {
    for m in [250., 450.] {
        assert!(spacing_ok("Works 5", (33, 34), m));
    }
    for m in [0., 99., 451., f32::NAN] {
        assert!(!spacing_ok("Jade 1", (1, 2), m));
    }
    assert!(spacing_ok("Jade 1", (6, 1), 174.));
    assert!(!spacing_ok("Jade 1", (6, 7), 174.));
    assert!(!spacing_ok("Works 5", (1, 2), 174.));
}

#[test]
fn incomplete_and_wrong_deck_walks_do_not_count() {
    let a = ROUTES[0].stops[0].p;
    let b = lantern();
    let high = Pos { y: a.y + 5., ..a };
    assert!(!clear(a, high));
    assert!(walked(a, b, vec![a]).is_none());
    assert!(walked(a, high, vec![a, high]).is_none());
}

pub(super) fn survey() {
    let mut total = 0;
    let mut town = [0_usize; 4]; // short, in band, long, incomplete
    let mut failures = vec![];
    let mut short = vec![];
    for r in ROUTES.iter() {
        for (k, stop) in r.stops.iter().enumerate() {
            total += 1;
            let a = stop.p;
            let b = r.stops[r.next(k)].p;
            if !world::downtown(a.x, a.z) || !world::downtown(b.x, b.z) {
                continue;
            }
            let bays = (bay(r, k), bay(r, r.next(k)));
            let distance = curb(r, k)
                .and_then(|path| walked(a, b, path))
                .or_else(|| link(a, b).and_then(|path| walked(a, b, path)))
                .or_else(|| between(a, b).and_then(|path| walked(a, b, path)));
            let bin = match distance {
                Some(m) if m < 250. => 0,
                Some(m) if m <= 450. => 1,
                Some(_) => 2,
                None => 3,
            };
            town[bin] += 1;
            if bin == 0 {
                short.push(bays);
            }
            if !distance.is_some_and(|m| spacing_ok(r.name, bays, m)) {
                failures.push((r.name, bays, distance));
            }
            eprintln!(
                "F01 {} bays {bays:?} walked_m={distance:.1?} coach_m={:.1}",
                r.name,
                r.distance(k)
            );
        }
    }
    eprintln!("F01 town <250 / 250–450 / >450 / incomplete: {town:?}");
    assert_eq!((total, town.iter().sum::<usize>()), (46, 24));
    assert!(failures.is_empty(), "unexpected spacing: {failures:?}");
    assert_eq!(short, JADE_INFILL);
}
