//! Route at the pocket, not every wheel substep. Save the chosen movement so
//! a changing shift, a reload or reopening a link cannot undo a committed turn.
use super::*;
use std::{cmp::Reverse, collections::BinaryHeap, sync::LazyLock};

type Edge = (usize, usize);
static KEYS: LazyLock<Vec<String>> = LazyLock::new(|| {
    (0..141)
        .map(|id| format!("service/street/turn/{id}"))
        .collect()
});

static GOALS: LazyLock<Vec<String>> = LazyLock::new(|| {
    (0..KEYS.len())
        .map(|id| format!("service/street/goal/{id}"))
        .collect()
});
const ARRIVALS: &str = "service/street/regional-arrivals";

// The same households return home. On weekends replace the work peak
// with midday market calls, not a second Monday morning rush.
fn destination(tick: u64, id: usize) -> Pos {
    let minute = env::minutes(tick);
    let weekday = crate::places::day(tick) % 7 < 5;
    let area = match (weekday, minute) {
        (true, 420..=569) => ["Exchange", "University", "Docklands"][(id / 3) % 3],
        (true, 570..=959) | (false, 600..=959) => ["Chinatown", "Old Town"][id % 2],
        _ => ["Garden Belt", "Old Town"][id % 2],
    };
    let &(_, x, z) = world::neighborhood_centers()
        .iter()
        .find(|c| c.0 == area)
        .unwrap();
    Pos::new(x, 0., z)
}

pub(super) fn choice(g: &Game, id: usize) -> i32 {
    KEYS.get(id).map_or(0, |key| get(g, key))
}

// Two intersecting survey lines have at most four arms. Zero means the
// ordinary local route; a negative choice holds at a cut with no open exit.
fn encode(node: usize, from: usize, exit: usize) -> i32 {
    (1 + node * 16 + from * 4 + exit) as i32
}

pub(super) fn chosen(j: &Junction, node: usize, from: usize, code: i32) -> Option<&Movement> {
    let n = code.unsigned_abs().checked_sub(1)? as usize;
    if n / 4 != node * 4 + from {
        return None;
    }
    j.arms[from].exits.iter().find(|m| m.to == n % 4)
}

impl Graph {
    fn cuts(&self, reports: impl Iterator<Item = Pos>) -> Vec<Edge> {
        let mut cuts = Vec::new();
        for p in reports {
            let (x, z) = bin(p);
            for i in x - 1..=x + 1 {
                for k in z - 1..=z + 1 {
                    let Some(samples) = self.outbound.get(&(i, k)) else {
                        continue;
                    };
                    for &(q, node, exit) in samples {
                        if (p.y - q.y).abs() < 1.5
                            && p.dist(q) < 3.6
                            && !cuts.contains(&(node, exit))
                        {
                            cuts.push((node, exit));
                        }
                    }
                }
            }
        }
        cuts
    }

    // Minimise driving distance to the closest reachable approach to the
    // district. State includes arrival arm: returning by an immediate U-turn
    // is not a legal connection even if it is the shortest geometric route.
    fn towards(&self, start: Edge, goal: Pos, cuts: &[Edge]) -> Option<usize> {
        self.route_to(start, goal, cuts).map(|(exit, _)| exit)
    }

    fn route_to(&self, start: Edge, goal: Pos, cuts: &[Edge]) -> Option<(usize, usize)> {
        let mut costs = vec![[u32::MAX; 4]; self.nodes.len()];
        let mut queue = BinaryHeap::new();
        costs[start.0][start.1] = 0;
        queue.push(Reverse((0u32, start, None)));
        let mut best = None;
        while let Some(Reverse((cost, (node, from), first))) = queue.pop() {
            if cost != costs[node][from] {
                continue;
            }
            let j = &self.nodes[node];
            if let Some(exit) = first {
                let score = (j.center.dist(goal).round() as u32, cost, exit, node);
                best = Some(best.map_or(score, |old| score.min(old)));
            }
            for m in &j.arms[from].exits {
                let arm = &j.arms[m.to];
                let Some((next, inbound)) = arm.next else {
                    continue;
                };
                if next == start.0 || cuts.contains(&(node, m.to)) {
                    continue;
                }
                let length = (self.nodes[next].arms[inbound].at - arm.at).abs();
                let d = cost + length.ceil() as u32 + if m.class == Turn::Through { 0 } else { 12 };
                if d < costs[next][inbound] {
                    costs[next][inbound] = d;
                    queue.push(Reverse((d, (next, inbound), first.or(Some(m.to)))));
                }
            }
        }
        best.map(|(_, _, exit, node)| (exit, node))
    }

    fn approach(&self, c: &Car) -> Option<Edge> {
        let (s, k) = c.yaw.sin_cos();
        let mut best = 3.5_f32;
        let mut edge = None;
        for &node in self.nearby.get(&bin(c.pos))? {
            let j = &self.nodes[node];
            let d = c.pos.dist(j.center);
            if !(9.5..=33.).contains(&d) {
                continue;
            }
            for (from, arm) in j.arms.iter().enumerate() {
                let path = &arm.exits[0].path;
                for w in path[..12].windows(2) {
                    let p = w[0];
                    if (p.y - c.pos.y).abs() > 1. {
                        continue;
                    }
                    let distance = p.dist(c.pos);
                    if distance < best && (w[1].x - p.x) * s + (w[1].z - p.z) * k > 1.6 {
                        best = distance;
                        edge = Some((node, from));
                    }
                }
            }
        }
        edge
    }
}

pub(in crate::city::life::traffic) fn plan(g: &mut Game) {
    if !g.tick.is_multiple_of(6) || g.cars.is_empty() {
        return;
    }
    let map = graph();
    let cuts = map.cuts(response::closures(g));
    for (id, key) in KEYS.iter().enumerate().take(g.cars.len()) {
        let goal_key = &GOALS[id];
        let saved = get(g, goal_key);
        let c = &g.cars[id];
        let old = get(g, key);
        if !c.traffic || g.players.iter().any(|p| p.car == Some(id)) {
            if saved != 0 {
                set(g, goal_key, 0);
            }
            if old != 0 {
                set(g, key, 0);
            }
            continue;
        }
        let goal = (saved as usize)
            .checked_sub(1)
            .and_then(|n| map.nodes.get(n));
        // A planned turn, red-light queue or bridge overhead isn't an
        // arrival. Only a car inside its destination box consumes the trip.
        if let Some(j) = goal
            && c.pos.dist(j.center) < 9.5
            && (c.pos.y - j.center.y).abs() < 1.
        {
            set(g, goal_key, 0);
            increment(g, ARRIVALS);
            continue;
        }
        let prior = old.unsigned_abs().checked_sub(1).map(|n| n as usize / 16);
        if let Some(node) = prior
            && let Some(j) = map.nodes.get(node)
        {
            let d = c.pos.dist(j.center);
            if d < 9.5 || (old > 0 && d < 23. && map.approach(c).is_none()) {
                continue;
            }
        }
        if (id < 27 && cuts.is_empty()) && old == 0 {
            continue;
        }
        let Some((node, from)) = map.approach(c) else {
            if old != 0 {
                set(g, key, 0);
            }
            continue;
        };
        let j = &map.nodes[node];
        if old > 0
            && let Some(m) = chosen(j, node, from, old)
            && !cuts.contains(&(node, m.to))
        {
            continue;
        }
        let ordinary_route = j.route(from, id);
        let ordinary = ordinary_route.to;
        let exit = if id < 27 {
            if !cuts.contains(&(node, ordinary)) {
                set(g, key, 0);
                continue;
            }
            let target = j.arms[ordinary].next.map_or_else(
                || *ordinary_route.path.last().unwrap(),
                |(n, _)| map.nodes[n].center,
            );
            map.towards((node, from), target, &cuts)
        } else {
            // Choose a reachable gateway on departure. A later cut can
            // change the path, but not the promised destination or credit.
            let target = goal.map_or_else(|| destination(g.tick, id), |j| j.center);
            let route = map.route_to((node, from), target, &cuts);
            if goal.is_none()
                && let Some((_, end)) = route
            {
                set(g, goal_key, end as i32 + 1);
            }
            route.map(|(exit, _)| exit)
        };
        let exit = exit.or_else(|| {
            j.arms[from]
                .exits
                .iter()
                .filter(|m| !cuts.contains(&(node, m.to)))
                .min_by_key(|m| m.to != ordinary)
                .map(|m| m.to)
        });
        let code = exit.map_or_else(
            || -encode(node, from, ordinary),
            |to| encode(node, from, to),
        );
        if code != old {
            set(g, key, code);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // At a surveyed stop line replay the same gate as guide(), not an
    // independent phase table. Two periods include waits across wraparound.
    fn phase_wait(g: &mut Game, j: &Junction, m: &Movement, code: i32) -> u64 {
        let (mut red, mut longest, mut green) = (0, 0, 0);
        for _ in 0..1200 {
            let held = j.held(g, 0, m, code, &[]);
            if let Some(signal) = j.signal {
                let [a, b] = signal.headings.map(|h| (h - g.cars[0].yaw).cos().abs());
                let base = signal.light(g.tick, usize::from(b > a));
                assert_eq!(held, base != Light::Green, "{:?} tick {}", j.center, g.tick);
            }
            if held {
                red += 1;
                longest = longest.max(red);
            } else {
                green += 1;
                red = 0;
            }
            g.tick += 1;
        }
        if j.signal.is_some() {
            assert_eq!((green, longest), (468, 366), "signal {:?}", j.center);
        } else {
            assert_eq!(green, 1200);
        }
        longest
    }

    #[test]
    fn regional_phase_waits_spillback_and_tail_release() {
        let map = graph();
        for minute in [720_u64, 1380] {
            let start = (minute - 350) * 450;
            let mut g = Game::default();
            let (mut served, mut signals, mut worst, mut holds) = (0, 0, 0, 0);
            let mut min_tail = f32::INFINITY;
            for (node, j) in map.nodes.iter().enumerate() {
                for (from, arm) in j.arms.iter().enumerate() {
                    for m in &arm.exits {
                        let code = encode(node, from, m.to);
                        let p = &m.path;
                        let yaw = (p[11].x - p[10].x).atan2(p[11].z - p[10].z);
                        g.cars = vec![Car {
                            pos: p[11],
                            yaw,
                            traffic: true,
                            ..Default::default()
                        }];
                        g.tick = start;
                        worst = worst.max(phase_wait(&mut g, j, m, code));
                        signals += usize::from(j.signal.is_some());
                        // Start on green so neither cut nor queue rejection
                        // can be satisfied just by an unrelated red light.
                        while !j.green(&g, yaw) {
                            g.tick += 1;
                            assert!(g.tick < start + 1800);
                        }
                        assert!(!j.held(&g, 0, m, code, &[]));
                        assert!(j.held(&g, 0, m, -code, &[]));
                        // Move a stopped queue tail down the receiving lane
                        // in 25 cm increments. No release inside the merge.
                        g.cars.push(Car::default());
                        let mut released = false;
                        for w in p[23..].windows(2) {
                            for k in 0..=8 {
                                let leader = mix(w[0], w[1], k as f32 / 8.);
                                g.cars[1].pos = leader;
                                let held = j.held(&g, 0, m, code, &[]);
                                if held {
                                    assert!(!released, "re-entered queue at {leader:?}");
                                    holds += 1;
                                } else if !released {
                                    let tail = drive::offset(leader, w[0], w[1], 0., -2.48);
                                    min_tail = min_tail.min(tail.dist(j.center));
                                    assert!(
                                        tail.dist(j.center) > 9. && leader.dist(p[27]) >= 2.8,
                                        "early release {:?} {from}->{} at {leader:?}, merge {:?}",
                                        j.center,
                                        m.to,
                                        p[27]
                                    );
                                    released = true;
                                }
                            }
                        }
                        assert!(released, "permanent hold {:?} {from}->{}", j.center, m.to);
                        g.cars[1].pos = p[25];
                        assert!(j.held(&g, 0, m, code, &[]));
                        g.cars[1].pos.y += 5.;
                        assert!(!j.held(&g, 0, m, code, &[]));
                        served += 1;
                    }
                }
            }
            eprintln!(
                "minute={minute} served={served} signal movements={signals} max wait={worst} ticks \
                 spillback holds={holds} min tail radius at release={min_tail:.2}m"
            );
            assert_eq!((served, worst), (expected_movements(map), 366));
            assert!(signals > 0 && holds >= served);
        }
    }

    #[test]
    fn district_requests_follow_calendar_and_actual_arrivals() {
        let map = graph();
        let morning = (480 - 350) * 450;
        let evening = (1020 - 350) * 450;
        let saturday = 5 * DAY + morning;
        let mut changed = 0;
        let mut remote = 0;
        for (n, j) in map.nodes.iter().enumerate() {
            for from in 0..j.arms.len() {
                let route = |tick| map.route_to((n, from), destination(tick, 27), &[]);
                assert_eq!(route(evening), route(saturday));
                if route(morning) != route(saturday) {
                    changed += 1;
                    remote += usize::from(j.center.dist(Pos::default()) > 500.);
                }
            }
        }
        eprintln!("{changed} changed weekday approaches ({remote} beyond 500 m)");
        assert!(changed > 10 && remote > 0);

        // Use a real scheduled one-link trip. Run the fleet and pocket
        // controllers, with the rest of the handles parked out of the way.
        let id = 27;
        let (start, end) = map
            .nodes
            .iter()
            .enumerate()
            .find_map(|(n, j)| {
                j.arms.iter().enumerate().find_map(|(from, arm)| {
                    let (exit, end) = map.route_to((n, from), destination(morning, id), &[])?;
                    let m = arm.exits.iter().find(|m| m.to == exit)?;
                    (m.class == Turn::Through
                        && j.arms[exit].next?.0 == end
                        && j.center.dist(map.nodes[end].center) < 160.)
                        .then_some((&m.path, end))
                })
            })
            .unwrap();
        let mut g = Game {
            tick: morning,
            cars: vec![Car::default(); id + 1],
            ..Default::default()
        };
        for (i, c) in g.cars[..id].iter_mut().enumerate() {
            c.pos = ground(3200. + 9. * i as f32, 2000.);
        }
        g.cars[id] = Car {
            traffic: true,
            pos: start[1],
            speed: 6.,
            yaw: (start[2].x - start[1].x).atan2(start[2].z - start[1].z),
            ..Default::default()
        };
        drive::settle(&mut g.cars[id], id);
        plan(&mut g);
        assert_eq!(get(&g, &GOALS[id]), end as i32 + 1);
        let dest = map.nodes[end].center;
        let mut loaded: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        g.cars[id].pos = Pos {
            y: dest.y + 6.,
            ..dest
        };
        plan(&mut g);
        assert_eq!(get(&g, ARRIVALS), 0);
        g.cars[id].traffic = false;
        g.cars[id].pos = dest;
        plan(&mut g);
        assert_eq!(get(&g, &GOALS[id]), 0);
        assert_eq!(get(&g, ARRIVALS), 0);
        loaded.tick = evening;
        for _ in 0..1800 {
            plan(&mut loaded);
            if get(&loaded, ARRIVALS) > 0 {
                break;
            }
            assert_eq!(get(&loaded, &GOALS[id]), end as i32 + 1);
            drive::step(&mut loaded, &[], &[]);
            loaded.tick += 1;
        }
        assert!(
            loaded.cars[id].pos.dist(dest) < 9.5,
            "{:?} -> {dest:?}",
            loaded.cars[id]
        );
        plan(&mut loaded);
        assert_eq!(get(&loaded, ARRIVALS), 1);
        assert_eq!(get(&loaded, &GOALS[id]), 0);
    }

    #[test]
    fn regional_wrong_way_and_closed_exits() {
        let map = graph();
        let mut tested = 0;
        for (node, j) in map.nodes.iter().enumerate() {
            for (from, arm) in j.arms.iter().enumerate() {
                let a = arm.exits[0].path[7];
                let b = arm.exits[0].path[8];
                let mut c = Car {
                    pos: a,
                    yaw: (b.x - a.x).atan2(b.z - a.z),
                    traffic: true,
                    ..Default::default()
                };
                assert_eq!(map.approach(&c), Some((node, from)));
                c.yaw += PI;
                assert_ne!(map.approach(&c), Some((node, from)));
                let cuts = map.cuts(arm.exits.iter().map(|m| m.path[26]));
                for m in &arm.exits {
                    assert!(cuts.contains(&(node, m.to)), "missed cut {:?}", m.path[26]);
                    tested += 1;
                }
                assert_eq!(map.towards((node, from), a, &cuts), None);
            }
        }
        assert_eq!(tested, expected_movements(map));
    }

    #[test]
    fn concurrent_exit_cuts_redirect_live_wheels_and_reopen() {
        let map = graph();
        let mut g = Game {
            cars: vec![Car {
                pos: ground(2.2, 51.),
                speed: 6.,
                traffic: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        drive::settle(&mut g.cars[0], 0);
        let (node, from) = map.approach(&g.cars[0]).unwrap();
        let j = &map.nodes[node];
        assert!(jade(j.center));
        assert_eq!(j.route(from, 0).class, Turn::Right);
        for m in &j.arms[from].exits {
            if m.class != Turn::Through {
                incident(&mut g.changes, 0, m.path[28]);
            }
        }
        assert_eq!(response::closures(&g).count(), 2);
        plan(&mut g);
        assert_eq!(
            chosen(j, node, from, choice(&g, 0)).unwrap().class,
            Turn::Through
        );
        let mut loaded: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        for t in 1..=900 {
            loaded.tick = t;
            crate::city::tick(&mut loaded, &[]);
            let c = &loaded.cars[0];
            assert!(c.pos.x.abs() < 5., "{t}: {c:?}");
            if c.pos.z > 99. {
                break;
            }
        }
        assert!(loaded.cars[0].pos.z > 99., "{:?}", loaded.cars[0]);
        for _ in 0..630 {
            response::dispatch(&mut g);
        }
        assert!(response::closures(&g).next().is_none());
        g.cars[0].pos = ground(2.2, 40.);
        plan(&mut g);
        assert_eq!(choice(&g, 0), 0);
    }

    #[test]
    fn remote_survey_reroutes_around_two_cuts_without_crossing_decks() {
        let map = graph();
        let mut surveyed = 0;
        for (node, j) in map
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, j)| j.center.dist(ground(0., 0.)) > 500.)
        {
            for (from, a) in j.arms.iter().enumerate() {
                if a.exits.len() < 3 {
                    continue;
                }
                let goal = a.exits[0].path[29];
                let Some(first) = map.towards((node, from), goal, &[]) else {
                    continue;
                };
                let Some(second) = map.towards((node, from), goal, &[(node, first)]) else {
                    continue;
                };
                let reports = a
                    .exits
                    .iter()
                    .filter(|m| [first, second].contains(&m.to))
                    .map(|m| m.path[28])
                    .collect::<Vec<_>>();
                let cuts = map.cuts(reports.iter().copied());
                assert!(cuts.contains(&(node, first)) && cuts.contains(&(node, second)));
                let Some(third) = map.towards((node, from), goal, &cuts) else {
                    continue;
                };
                assert!(![first, second, from].contains(&third));
                let upper = map.cuts(reports.into_iter().map(|mut p| {
                    p.y += 6.;
                    p
                }));
                assert!(!upper.contains(&(node, first)));
                surveyed += 1;
            }
        }
        eprintln!("{surveyed} regional approaches retained a connected exit after two cuts");
        assert!(surveyed > 0);
    }
}
