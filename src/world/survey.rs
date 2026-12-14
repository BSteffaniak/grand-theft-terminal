//! Independent acceptance probes. Run `cargo test --release --locked --offline world::survey -- --nocapture`
//! for measured ground floors and duplicate candidates, not a perception score.
use super::*;
use crate::model::Player;
use std::collections::BTreeMap;

fn addresses() -> impl Iterator<Item = House> {
    (-62..62).flat_map(|i| (-50..50).flat_map(move |j| settlement::lots(i, j).iter().copied()))
}

fn commissions() -> Vec<House> {
    use Landmark::*;
    let sites: Vec<_> = addresses().filter(|h| h.landmark().is_some()).collect();
    assert_eq!(sites.len(), 6);
    for (name, w, d, n, base, rise) in [
        (Crown, 85., 65., 56, 8., 4.3),
        (Works, 140., 75., 1, 16., 16.),
        (Guild, 65., 44., 2, 12., 6.),
        (Court, 90., 60., 3, 5., 3.6),
        (Glass, 110., 70., 1, 14., 14.),
        (Hotel, 150., 32., 6, 6., 3.6),
    ] {
        let h = *sites
            .iter()
            .find(|h| h.landmark() == Some(name))
            .unwrap_or_else(|| panic!("missing {name:?}"));
        assert!(
            h.modern() && (h.w() - w).abs() < 0.01 && (h.d() - d).abs() < 0.01,
            "{h:?}"
        );
        assert_eq!(h.floors, n);
        for f in 1..=n {
            let y = h.c.y + base + (f - 1) as f32 * rise;
            assert!((h.y(f) - y).abs() < 0.01, "{name:?} level {f}");
            assert_eq!(h.floor(h.y(f - 1)), f - 1);
        }
        assert_eq!(h.layout().stair.is_some(), n > 1);
        assert_eq!(h.layout().lift.is_some(), n > 1);
    }
    sites
}

// Feed the authority normal-speed increments, correcting accumulated world-coordinate
// rounding, not collision. Allow no extra ticks to slide around a blocked waypoint.
fn go(mut p: Pos, end: Pos, tick: &mut u64) -> Pos {
    const STEP: f32 = 3.1 / 30.;
    let n = (p.dist(end) / STEP).ceil() as u64;
    for _ in 0..n {
        let scale = STEP / p.dist(end).max(STEP);
        let q = walk(p, (end.x - p.x) * scale, (end.z - p.z) * scale, *tick);
        assert!((p.y - q.y).abs() < 0.3, "jump {p:?} -> {q:?}");
        p = q;
        *tick += 1;
    }
    assert!(
        p.dist(end) < 0.045 && (p.y - end.y).abs() < 0.045,
        "stopped at {p:?}, wanted {end:?} tick {tick}"
    );
    p
}

#[test]
fn six_walks_in_and_back() {
    for h in commissions() {
        let l = h.layout();
        let front = -h.d() / 2.;
        let mut street = h.point(l.entry, h.c.y, front - 3.);
        street.y = height(street.x, street.z);
        assert!(!inside(street));
        let mut t = 0;
        let service = h.point(l.service.0, h.c.y, l.service.1);
        let mut p = go(street, service, &mut t);
        assert!(inside(p), "{h:?}");
        let g = visitor(p, t);
        assert!(
            matches!(
                action(&g, 0),
                Some(Action::Directory(_) | Action::Forecast | Action::Counter(..))
            ),
            "no service at {p:?}"
        );
        let geometry = scene(p, t);
        // The finish is 15 mm above the walking datum on the ground plate only.
        check_column(
            &geometry,
            h.point(l.entry, h.c.y + 0.015, front + 0.15),
            0.01,
        );
        let destination = if let Some(Rect(x, z, _, d)) = l.stair {
            let lobby = h.point(x, h.c.y, front + 2.);
            p = go(p, h.point(l.entry, h.c.y, front + 2.), &mut t);
            p = go(p, lobby, &mut t);
            let foot = h.point(x, h.c.y, z - d / 2. - 0.6);
            p = go(p, foot, &mut t);
            p = go(p, h.point(x, h.y(1), z + d / 2. + 0.6), &mut t);
            let reached = t;
            p = go(p, foot, &mut t);
            p = go(p, lobby, &mut t);
            p = go(p, h.point(l.entry, h.c.y, front + 2.), &mut t);
            reached
        } else {
            p = go(p, h.point(l.entry, h.c.y, front + 42.), &mut t);
            t
        };
        eprintln!(
            "{:?} street to {}: {:.2} s",
            h.landmark().unwrap(),
            if l.stair.is_some() {
                "first landing"
            } else {
                "42 m aisle mark"
            },
            destination as f32 / 30.
        );
        go(p, street, &mut t);
        if let Some(Rect(x, z, _, _)) = l.court {
            assert!(contact(h.point(x, h.c.y, z), 0).is_some());
            for f in 1..=h.floors {
                assert!(
                    contact(h.point(x, h.y(f), z), 0).is_none(),
                    "false court slab {h:?} level {f}"
                );
            }
        }
    }
}

// Intersect the actual emitted boxes with a vertical line, not the plan or
// collision recipe. Require both a floor near the feet and space for a person.
fn visitor(pos: Pos, tick: u64) -> Game {
    Game {
        players: vec![Player {
            pos,
            ..Default::default()
        }],
        tick,
        ..Default::default()
    }
}
fn scene(pos: Pos, tick: u64) -> Vec<Block> {
    let mut result = Vec::new();
    blocks(&visitor(pos, tick), 0, &mut result);
    result
}
fn check_column(blocks: &[Block], p: Pos, tolerance: f32) {
    let mut supported = false;
    for b in blocks {
        if b.pitch != 0. || b.roll != 0. {
            continue;
        }
        let (s, c) = b.yaw.sin_cos();
        let (x, z) = (p.x - b.pos.x, p.z - b.pos.z);
        if (x * c - z * s).abs() >= b.size.x / 2. || (x * s + z * c).abs() >= b.size.z / 2. {
            continue;
        }
        let top = b.pos.y + b.size.y / 2.;
        supported |= (top - p.y).abs() <= tolerance;
        assert!(
            top <= p.y + tolerance || b.pos.y - b.size.y / 2. >= p.y + 1.8,
            "obstruction at {p:?}: {b:?}"
        );
    }
    assert!(supported, "no rendered floor at {p:?}");
}

#[test]
fn treads_landings_and_lift_stops() {
    for h in commissions() {
        let l = h.layout();
        let Some(Rect(x, z, _, d)) = l.stair else {
            continue;
        };
        for f in [0, h.floors - 1] {
            let foot = h.point(x, h.y(f), z - d / 2. - 0.6);
            let geometry = scene(foot, 0);
            let mut finish = foot;
            if f == 0 {
                finish.y += 0.015;
            }
            check_column(&geometry, finish, 0.01);
            let mut p = foot;
            let mut t = 0;
            for i in 0..8 {
                let u = (i as f32 + 0.5) / 8.;
                let sample = h.point(x, h.y(f) + u * (h.y(f + 1) - h.y(f)), z + (u - 0.5) * d);
                p = go(p, sample, &mut t);
                // Collision follows a continuous slope; mesh is stepped.
                check_column(&geometry, p, 0.19);
            }
            p = go(p, h.point(x, h.y(f + 1), z + d / 2. + 0.6), &mut t);
            check_column(&geometry, p, 0.01);
        }
        let Rect(x, z, _, d) = l.lift.unwrap();
        let door = |f| h.point(x, h.y(f), z - d / 2. - 0.9);
        let mut t = 0;
        let mut p = go(door(0), h.point(x, h.y(0), z), &mut t);
        check_column(&scene(p, t), p, 0.01);
        for f in 1..h.floors {
            let stop = f as u64 * LEG;
            for tick in t..=stop {
                let q = walk(p, 0., 0., tick);
                if f == 1 && tick == (STOP + LEG) / 2 {
                    assert!(q.y > h.c.y && q.y < h.y(1));
                    check_column(&scene(q, tick), q, 0.01);
                    let exit = door(0);
                    let blocked = walk(q, exit.x - q.x, exit.z - q.z, tick);
                    assert!(
                        h.metric(blocked).1 > z - d / 2.,
                        "walked out of moving car {blocked:?}"
                    );
                }
                assert!(
                    q.y >= p.y - 0.001 && q.y - p.y < 0.3 && q.dist(p) < 0.01,
                    "{p:?} -> {q:?} at {tick}"
                );
                p = q;
            }
            assert!((p.y - h.y(f)).abs() < 0.01, "{h:?} stop {f} at {p:?}");
            t = stop + 1;
            if f == 1 || f == h.floors - 1 {
                check_column(&scene(p, stop), p, 0.01);
                go(p, door(f), &mut t);
                let a = door(0);
                let b = walk(a, p.x - a.x, p.z - a.z, stop);
                assert!(h.metric(b).1 < z - d / 2., "entered empty shaft {b:?}");
            }
        }
    }
}

// A structural mask, not a hash of the seed, tenant, material or furniture.
// Align all entrances toward -Z. Reflect before quantizing so a wall exactly
// on a cell boundary is treated identically in the two versions.
type Mask = [u32; 32];
fn structure(h: House) -> Vec<Rect> {
    let l = h.layout();
    let mut walls: Vec<_> = [l.stair, l.lift, l.court].into_iter().flatten().collect();
    fitout::visit(h, 0, |p| {
        let Rect(_, _, w, d) = p.rect;
        if p.solid && p.base <= 0.05 && p.height >= 2.4 && w.min(d) < 0.4 {
            walls.push(p.rect);
        }
    });
    walls
}
fn mask(h: House, walls: &[Rect], sign: f32) -> Mask {
    let bin = |x: f32| ((x + 0.5) * 32.).floor().clamp(0., 31.) as usize;
    let mut rows = [0; 32];
    rows[0] = 1 << bin(sign * h.layout().entry / h.w());
    for &Rect(x, z, w, d) in walls {
        let left = bin((sign * x - w / 2.) / h.w());
        let right = bin((sign * x + w / 2.) / h.w());
        let bits = (u32::MAX << left) & (u32::MAX >> (31 - right));
        for row in &mut rows[bin((z - d / 2.) / h.d())..=bin((z + d / 2.) / h.d())] {
            *row |= bits;
        }
    }
    rows
}

// Ground-floor samples at ~1 m centres. Net excludes perimeter, structural
// walls, courts and cores; furnished is the subset accepting a body at slab
// height. Clear runs are walkable chords, not estimates of optical visibility.
fn measure(h: House) {
    let walls = structure(h);
    let (w, d) = (h.w(), h.d());
    let mut net = 0;
    let mut free = 0;
    let mut longest = 0.;
    let mut columns = vec![0.; w.ceil() as usize];
    let (dx, dz) = (w / w.ceil(), d / d.ceil());
    for j in 0..d.ceil() as usize {
        let z = (j as f32 + 0.5) * dz - d / 2.;
        let mut run = 0.;
        for (i, column) in columns.iter_mut().enumerate() {
            let x = (i as f32 + 0.5) * dx - w / 2.;
            let usable = x.abs() < w / 2. - 0.22
                && z.abs() < d / 2. - 0.22
                && !walls
                    .iter()
                    .any(|&Rect(a, b, c, e)| (x - a).abs() < c / 2. && (z - b).abs() < e / 2.);
            net += usize::from(usable);
            if usable && contact(h.point(x, h.c.y, z), 0).is_some_and(|y| (y - h.c.y).abs() < 0.01)
            {
                free += 1;
                run += dx;
                *column += dz;
                longest = run.max(*column).max(longest);
            } else {
                run = 0.;
                *column = 0.;
            }
        }
    }
    eprintln!(
        "{:?} {:?} ({:.0},{:.0}) {w:.1}x{d:.1} m: gross {:.0}, net ~{:.0}, furnished ~{:.0} m²; clear axis ~{longest:.1} m",
        h.landmark(),
        h.layout().family,
        h.c.x,
        h.c.z,
        w * d,
        net as f32 * dx * dz,
        free as f32 * dx * dz
    );
    assert!(free > 0 && free <= net, "{h:?}");
}

#[test]
fn scale_and_repetition() {
    for h in commissions() {
        measure(h);
    }
    // Bin surveyed road samples once. Compare consecutive doors along the
    // nearest named polyline rather than comparing every pair of houses.
    let mut roads = BTreeMap::new();
    for (name, points) in road_routes() {
        for (i, &p) in points.iter().enumerate() {
            roads
                .entry((cell(p.x), cell(p.z)))
                .or_insert_with(Vec::new)
                .push((name, i, p));
        }
    }
    let mut streets = BTreeMap::new();
    let mut districts = BTreeMap::new();
    let mut examples = Vec::new();
    for h in addresses().filter(|h| h.modern() && h.landmark().is_none()) {
        let family = h.layout().family;
        if !examples.contains(&family) {
            examples.push(family);
            measure(h);
        }
        let walls = structure(h);
        let plan = mask(h, &walls, 1.).min(mask(h, &walls, -1.));
        let group = districts.entry(district(h.c)).or_insert_with(BTreeMap::new);
        *group.entry(plan).or_insert(0usize) += 1;
        let door = h.point(h.layout().entry, h.c.y, -h.d() / 2.);
        let (x, z) = (cell(door.x), cell(door.z));
        let mut best = 80.;
        let mut street = None;
        for i in x - 1..=x + 1 {
            for j in z - 1..=z + 1 {
                if let Some(points) = roads.get(&(i, j)) {
                    for &(name, index, p) in points {
                        let distance = p.dist(door);
                        if distance < best {
                            best = distance;
                            street = Some((name, index));
                        }
                    }
                }
            }
        }
        if let Some((name, index)) = street {
            streets
                .entry(name)
                .or_insert_with(Vec::new)
                .push((index, door, plan));
        }
    }
    assert!(examples.len() > 1);
    for (name, plans) in districts {
        eprintln!(
            "{name}: {} ground plans / {} addresses; most common {}",
            plans.len(),
            plans.values().sum::<usize>(),
            plans.values().max().unwrap()
        );
        assert!(plans.len() > 1, "universal ground plan in {name}");
    }
    let mut pairs = 0;
    let mut matches = 0;
    for (name, mut entries) in streets {
        entries.sort_by_key(|e| e.0);
        let mut repeats = 0;
        let mut count = 0;
        let mut closest = None;
        for [(_, a, left), (_, b, right)] in entries.array_windows::<2>() {
            if a.dist(*b) > 80. {
                continue;
            }
            let delta: u32 = left
                .iter()
                .zip(right)
                .map(|(x, y)| (x ^ y).count_ones())
                .sum();
            count += 1;
            repeats += usize::from(delta == 0);
            if closest.is_none_or(|(n, _, _)| delta < n) {
                closest = Some((delta, *a, *b));
            }
        }
        if let Some((delta, a, b)) = closest {
            pairs += count;
            matches += repeats;
            eprintln!(
                "{name}: {repeats}/{count} adjacent matches; closest Δ{delta}/1024 at ({:.0},{:.0}) ({:.0},{:.0})",
                a.x, a.z, b.x, b.z
            );
        }
    }
    assert!(pairs > 0);
    eprintln!(
        "Ordinary ground floors: {matches}/{pairs} exact structural mask matches among adjacent street pairs within 80 m"
    );
}
