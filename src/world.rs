//! Coordinates are metres; positions refer to feet. The same parcel recipe is
//! evaluated for point contacts and for bounded render queries (no resident map).
use crate::model::{Block, Game, Pos};
mod view;
pub use view::blocks;
#[cfg(test)]
mod tests;

const STOREY: f32 = 3.6;
const STOP: u64 = 85;
const LEG: u64 = 130;
const R: f32 = 0.32;
const DISTRICTS: [&str; 10] = [
    "West Yards",
    "Tideworks",
    "Salt Exchange",
    "Switchback",
    "High Lantern",
    "Reservoir",
    "Breakwater",
    "Old Cut",
    "Glass Mile",
    "South Circuit",
];
fn zone(x: f32, z: f32) -> usize {
    if z < -800. {
        return if x < -1500. {
            6
        } else if x < 0. {
            7
        } else if x < 1800. {
            8
        } else {
            9
        };
    }
    if x < -2400. {
        0
    } else if x < -800. {
        1
    } else if x < -240. {
        2
    } else if x < 240. {
        3
    } else if x < 1200. {
        4
    } else {
        5
    }
}
pub fn district(p: Pos) -> &'static str {
    DISTRICTS[zone(p.x, p.z)]
}

// Terrace breaks fall within the street easement. Linear ramps meet
// identical level pads on both sides, including the entire railway strip.
pub fn height(x: f32, z: f32) -> f32 {
    fn terrace(a: f32) -> f32 {
        let n = (a / 80.).round();
        (n + ((a - n * 80.) / 20. + 0.5).clamp(0., 1.) - 1.).max(0.)
    }
    if z.abs() <= 70. {
        return 0.;
    }
    let t = terrace(z.abs());
    let ridge = (terrace(x.abs()) * 0.11).sin() * 12.;
    (t * 0.105).sin() * 23. + ridge * (t / 8.).min(1.)
}

#[derive(Clone, Copy, Debug)]
struct House {
    c: Pos,
    floors: i32,
    seed: u32,
}
fn cell(a: f32) -> i32 {
    (a / 80.).floor() as i32
}
fn houses(i: i32, j: i32, mut visit: impl FnMut(House)) {
    if !(-62..62).contains(&i) || !(-50..50).contains(&j) {
        return;
    }
    for k in 0..4 {
        let x = i as f32 * 80. + if k & 1 == 0 { 24. } else { 56. };
        let z = j as f32 * 80. + if k < 2 { 27. } else { 53. };
        let d = zone(x, z);
        let mut seed = ((i + 62) * 400 + (j + 50) * 4 + k) as u32;
        seed = seed.wrapping_mul(0x9e3779b9);
        seed ^= seed >> 16;
        if k != 0 && (seed % 6 == 0 || ((d == 5 || d == 6) && seed % 3 != 0)) {
            continue;
        }
        let floors = if (i, j, k) == (0, 0, 0) {
            6
        } else {
            match d {
                4 | 8 => 7 + (seed % 9) as i32,
                3 => 4 + (seed % 5) as i32,
                0 | 1 | 5 | 6 => 2 + (seed % 3) as i32,
                _ => 3 + (seed % 5) as i32,
            }
        };
        visit(House {
            c: Pos::new(x, height(x, z), z),
            floors,
            seed,
        });
    }
}
fn nearby(p: Pos) -> Option<House> {
    let mut found = None;
    houses(cell(p.x), cell(p.z), |h| {
        if (p.x - h.c.x).abs() < 13. && (p.z - h.c.z).abs() < 10. {
            found = Some(h)
        }
    });
    found
}
pub fn spawn() -> Pos {
    Pos::new(24., 5. * STOREY, 33.)
}
pub fn inside(p: Pos) -> bool {
    nearby(p).is_some_and(|h| {
        (p.x - h.c.x).abs() < 12.
            && (p.z - h.c.z).abs() < 9.
            && p.y >= h.c.y - 0.2
            && p.y < h.y(h.floors) - 0.001
    })
}

impl House {
    fn y(self, f: i32) -> f32 {
        self.c.y + f as f32 * STOREY
    }
    fn floor(self, y: f32) -> i32 {
        (((y - self.c.y) / STOREY).round() as i32).clamp(0, self.floors - 1)
    }
    fn light(self, f: i32, side: i32) -> String {
        format!("light/{}/{}/{f}/{side}", self.c.x, self.c.z)
    }
    // Shuttle service, dwelling on every floor in both directions. There
    // is no mutable clock or client-side prediction needed for remote cabins.
    fn cabin(self, t: u64) -> (f32, bool) {
        let top = (self.floors - 1) as u64;
        let phase = t % (2 * top * LEG);
        let n = phase / LEG;
        let dt = phase % LEG;
        let f = n as f32 + (dt.saturating_sub(STOP)) as f32 / (LEG - STOP) as f32;
        (
            self.c.y + (top as f32 - (top as f32 - f).abs()) * STOREY,
            dt <= STOP,
        )
    }
}

#[derive(Clone, Copy)]
struct Rect(f32, f32, f32, f32);
impl Rect {
    fn hits(self, x: f32, z: f32) -> bool {
        (x - self.0).abs() < self.2 * 0.5 + R && (z - self.1).abs() < self.3 * 0.5 + R
    }
}
// Solid partitions and furnishings shared by rendering and contact tests.
fn rooms(h: House, f: i32, mut emit: impl FnMut(Rect, f32, u32)) {
    for s in [-1., 1.] {
        emit(Rect(-2.65, s * 2., 2.7, 0.16), STOREY, 0xb6afa0);
        emit(Rect(3.15, s * 2., 3.7, 0.16), STOREY, 0xb6afa0);
        emit(Rect(-4., s * 5.5, 0.16, 7.), STOREY, 0x908b89);
        emit(Rect(5., s * 5.5, 0.16, 7.), STOREY, 0x908b89);
        let kind = h
            .seed
            .wrapping_add(f as u32)
            .wrapping_add(u32::from(s > 0.))
            % 3;
        let (w, y, color) = if f == 0 {
            (2.8, 1., 0xb87540)
        } else {
            match kind {
                0 => (2.2, 0.6, 0x538691),
                1 => (1.8, 0.85, 0x976249),
                _ => (2.4, 0.75, 0xa56460),
            }
        };
        emit(Rect(3., s * 6.5, w, 1.6), y, color);
        emit(Rect(-3., s * 4., 1., 1.8), 1.6, 0x665246);
    }
}
fn riding(x: f32, z: f32) -> bool {
    (x - 9.).abs() < 2. && (-3.0..1.).contains(&z)
}
fn support(h: House, p: Pos, t: u64) -> Option<f32> {
    let x = p.x - h.c.x;
    let z = p.z - h.c.z;
    let f = h.floor(p.y);
    let y = h.y(f);
    if x.abs() > 12. + R + 0.1 || z.abs() > 9. + R + 0.1 {
        return Some(h.c.y);
    }
    if x.abs() > 12. - R - 0.1 || z.abs() > 9. - R - 0.1 {
        return (f == 0 && z < 0. && x.abs() < 1.5 - R).then_some(h.c.y);
    }
    // Stair flights run +Z; adjacent landings connect via the west aisle.
    if z.abs() < 5. && x < -8. + R + 0.1 {
        if x > -8. - R - 0.1 {
            return None;
        }
        let rise = (z + 5.) * STOREY / 10.;
        let start = ((p.y - h.c.y - rise) / STOREY).round() as i32;
        return (0..h.floors - 1)
            .contains(&start)
            .then(|| h.y(start) + rise);
    }
    let (lift, docked) = h.cabin(t);
    if Rect(9., -1., 4., 4.).hits(x, z) {
        if (x - 9.).abs() > 1.6 || z > 0.6 {
            return None;
        }
        if z < -2.6 && (!docked || (lift - y).abs() > 0.1) {
            return None;
        }
        return Some(lift);
    }
    let mut blocked = false;
    rooms(h, f, |rect, _, _| blocked |= rect.hits(x, z));
    (!blocked).then_some(y)
}

fn street(i: i32, j: i32, mut emit: impl FnMut(Rect, f32, u32)) {
    let x = i as f32 * 80.;
    let z = j as f32 * 80.;
    for (u, v, w, d, y, c) in [
        (10., 24., 0.3, 0.3, 4., 0x627480),
        (10., 48., 0.7, 3., 0.65, 0xa37853),
        (70., 32., 0.65, 0.65, 3., 0x835b3c),
        (70., 57., 1., 1., 1.3, 0x44756e),
    ] {
        emit(Rect(x + u, z + v, w, d), y, c)
    }
}
fn deck(x: f32) -> f32 {
    height(0., 120.) + 5. * ((30. - x.abs()) / 20.).clamp(0., 1.)
}
fn contact(p: Pos, t: u64) -> Option<f32> {
    let ground = height(p.x, p.z);
    if p.x.abs() <= 30. && (p.z - 120.).abs() < 2.5 + R {
        let y = deck(p.x);
        if (p.y - y).abs() < 0.35 {
            return ((p.z - 120.).abs() < 2.5 - R).then_some(y);
        }
        if p.x.abs() > 10. {
            return None;
        }
    }
    if let Some(h) = nearby(p) {
        return support(h, p, t);
    }
    let mut hit = false;
    street(cell(p.x), cell(p.z), |r, _, _| hit |= r.hits(p.x, p.z));
    (!hit).then_some(ground)
}

pub fn walk(mut p: Pos, dx: f32, dz: f32, tick: u64) -> Pos {
    // Update the support before lateral motion, even on idle ticks.
    if let Some(h) = nearby(p)
        && (p.x - h.c.x - 9.).abs() < 1.61
        && (p.z - h.c.z + 3.).abs() < 0.41
        && !h.cabin(tick).1
    {
        p.z = h.c.z + if p.z < h.c.z - 3. { -3.5 } else { -2.5 };
    }
    if let Some(h) = nearby(p)
        && riding(p.x - h.c.x, p.z - h.c.z)
    {
        p.y = h.cabin(tick).0
    } else if let Some(y) = contact(p, tick) {
        p.y = y
    }
    let n = ((dx.abs().max(dz.abs()) / 0.18).ceil() as usize).clamp(1, 65536);
    for _ in 0..n {
        for (a, b) in [(dx / n as f32, 0.), (0., dz / n as f32)] {
            if a == 0. && b == 0. {
                continue;
            }
            let mut q = Pos::new(
                (p.x + a).clamp(-5000., 5000.),
                p.y,
                (p.z + b).clamp(-4000., 4000.),
            );
            if let Some(y) = contact(q, tick)
                && (y - p.y).abs() < 0.3
            {
                q.y = y;
                p = q
            }
        }
    }
    p
}

enum Action {
    Lift(f32),
    Wait,
    Light(String),
}
fn action(g: &Game, i: usize) -> Option<Action> {
    let p = g.players[i].pos;
    let h = nearby(p)?;
    let x = p.x - h.c.x;
    let z = p.z - h.c.z;
    let (y, open) = h.cabin(g.tick);
    let aboard = riding(x, z);
    if aboard || ((x - 9.).abs() < 1.5 && (-5.0..-3.).contains(&z)) {
        return Some(if open && (p.y - y).abs() < 0.15 {
            Action::Lift(if aboard { h.c.z - 4. } else { h.c.z - 1. })
        } else {
            Action::Wait
        });
    }
    (inside(p) && (-4.0..5.).contains(&x) && z.abs() > 2.)
        .then(|| Action::Light(h.light(h.floor(p.y), z.signum() as i32)))
}
pub fn prompt(g: &Game, i: usize) -> Option<String> {
    let p = g.players[i].pos;
    let h = nearby(p)?;
    let level = h.floor(p.y) + 1;
    Some(match action(g, i)? {
        Action::Lift(z) if z < p.z => format!("E Exit lift • F{level}"),
        Action::Lift(_) => format!("E Board lift • F{level}"),
        Action::Wait => {
            let (y, _) = h.cabin(g.tick);
            format!("Lift F{} of {} • wait for doors", h.floor(y) + 1, h.floors)
        }
        Action::Light(_) => format!("E Room light • F{level} • west stairs / east lift"),
    })
}
pub fn interact(g: &mut Game, i: usize) -> bool {
    let Some(a) = action(g, i) else { return false };
    let p = &mut g.players[i];
    let msg = match a {
        Action::Lift(z) => {
            let exit = z < p.pos.z;
            p.pos.z = z;
            if exit {
                "Lift landing"
            } else {
                "Lift • E at a stop to leave"
            }
        }
        Action::Wait => "Wait for the lift doors",
        Action::Light(key) => {
            let v = g.changes.entry(key).or_default();
            *v ^= 1;
            if *v == 1 { "Lights on" } else { "Lights off" }
        }
    };
    p.say(g.tick, msg);
    true
}

pub fn validate() -> Result<(), String> {
    if !inside(spawn()) {
        return Err("missing apartment".into());
    }
    for i in -62..62 {
        for j in -50..50 {
            let mut good = true;
            houses(i, j, |h| {
                let Pos { x, y, z } = h.c;
                good &= z.abs() >= 25.
                    && h.floors >= 2
                    && height(x - 12., z - 9.) == y
                    && height(x + 12., z + 9.) == y;
                for f in 0..h.floors {
                    good &= support(h, Pos::new(x, h.y(f), z), 0) == Some(h.y(f))
                        && (h.cabin(f as u64 * LEG).0 - h.y(f)).abs() < 0.001;
                }
            });
            if !good {
                return Err(format!("bad parcel {i},{j}"));
            }
        }
    }
    Ok(())
}
