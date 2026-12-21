//! Tick-local broad phase. Both contact and traffic headway reject on
//! either horizontal axis first. Intersect the two ordered sets of handles.
use super::{Car, Pos};

const BINS: usize = 64;
const CELL: f32 = 64.;
pub(in crate::city) const HEADWAY: f32 = 37.;
const _: () = assert!(HEADWAY < CELL && super::PAIR_REACH < CELL);
const WORDS: usize = 3;
type Mask = [u64; WORDS]; // 141 seeded handles; larger saves use the linear path.

pub(super) struct Fleet {
    x: [Mask; BINS],
    z: [Mask; BINS],
    len: usize,
    linear: bool,
}

// A power-of-two cell width keeps boundary classification exact. Distant
// cells can alias, which only adds candidates for the original narrow phase.
fn bin(x: f32) -> usize {
    (x / CELL).floor() as i32 as usize % BINS
}

impl Fleet {
    pub fn new(cars: &[Car]) -> Self {
        let mut fleet = Self {
            x: [[0; WORDS]; BINS],
            z: [[0; WORDS]; BINS],
            len: cars.len(),
            linear: cars.len() > WORDS * 64,
        };
        for (id, c) in cars.iter().enumerate() {
            fleet.record(id, c.pos);
        }
        fleet
    }

    // Leave stale bits until the next tick. Record both partners' new
    // positions before they can be queried by any later driver.
    pub fn record(&mut self, id: usize, p: Pos) {
        self.linear |= !p.x.is_finite() || !p.z.is_finite();
        if !self.linear {
            let bit = 1 << (id % 64);
            self.x[bin(p.x)][id / 64] |= bit;
            self.z[bin(p.z)][id / 64] |= bit;
        }
    }

    pub fn nearby(&self, p: Pos, start: usize) -> impl Iterator<Item = usize> + use<> {
        let linear = self.linear || !p.x.is_finite() || !p.z.is_finite();
        let (x, z) = (bin(p.x), bin(p.z));
        let mut mask: Mask = std::array::from_fn(|i| {
            let adjacent = |axis: &[Mask; BINS], k: usize| {
                axis[(k + BINS - 1) % BINS][i] | axis[k][i] | axis[(k + 1) % BINS][i]
            };
            adjacent(&self.x, x) & adjacent(&self.z, z)
        });
        let mut word = if linear { mask.len() } else { start / 64 };
        if let Some(bits) = mask.get_mut(word) {
            *bits &= u64::MAX << (start % 64);
        }
        std::iter::from_fn(move || {
            while let Some(bits) = mask.get_mut(word) {
                if *bits != 0 {
                    let id = word * 64 + bits.trailing_zeros() as usize;
                    *bits &= *bits - 1;
                    return Some(id);
                }
                word += 1;
            }
            None
        })
        .chain(start..if linear { self.len } else { 0 })
    }

    #[cfg(test)]
    pub fn linear(cars: &[Car]) -> Self {
        let mut fleet = Self::new(cars);
        fleet.linear = true;
        fleet
    }
}

#[test]
fn ordered_candidates_match_full_scan_after_moves() {
    for n in [0, 1, 64, 141, 192, 193] {
        let mut cars = vec![Car::default(); n];
        for (i, car) in cars.iter_mut().enumerate() {
            car.pos = Pos::new(
                (i % 12) as f32 * 80. - 480.,
                0.,
                (i / 12) as f32 * 80. - 480.,
            );
        }
        let mut index = Fleet::new(&cars);
        let visits: usize = cars.iter().map(|c| index.nearby(c.pos, 0).count()).sum();
        if n == 141 {
            eprintln!("fleet visits: {visits} vs {}", n * n);
            assert!(visits < n * n / 10);
        }
        for i in 0..n {
            let p = Pos::new(
                (i % 5) as f32 * HEADWAY - 64.,
                0.,
                (i % 7) as f32 * 0.1 - 0.3,
            );
            cars[i].pos = p;
            index.record(i, p);
            for reach in [HEADWAY, super::PAIR_REACH] {
                let close = |&j: &usize| {
                    let q = cars[j].pos;
                    (p.x - q.x).abs() <= reach && (p.z - q.z).abs() <= reach
                };
                for start in [0, i + 1] {
                    assert!(
                        index
                            .nearby(p, start)
                            .filter(close)
                            .eq((start..n).filter(close))
                    );
                }
            }
        }
        assert!(index.nearby(Pos::new(f32::NAN, 0., 0.), 0).eq(0..n));
    }
}
