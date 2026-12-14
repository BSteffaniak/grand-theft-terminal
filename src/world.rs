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

mod terrain;
#[cfg(feature = "client")]
pub use terrain::{curve_offset, lantern_route};
pub(crate) fn grid_junction(x: f32, z: f32) -> bool {
    !terrain::park(x, z)
}
pub use terrain::{drive_height, height, road_distance, road_routes, solid, surface};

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
    for k in 0..4 {
        if let Some(h) = house(i, j, k) {
            visit(h);
        }
    }
}
fn house(i: i32, j: i32, k: i32) -> Option<House> {
    if !(-62..62).contains(&i) || !(-50..50).contains(&j) {
        return None;
    }
    let x = i as f32 * 80. + if k & 1 == 0 { 24. } else { 56. };
    let z = j as f32 * 80. + if k < 2 { 27. } else { 53. };
    let d = zone(x, z);
    let mut seed = ((i + 62) * 400 + (j + 50) * 4 + k) as u32;
    seed = seed.wrapping_mul(0x9e3779b9);
    seed ^= seed >> 16;
    if k != 0 && (seed.is_multiple_of(6) || ((d == 5 || d == 6) && !seed.is_multiple_of(3))) {
        return None;
    }
    // Reserve the full foundation blend plus the road and shoulders.
    if terrain::park(x, z) || terrain::curve_distance(x, z) < 30. {
        return None;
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
    Some(House {
        c: Pos::new(x, terrain::grade(x, z), z),
        floors,
        seed,
    })
}
fn nearby(p: Pos) -> Option<House> {
    let (i, j) = (cell(p.x), cell(p.z));
    let (x, z) = (p.x - i as f32 * 80., p.z - j as f32 * 80.);
    if !(11.0..69.).contains(&x) || !(17.0..63.).contains(&z) {
        return None;
    }
    let k = i32::from(x >= 40.) + 2 * i32::from(z >= 40.);
    house(i, j, k).filter(|h| (p.x - h.c.x).abs() < 13. && (p.z - h.c.z).abs() < 10.)
}
pub fn spawn() -> Pos {
    Pos::new(24., 5. * STOREY, 33.)
}
/// Absolute outdoor deck height over a building footprint, independent of Y.
pub fn roof(p: Pos) -> Option<f32> {
    nearby(p)
        .filter(|h| (p.x - h.c.x).abs() <= 12. && (p.z - h.c.z).abs() <= 9.)
        .map(|h| h.y(h.floors))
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
    fn on_roof(self, p: Pos) -> bool {
        p.y >= self.y(self.floors) - 0.001
    }
    fn lock(self, f: i32) -> String {
        format!("service/{}/{}/{f}", self.c.x, self.c.z)
    }
    fn service(self, f: i32) -> bool {
        (self.seed ^ f as u32).is_multiple_of(3)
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
    if h.service(f) {
        // The east utility room uses a self-closing door. The two jambs
        // and the closed leaf together occupy the full width during walk.
        emit(Rect(6.5, 4.5, 3., 0.16), STOREY, 0x72848a);
        emit(Rect(11., 4.5, 2., 0.16), STOREY, 0x72848a);
        emit(Rect(6.5, 7.5, 1.8, 1.), 1.35, 0x698a8b);
    }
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
        if kind == 1 && f > 0 {
            // Sleeping alcove with a partial divider; leave the door axis clear.
            emit(Rect(-2.7, s * 6., 2.6, 0.16), 2.4, 0x738e95);
        } else if kind == 2 && f > 0 {
            emit(Rect(3.7, s * 3.5, 2.1, 0.75), 1.1, 0x536a76);
        }
        emit(Rect(3., s * 6.5, w, 1.6), y, color);
        emit(Rect(-3., s * 4., 1., 1.8), 1.6, 0x665246);
    }
}
const ROOF_PLANT: Rect = Rect(9., 6., 3., 2.);
const SERVICE_DOOR: Rect = Rect(9., 4.5, 2., 0.16);
fn riding(x: f32, z: f32) -> bool {
    (x - 9.).abs() < 2. && (-3.0..1.).contains(&z)
}
fn support(h: House, p: Pos, t: u64) -> Option<f32> {
    let x = p.x - h.c.x;
    let z = p.z - h.c.z;
    let f = h.floor(p.y);
    let y = h.y(f);
    if x.abs() > 12. + R + 0.1 || z.abs() > 9. + R + 0.1 {
        return Some(height(p.x, p.z));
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
        return (0..h.floors).contains(&start).then(|| h.y(start) + rise);
    }
    // Accept the last substep from the stairs onto the roof.
    if p.y > h.y(h.floors) - 0.3 {
        if x < -8. + R && (z + 5.).abs() < R {
            return None;
        }
        return (!ROOF_PLANT.hits(x, z)).then(|| h.y(h.floors));
    }
    if h.service(f) && SERVICE_DOOR.hits(x, z) {
        return None;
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
    if terrain::park(x + 40., z + 40.) {
        // Plant small groves off the former streets, leaving the axes clear
        // for curb-based contracts and pedestrian crossings. Trunks go
        // through the same emitter as street trees, including collision.
        let seed = (i as u32).wrapping_mul(0x9e3779b9) ^ (j as u32).wrapping_mul(0x7f4a7c15);
        for k in 0..3 {
            let bits = seed.rotate_left(10 * k);
            let u = x + 18. + (bits % 44) as f32;
            let v = z + 18. + ((bits >> 8) % 44) as f32;
            for (a, b) in [(u, v), (u + 4., v - 3.), (u - 3., v - 5.)] {
                if terrain::curve_distance(a, b) > 14. && (a - x - 40.).abs() > 3. {
                    emit(Rect(a, b, 0.65, 0.65), 3., 0x795840)
                }
            }
        }
        return;
    }
    for (u, v, w, d, y, c) in [
        (10., 24., 0.3, 0.3, 4., 0x627480),
        (10., 48., 0.7, 3., 0.65, 0xa37853),
        (70., 32., 0.65, 0.65, 3., 0x835b3c),
        (70., 57., 1., 1., 1.3, 0x44756e),
    ] {
        if terrain::curve_distance(x + u, z + v) > 10. {
            emit(Rect(x + u, z + v, w, d), y, c)
        }
    }
}
fn deck(x: f32) -> f32 {
    // Two-metre vertical curves at each end of a short legacy ramp.
    let d = (30. - x.abs()).clamp(0., 20.);
    let rise = if d < 2. {
        d * d / 4.
    } else if d > 18. {
        18. - (20. - d).powi(2) / 4.
    } else {
        d - 1.
    };
    height(0., 120.) + 5. * rise / 18.
}
fn contact(p: Pos, t: u64) -> Option<f32> {
    if crate::transit::trench(p.x, p.z) {
        return None;
    }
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
        && !h.on_roof(p)
        && (p.x - h.c.x - 9.).abs() < 1.61
        && (p.z - h.c.z + 3.).abs() < 0.41
        && !h.cabin(tick).1
    {
        p.z = h.c.z + if p.z < h.c.z - 3. { -3.5 } else { -2.5 };
    }
    if let Some(h) = nearby(p)
        && !h.on_roof(p)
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
    Unlock(String),
    Cross(f32),
    Lock(String),
    Light(String),
}
fn action(g: &Game, i: usize) -> Option<Action> {
    let p = g.players[i].pos;
    let h = nearby(p)?;
    let x = p.x - h.c.x;
    let z = p.z - h.c.z;
    if h.on_roof(p) {
        return None;
    }
    let f = h.floor(p.y);
    if h.service(f) {
        if (x - 9.).abs() < 0.65 && (z - 4.5).abs() < 1.4 {
            if z > 4.5 {
                return Some(Action::Cross(h.c.z + 3.6));
            }
            let key = h.lock(f);
            return Some(if g.changes.get(&key) == Some(&1) {
                Action::Cross(h.c.z + 5.4)
            } else {
                Action::Unlock(key)
            });
        }
        if (x - 6.5).abs() < 1.4 && (z - 7.5).abs() < 1.9 {
            return Some(Action::Lock(h.lock(f)));
        }
    }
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
        Action::Unlock(_) => "E Unlock utility room".into(),
        Action::Cross(_) => "E Pass through utility door".into(),
        Action::Lock(_) => "E Lock utility room • free exit".into(),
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
        Action::Unlock(key) => {
            g.changes.insert(key, 1);
            "Unlocked • E to enter"
        }
        Action::Cross(z) => {
            p.pos.z = z;
            "Utility door closed"
        }
        Action::Lock(key) => {
            g.changes.remove(&key);
            "Locked • exit always available"
        }
        Action::Light(key) => {
            let v = g.changes.entry(key).or_default();
            *v ^= 1;
            if *v == 1 { "Lights on" } else { "Lights off" }
        }
    };
    p.say(g.tick, msg);
    true
}

// The floor plan depends on the two furnishing choices, ground level and
// service partition. Check each distinct variant once using the same probes
// as walk, rather than marching identical corridors in every city block.
fn verify_plan(h: House, f: i32) -> bool {
    let y = h.y(f);
    let clear = |x: f32, z: f32| support(h, Pos::new(h.c.x + x, y, h.c.z + z), 0) == Some(y);
    let line = |x: f32, z: f32, u: f32, v: f32| {
        let n = (((x - u).abs() + (z - v).abs()) * 8.).ceil() as i32;
        (0..=n).all(|k| {
            let t = k as f32 / n as f32;
            clear(x + (u - x) * t, z + (v - z) * t)
        })
    };
    // Both rooms, corridor, stair landings and the path round the shaft.
    line(0., if f == 0 { -9.6 } else { -8. }, 0., 8.)
        && line(-6., 0., 6., 0.)
        && line(-6., -6., -6., 6.)
        && line(-10., -6., -6., -6.)
        && line(-10., 6., -6., 6.)
        && line(6., -4., 6., 3.6)
        && line(6., -4., 9., -4.)
        && line(6., 3.6, 9., 3.6)
        && (!h.service(f) || (!clear(9., 4.5) && line(9., 5.4, 9., 7.) && line(9., 6., 6.5, 6.)))
        && !clear(3., 2.)
        && !clear(3., 6.5)
        && !clear(3., -9.)
        && (f == 0 || !clear(0., -9.))
}

pub fn validate() -> Result<(), String> {
    let mut checked = std::collections::BTreeSet::new();
    if !inside(spawn()) {
        return Err("missing apartment".into());
    }
    // Sample a 1 m longitudinal chord every 8 m on both axes of the
    // retained street network. This excludes the separate upper bridge.
    for (name, points) in road_routes() {
        if points.len() < 2 || points.windows(2).any(|p| p[0].dist(p[1]) > 5.) {
            return Err(format!("disconnected map route: {name}"));
        }
    }
    terrain::verify_drive()?;
    for i in -62..=62 {
        for j in -50..=50 {
            let x = i as f32 * 80.;
            let z = j as f32 * 80.;
            for k in 0..10 {
                let d = k as f32 * 8.;
                let along_x = (height(x + d + 0.5, z) - height(x + d - 0.5, z)).abs();
                let along_z = (height(x, z + d + 0.5) - height(x, z + d - 0.5)).abs();
                if along_x.max(along_z) > 0.10 {
                    return Err(format!(
                        "excess street grade at {x},{z} +{d}: {along_x:.4}/{along_z:.4}"
                    ));
                }
            }
        }
    }
    for i in -62..62 {
        for j in -50..50 {
            let mut good = true;
            houses(i, j, |h| {
                let Pos { x, y, z } = h.c;
                good &= z.abs() >= 25.
                    && h.floors >= 2
                    && height(x - 12., z - 9.) == y
                    && height(x + 12., z + 9.) == y
                    && height(x, z - 10.) == y
                    && support(h, Pos::new(x, y, z - 9.), 0) == Some(y);
                good &= roof(h.c) == Some(h.y(h.floors)) && !inside(Pos::new(x, h.y(h.floors), z));
                for f in 0..h.floors {
                    let kind = h.seed.wrapping_add(f as u32);
                    let plan = (f == 0, h.service(f), kind % 3, kind.wrapping_add(1) % 3);
                    if checked.insert(plan) {
                        good &= verify_plan(h, f);
                    }
                    let landing = Pos::new(x - 10., h.y(f + 1), z + 6.);
                    good &= support(h, landing, 0) == Some(h.y(f + 1))
                        && support(h, Pos::new(x - 10., h.y(f) + STOREY / 2., z), 0)
                            == Some(h.y(f) + STOREY / 2.)
                        && support(h, Pos::new(x + 9., h.y(f), z - 3.), f as u64 * LEG)
                            == Some(h.y(f));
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
