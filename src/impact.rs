//! Authority-only street impacts. Call collide on committed drive substeps, never
//! on prediction paths. Keep world::solid for structures; rigid adds fixed props.
use crate::model::{Block, Car, Game, Pos};
use crate::world::{
    self,
    urban::furniture::{self, Fixture},
};
use std::collections::BTreeMap;

mod debris;
#[cfg(test)]
mod tests;

pub(crate) use debris::wreckage;
pub(crate) use furniture::{emit_live as emit, rigid, top_live as top};
type Changes = BTreeMap<String, i32>;
const PREFIX: &str = "service/impact/";
const SLIDE: u16 = 18;
const REPAIR: u16 = 30 * 180;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Material {
    Bin,
    Pot,
    Sign,
    Glass,
    Fence,
    Wood,
    Metal,
}
impl Material {
    // Effective mass includes the work of breaking fasteners.
    fn mass(self) -> f32 {
        match self {
            Self::Bin => 18.,
            Self::Pot => 32.,
            Self::Sign => 24.,
            Self::Glass => 14.,
            Self::Fence => 65.,
            Self::Wood => 82.,
            Self::Metal => 125.,
        }
    }
}

// Survey coordinates, not iteration order: changing another neighbourhood
// must not move damage. Public service keys travel in saves and snapshots.
fn key(f: &Fixture) -> String {
    format!(
        "{PREFIX}{}/{}",
        (f.foot.x * 100.).round() as i32,
        (f.foot.z * 100.).round() as i32
    )
}

// One record per site: low 16 bits of the strike clock, signed centimetres
// of throw. The repair sweep runs every second, well before clock rollover.
struct Strike {
    tick: u16,
    x: i8,
    z: i8,
}
impl Strike {
    fn pack(&self) -> i32 {
        let [a, b] = self.tick.to_le_bytes();
        i32::from_le_bytes([a, b, self.x as u8, self.z as u8])
    }
    fn read(value: i32) -> Self {
        let [a, b, x, z] = value.to_le_bytes();
        Self {
            tick: u16::from_le_bytes([a, b]),
            x: x as i8,
            z: z as i8,
        }
    }
    fn age(&self, tick: u64) -> u16 {
        (tick as u16).wrapping_sub(self.tick)
    }
    fn position(&self, foot: Pos, tick: u64) -> Pos {
        let t = self.age(tick).min(SLIDE) as f32 / SLIDE as f32;
        let travel = t * (2. - t) * 0.01;
        let x = foot.x + travel * self.x as f32;
        let z = foot.z + travel * self.z as f32;
        Pos::new(x, world::height(x, z), z)
    }
}

pub(crate) fn damaged(changes: &Changes, f: &Fixture) -> bool {
    !changes.is_empty() && f.material().is_some() && changes.contains_key(&key(f))
}

// Four separating axes, not bumper points that can straddle a signpost.
fn overlaps(car: &Car, length: f32, f: &Fixture) -> bool {
    let (w, h, d) = f.size();
    let dy = car.pos.y - f.foot.y;
    if dy + 1.45 < 0. || dy + 0.1 > h {
        return false;
    }
    let delta = Pos::new(f.foot.x - car.pos.x, 0., f.foot.z - car.pos.z);
    let a = delta.unrotated(car.yaw, 0., 0.);
    let b = delta.unrotated(f.yaw, 0., 0.);
    let (s, c) = (car.yaw - f.yaw).sin_cos();
    let (s, c) = (s.abs(), c.abs());
    a.x.abs() <= 0.94 + (w * c + d * s) * 0.5
        && a.z.abs() <= length + (w * s + d * c) * 0.5
        && b.x.abs() <= w * 0.5 + 0.94 * c + length * s
        && b.z.abs() <= d * 0.5 + 0.94 * s + length * c
}

/// `length` is Spec.length (half length), mass in kg. Invalidate the remaining
/// predicted path on true. Wrecks lie below the walking step and yield no
/// repeated impulse while the same vehicle is crossing the original footprint.
pub(crate) fn collide(
    changes: &mut Changes,
    tick: u64,
    car: &mut Car,
    length: f32,
    mass: f32,
) -> bool {
    let mut hit = false;
    for f in furniture::local(car.pos, length + 2.) {
        let Some(material) = f.material() else {
            continue;
        };
        if !overlaps(car, length, f) {
            continue;
        }
        let id = key(f);
        if changes.contains_key(&id) {
            continue;
        }
        let arm =
            Pos::new(f.foot.x - car.pos.x, 0., f.foot.z - car.pos.z).unrotated(car.yaw, 0., 0.);
        let vx = car.lateral + car.yaw_rate * arm.z;
        let vz = car.speed - car.yaw_rate * arm.x;
        let speed = vx.hypot(vz);
        if speed < 0.05 || vx * arm.x + vz * arm.z <= 0. {
            continue;
        }
        let dir = Pos::new(vx / speed, 0., vz / speed).rotated(car.yaw, 0., 0.);
        let lever = (arm.z * vx - arm.x * vz) / speed;
        let inertia = mass * (length * length + 0.94 * 0.94) / 3.;
        let impulse = speed / (1. / mass + 1. / material.mass() + lever * lever / inertia);
        car.lateral -= impulse * vx / (mass * speed);
        car.speed -= impulse * vz / (mass * speed);
        car.yaw_rate -= impulse * lever / inertia;
        // Stop the slide before a wall, reserved lane or grade discontinuity.
        let reach = (impulse / material.mass() * 0.26).clamp(0.1, 1.2);
        let mut strike = Strike {
            tick: tick as u16,
            x: 0,
            z: 0,
        };
        for step in 1..=12 {
            let cm = reach * step as f32 * (100. / 12.);
            let x = (dir.x * cm).round() as i8;
            let z = (dir.z * cm).round() as i8;
            let p = Pos::new(
                f.foot.x + x as f32 * 0.01,
                f.foot.y,
                f.foot.z + z as f32 * 0.01,
            );
            if !furniture::slide_clear(p) {
                break;
            }
            strike.x = x;
            strike.z = z;
        }
        changes.insert(id, strike.pack());
        hit = true;
    }
    hit
}

/// Municipal sweep. Restore the surveyed footprint only after every occupant
/// has cleared it. Never age or remove another system's service records.
pub(crate) fn advance(g: &mut Game) {
    if !g.tick.is_multiple_of(30) {
        return;
    }
    let mut repaired = Vec::new();
    for (id, value) in g.changes.range_mut::<str, _>((
        std::ops::Bound::Included(PREFIX),
        std::ops::Bound::Excluded("service/impact0"),
    )) {
        let mut strike = Strike::read(*value);
        if strike.age(g.tick) < REPAIR {
            continue;
        }
        let Some((x, z)) = id[PREFIX.len()..].split_once('/') else {
            continue;
        };
        let (Ok(x), Ok(z)) = (x.parse::<i32>(), z.parse::<i32>()) else {
            continue;
        };
        let p = Pos::new(x as f32 * 0.01, 0., z as f32 * 0.01);
        if g.players.iter().any(|player| player.pos.dist(p) < 1.9)
            || g.cars.iter().any(|car| car.pos.dist(p) < 4.2)
        {
            // A car may stay parked for longer than the packed clock period.
            // Pin overdue damage so the throw never replays at rollover.
            if strike.age(g.tick) > u16::MAX - 60 {
                strike.tick = (g.tick as u16).wrapping_sub(REPAIR);
                *value = strike.pack();
            }
            continue;
        }
        repaired.push(id.clone());
    }
    for id in repaired {
        g.changes.remove(&id);
    }
}
