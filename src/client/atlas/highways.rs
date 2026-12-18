//! Road survey directions, separate from certified walks and timetabled trips.
//! Only shared stakes connect roads. A crossing on the plate is not a junction.
use super::*;
use geography::road_point;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::sync::LazyLock;

struct Network {
    points: Vec<Pos>,
    cells: HashMap<(i32, i32), Vec<usize>>,
    links: Vec<Vec<(usize, &'static str)>>,
}

fn cell(p: Pos) -> (i32, i32) {
    ((p.x / 32.).floor() as i32, (p.z / 32.).floor() as i32)
}

impl Network {
    fn survey<'a>(roads: impl Iterator<Item = (&'static str, &'a [Pos])>) -> Self {
        let mut ids = HashMap::new();
        let mut points = Vec::new();
        let mut links = Vec::new();
        let mut cells = HashMap::<_, Vec<usize>>::new();
        // Treat -0 and +0 as the same survey coordinate.
        let key = |x: f32| (x + 0.).to_bits();
        for (name, road) in roads {
            let mut previous: Option<usize> = None;
            for &p in road {
                let i = *ids.entry((key(p.x), key(p.z))).or_insert_with(|| {
                    cells.entry(cell(p)).or_default().push(points.len());
                    points.push(p);
                    links.push(Vec::new());
                    points.len() - 1
                });
                if let Some(j) = previous
                    && i != j
                {
                    links[i].push((j, name));
                    links[j].push((i, name));
                }
                previous = Some(i);
            }
        }
        Self {
            points,
            links,
            cells,
        }
    }

    fn nearest(&self, p: Pos, radius: f32) -> Option<usize> {
        let (x, z) = cell(p);
        debug_assert!(radius <= 32.);
        (x - 1..=x + 1)
            .flat_map(|i| (z - 1..=z + 1).map(move |j| (i, j)))
            .filter_map(|k| self.cells.get(&k))
            .flatten()
            .copied()
            .filter(|&i| p.dist(self.points[i]) <= radius)
            .min_by(|&i, &j| p.dist(self.points[i]).total_cmp(&p.dist(self.points[j])))
    }

    // A reverse tree survives movement along the same itinerary. Distances
    // are integral millimetres; stable node order breaks equal-cost ties.
    fn towards(&self, goal: usize, closed: &[Pos]) -> Tree {
        let mut next = vec![None; self.points.len()];
        let mut distance = vec![u64::MAX; self.points.len()];
        let mut heap = BinaryHeap::from([Reverse((0, goal))]);
        distance[goal] = 0;
        while let Some(Reverse((cost, i))) = heap.pop() {
            if cost != distance[i] {
                continue;
            }
            let a = self.points[i];
            for &(j, name) in &self.links[i] {
                let b = self.points[j];
                let d = cost + (a.dist(b) * 1000.).round().max(1.) as u64;
                if d >= distance[j]
                    || closed.iter().any(|&c| {
                        if a.dist(c) > a.dist(b) + 4. {
                            return false;
                        }
                        regional::blocked(&[road_point(a, name), road_point(b, name)], c)
                    })
                {
                    continue;
                }
                distance[j] = d;
                next[j] = Some((i, name));
                heap.push(Reverse((d, j)));
            }
        }
        Tree {
            goal,
            distance,
            closed: closed.to_vec(),
            next,
        }
    }
}

fn ground(mut p: Pos) -> Pos {
    p.y = world::height(p.x, p.z);
    p
}
struct Tree {
    goal: usize,
    distance: Vec<u64>,
    closed: Vec<Pos>,
    next: Vec<Option<(usize, &'static str)>>,
}
// The separate port deck/service survey is not a planar road network.
static ROADS: LazyLock<Network> = LazyLock::new(|| Network::survey(world::road_routes()));
thread_local! {static TREES:RefCell<[Option<Tree>;2]>=const{RefCell::new([None,None])};}

pub(super) fn trip(p: Pos, local: usize, stop: usize, closed: &[Pos], map: bool) -> Journey {
    let mut trip = Journey {
        lines: vec!["Roads · ← Sunhaven · → Redstone".into()],
        hint: "Select city · road survey only".into(),
        path: vec![],
        marks: vec![],
        target: None,
    };
    let Some(&(name, x, z)) = stop.checked_sub(1).and_then(|i| world::ATLAS_CITIES.get(i)) else {
        return trip;
    };
    let target = ground(Pos::new(x, 0., z));
    trip.target = Some(target);
    trip.lines = vec![format!("Roads · {name} · {}", coordinates(target))];
    trip.hint = "No connecting road survey".into();
    let Some(goal) = ROADS.nearest(target, 0.01) else {
        return trip;
    };
    let Some(start) = ROADS.nearest(p, 9.) else {
        trip.hint = "Join a surveyed road".into();
        return trip;
    };
    // The centreline survey is planar. Do not attach a swimmer or a
    // vehicle below the span to the route on top of it.
    let origin = ROADS.links[start]
        .iter()
        .find(|(_, name)| name.ends_with(" Bridge"))
        .map_or_else(
            || ground(ROADS.points[start]),
            |&(_, name)| road_point(ROADS.points[start], name),
        );
    if (origin.y - p.y).abs() > 2. || world::water_level(p.x, p.z).is_some_and(|y| p.y <= y + 0.3) {
        return trip;
    }
    if start == goal {
        trip.hint = format!("At {name}");
        return trip;
    }
    TREES.with_borrow_mut(|trees| {
        let entry = &mut trees[local];
        if !entry
            .as_ref()
            .is_some_and(|t| t.goal == goal && t.closed == closed)
        {
            *entry = Some(ROADS.towards(goal, closed));
        }
        let tree = entry.as_ref().unwrap();
        let Some((_, road)) = tree.next[start] else {
            return;
        };
        let mut i = start;
        trip.path.push(origin);
        // Street HUD only needs the next bend. The map gets every surveyed
        // sample; no path is interpolated from a player to a distant stake.
        while i != goal && (map || tree.distance[start] - tree.distance[i] < 8_000) {
            let (j, name) = tree.next[i].unwrap();
            trip.path.push(road_point(ROADS.points[j], name));
            i = j;
        }
        let (next, _) = directions(origin, &trip.path);
        let d = tree.distance[start] / 1000;
        // Put the bearing before long bridge names on split-screen HUDs.
        trip.hint = format!("{} · {road} · {d}m by road", bearing(origin, next));
    });
    trip
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn turns_only_at_shared_stakes_and_honors_closures() {
        let p = |x, z| Pos::new(x, 0., z);
        let bent = [p(-20., 0.), p(-10., 0.), p(-10., 20.)];
        let joined = [p(-10., 20.), p(10., 20.)];
        let crossing = [p(0., 10.), p(0., 30.)];
        let graph = Network::survey(
            [
                ("bend", &bent[..]),
                ("joined", &joined[..]),
                ("crossing", &crossing[..]),
            ]
            .into_iter(),
        );
        let start = graph.nearest(bent[0], 0.).unwrap();
        let goal = graph.nearest(joined[1], 0.).unwrap();
        let tree = graph.towards(goal, &[]);
        assert_eq!(tree.distance[start], 50_000);
        assert_eq!(tree.next[start], Some((1, "bend")));
        assert_eq!(tree.next[graph.nearest(crossing[0], 0.).unwrap()], None);
        assert_eq!(
            graph.towards(goal, &[ground(p(-10., 10.))]).next[start],
            None
        );
        assert!(graph.nearest(p(-7200., 800.), 9.).is_none());
    }
}
