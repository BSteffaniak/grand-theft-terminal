//! Independent census on the road chords. Do not use the markings index
//! to decide how many junctions or free-verge transitions should be painted.
use super::*;

type Crossing = [(f32, f32); 2];

fn middle([a, b]: Crossing) -> Pos {
    Pos::new((a.0 + b.0) * 0.5, 0., (a.1 + b.1) * 0.5)
}

struct Section {
    centre: Pos,
    normal: (f32, f32),
}

impl Section {
    fn new(a: Pos, b: Pos) -> Self {
        let length = a.dist(b);
        assert!(length >= 0.01);
        Self {
            centre: middle([(a.x, a.z), (b.x, b.z)]),
            normal: ((b.z - a.z) / length, (a.x - b.x) / length),
        }
    }

    fn point(&self, d: f32) -> (f32, f32) {
        (
            self.centre.x + d * self.normal.0,
            self.centre.z + d * self.normal.1,
        )
    }

    fn clear_of_tracks(&self) -> bool {
        (-8..=8).all(|i| {
            let (x, z) = self.point(i as f32);
            !crate::transit::trench(x, z)
        })
    }
}

// Visit each outgoing arm, including those with no room for a marking.
// Record the first usable chord in survey order, not just a global total:
// a duplicate on another street cannot compensate for a missing crossing.
fn forks(suburban: bool) -> Vec<Crossing> {
    let arms = terrain::junction_arms(suburban);
    let mut marked = Vec::new();
    for &(road, start, step) in &arms {
        let node = road[start];
        let range = if (node.x, node.z) == (-1185., 1515.) {
            45. ..=68.
        } else {
            8. ..=32.
        };
        let chords = (1..).map_while(|n| {
            let end = start.checked_add_signed(n * step)?;
            let b = *road.get(end)?;
            Some(Section::new(
                road[end.checked_add_signed(-step).unwrap()],
                b,
            ))
        });
        for section in chords {
            let run = section.centre.dist(node);
            if run > *range.end() {
                break;
            }
            if !range.contains(&run) {
                continue;
            }
            let ends = [section.point(-7.), section.point(7.)];
            if ends
                .iter()
                .all(|&(x, z)| !terrain::downtown(x, z) && road_distance(x, z) > 6.98)
                && section.clear_of_tracks()
            {
                marked.push(ends);
                break;
            }
        }
    }
    eprintln!(
        "suburban={suburban}: {} marked / {} surveyed arms",
        marked.len(),
        arms.len()
    );
    assert!(!marked.is_empty() && marked.len() < arms.len());
    marked
}

pub(in crate::world::urban) static MARKED: LazyLock<[Vec<Crossing>; 2]> =
    LazyLock::new(|| [forks(true), forks(false)]);

// A free run needs a table at each end adjoining a blocked chord, but
// not at a road terminus or within seven metres of an earlier crossing.
pub(in crate::world::urban) fn table_count() -> usize {
    let mut occupied: Vec<_> = MARKED.iter().flatten().copied().map(middle).collect();
    let mut count = 5; // Authored common, cutting and Chinatown Gate tables.
    for (_, road) in road_routes() {
        let sections: Vec<_> = road.windows(2).map(|w| Section::new(w[0], w[1])).collect();
        for run in sections
            .split(|s| {
                let p = s.centre;
                let width: f32 = if terrain::downtown(p.x, p.z) {
                    7.55
                } else {
                    7.
                };
                [-width, width].into_iter().any(|d| {
                    let (x, z) = s.point(d);
                    road_distance(x, z) < if terrain::downtown(x, z) { 7.39 } else { 6.96 }
                }) || !s.clear_of_tracks()
            })
            .filter(|run| !run.is_empty())
        {
            let first = &run[0];
            let last = run.last().unwrap();
            for (end, terminal) in [(first, &sections[0]), (last, sections.last().unwrap())] {
                let p = end.centre;
                if std::ptr::eq(end, terminal)
                    || p.dist(Pos::new(-16., 0., -10.)) <= 4.
                    || p.dist(Pos::new(-1185., 0., 1515.)) <= 42.
                    || occupied.iter().any(|q| q.dist(p) <= 7.)
                {
                    continue;
                }
                occupied.push(p);
                count += 1;
            }
        }
    }
    count
}
