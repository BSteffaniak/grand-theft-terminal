//! Planar subdivision of the ground survey. Keep the curve vertices between
//! junctions. A dead end is traversed in both directions in the same ring.
use super::*;
use std::collections::BTreeSet;

type Key = (i32, i32);
fn key(p: Pos) -> Key {
    ((p.x * 100.).round() as i32, (p.z * 100.).round() as i32)
}

#[derive(Default)]
pub(super) struct Blocks {
    rings: Vec<Vec<Pos>>,
    cells: BTreeMap<Bin, Vec<usize>>,
    pub nodes: Vec<Pos>,
}
impl Blocks {
    /// Test the union of bounded faces. Negative
    /// rings bound the exterior of each component, not another area claim.
    pub fn contains(&self, x: f32, z: f32) -> bool {
        self.cells.get(&bin(x, z)).is_some_and(|ids| {
            ids.iter().any(|&i| {
                let mut inside = false;
                for edge in self.rings[i].windows(2) {
                    let (a, b) = (edge[0], edge[1]);
                    if (a.z > z) != (b.z > z) && x < a.x + (z - a.z) * (b.x - a.x) / (b.z - a.z) {
                        inside = !inside;
                    }
                }
                inside
            })
        })
    }
    fn add(&mut self, ring: Vec<Pos>) {
        let origin = ring[0];
        let area = ring
            .windows(2)
            .map(|e| {
                (e[0].x - origin.x) * (e[1].z - origin.z)
                    - (e[0].z - origin.z) * (e[1].x - origin.x)
            })
            .sum::<f32>();
        if area < 2. {
            return;
        }
        let (mut x0, mut z0) = bin(origin.x, origin.z);
        let (mut x1, mut z1) = (x0, z0);
        for p in &ring {
            let (i, j) = bin(p.x, p.z);
            x0 = x0.min(i);
            z0 = z0.min(j);
            x1 = x1.max(i);
            z1 = z1.max(j);
        }
        for i in x0..=x1 {
            for j in z0..=z1 {
                self.cells.entry((i, j)).or_default().push(self.rings.len());
            }
        }
        self.rings.push(ring);
    }
}

#[derive(Default)]
pub(super) struct Graph {
    points: BTreeMap<Key, Pos>,
    edges: BTreeMap<Key, Vec<Key>>,
}
impl Graph {
    pub fn link(&mut self, a: Pos, b: Pos) {
        let (i, j) = (key(a), key(b));
        if i == j {
            return;
        }
        self.points.insert(i, a);
        self.points.insert(j, b);
        self.edges.entry(i).or_default().push(j);
        self.edges.entry(j).or_default().push(i);
    }
    pub fn trace(mut self) -> Blocks {
        let mut blocks = Blocks::default();
        for (k, adj) in &mut self.edges {
            let a = self.points[k];
            let angle = |b: &Key| {
                let p = self.points[b];
                (p.z - a.z).atan2(p.x - a.x)
            };
            adj.sort_by(|i, j| angle(i).total_cmp(&angle(j)).then(i.cmp(j)));
            adj.dedup();
            if adj.len() >= 3 {
                blocks.nodes.push(a);
            }
        }
        let mut used = BTreeSet::new();
        for (&start, adj) in &self.edges {
            for &next in adj {
                if used.contains(&(start, next)) {
                    continue;
                }
                let mut ring = vec![self.points[&start]];
                let (mut a, mut b) = (start, next);
                while used.insert((a, b)) {
                    ring.push(self.points[&b]);
                    let choices = &self.edges[&b];
                    let incoming = choices.iter().position(|&k| k == a).unwrap();
                    (a, b) = (b, choices[(incoming + choices.len() - 1) % choices.len()]);
                }
                blocks.add(ring);
            }
        }
        blocks
    }
}

#[test]
fn spur_does_not_close_a_second_face() {
    let mut g = Graph::default();
    let p = |x, z| Pos::new(x, 0., z);
    for edge in [
        p(0., 0.),
        p(5., 0.),
        p(10., 0.),
        p(10., 10.),
        p(0., 10.),
        p(0., 0.),
    ]
    .windows(2)
    {
        g.link(edge[0], edge[1]);
    }
    g.link(p(5., 0.), p(5., 4.));
    let blocks = g.trace();
    assert_eq!(blocks.nodes.len(), 1);
    assert_eq!(blocks.rings.len(), 1);
    assert!(blocks.contains(6., 3.) && blocks.contains(4., 3.));
    assert!(!blocks.contains(11., 5.));
}
