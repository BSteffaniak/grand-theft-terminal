//! Coordinates are metres; positions refer to feet. The same parcel recipe is
//! evaluated once, then indexed for point contacts and bounded render queries.
use crate::model::{Block, Game, Pos};
#[cfg(all(test, feature = "client"))]
mod geography;
mod jump;
mod lifts;
pub(crate) use lifts::{clear_panel, select_floor};
type Changes = std::collections::BTreeMap<String, i32>;

mod plan;
#[cfg(test)]
pub(crate) use jump::motion;
pub(crate) use jump::motion_live;
mod style;
#[cfg(feature = "client")]
pub use style::quarter;
use style::*;
#[cfg(feature = "client")]
pub fn quarter_centers() -> impl Iterator<Item = &'static (&'static str, f32, f32)> {
    neighborhood_centers().iter().chain(style::QUARTERS.iter())
}
pub(crate) mod platform_walk;
pub(crate) mod urban;
#[cfg(feature = "client")]
pub use urban::finish;
mod view;
#[cfg(feature = "client")]
pub use plan::landmarks;
use plan::*;
mod circulation;
mod errands;
mod finishes;
mod fitout;
mod frontages;
mod grand_rooms;
mod modern;
mod monuments;
mod relocate;
mod residents;
pub(crate) use relocate::{relocate, relocate_live};
#[cfg(feature = "client")]
mod atlas;
#[cfg(feature = "client")]
pub use atlas::*;
#[cfg(test)]
mod survey;
pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    jump::escape_blocks(g.players[seat].pos, out);
    urban::civic::emit(g.players[seat].pos, out);
    view::blocks(g, seat, out);
    terrain::emit(g.players[seat].pos, g.tick, out);
    terrain::works::emit(g, seat, out);
    errands::emit(g, seat, out);
    crate::impact::emit(g, g.players[seat].pos, out);
}
#[cfg(feature = "client")]
pub(crate) use view::skyline;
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
    settlement::district_at(p).unwrap_or(DISTRICTS[zone(p.x, p.z)])
}

mod interiors;
mod terrain;
use interiors::rooms;
mod infill;
mod settlement;
use settlement::foundation;
pub use terrain::downtown;
pub use terrain::{ocean, water_level};

#[cfg(feature = "client")]
pub use terrain::curve_offset;
// Older districts follow the harbour and rail alignments; valley towns have
// their own catchments. These anchors are shared by zoning and the atlas.
pub fn neighborhood_centers() -> &'static [(&'static str, f32, f32)] {
    &[
        ("Chinatown", -260., 100.),
        ("Old Town", 200., -130.),
        ("Exchange", 410., 95.),
        ("University", 730., 320.),
        ("Docklands", -720., -130.),
        ("Garden Belt", -925., 515.),
    ]
}
pub fn neighborhood(p: Pos) -> &'static str {
    if let Some(name) = settlement::zoning(p) {
        return name;
    }
    let (x, z) = (p.x, p.z);
    if p.y > 70. && x.hypot(z) > 1500. {
        return "Hill Country";
    }
    for (&(name, u, v), (w, d, lean)) in neighborhood_centers().iter().zip([
        (205., 115., 0.33),
        (235., 128., -0.42),
        (300., 200., 0.12),
        (335., 265., 0.28),
        (470., 280., -0.52),
    ]) {
        if ((x - u - lean * (z - v)) / w).powi(2) + ((z - v) / d).powi(2) < 1. {
            return name;
        }
    }
    if (x / 1770.).hypot(z / 1170.) < 1. {
        if x.hypot(z) < 265. {
            "Exchange"
        } else {
            "Garden Belt"
        }
    } else {
        "Countryside"
    }
}
#[cfg(feature = "client")]
pub(crate) use terrain::mesh_height;
#[cfg(test)]
pub use terrain::surface;
pub(crate) use terrain::tyre_contact;
pub use terrain::{
    drive_height, height, port_routes, road_distance, road_routes, solid, wet_surface,
};

#[derive(Clone, Copy, Debug)]
struct House {
    sx: f32,
    sz: f32,
    yaw: f32,
    c: Pos,
    floors: i32,
    seed: u32,
}
fn cell(a: f32) -> i32 {
    (a / 80.).floor() as i32
}
fn houses(i: i32, j: i32, mut visit: impl FnMut(House)) {
    for &h in settlement::lots(i, j) {
        visit(h);
    }
}
// Historical addresses retained for the rail stops, tour and starting block.
fn house(i: i32, j: i32, k: i32) -> Option<House> {
    if !(-62..62).contains(&i) || !(-50..50).contains(&j) {
        return None;
    }
    let x = i as f32 * 80. + if k & 1 == 0 { 24. } else { 56. };
    let z = j as f32 * 80. + if k < 2 { 27. } else { 53. };
    if !(k == 0 && i % 6 == 0 && (j == 0 || j == -12)
        || (j == 0 && k == 0 && (-7..=8).contains(&i))
        || (-1..=0).contains(&i) && (-1..=0).contains(&j))
    {
        return None;
    }
    let d = zone(x, z);
    let mut seed = ((i + 62) * 400 + (j + 50) * 4 + k) as u32;
    seed = seed.wrapping_mul(0x9e3779b9);
    seed ^= seed >> 16;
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
        sx: 1.,
        sz: 1.,
        yaw: 0.,
        c: Pos::new(x, terrain::grade(x, z), z),
        floors,
        seed,
    })
}
#[cfg(feature = "client")]
pub fn buildings(
    x0: f32,
    z0: f32,
    x1: f32,
    z1: f32,
    mut visit: impl FnMut(Pos, i32, &'static str),
) {
    let cells = settlement::CELLS;
    for i in cell(x0).max(cells.start)..=cell(x1).min(cells.end - 1) {
        for j in cell(z0).max(cells.start)..=cell(z1).min(cells.end - 1) {
            houses(i, j, |h| {
                if (x0..=x1).contains(&h.c.x) && (z0..=z1).contains(&h.c.z) {
                    visit(h.c, h.floors, h.purpose(0));
                }
            })
        }
    }
}
#[cfg(feature = "client")]
pub fn purpose(p: Pos) -> Option<&'static str> {
    let h = nearby(p)?;
    Some(h.purpose(h.floor(p.y)))
}
#[cfg(all(test, feature = "client"))]
pub fn building_pose(p: Pos) -> Option<(Pos, f32, f32, f32)> {
    nearby(p)
        .filter(|h| h.contains(p, 0.))
        .map(|h| (h.c, h.yaw, h.sx, h.sz))
}
fn nearby(p: Pos) -> Option<House> {
    settlement::close(p.x, p.z)
        .iter()
        .copied()
        .find(|h| h.contains(p, 1.))
}
pub fn spawn() -> Pos {
    Pos::new(24., 5. * STOREY, 33.)
}
/// Absolute outdoor deck height over a building footprint, independent of Y.
pub fn roof(p: Pos) -> Option<f32> {
    nearby(p)
        .filter(|h| h.contains(p, 0.))
        .map(|h| h.y(h.floors))
}
pub fn inside(p: Pos) -> bool {
    nearby(p).is_some_and(|h| {
        h.contains(p, -0.0001)
            && h.sheltered(p)
            && p.y >= h.c.y - 0.2
            && p.y < h.y(h.floors) - 0.001
    })
}

impl House {
    fn y(self, f: i32) -> f32 {
        if !self.modern() {
            return self.c.y + f as f32 * STOREY;
        }
        if f == 0 {
            self.c.y
        } else {
            self.c.y + self.rise(0) + (f - 1) as f32 * self.rise(1)
        }
    }
    fn floor(self, y: f32) -> i32 {
        if self.modern() {
            let rel = y - self.c.y;
            if rel < self.rise(0) * 0.5 {
                return 0;
            }
            return (1 + ((rel - self.rise(0)) / self.rise(1)).round() as i32)
                .clamp(1, self.floors.max(2) - 1)
                .min(self.floors - 1);
        }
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
        if self.floors <= 1 {
            return (self.c.y, true);
        }
        let top = (self.floors - 1) as u64;
        let phase = t % (2 * top * LEG);
        let n = phase / LEG;
        let dt = phase % LEG;
        let f = n as f32 + (dt.saturating_sub(STOP)) as f32 / (LEG - STOP) as f32;
        let floor = top as f32 - (top as f32 - f).abs();
        let k = floor.floor() as i32;
        (self.y(k) + floor.fract() * self.rise(k), dt <= STOP)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect(f32, f32, f32, f32);
impl Rect {
    fn hits(self, x: f32, z: f32) -> bool {
        (x - self.0).abs() < self.2 * 0.5 + R && (z - self.1).abs() < self.3 * 0.5 + R
    }
}
const ROOF_PLANT: Rect = Rect(9., 6., 3., 2.);
const SERVICE_DOOR: Rect = Rect(9., 4.5, 2., 0.16);
fn riding(x: f32, z: f32) -> bool {
    (x - 9.).abs() < 2. && (-3.0..1.).contains(&z)
}
fn support(h: House, p: Pos, t: u64) -> Option<f32> {
    support_live(h, p, t, &Changes::new())
}
fn support_live(h: House, p: Pos, t: u64, changes: &Changes) -> Option<f32> {
    if h.modern() {
        return circulation::floor_contact(h, p, t, changes);
    }
    let (x, z) = h.local(p);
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
    if Rect(9., -1., 4., 4.).hits(x, z) {
        let (lift, docked) = lifts::cabin(h, t, changes);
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

fn street(i: i32, j: i32, emit: impl FnMut(Rect, f32, u32)) {
    street_filtered(i, j, |_| true, emit)
}

// Reject irrelevant footprints before surveying roads and nearby lots.
fn street_filtered(
    i: i32,
    j: i32,
    accept: impl Fn(Rect) -> bool,
    mut emit: impl FnMut(Rect, f32, u32),
) {
    let x = i as f32 * 80.;
    let z = j as f32 * 80.;
    if i != 0 || j != 0 {
        // Plant small groves off the former streets, leaving the axes clear
        // for curb-based contracts and pedestrian crossings. Trunks go
        // through the same emitter as street trees, including collision.
        let seed = (i as u32).wrapping_mul(0x9e3779b9) ^ (j as u32).wrapping_mul(0x7f4a7c15);
        for k in 0..if downtown(x, z) { 1 } else { 3 } {
            let bits = seed.rotate_left(10 * k);
            let u = x + 18. + (bits % 44) as f32;
            let v = z + 18. + ((bits >> 8) % 44) as f32;
            for (a, b) in [(u, v), (u + 4., v - 3.), (u - 3., v - 5.)] {
                let rect = Rect(a, b, 0.65, 0.65);
                if accept(rect)
                    && b.abs() > 22.
                    && (b + 960.).abs() > 21.
                    && (a + 480.).abs() > 20.
                    && !terrain::reserved(a, b)
                    && road_distance(a, b) > 14.
                    && (a - x - 40.).abs() > 3.
                    && settlement::close(a, b)
                        .iter()
                        .all(|h| !h.contains(Pos::new(a, 0., b), 5.))
                {
                    emit(rect, 3., 0x795840)
                }
            }
        }
        return;
    }
    for (u, v, w, d, y, c) in [
        // Low masonry seat wall in the courtyard behind First Rise.
        (24., 40., 6., 1.4, 0.85, 0xb58b69),
        (10., 24., 0.3, 0.3, 4., 0x627480),
        (10., 48., 0.7, 3., 0.65, 0xa37853),
        (70., 32., 0.65, 0.65, 3., 0x835b3c),
        (70., 57., 1., 1., 1.3, 0x44756e),
    ] {
        let rect = Rect(x + u, z + v, w, d);
        if accept(rect) && road_distance(rect.0, rect.1) > 7. {
            emit(rect, y, c)
        }
    }
}
use terrain::deck;
fn contact(p: Pos, t: u64) -> Option<f32> {
    contact_live(p, t, &Changes::new())
}
fn contact_live(p: Pos, t: u64, changes: &Changes) -> Option<f32> {
    let ground = terrain::outdoor_support(p, false)?;
    if let Some(h) = nearby(p) {
        return support_live(h, p, t, changes);
    }
    let mut hit = crate::impact::top(p, changes).is_some() || urban::civic::top(p).is_some();
    street(cell(p.x), cell(p.z), |r, _, _| hit |= r.hits(p.x, p.z));
    (!hit).then_some(ground)
}

pub fn walk(p: Pos, dx: f32, dz: f32, tick: u64) -> Pos {
    walk_live(p, dx, dz, tick, &Changes::new())
}
fn walk_live(mut p: Pos, dx: f32, dz: f32, tick: u64, changes: &Changes) -> Pos {
    // A saved ground position can predate the excavation. Airborne
    // recovery waits for actual immersion; idle walkers have no fall tick.
    if let Some(safe) = terrain::stranded(p) {
        p = safe;
    }
    // Update the support before lateral motion, even on idle ticks.
    if let Some(h) = nearby(p) {
        p = h.carry(p, tick, changes);
    }
    if let Some(y) = contact_live(p, tick, changes) {
        p.y = y;
    }
    let n = ((dx.abs().max(dz.abs()) / 0.18).ceil() as usize).clamp(1, 65536);
    for _ in 0..n {
        for (a, b) in [(dx / n as f32, 0.), (0., dz / n as f32)] {
            if a == 0. && b == 0. {
                continue;
            }
            let mut q = Pos::new(p.x + a, p.y, p.z + b);
            if let Some(y) = contact_live(q, tick, changes)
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
    Directory(&'static str),
    Lift(Pos, bool),
    Wait(bool),
    Unlock(String),
    Cross(Pos),
    Lock(String),
    Light(String),
    Counter(&'static str, i32, i32),
    Forecast,
}
fn action(g: &Game, i: usize) -> Option<Action> {
    let p = g.players[i].pos;
    if urban::furniture::newsstand(p) {
        return Some(Action::Counter("Newsstand • trail mix", 2, 8));
    }
    let h = nearby(p)?;
    let (x, z) = h.local(p);
    if h.on_roof(p) {
        return None;
    }
    if h.modern() {
        return circulation::live_action(h, p, g.tick, &g.changes);
    }
    let f = h.floor(p.y);
    if f == 0 && x.abs() < 1.25 && (-7.5..-4.).contains(&z) {
        match h.purpose(f) {
            "Family practice" | "Gorge Rescue Lodge" => {
                return Some(Action::Counter("Treatment", 18, 80));
            }
            "Canteen" | "Roadhouse" | "Cloudline Inn" | "Farm kitchen" | "Supper club" => {
                return Some(Action::Counter("Hot meal", 8, 40));
            }
            "Tea room" | "Summit cafe" | "Coffee house" | "Bakery" => {
                return Some(Action::Counter("Coffee and pastry", 4, 18));
            }
            "Farm shop" | "Greengrocer" | "Orchard store" | "Corner grocer" => {
                return Some(Action::Counter("Fresh fruit", 3, 12));
            }
            "Divide Observatory" | "Cape Signal House" | "Ranger station" | "Fire lookout"
            | "Mountain refuge" => return Some(Action::Forecast),
            _ => {}
        }
    }
    if h.service(f) {
        if (x - 9.).abs() < 0.65 && (z - 4.5).abs() < 1.4 {
            if z > 4.5 {
                return Some(Action::Cross(h.at(x, p.y, 3.6)));
            }
            let key = h.lock(f);
            return Some(if g.changes.get(&key) == Some(&1) {
                Action::Cross(h.at(x, p.y, 5.4))
            } else {
                Action::Unlock(key)
            });
        }
        if (x - 6.5).abs() < 1.4 && (z - 7.5).abs() < 1.9 {
            return Some(Action::Lock(h.lock(f)));
        }
    }
    let aboard = riding(x, z);
    if aboard || ((x - 9.).abs() < 1.5 && (-5.0..-3.).contains(&z)) {
        let (y, open) = lifts::cabin(h, g.tick, &g.changes);
        return Some(if open && (p.y - y).abs() < 0.15 {
            Action::Lift(h.at(x, p.y, if aboard { -4. } else { -1. }), aboard)
        } else {
            Action::Wait(aboard)
        });
    }
    (inside(p) && (-4.0..5.).contains(&x) && z.abs() > 2.)
        .then(|| Action::Light(h.light(h.floor(p.y), z.signum() as i32)))
}
pub fn prompt(g: &Game, i: usize) -> Option<String> {
    if let Some(task) = terrain::works::prompt(g, i).or_else(|| errands::prompt(g, i)) {
        return Some(task);
    }
    let p = g.players[i].pos;
    let a = action(g, i)?;
    if let Action::Counter(label, cost, hp) = a {
        return Some(format!("E {label} • ${cost} (+{hp} HP)"));
    }
    let h = nearby(p)?;
    let level = h.floor(p.y) + 1;
    Some(match a {
        Action::Directory(name) => match settlement::address_at(p) {
            Some((street, number)) => format!("E Directory • {name} • {number} {street}"),
            None => format!("E Directory • {name}"),
        },
        Action::Light(_) if h.modern() => format!("E Lights • F{level} • {}", h.purpose(level - 1)),
        Action::Counter(..) => unreachable!(),
        Action::Forecast => "E Read the local weather report".into(),
        Action::Lift(_, true) => lifts::panel(g, i, h, true),
        Action::Lift(..) => format!("E Board lift • F{level}"),
        Action::Wait(true) => lifts::panel(g, i, h, false),
        Action::Wait(false) => lifts::hall_prompt(g, h, p),
        Action::Unlock(_) => "E Unlock utility room".into(),
        Action::Cross(_) => "E Pass through utility door".into(),
        Action::Lock(_) => "E Lock utility room • free exit".into(),
        Action::Light(_) => format!("E Room light • F{level} • west stairs / east lift"),
    })
}
pub fn interact(g: &mut Game, i: usize) -> bool {
    if terrain::works::interact(g, i) || errands::interact(g, i) {
        return true;
    }
    let Some(a) = action(g, i) else { return false };
    if matches!(a, Action::Wait(_) | Action::Lift(_, true))
        && lifts::submit(g, i, matches!(a, Action::Wait(false)))
    {
        return true;
    }
    let p = &mut g.players[i];
    let msg = match a {
        Action::Directory(name) => {
            let h = nearby(p.pos).unwrap();
            let l = h.layout();
            let route = if let Some(r) = l.lift {
                if r.0 > 0. { "lift right" } else { "lift left" }
            } else if l.stair.is_some() {
                "stairs"
            } else {
                "ground floor"
            };
            p.say(g.tick, format!("{name} • {} floors • {route}", h.floors));
            return true;
        }
        Action::Counter(label, cost, hp) => {
            if p.hp >= 100 {
                "Already at full health"
            } else if p.cash < cost {
                "Not enough cash"
            } else {
                p.cash -= cost;
                p.hp = (p.hp + hp).min(100);
                label
            }
        }
        Action::Forecast => {
            let state = |t| {
                if crate::env::rain_at(t, p.pos.x, p.pos.z) {
                    "rain"
                } else {
                    "clear"
                }
            };
            let later = g.tick + 450 * 15;
            let report = format!(
                "Local: {} • {}: {}",
                state(g.tick),
                crate::env::clock(later),
                state(later)
            );
            p.say(g.tick, report);
            return true;
        }
        Action::Lift(pos, exit) => {
            p.pos = pos;
            if exit {
                "Lift landing"
            } else {
                "Lift • L floor • E at stop to exit"
            }
        }
        Action::Wait(_) => "Wait for the lift doors",
        Action::Unlock(key) => {
            g.changes.insert(key, 1);
            "Unlocked • E to enter"
        }
        Action::Cross(pos) => {
            p.pos = pos;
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

// Check each use, circulation level and service variant using the same probes
// as walk, rather than marching identical corridors in every city block.
fn verify_plan(h: House, f: i32) -> bool {
    let y = h.y(f);
    let clear = |x: f32, z: f32| support(h, h.at(x, y, z), 0) == Some(y);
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
    if sites().len() != 6 {
        return Err(format!("missing commissions: {} of 6", sites().len()));
    }
    for i in settlement::CELLS {
        for j in settlement::CELLS {
            let mut good = true;
            houses(i, j, |h| {
                let Pos { x, y, z } = h.c;
                if h.modern() {
                    let l = h.layout();
                    let door = h.point(l.entry, y, -h.d() * 0.5);
                    good &= h.floors >= 1
                        && support(h, door, 0) == Some(y)
                        && (height(door.x, door.z) - y).abs() < 0.01;
                    for f in 0..h.floors {
                        good &= h.floor(h.y(f)) == f && h.rise(f) > 2.5;
                        if let Some(r) = l.stair {
                            let q = h.point(r.0, h.y(f) + h.rise(f) * 0.5, r.1);
                            good &= support(h, q, 0).is_some_and(|s| (s - q.y).abs() < 0.01);
                        }
                        if let Some(r) = l.lift {
                            let q = h.point(r.0, h.y(f), r.1);
                            good &= support(h, q, f as u64 * LEG) == Some(q.y);
                        }
                    }
                    return;
                }
                good &= z.abs() >= 25.
                    && h.floors >= 2
                    && height(h.at(-12., y, -9.).x, h.at(-12., y, -9.).z) == y
                    && height(h.at(12., y, 9.).x, h.at(12., y, 9.).z) == y
                    && height(h.at(0., y, -10.).x, h.at(0., y, -10.).z) == y
                    && support(h, h.at(0., y, -9.), 0) == Some(y);
                good &= roof(h.c) == Some(h.y(h.floors)) && !inside(Pos::new(x, h.y(h.floors), z));
                for f in 0..h.floors {
                    let plan = (h.purpose(f), f == 0, h.service(f));
                    if checked.insert(plan) {
                        good &= verify_plan(h, f);
                    }
                    let landing = h.at(-10., h.y(f + 1), 6.);
                    good &= support(h, landing, 0) == Some(h.y(f + 1))
                        && support(h, h.at(-10., h.y(f) + STOREY / 2., 0.), 0)
                            .is_some_and(|y| (y - h.y(f) - STOREY / 2.).abs() < 0.001)
                        && support(h, h.at(9., h.y(f), -3.), f as u64 * LEG) == Some(h.y(f));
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
