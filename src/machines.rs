//! Common municipal motor pool. Persistent positions and couplings live in the
//! public snapshot, not in a local physics cache. Fleet handles never change.
use crate::{
    model::{Block, Game, Input, Pos},
    world,
};
use std::f32::consts::{FRAC_PI_2, TAU};
mod view;
mod work;
pub use view::blocks;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
enum Rig {
    Hook,
    Bed,
    Fork,
    Blade,
    Tractor,
    Bus,
    Launch,
}
use Rig::*;
const ALL: [Rig; 7] = [Hook, Bed, Fork, Blade, Tractor, Bus, Launch];
const STOPS: [(f32, f32); 3] = [(10., 264.), (10., 352.), (10., 440.)];
#[derive(Clone, Copy, Debug)]
struct Pose {
    p: Pos,
    yaw: f32,
}
fn ground(x: f32, z: f32) -> Pos {
    Pos::new(x, world::height(x, z), z)
}
impl Pose {
    fn at(self, x: f32, z: f32) -> Pos {
        let d = Pos::new(x, 0., z).rotated(self.yaw, 0., 0.);
        Pos::new(self.p.x + d.x, self.p.y, self.p.z + d.z)
    }
    fn floor(self, x: f32, z: f32) -> Pos {
        let mut p = self.at(x, z);
        p.y = world::drive_height(p.x, p.z, p.y);
        p
    }
    fn clear(self, length: f32, width: f32) -> bool {
        [-length, 0., length].into_iter().all(|z| {
            [-width, 0., width].into_iter().all(|x| {
                let p = self.floor(x, z);
                (p.y - self.p.y).abs() < 1.5 && !world::solid(p)
            })
        })
    }
}
impl Rig {
    fn name(self) -> &'static str {
        [
            "Latch wrecker",
            "Slide flatbed",
            "Pallet lift",
            "Crawler dozer",
            "Orchard tractor",
            "Common shuttle",
            "Slipway tender",
        ][self as usize]
    }
    fn start(self) -> Pose {
        if self == Launch {
            Pose {
                p: ground(5230., -6494.),
                yaw: -FRAC_PI_2,
            }
        } else {
            Pose {
                p: ground(-40. + self as usize as f32 * 6., 248.),
                yaw: 0.,
            }
        }
    }
    fn key(self, k: &str) -> &'static str {
        // Index the fixed fleet directly, including the idle seat probes.
        macro_rules! fields {
            ($($field:literal),+) => {
                match k {
                    $($field => {
                        static KEYS: std::sync::LazyLock<[String; ALL.len()]> =
                            std::sync::LazyLock::new(|| ALL.map(|r| format!("service/machines/{}/{}", r as usize, $field)));
                        &KEYS[self as usize]
                    },)+
                    _ => unreachable!("unknown machine field {k}"),
                }
            };
        }
        fields!(
            "seat", "park", "x", "y", "z", "yaw", "speed", "load", "placed", "cx", "cy", "cz",
            "angle", "stop", "latched"
        )
    }
    fn get(self, g: &Game, k: &str) -> i32 {
        g.changes.get(self.key(k)).copied().unwrap_or_default()
    }
    fn set(self, g: &mut Game, k: &str, n: i32) {
        let key = self.key(k);
        if n == 0 {
            g.changes.remove(key);
        } else {
            crate::jobs::keys::store(g, key, n);
        }
    }
    fn pose(self, g: &Game) -> Pose {
        if self.get(g, "park") == 0 {
            return self.start();
        }
        let read = |k| self.get(g, k) as f32 / 1000.;
        Pose {
            p: Pos::new(read("x"), read("y"), read("z")),
            yaw: read("yaw"),
        }
    }
    fn save(self, g: &mut Game, t: Pose) {
        self.set(g, "park", 1);
        for (k, v) in [("x", t.p.x), ("y", t.p.y), ("z", t.p.z), ("yaw", t.yaw)] {
            self.set(g, k, (v * 1000.).round() as i32)
        }
    }
    fn length(self) -> f32 {
        match self {
            Bus => 4.,
            Bed => 3.6,
            Fork => 1.3,
            _ => 2.2,
        }
    }
    fn seat(self, g: &Game) -> Option<usize> {
        usize::try_from(self.get(g, "seat")).ok()?.checked_sub(1)
    }
    fn driver(self, g: &Game) -> Option<usize> {
        let i = self.seat(g)?;
        self.driver_pose(g, i).map(|_| i)
    }
    fn driver_pose(self, g: &Game, i: usize) -> Option<Pose> {
        let p = g.players.get(i)?;
        let t = self.pose(g);
        (p.car.is_none()
            && p.train.is_none()
            && p.pos.dist(t.p) < 2.
            && (p.pos.y - t.p.y).abs() < 2.)
            .then_some(t)
    }
}
fn rider(g: &Game, i: usize) -> Option<(Rig, Pose)> {
    ALL.into_iter()
        .filter(|r| r.seat(g) == Some(i))
        .find_map(|r| Some((r, r.driver_pose(g, i)?)))
}
pub fn mounted(g: &Game, i: usize) -> bool {
    rider(g, i).is_some()
}
fn nearby(g: &Game, i: usize) -> Option<Rig> {
    let p = g.players.get(i)?;
    if p.car.is_some()
        || p.train.is_some()
        || p.perched
        || p.gait.airborne
        || [
            format!("service/street/rider/{i}"),
            format!("service/ferry/{i}"),
            format!("places:{i}:jade"),
        ]
        .iter()
        .any(|k| g.changes.contains_key(k))
    {
        return None;
    }
    ALL.into_iter()
        .filter(|r| {
            let q = r.pose(g).p;
            p.pos.dist(q) < 3. && (q.y - p.pos.y).abs() < 1.4 && r.driver(g).is_none()
        })
        .min_by_key(|r| (p.pos.dist(r.pose(g).p) * 100.) as i32)
}
pub fn prompt(g: &Game, i: usize) -> Option<String> {
    if let Some((r, _)) = rider(g, i) {
        return Some(format!(
            "{} · W/S drive · A/D steer · F {} · E park",
            r.name(),
            r.task(g)
        ));
    }
    nearby(g, i).map(|r| format!("E drive {}", r.name()))
}

pub fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    let Some((r, t)) = rider(g, i) else {
        if input.action != 'e' {
            return false;
        }
        let Some(r) = nearby(g, i) else { return false };
        for old in ALL {
            if old.get(g, "seat") == i as i32 + 1 {
                old.set(g, "seat", 0)
            }
        }
        let t = r.pose(g);
        r.set(g, "seat", i as i32 + 1);
        r.set(g, "speed", 0);
        let p = &mut g.players[i];
        p.pos = t.p;
        p.yaw = t.yaw;
        p.gait = Default::default();
        p.drift = [0.; 2];
        p.vertical_speed = 0.;
        p.jump_floor = None;
        p.moving = false;
        return true;
    };
    let speed = r.get(g, "speed") as f32 / 1000.;
    if input.action == 'e' {
        if r == Bed && r.active(g) {
            r.set(g, "speed", 0);
            let msg = r.operate(g, t, i);
            g.players[i].say(g.tick, msg);
            if r.active(g) {
                return true;
            }
        }
        r.set(g, "speed", 0);
        if let Some(exit) = [2., -2., 2.7, -2.7]
            .into_iter()
            .map(|x| t.floor(x, 0.))
            .find(|&p| {
                !world::solid(p)
                    && (p.y - t.p.y).abs() < 1.
                    && g.cars.iter().all(|c| p.dist(c.pos) > 1.5)
            })
        {
            r.set(g, "seat", 0);
            g.players[i].pos = exit;
        } else {
            g.players[i].say(g.tick, "Door blocked · move to open ground")
        }
        return true;
    }
    if input.action == 'f' {
        let msg = if speed.abs() > 0.6 {
            "Brake before using equipment"
        } else {
            r.operate(g, t, i)
        };
        g.players[i].say(g.tick, msg);
        return true;
    }
    let max = [14., 12., 5., 4., 8., 16., 10.][r as usize];
    let target = if input.handbrake {
        0.
    } else {
        (input.forward * max).clamp(-4., max)
    };
    let accel = if input.handbrake {
        0.65
    } else if target == 0. {
        0.25
    } else {
        0.15
    };
    let v = speed + (target - speed).clamp(-accel, accel);
    let steer = (input.turn + input.strafe).clamp(-1., 1.);
    let yaw = (t.yaw + steer * (v / 3.).clamp(-1., 1.) * 0.045).rem_euclid(TAU);
    let mut next = Pose { yaw, ..t };
    next.p = next.floor(0., v / 30.);
    let moving = v != 0.;
    let towed = (moving && matches!(r, Hook | Bed)).then(|| r.get(g, "load"));
    let valid = !moving
        || ((next.p.y - t.p.y).abs() < 0.55
            && (r != Launch || next.p.y >= 0.)
            && next.clear(r.length(), 1.05)
            && g.cars.iter().enumerate().all(|(id, c)| {
                if towed == Some(id as i32 + 1) {
                    return true;
                }
                let local = Pos::new(c.pos.x - next.p.x, c.pos.y - next.p.y, c.pos.z - next.p.z)
                    .unrotated(next.yaw, 0., 0.);
                local.y.abs() > 2.5 || local.x.abs() > 2. || local.z.abs() > r.length() + 1.8
            })
            && ALL
                .into_iter()
                .filter(|&b| b != r)
                .all(|b| next.p.dist(b.pose(g).p) > 2.5));
    let accepted = valid && r.follow(g, next);
    let end = if accepted { next } else { t };
    if moving && accepted {
        r.save(g, end)
    }
    r.set(
        g,
        "speed",
        if accepted {
            (v * 1000.).round() as i32
        } else {
            0
        },
    );
    g.players[i].pos = end.p;
    g.players[i].yaw = end.yaw;
    true
}
