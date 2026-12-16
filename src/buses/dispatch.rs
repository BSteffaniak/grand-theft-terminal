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
    // Runtime fields projected from the authority's public movement record.
    pub bypass: i32,
    pub hold: u64,
}

// The third survey crossing in city/drive_streets is Jade (axis 0) /
// Meridian (axis 1). Keep the phase tied to the actual lamps in tests.
const JADE_PHASE: u64 = 2 * 137;
fn phase(t: u64, north: bool) -> u64 {
    (t % 600 + JADE_PHASE + 300 * u64::from(north)) % 600
}

pub(super) fn green(t: u64, north: bool) -> bool {
    phase(t, north) < 234
}

pub(super) fn reserved(g: &Game) -> bool {
    let get = |key: &str| g.changes.get(key).copied().unwrap_or_default();
    get("service/street/walk") > 0 || crate::city::jade_reserved(g)
}

pub(super) fn meridian_bypass(g: &Game, p: Pos, yaw: f32) -> Option<i32> {
    let site = *g.changes.get("service/street/site")?;
    ((22..=58).contains(&site)
        && g.changes
            .get("service/street/incident")
            .is_some_and(|&v| v > 0)
        && yaw.cos() > 0.94
        && (0.0..5.6).contains(&p.x)
        && (17.0..=34.).contains(&(site as f32 - p.z)))
    .then_some(site)
}

fn movement(id: usize) -> String {
    format!("service/bus/{id}/movement")
}

impl Route {
    // Only the approach to Jade / Meridian has a pedestrian/taxi override.
    // Measure from the centre of the coach; leave six metres for its nose.
    pub fn approach(&self, k: usize) -> Option<(f32, bool)> {
        let s = &self.stops[k];
        let p = offset(s.p, s.yaw, -3.3, -3.75);
        let north = s.yaw.cos() > 0.95 && p.x.abs() < 6. && (0.0..60.).contains(&p.z);
        let d = if north {
            80. - p.z
        } else if (p.z - 80.).abs() < 7. && p.x.abs() < 180. && s.yaw.sin().abs() > 0.95 {
            -p.x * s.yaw.sin().signum()
        } else {
            return None;
        };
        (d > 16. && d < self.distance(k)).then_some((d - 16., north))
    }

    pub fn signal(&self, c: Call) -> Option<(f32, u64, u64)> {
        if c.last || c.start == c.close {
            return None;
        }
        let (line, north) = self.approach(c.k)?;
        let run = c.end - c.close - if self.turning(c.k) { 180 } else { 0 };
        let arrive = c.close + (line * 3.5).ceil() as u64;
        // For short approaches the bay itself is the holding point. On
        // longer ones use a separate braking segment before the stop line.
        let (line, arrive) = if line < 20. {
            (0., c.close)
        } else {
            (line, arrive)
        };
        let release = arrive + c.hold;
        let phase = phase(release, north);
        let go = release + if phase < 234 { 0 } else { 600 - phase };
        (go < c.close + run).then_some((line, arrive, go))
    }

    pub fn live(&self, g: &Game, id: usize, mut c: Call) -> Call {
        if !self.circular && self.approach(c.k).is_none() {
            return c;
        }
        if let Some(&value) = g.changes.get(&movement(id)) {
            c.bypass = value & 63;
            c.hold = (value >> 6).max(0) as u64;
        }
        c
    }

    pub fn update(&self, g: &mut Game, id: usize, base: Call) -> Call {
        let t = g.tick % DAY;
        let mut c = self.live(g, id, base);
        if t <= c.close {
            if t == c.start || c.hold != 0 || c.bypass != 0 {
                g.changes.remove(&movement(id));
            }
            return base;
        }
        if !self.circular && self.approach(c.k).is_none() {
            return base;
        }
        let old = (c.bypass, c.hold);
        if reserved(g)
            && let Some((_, arrive, go)) = self.signal(c)
            && (arrive..=go + 1).contains(&t)
        {
            let held = Call {
                hold: t - arrive + 1,
                ..c
            };
            // Do not drop back onto the unconstrained path part-way
            // through a hold if a reservation outlasts recovery time.
            if let Some((line, _, release)) = self.signal(held) {
                let recovery = ((self.distance(c.k) - line) * 2.).ceil() as u64;
                if release + recovery < c.end {
                    c = held;
                }
            }
        }
        if self.circular && c.k == 0 && c.bypass == 0 {
            let (p, yaw) = self.horizontal(c, t);
            c.bypass = meridian_bypass(g, p, yaw).unwrap_or_default();
        }
        if old != (c.bypass, c.hold) {
            g.changes
                .insert(movement(id), c.bypass | ((c.hold as i32) << 6));
        }
        c
    }
    pub fn quay(&self) -> bool {
        self.name == "Quay 6"
    }

    // A round trip spans two actual launch slots. A long quay layover
    // covers both walks: inbound from this pulse, outbound to the next.
    fn shuttle(&mut self) {
        let pulse = crate::ferry::LEG;
        self.boards = vec![vec![], vec![]];
        let mut runs = Vec::new();
        for slot in (0..DAY / pulse).step_by(2) {
            let t = slot * pulse;
            for (k, start, close, end) in [
                (0, t, t + pulse - 60, t + pulse + 495),
                (1, t + pulse + 495, t + pulse + 645, t + 2 * pulse),
            ] {
                runs.push(Call {
                    k,
                    start,
                    close,
                    end,
                    delay: 0,
                    last: false,
                    bypass: 0,
                    hold: 0,
                });
                self.boards[k].push(start);
            }
        }
        self.calls.push(runs);
    }

    // Protect a real Ridge arrival when a walking connection would miss
    // the doors by at most three seconds. One pulse per direction per LEG.
    // Never stack extensions beyond the next terminal's recovery budget.
    fn connection_hold(&self, k: usize, close: u64, late: u64) -> u64 {
        let Some((_, walk)) = interchange(self.stops[k].p) else {
            return 0;
        };
        let pulse = crate::transit::LEG;
        // Budget a second at the ramp including the interaction tick.
        let ready = walk + (close.saturating_sub(walk + 29)).div_ceil(pulse) * pulse;
        let extra = ready + 30 - close;
        // Night 4 has a single vehicle and twice the terminal recovery.
        // Protect up to six seconds on the last connection of the day.
        let budget = if self.circular { 360 } else { 180 };
        if extra <= budget / 2 && late + extra <= budget {
            extra
        } else {
            0
        }
    }

    pub fn schedule(&mut self) {
        if self.quay() {
            return self.shuttle();
        }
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
            while start < finish {
                let terminal = k == 0 || (!night && k == legs.len() / 2);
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
                let scheduled = start + DWELL + layover;
                let residual = late.saturating_sub(recovery);
                // Keep the Jade legacy clock and don't sacrifice the last run.
                let hold = if jade {
                    0
                } else {
                    self.connection_hold(k, scheduled, residual)
                        .min(finish.saturating_sub(scheduled + legs[k] + 1))
                };
                let close = scheduled + hold;
                let end = close + legs[k] - DWELL;
                let last = end + DWELL >= finish;
                runs.push(Call {
                    k,
                    start,
                    close: if last { start + DWELL } else { close },
                    end: if last { start + DWELL } else { end },
                    delay: late,
                    last,
                    bypass: 0,
                    hold: 0,
                });
                if last {
                    break;
                }
                self.boards[k].push(start);
                late = residual + hold;
                start = end;
                k = self.next(k);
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

    // The published line terminus is not necessarily reachable on the
    // next coach. Follow this vehicle up to its turn or final drop-off.
    pub fn destination_at(&self, k: usize, tick: u64) -> &'static str {
        let board = tick % DAY + self.arrivals(k, tick)[0];
        let (id, c) = self.doors(k, board).expect("boarding index");
        if self.circular || self.quay() {
            return self.destination(k);
        }
        let calls = &self.calls[id - self.first];
        let i = calls.partition_point(|a| a.start < c.start);
        let half = self.stops.len() / 2;
        let end = calls[(i + half - k % half).min(calls.len() - 1)];
        self.stops[end.k].name
    }

    // A known full bus is unavailable only during this dwell. Don't carry
    // its load into the next trip on the same vehicle (especially Quay 6).
    pub fn next_boarding(&self, g: &Game, k: usize, ready: u64) -> u64 {
        let [first, second] = self.arrivals(k, ready);
        if let Some((id, c)) = self.doors(k, g.tick)
            && ready - g.tick < c.close - g.tick % DAY
            && load(g, id) >= CAPACITY
        {
            ready + second
        } else {
            ready + first
        }
    }

    pub fn arrivals(&self, k: usize, tick: u64) -> [u64; 2] {
        let list = &self.boards[k];
        let t = tick % DAY;
        let start = self.doors(k, t).map_or(t, |(_, c)| c.start);
        let i = list.partition_point(|&v| v < start);
        [i, i + 1].map(|n| (list[n % list.len()] + DAY * (n / list.len()) as u64).saturating_sub(t))
    }
}

pub(super) fn ridge_path(x: f32, z: f32, bay: Pos) -> [(f32, f32); 5] {
    let exit = x + (bay.x - x).signum() * 7.6;
    let turn = if x == 480. { 72.4 } else { bay.z };
    [
        (x, z),
        (exit, z),
        (exit, turn),
        (bay.x, turn),
        (bay.x, bay.z),
    ]
}

// These are surveyed platform exits, not proximity matches. The southern
// Lock flags need a different approach. East Market uses a dogleg around
// the frontage. Both platform directions are replayed in tests.
pub(super) fn interchange(p: Pos) -> Option<(f32, u64)> {
    let x = if p.x.abs() <= 110. && p.z.abs() <= 90. {
        0.
    } else if (p.x + 480.).abs() < 35. && (25.0..90.).contains(&p.z) {
        -480.
    } else if (p.x - 360.).abs() < 10. && (60.0..85.).contains(&p.z) {
        480.
    } else {
        return None;
    };
    let exit = x + (p.x - x).signum() * 7.6;
    let turn = if x == 480. { 72.4 } else { p.z };
    let walk = 7.6 + (p.x - exit).abs() + turn.abs() + (turn - p.z).abs() + 6.;
    Some((x, (walk * 10.).ceil() as u64))
}

// At the station compare boardable trips *after* the walk, not the
// closest flag or the next departure from a platform we cannot reach.
pub(crate) fn ridge_board(g: &Game, x: f32, dir: f32) -> Option<String> {
    let tick = g.tick;
    if !matches!(x, -480. | 0. | 480.) {
        return None;
    }
    let mut best = None;
    for r in ROUTES.iter() {
        for (k, stop) in r.stops.iter().enumerate() {
            let Some((station, walk)) = interchange(stop.p) else {
                continue;
            };
            if station != x || walk_closed(g, &ridge_path(x, 6. * dir, stop.p)) {
                continue;
            }
            let walk = if stop.p.z * dir > 0. {
                walk - 120
            } else {
                walk
            };
            let ready = tick + walk + 1;
            let arrival = r.next_boarding(g, k, ready);
            if best.is_none_or(|(time, _, _, _)| arrival < time) {
                best = Some((arrival, r, k, walk));
            }
        }
    }
    let (arrival, r, k, walk) = best?;
    let p = r.stops[k].p;
    let north = if p.z >= 0. { "N" } else { "S" };
    let east = if p.x >= x { "E" } else { "W" };
    let via = if x == 480. {
        " then west on south curb"
    } else {
        ""
    };
    Some(format!(
        "{} → {} · bay {} ~{}m {north}{east} via {east} exit{via} · board in {}s",
        r.name,
        r.destination_at(k, arrival),
        bay(r, k),
        walk.div_ceil(10),
        (arrival - tick).div_ceil(30)
    ))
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
    (p.dist(s.p) < 3.
        && (p.y - s.p.y).abs() < 0.55
        && side > -1.4
        && !crate::transit::nearer_platform(p, s.p))
    .then_some((r, k))
}

pub(super) fn times(r: &Route, k: usize, tick: u64) -> String {
    let [a, b] = r.arrivals(k, tick);
    let last = *r.boards[k].last().unwrap();
    let delay = r
        .doors(k, (tick % DAY + a) % DAY)
        .map_or(0, |(_, c)| c.delay);
    // Never translate a straight-line distance to a catchable service. The
    // two end points may be on different decks or behind a cordon.
    let alternative = if a > 3600 && !r.circular && tick % DAY + a >= NIGHT - 9000 {
        " · Check Night 4 on map"
    } else {
        ""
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

#[test]
#[ignore = "full day door edges and demand; run serially with --nocapture"]
fn observed_doors_under_demand_and_terminal_recovery() {
    let mut entries = 0;
    for r in ROUTES.iter() {
        let mut openings = vec![Vec::new(); r.stops.len()];
        let mut delays = Vec::new();
        let mut recovered = 0;
        let mut riders = 0;
        // Discover arrivals from the live coach clock, not the board index.
        // Independent duty per coach: unload, then admit a wave of 1..12.
        for id in r.first..r.first + r.fleet {
            let mut g = Game {
                players: vec![Player::default(); CAPACITY],
                ..Default::default()
            };
            let e = Input {
                action: 'e',
                ..Default::default()
            };
            let mut aboard = 0;
            let mut last_delay = 0;
            let mut destination = 0;
            for tick in 0..=DAY {
                let Some(c) = r.call(id, tick) else {
                    continue;
                };
                if tick % DAY != c.start {
                    continue;
                }
                g.tick = tick;
                let p = r.stops[c.k].p;
                if aboard > 0 {
                    assert_eq!(c.k, destination);
                    for i in 0..aboard {
                        assert!(ride(&mut g, i, e));
                        assert_eq!(g.players[i].pos, p);
                    }
                    assert_eq!(load(&g, id), 0);
                    recovered += usize::from(last_delay > 0 && c.delay == 0);
                    aboard = 0;
                }
                if c.last || tick == DAY {
                    continue;
                }
                let wave = 1 + (openings[c.k].len() + c.k) % CAPACITY;
                for i in 0..wave {
                    g.players[i].pos = p;
                    assert!(ride(&mut g, i, e));
                    assert_eq!(g.changes[&key(i)], id as i32);
                }
                assert_eq!(load(&g, id), wave);
                openings[c.k].push((tick, c.close, c.delay));
                delays.push(c.delay);
                last_delay = c.delay;
                destination = r.next(c.k);
                aboard = wave;
                riders += wave;
            }
            assert_eq!(aboard, 0);
        }
        let mut bunches = 0;
        let mut restored = 0;
        for (k, calls) in openings.iter_mut().enumerate() {
            entries += 1;
            calls.sort_unstable();
            assert!(calls.len() >= 2);
            let gaps: Vec<_> = calls.windows(2).map(|w| w[1].0 - w[0].0).collect();
            let mut sorted = gaps.clone();
            sorted.sort_unstable();
            let median = sorted[sorted.len() / 2];
            let mut bunched = false;
            for gap in gaps {
                if gap * 2 < median {
                    bunches += 1;
                    bunched = true;
                } else if bunched && gap <= median * 2 {
                    restored += 1;
                    bunched = false;
                }
            }
            for (i, &(_, close, _)) in calls.iter().enumerate() {
                let next = |n: usize| {
                    let (start, _, delay) = calls[n % calls.len()];
                    (start + DAY * (n / calls.len()) as u64, delay)
                };
                let (a, late) = next(i + 1);
                let (b, _) = next(i + 2);
                let observed = [a - close, b - close];
                assert_eq!(r.arrivals(k, close), observed, "{} {k} {close}", r.name);
                let [one, two] = observed.map(|d| d.div_ceil(30));
                let text = times(r, k, close);
                assert!(text.starts_with(&format!("{one}s / {two}s · +{}s ·", late / 30)));
            }
        }
        delays.sort_unstable();
        let p95 = delays[(delays.len() * 95).div_ceil(100) - 1];
        eprintln!(
            "F04 {} calls={} riders={riders} p95 delay={p95} ticks bunch gaps={bunches} \
             restored episodes={restored} recovered delays={recovered}",
            r.name,
            delays.len()
        );
        if r.first != 0 && !r.quay() {
            assert!(recovered > 0, "{}", r.name);
        }
    }
    assert_eq!(entries, 46);
}
