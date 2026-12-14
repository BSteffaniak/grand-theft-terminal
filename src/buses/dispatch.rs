//! Compile the service day once. A call spans arrival through approach to the
//! next platform. Late running eats terminal recovery, never boarding time.
use super::*;

pub(super) const DAY: u64 = 1440 * 450;
pub(super) const DWELL: u64 = 150;
pub(super) const LEG: u64 = 930;
const NIGHT: u64 = (23 * 60 - 350) * 450;

#[derive(Clone, Copy, Debug)]
pub(super) struct Call {
    pub k: usize,
    pub start: u64,
    pub close: u64,
    pub end: u64,
    pub delay: u64,
    pub last: bool,
}

impl Route {
    pub fn schedule(&mut self) {
        let jade = self.first == 0;
        let night = self.circular;
        let (begin, finish) = if night {
            (NIGHT - 9000, DAY)
        } else {
            (0, NIGHT)
        };
        let legs: Vec<_> = (0..self.stops.len())
            .map(|k| {
                if jade {
                    LEG
                } else {
                    DWELL
                        + (self.distance(k) * 4.).ceil() as u64
                        + if self.turning(k) { 180 } else { 0 }
                }
            })
            .collect();
        let cycle = legs.iter().sum::<u64>() + if jade { 0 } else { 360 };
        self.boards = vec![vec![]; legs.len()];
        for vehicle in 0..self.fleet {
            let mut runs = vec![];
            let mut k = if jade { vehicle * 3 } else { 0 };
            let mut start = begin
                + if jade {
                    0
                } else {
                    cycle * vehicle as u64 / self.fleet as u64
                };
            let mut late = 0;
            let mut trip = 0;
            while start < finish {
                let terminal = k == 0 || (!night && k == legs.len() / 2);
                // A busy connection holds the doors for an extra three seconds.
                let hold = if !jade && !terminal && (trip + vehicle + k) % 5 == 0 {
                    90
                } else {
                    0
                };
                let recovery: u64 = if jade {
                    0
                } else if night && terminal {
                    360
                } else if terminal {
                    180
                } else {
                    0
                };
                let layover = recovery.saturating_sub(late);
                let close = start + DWELL + layover + hold;
                let end = close + legs[k] - DWELL;
                let last = end + DWELL >= finish;
                runs.push(Call {
                    k,
                    start,
                    close: if last { start + DWELL } else { close },
                    end: if last { start + DWELL } else { end },
                    delay: late,
                    last,
                });
                if last {
                    break;
                }
                self.boards[k].push(start);
                late = late.saturating_sub(recovery) + hold;
                start = end;
                k = self.next(k);
                trip += usize::from(k == 0);
            }
            self.calls.push(runs);
        }
        for calls in &mut self.boards {
            calls.sort_unstable();
        }
    }

    pub fn call(&self, id: usize, tick: u64) -> Option<Call> {
        let calls = self.calls.get(id.checked_sub(self.first)?)?;
        let t = tick % DAY;
        calls
            .get(calls.partition_point(|c| c.end <= t))
            .copied()
            .filter(|c| c.start <= t)
    }

    pub fn doors(&self, k: usize, tick: u64) -> Option<(usize, Call)> {
        (self.first..self.first + self.fleet).find_map(|id| {
            let c = self.call(id, tick)?;
            (c.k == k && !c.last && tick % DAY < c.close).then_some((id, c))
        })
    }

    pub fn arrivals(&self, k: usize, tick: u64) -> [u64; 2] {
        let list = &self.boards[k];
        let t = tick % DAY;
        let start = self.doors(k, t).map_or(t, |(_, c)| c.start);
        let i = list.partition_point(|&v| v < start);
        [i, i + 1].map(|n| (list[n % list.len()] + DAY * (n / list.len()) as u64).saturating_sub(t))
    }
}

pub(super) fn nearest(p: Pos) -> (&'static Route, usize) {
    ROUTES
        .iter()
        .flat_map(|r| {
            r.stops
                .iter()
                .enumerate()
                .map(move |(k, s)| (r, k, p.dist(s.p)))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(r, k, _)| (r, k))
        .unwrap()
}

pub(super) fn nearby(p: Pos) -> Option<(&'static Route, usize)> {
    let (r, k) = nearest(p);
    let s = &r.stops[k];
    let (sin, cos) = s.yaw.sin_cos();
    let side = (p.x - s.p.x) * cos - (p.z - s.p.z) * sin;
    (p.dist(s.p) < 3. && (p.y - s.p.y).abs() < 0.55 && side > -1.4).then_some((r, k))
}

pub(super) fn times(r: &Route, k: usize, tick: u64) -> String {
    let [a, b] = r.arrivals(k, tick);
    let last = *r.boards[k].last().unwrap();
    let delay = r
        .doors(k, (tick % DAY + a) % DAY)
        .map_or(0, |(_, c)| c.delay);
    let alternative = if a > 3600 && !r.circular && tick % DAY + a >= NIGHT - 9000 {
        let night = ROUTES.last().unwrap();
        let p = r.stops[k].p;
        let s = night
            .stops
            .iter()
            .min_by(|a, b| a.p.dist(p).total_cmp(&b.p.dist(p)))
            .unwrap();
        format!(" · walk {:.0}m to Night 4 {}", p.dist(s.p), s.name)
    } else {
        String::new()
    };
    format!(
        "{}s / {}s · +{}s · last {}{}",
        a.div_ceil(30),
        b.div_ceil(30),
        delay / 30,
        crate::env::clock(last),
        alternative
    )
}
