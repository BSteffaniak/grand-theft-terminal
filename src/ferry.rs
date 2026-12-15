//! Three double-ended launches, one per leg. Only passenger tickets need
//! saving: berth works, signals and hulls all follow the same host clock.
use crate::model::{Block, Game, Input, Pos};

#[cfg(feature = "client")]
pub(crate) mod planner;
#[cfg(test)]
mod tests;

pub(crate) const LEG: u64 = 40 * 30;
const DWELL: u64 = 8 * 30;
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

// At normal walking speed allow ten simulation ticks per metre. Select a
// reachable sailing, not simply the hull nearest the quay right now.
pub(crate) fn connection(g: &Game) -> String {
    let p = crate::buses::quay_bay();
    let q = Works.gate();
    let walk = (p.x - q.x).abs() + (p.z - q.z).abs();
    let ready = g.tick + (walk * 10.).ceil() as u64;
    let mut slot = ready / LEG + u64::from(ready % LEG >= DWELL);
    let mut id = alongside(Works, slot * LEG).unwrap();
    if slot == g.tick / LEG && vacant(g, id).is_none() {
        slot += 1;
        id = alongside(Works, slot * LEG).unwrap();
    }
    format!(
        "Ferry {} → {} · {:.0}m east along water · closes {}s",
        id + 1,
        call(id, slot + 1).name(),
        walk,
        (slot * LEG + DWELL - g.tick).div_ceil(30)
    )
}

// The verified step-free path rounds the viaduct's eastern fill. Use the
// next actual terminal arrival after walking, not a guessed train phase.
fn ridge_connection(tick: u64) -> String {
    use crate::transit::{LEG as RAIL, TRAIN_COUNT, ridge_event};
    let ready = tick + 2690 + 1; // walk, then interact
    // Arriving just after the train needn't cost a whole headway. Count
    // only the guaranteed seven open seconds, never a possible signal hold.
    let arrival = ready / RAIL * RAIL;
    for t in [arrival, arrival + RAIL, arrival + 2 * RAIL] {
        if ready >= t + 7 * 30 {
            continue;
        }
        if (0..TRAIN_COUNT).any(|id| {
            ridge_event(t - RAIL, id).is_some_and(|(_, _, x, end)| x == 4800. && end == t)
        }) {
            return format!(
                "East Ridge 269m via east end · train {}s",
                (t - tick).div_ceil(30)
            );
        }
    }
    "East Ridge 269m via east end · check platform".into()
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
fn next_sailing(stop: Stop, tick: u64) -> String {
    let slot = tick / LEG;
    let mut best = None;
    for pier in [Steps, Works, Mouth, Relief] {
        let walk = if stop == pier {
            0
        } else if matches!((stop, pier), (Steps, Relief) | (Relief, Steps)) {
            diversion_walk() * 10 + 1 // E on the tick after reaching the gate
        } else {
            continue;
        };
        let ready = tick + walk;
        for n in slot + 1..=slot + 8 {
            let at = ready.max(n * LEG);
            if at >= n * LEG + DWELL {
                continue;
            }
            if let Some(id) = alongside(pier, at) {
                if best.is_none_or(|(time, _, _)| at < time) {
                    best = Some((at, pier, id));
                }
                break;
            }
        }
    }
    let (at, pier, id) = best.expect("every pier served at least once per eight calls");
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
        ridge_connection(g.tick)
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
            format!("E leave · {} · next {next}", call(id, slot).name())
        } else {
            format!(
                "Ferry {} → {next} · {}s",
                id + 1,
                (LEG - elapsed).div_ceil(30)
            )
        };
        if elapsed < DWELL && call(id, slot) == Works {
            text.push_str(" · ");
            text.push_str(&onward(g));
        } else if dest == Relief {
            text.push_str(" · Basin Steps closed");
        } else if elapsed < DWELL && call(id, slot) == Relief {
            text.push_str(" · stay aboard for Quay 6 / East Ridge");
        }
        return Some(text);
    }
    let stop = nearby(g, i)?;
    if let Some(id) = alongside(stop, g.tick) {
        let transfer = if stop == Works {
            format!(" · {}", onward(g))
        } else if call(id, slot + 1) == Relief && vacant(g, id).is_some() {
            " · Basin Steps closed".into()
        } else {
            String::new()
        };
        if vacant(g, id).is_none() {
            return Some(format!("Full · {}{transfer}", next_sailing(stop, g.tick)));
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
        Works => format!(
            "Ramp shut · ferry {}s · {}",
            (LEG - elapsed).div_ceil(30),
            onward(g)
        ),
        Steps if diverted(next) => {
            let cause = if flood(next) { " · flood tide" } else { "" };
            format!("Closed{cause} · {}", next_sailing(stop, g.tick))
        }
        Relief if !diverted(next) => format!("Relief only · {}", next_sailing(stop, g.tick)),
        _ => next_sailing(stop, g.tick),
    })
}

pub fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    let e = input.action == 'e';
    let n = if let Some(n) = ticket(g, i) {
        if e && g.tick % LEG < DWELL {
            let stop = call(n / SEATS, g.tick / LEG);
            release(g, i);
            let transfer = (stop == Works).then(|| onward(g));
            let p = &mut g.players[i];
            p.pos = stop.gate();
            p.drift = [0.; 2];
            if let Some(bus) = transfer {
                p.say(g.tick, bus);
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
        if e {
            g.players[i].say(g.tick, "Under way · E when the ramp opens");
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
        let Some(n) = vacant(g, id) else {
            g.players[i].say(
                g.tick,
                format!("Ferry full · {}", next_sailing(stop, g.tick)),
            );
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

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let eye = g.players[seat].pos;
    for stop in [Steps, Works, Mouth, Relief] {
        let p = stop.edge();
        if eye.dist(p) > 360. {
            continue;
        }
        let id = alongside(stop, g.tick);
        let light = match id {
            Some(id) if vacant(g, id).is_some() => 0x60ffc2,
            Some(_) => 0xff5946,
            None if matches!(stop, Steps | Relief) => {
                let next = g.tick / LEG + u64::from(g.tick % LEG >= DWELL);
                if alongside(stop, next * LEG).is_none() {
                    0xff5946
                } else {
                    0xffbe44
                }
            }
            None => 0xffbe44,
        };
        let post = |y| Pos::new(p.x + 1.6, y, p.z + stop.inland() * 1.8);
        out.push(Block::new(post(1.35), 0.13, 2.7, 0.13, 0x233345));
        out.push(Block::new(post(2.7), 0.45, 0.55, 0.45, light));
        if id.is_some() {
            let h = deck(g.tick);
            let d = stop.ramp();
            let mut ramp = Block::new(
                Pos::new(p.x, h * 0.5, p.z - stop.inland() * d * 0.5),
                1.8,
                0.08,
                d.hypot(h),
                0xefbd65,
            );
            ramp.pitch = -stop.inland() * h.atan2(d);
            out.push(ramp);
        }
    }
    for (id, color) in COLORS.into_iter().enumerate() {
        let p = boat(id, g.tick);
        if eye.dist(p) > 600. {
            continue;
        }
        let mut part = |x, y, z, w, h, d, c| {
            out.push(Block::new(Pos::new(p.x + x, p.y + y, p.z + z), w, h, d, c))
        };
        part(0., -0.45, 0., 9., 0.8, 3.8, color);
        part(0., -0.06, 0., 9.2, 0.12, 4., 0xd4c6a4);
        for sign in [-1., 1.] {
            part(sign * 3.3, 0.9, 0., 1.55, 1.8, 2.8, 0xffefd2);
            part(sign * 3.3, 1.4, 0., 1.6, 0.7, 2.86, 0x244454);
            for side in [-1., 1.] {
                part(sign * 2.65, 0.48, side * 1.94, 3.2, 0.12, 0.1, 0xffefd2);
                part(sign * 1.1, 0.25, side * 1.94, 0.1, 0.5, 0.1, 0xffefd2);
            }
        }
        part(0., 2.3, 0., 8.8, 0.18, 3.6, color);
        part(0., 2.17, 0., 5., 0.09, 0.28, 0xffedb6);
    }
}
