//! Three double-ended launches, one per leg. Only passenger tickets need
//! saving: berth works, signals and hulls all follow the same host clock.
use crate::model::{Game, Input, Pos};

mod view;
pub use view::blocks;

#[cfg(feature = "client")]
pub(crate) mod planner;
#[cfg(test)]
mod tests;

pub(crate) const LEG: u64 = 40 * 30;
const DWELL: u64 = 8 * 30;
const APPROACH: u64 = LEG - 5 * 30;
const TIDE: u64 = 324_000;
const SEATS: usize = 6;
const COLORS: [u32; 3] = [0xe06039, 0x138d8b, 0xd59b29];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stop {
    Steps,
    Works,
    Mouth,
    Relief,
}
use Stop::*;

impl Stop {
    fn name(self) -> &'static str {
        match self {
            Steps => "Basin Steps",
            Works => "Crane Quay",
            Mouth => "Estuary",
            Relief => "West Pier",
        }
    }

    // Finger tips in terrain/port.rs; opposite them a beaching ramp
    // spans the shallow shelf between the crane and pump house.
    fn edge(self) -> Pos {
        match self {
            Steps => Pos::new(4780., 0., 262.),
            Works => Pos::new(4772., 0., 200.),
            Mouth => Pos::new(4940., 0., 264.),
            Relief => Pos::new(4736., 0., 262.),
        }
    }
    fn inland(self) -> f32 {
        if self == Works { -1. } else { 1. }
    }
    fn gate(self) -> Pos {
        let mut p = self.edge();
        p.z += self.inland();
        p
    }
    fn ramp(self) -> f32 {
        if self == Works { 9. } else { 2. }
    }
    fn mooring(self) -> Pos {
        let mut p = self.edge();
        p.z -= self.inland() * (self.ramp() + 2.);
        p
    }
}

pub(crate) fn crane_quay() -> Pos {
    Works.gate()
}

pub fn landing() -> Pos {
    Steps.gate()
}

// The low steps take a cross-current on the flood. Divert while the
// deck is over 13 cm and still rising by more than 1 mm per leg. Slack
// high water is safe again. Sample at the booked call, never mid-sailing.
fn flood(slot: u64) -> bool {
    let t = (slot % (TIDE / LEG)) * LEG;
    let h = deck(t);
    h > 0.13 && deck(t + LEG) - h > 0.001
}

fn diverted(slot: u64) -> bool {
    slot % 8 == 7 || flood(slot)
}

// A scheduled maintenance window every eighth call. Publish the change
// on departure, not at arrival: no teleport when the berth closes/reopens.
fn call(id: usize, slot: u64) -> Stop {
    match (slot + id as u64) % 3 {
        0 if diverted(slot) => Relief,
        0 => Steps,
        1 => Works,
        _ => Mouth,
    }
}

fn deck(tick: u64) -> f32 {
    // Small residual tide about the controlled basin datum (-0.32 m).
    0.08 + 0.07 * (std::f32::consts::TAU * (tick % TIDE) as f32 / TIDE as f32).sin()
}

pub fn fleet(tick: u64) -> impl Iterator<Item = Pos> {
    (0..COLORS.len()).map(move |id| boat(id, tick))
}

fn boat(id: usize, tick: u64) -> Pos {
    let slot = tick / LEG;
    let from = call(id, slot);
    let a = from.mooring();
    let b = call(id, slot + 1).mooring();
    let u = (tick % LEG).saturating_sub(DWELL) as f32 / (LEG - DWELL) as f32;
    let t = u * u * (3. - 2. * u);
    // Separate east/west tracks through the 4880 span, clear of its fills.
    let control = match from {
        Works => 218.,
        Mouth => 235.,
        _ => 240.,
    };
    Pos::new(
        a.x + (b.x - a.x) * t,
        deck(tick),
        (1. - t) * (1. - t) * a.z + 2. * t * (1. - t) * control + t * t * b.z,
    )
}

// Seat assignment is public like the pose so observers agree on capacity.
fn key(i: usize) -> String {
    format!("service/ferry/{i}")
}
// Recovery releases capacity without stamping a delivery at a landing.
pub(crate) fn release(g: &mut Game, i: usize) {
    g.changes.remove(&key(i));
}
fn ticket(g: &Game, i: usize) -> Option<usize> {
    let n = *g.changes.get(&key(i))? as usize;
    (n < COLORS.len() * SEATS).then_some(n)
}
fn vacant(g: &Game, id: usize) -> Option<usize> {
    (id * SEATS..(id + 1) * SEATS).find(|&n| !(0..g.players.len()).any(|i| ticket(g, i) == Some(n)))
}
fn nearby(g: &Game, i: usize) -> Option<Stop> {
    let p = g.players.get(i)?;
    if p.car.is_some() || p.train.is_some() || p.gait.airborne || p.perched || p.pos.y.abs() > 0.1 {
        return None;
    }
    [Steps, Works, Mouth, Relief]
        .into_iter()
        .find(|s| p.pos.dist(s.gate()) <= 1.25 && (p.pos.z - s.edge().z) * s.inland() >= 0.)
}
fn alongside(stop: Stop, tick: u64) -> Option<usize> {
    (0..3).find(|&id| call(id, tick / LEG) == stop && tick % LEG < DWELL)
}

// Street incidents suspend boarding, never the exit ramp. Check the
// public deck height, not the terrain under a timber finger.
fn closed(g: &Game, stop: Stop) -> bool {
    crate::buses::regional_closures(g).any(|(p, _)| p.y.abs() < 1.8 && p.dist(stop.gate()) < 4.)
}

fn diversion_blocked(g: &Game) -> bool {
    let a = Steps.gate();
    let b = Relief.gate();
    crate::buses::regional_closures(g).any(|(p, _)| {
        let z = p.z.clamp(a.z, PROMENADE_Z);
        p.y.abs() < 1.8
            && [
                Pos::new(a.x, 0., z),
                Pos::new(b.x, 0., z),
                Pos::new(p.x.clamp(b.x, a.x), 0., PROMENADE_Z),
            ]
            .into_iter()
            .any(|q| p.dist(q) < 4.)
    })
}

fn cause(slot: u64) -> &'static str {
    if flood(slot) {
        "flood tide"
    } else {
        "maintenance"
    }
}

// At normal walking speed allow ten simulation ticks per metre. Select a
// reachable sailing, not simply the hull nearest the quay right now.
pub(crate) fn connection(g: &Game) -> String {
    let p = crate::buses::quay_bay();
    let q = Works.gate();
    let walk = (p.x - q.x).abs() + (p.z - q.z).abs();
    let ready = g.tick + (walk * 10.).ceil() as u64 + 1;
    let first = ready / LEG + u64::from(ready % LEG >= DWELL);
    let Some((slot, id)) = (first..first + 3).find_map(|slot| {
        let id = alongside(Works, slot * LEG)?;
        vacant(g, id).map(|_| (slot, id))
    }) else {
        return "Ferries full · check quay".into();
    };
    format!(
        "Ferry {} → {} · {:.0}m east along water · closes {}s",
        id + 1,
        call(id, slot + 1).name(),
        walk,
        (slot * LEG + DWELL - g.tick).div_ceil(30)
    )
}

// Shared with the atlas: the freight fill makes the straight chord impassable.
fn ridge_path() -> [Pos; 6] {
    let q = Works.gate();
    [
        q,
        Pos::new(q.x, 0., 120.),
        Pos::new(4824., 0., 120.),
        Pos::new(4824., 0., 60.),
        Pos::new(4800., 0., 60.),
        Pos::new(4800., 0., 6.),
    ]
}
fn ridge_connection(g: &Game) -> String {
    crate::transit::east_ridge_board(g, &ridge_path())
}

// The 44m chord between the finger tips is open water. Walk both
// fingers and cross on the dry promenade, two metres behind the coping.
const PROMENADE_Z: f32 = 282.;
fn diversion_walk() -> u64 {
    let a = Steps.gate();
    let b = Relief.gate();
    (PROMENADE_Z - a.z + (a.x - b.x).abs() + PROMENADE_Z - b.z).ceil() as u64
}

// When a berth closes, compare waiting for it to reopen with walking to
// the spare pier. A sailing whose ramp shuts during the walk is unusable.
fn next_sailing(g: &Game, stop: Stop) -> String {
    let tick = g.tick;
    let slot = tick / LEG;
    let mut best = None;
    for pier in [Steps, Works, Mouth, Relief] {
        let walk = if stop == pier {
            0
        } else if matches!((stop, pier), (Steps, Relief) | (Relief, Steps)) {
            if diversion_blocked(g) {
                continue;
            }
            diversion_walk() * 10 + 1 // E on the tick after reaching the gate
        } else {
            continue;
        };
        let ready = tick + walk;
        for n in slot + 1..=slot + 24 {
            if best.is_some_and(|(time, _, _)| n * LEG >= time) {
                break;
            }
            let at = ready.max(n * LEG);
            if at >= n * LEG + DWELL {
                continue;
            }
            if let Some(id) = alongside(pier, at)
                && vacant(g, id).is_some()
            {
                if best.is_none_or(|(time, _, _)| at < time) {
                    best = Some((at, pier, id));
                }
                break;
            }
        }
    }
    let Some((at, pier, id)) = best else {
        return "No available sailing · check map".into();
    };
    let via = if pier == stop {
        String::new()
    } else {
        format!(
            " · {}m: inland, {} on promenade, down pier",
            diversion_walk(),
            if pier == Relief { "west" } else { "east" }
        )
    };
    format!(
        "{} · ferry {} → {} in {}s{via}",
        pier.name(),
        id + 1,
        call(id, at / LEG + 1).name(),
        (at - tick).div_ceil(30)
    )
}

fn onward(g: &Game) -> String {
    format!(
        "{} · {}",
        crate::buses::quay_connection(g, Works.gate()),
        ridge_connection(g)
    )
}

pub fn prompt(g: &Game, i: usize) -> Option<String> {
    let slot = g.tick / LEG;
    let elapsed = g.tick % LEG;
    if let Some(n) = ticket(g, i) {
        let id = n / SEATS;
        let dest = call(id, slot + 1);
        let next = dest.name();
        let mut text = if elapsed < DWELL {
            format!(
                "E leave · {} · closes {}s · next {next}",
                call(id, slot).name(),
                (DWELL - elapsed).div_ceil(30)
            )
        } else {
            format!(
                "Ferry {} → {next} · {}s · {}",
                id + 1,
                (LEG - elapsed).div_ceil(30),
                if elapsed >= APPROACH {
                    "approaching · E at ramp"
                } else {
                    "under way"
                }
            )
        };
        let here = call(id, slot);
        if elapsed < DWELL && closed(g, here) {
            text.push_str(" · exit only · street closure");
        } else if elapsed < DWELL && here == Works {
            text.push_str(" · ");
            text.push_str(&onward(g));
        } else if dest == Relief {
            text.push_str(&format!(" · Basin Steps closed: {}", cause(slot + 1)));
        } else if elapsed < DWELL && here == Relief {
            text.push_str(" · stay aboard for Quay 6 / East Ridge");
        } else if elapsed >= DWELL && dest == Works {
            text.push_str(" · change for Quay 6 / East Ridge");
        }
        return Some(text);
    }
    let stop = nearby(g, i)?;
    if closed(g, stop) {
        return Some(format!(
            "{} · boarding suspended · street closure",
            stop.name()
        ));
    }
    if let Some(id) = alongside(stop, g.tick) {
        let transfer = if stop == Works {
            format!(" · {}", onward(g))
        } else if call(id, slot + 1) == Relief && vacant(g, id).is_some() {
            format!(" · Basin Steps closed: {}", cause(slot + 1))
        } else {
            String::new()
        };
        if vacant(g, id).is_none() {
            return Some(format!("Full · {}{transfer}", next_sailing(g, stop)));
        }
        return Some(format!(
            "E board ferry {} → {} · closes {}s{transfer}",
            id + 1,
            call(id, slot + 1).name(),
            (DWELL - elapsed).div_ceil(30)
        ));
    }
    let next = slot + u64::from(elapsed >= DWELL);
    Some(match stop {
        Works => format!("Ramp shut · {} · {}", next_sailing(g, stop), onward(g)),
        Steps if diverted(next) => {
            format!("Closed · {} · {}", cause(next), next_sailing(g, stop))
        }
        Relief if !diverted(next) => format!("Relief only · {}", next_sailing(g, stop)),
        _ => next_sailing(g, stop),
    })
}

pub fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    let e = input.action == 'e';
    let n = if let Some(n) = ticket(g, i) {
        if e && g.tick % LEG < DWELL {
            let stop = call(n / SEATS, g.tick / LEG);
            release(g, i);
            let transfer = (stop == Works).then(|| onward(g));
            let blocked = stop == Relief && diversion_blocked(g);
            let p = &mut g.players[i];
            p.pos = stop.gate();
            p.drift = [0.; 2];
            if let Some(bus) = transfer {
                p.say(g.tick, bus);
            } else if blocked {
                p.say(g.tick, "Basin Steps closed · promenade blocked · check map");
            } else if stop == Relief {
                p.say(
                    g.tick,
                    "Basin Steps closed · inland then east along promenade",
                );
            } else {
                p.say(
                    g.tick,
                    format!("{} · promenade straight inland", stop.name()),
                );
            }
            crate::jobs::ferry_call(g, i, false, stop.gate());
            return true;
        }
        let elapsed = g.tick % LEG;
        if e || elapsed == 0 || elapsed == APPROACH {
            let slot = g.tick / LEG + u64::from(elapsed != 0);
            let stop = call(n / SEATS, slot);
            let cue = if elapsed == 0 {
                format!("{} · E leave at lit ramp", stop.name())
            } else if stop == Relief {
                format!("West Pier instead of Basin Steps · {}", cause(slot))
            } else if elapsed >= APPROACH {
                format!("Approaching {} · E when ramp opens", stop.name())
            } else {
                format!("Under way · E at {}", stop.name())
            };
            g.players[i].say(g.tick, cue);
        }
        n
    } else {
        if !e {
            return false;
        }
        let Some(stop) = nearby(g, i) else {
            return false;
        };
        let Some(id) = alongside(stop, g.tick) else {
            return false;
        };
        if closed(g, stop) {
            g.players[i].say(g.tick, "Boarding suspended · street closure");
            return true;
        }
        let Some(n) = vacant(g, id) else {
            let next = next_sailing(g, stop);
            g.players[i].say(g.tick, format!("Ferry full · {next}"));
            return true;
        };
        g.players[i].drift = [0.; 2];
        g.changes.insert(key(i), n as i32);
        g.players[i].say(g.tick, "Harbor loop · E to leave at a landing");
        crate::jobs::ferry_call(g, i, true, stop.gate());
        n
    };
    let mut p = boat(n / SEATS, g.tick);
    p.x += (n % 3) as f32 * 1.25 - 1.25;
    p.z += if n % SEATS < 3 { -0.65 } else { 0.65 };
    g.players[i].pos = p;
    true
}
