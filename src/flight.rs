//! Free rentals. Player position/yaw are authoritative; the main loop applies
//! turn and mouse yaw once before ride. No second clock or vehicle save file.
use crate::jobs::keys::{SeatKeys, store};
use crate::{model::*, world};
use std::sync::OnceLock;
mod view;
pub use view::blocks;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
enum Mode {
    Heli = 1,
    Plane,
    Suit,
    Chute,
}
use Mode::*;
impl Mode {
    fn name(self) -> &'static str {
        match self {
            Heli => "Kite heli",
            Plane => "Petrel plane",
            Suit => "Wingsuit",
            Chute => "Parachute",
        }
    }
}

#[derive(Clone, Copy)]
struct Field {
    name: &'static str,
    pad: Pos,
    plane: Option<Pos>,
}
fn ground(x: f32, z: f32) -> Pos {
    Pos::new(x, world::drive_height(x, z, 10000.), z)
}
// Survey short northbound strips against the procedural parcels once. Keep
// identifiers stable even if an updated parcel survey moves a threshold.
fn strip(name: &'static str, x: f32, z: f32) -> Field {
    // A road at the first probe used to hide everything farther down the
    // lane. Never rank a blocked threshold (including one under a roof).
    let mut best = None;
    for ring in 0_i32..=16 {
        for i in -ring..=ring {
            'candidate: for j in -ring..=ring {
                if i.abs().max(j.abs()) != ring {
                    continue;
                }
                let (x, z) = (x + i as f32 * 40., z + j as f32 * 40.);
                let start = ground(x, z);
                let pad = ground(x + 14., z);
                if world::solid(start) || world::solid(pad) {
                    continue;
                }
                let mut grade = 0_f32;
                for lane in [0., -6., 6., 14.] {
                    let mut prev = ground(x + lane, z - 6.);
                    for k in 0..=18 {
                        let p = ground(x + lane, z - 6. + 4. * k as f32);
                        if world::roof(p).is_some()
                            || world::solid(p)
                            || world::road_distance(p.x, p.z) < 8.
                        {
                            continue 'candidate;
                        }
                        grade = grade.max((p.y - prev.y).abs());
                        prev = p;
                    }
                }
                let field = Field {
                    name,
                    pad,
                    plane: Some(start),
                };
                if grade < 0.12 {
                    return field;
                }
                if best.is_none_or(|(old, _)| grade < old) {
                    best = Some((grade, field));
                }
            }
        }
        if ring >= 4
            && let Some((_, field)) = best
        {
            return field;
        }
    }
    unreachable!("no clear runway near {name}")
}
fn fields() -> &'static [Field; 4] {
    static FIELDS: OnceLock<[Field; 4]> = OnceLock::new();
    FIELDS.get_or_init(|| {
        [
            Field {
                name: "First Rise",
                pad: Pos::new(
                    24.,
                    world::roof(world::spawn()).expect("First Rise roof"),
                    27.,
                ),
                plane: None,
            },
            strip("Meridian", 960., -720.),
            // The city grids are dense all the way to their 1.5 km rims.
            // Start on the level apron outside the last row of parcels.
            strip("Redstone", -5680., 960.),
            strip("Sunhaven", 3360., -4980.),
        ]
    })
}
fn flight_key(i: usize, field: &str) -> std::borrow::Cow<'static, str> {
    static MODE: SeatKeys<String> = SeatKeys::new(|i| format!("flight:{i}:mode"));
    static SPEED: SeatKeys<String> = SeatKeys::new(|i| format!("flight:{i}:speed"));
    let cached = match field {
        "mode" => MODE.get(i),
        "speed" => SPEED.get(i),
        _ => return std::borrow::Cow::Owned(format!("flight:{i}:{field}")),
    };
    match cached {
        std::borrow::Cow::Borrowed(key) => std::borrow::Cow::Borrowed(key.as_str()),
        std::borrow::Cow::Owned(key) => std::borrow::Cow::Owned(key),
    }
}
fn get(g: &Game, i: usize, key: &str) -> i32 {
    g.changes
        .get(flight_key(i, key).as_ref())
        .copied()
        .unwrap_or(0)
}
fn set(g: &mut Game, i: usize, key: &str, n: i32) {
    store(g, &flight_key(i, key), n);
}
fn mode(g: &Game, i: usize) -> Option<Mode> {
    match get(g, i, "mode") {
        1 => Some(Heli),
        2 => Some(Plane),
        3 => Some(Suit),
        4 => Some(Chute),
        _ => None,
    }
}
pub fn mounted(g: &Game, i: usize) -> bool {
    mode(g, i).is_some()
}
fn busy(g: &Game, n: usize, m: Mode) -> bool {
    (0..g.players.len()).any(|j| mode(g, j) == Some(m) && get(g, j, "origin") == n as i32)
}
fn berths(f: Field) -> impl Iterator<Item = (Mode, Pos)> {
    [(Heli, Some(f.pad)), (Plane, f.plane)]
        .into_iter()
        .filter_map(|(m, p)| Some((m, p?)))
}
fn nearby(p: Pos) -> Option<(usize, Mode, Pos)> {
    fields().iter().enumerate().find_map(|(n, &f)| {
        berths(f)
            .find(|(_, q)| p.dist(*q) < 4.5 && (q.y - p.y).abs() < 1.)
            .map(|(m, q)| (n, m, q))
    })
}
fn deck(p: Pos) -> f32 {
    world::roof(p).unwrap_or_else(|| ground(p.x, p.z).y)
}
fn bearing(p: Pos, to: Pos) -> &'static str {
    let a = (to.x - p.x).atan2(to.z - p.z);
    ["N", "NE", "E", "SE", "S", "SW", "W", "NW"]
        [((a / std::f32::consts::FRAC_PI_4).round() as i32).rem_euclid(8) as usize]
}
pub fn prompt(g: &Game, i: usize) -> Option<String> {
    let player = &g.players[i];
    let p = player.pos;
    if let Some(m) = mode(g, i) {
        let alt = (p.y - deck(p)).max(0.);
        let f = fields()[get(g, i, "nav") as usize % fields().len()];
        let hint = match m {
            Heli | Plane if alt >= 12. => "Q/R down/up E suit",
            Heli if alt < 0.2 => "R lift W/S fly E exit",
            Plane if alt < 0.2 => "W takeoff S brake E exit",
            Heli | Plane => "Q land R climb",
            Suit => "E open chute",
            Chute => "W/S glide/brake",
        };
        return Some(format!(
            "{} {:.0}m | {} | F {} {} {:.0}m | X return",
            m.name(),
            alt,
            hint,
            f.name,
            bearing(p, f.pad),
            p.dist(f.pad)
        ));
    }
    if player.car.is_some() || player.train.is_some() || player.gait.airborne || player.perched {
        return None;
    }
    if let Some((n, m, _)) = nearby(p) {
        return Some(if busy(g, n, m) {
            format!("{} out on loan", m.name())
        } else {
            format!(
                "{} • E board {} • A/D steer, Q/R down/up",
                fields()[n].name,
                m.name()
            )
        });
    }
    if p.dist(world::spawn()) < 2. && (p.y - world::spawn().y).abs() < 0.1 {
        return Some("First Rise • Helipad upstairs on roof".into());
    }
    fields()
        .iter()
        .find(|f| p.dist(f.pad) < 100. && (p.y - f.pad.y).abs() < 4.)
        .map(|f| {
            format!(
                "{} • Helipad {} {:.0}m{}",
                f.name,
                bearing(p, f.pad),
                p.dist(f.pad),
                if f.plane.is_some() {
                    " • Plane 14m west of H"
                } else {
                    ""
                }
            )
        })
}

fn finish(g: &mut Game, i: usize, p: Pos, message: &str) {
    for k in ["mode", "origin", "nav", "speed"] {
        g.changes.remove(&format!("flight:{i}:{k}"));
    }
    let player = &mut g.players[i];
    player.pos = p;
    player.say(g.tick, message);
}
fn recover(g: &mut Game, i: usize) {
    let p = fields()[get(g, i, "origin") as usize % fields().len()].pad;
    let safe = world::relocate_live(p, g.tick, &g.changes);
    finish(g, i, safe, "Flight returned to base");
}
fn landing(g: &Game, p: Pos) -> Option<Pos> {
    let q = world::relocate_live(p, g.tick, &g.changes);
    (q.dist(p) < 2.1 && (q.y - p.y).abs() < 0.35 && !world::inside(q)).then_some(q)
}
// Sample the fuselage and tips at sub-metre intervals along the sweep.
fn obstructed(g: &Game, i: usize, p: Pos, m: Mode) -> bool {
    let player = &g.players[i];
    let radius = match m {
        Plane => 4.5,
        Heli => 3.,
        Suit | Chute => 0.6,
    };
    if g.players.iter().enumerate().any(|(j, b)| {
        j != i && mounted(g, j) && b.pos.dist(p) < radius + 2. && (b.pos.y - p.y).abs() < 2.5
    }) {
        return true;
    }
    for (x, z) in [
        (0., 0.),
        (-radius, 0.),
        (radius, 0.),
        (0., radius * 0.65),
        (0., -radius * 0.65),
    ] {
        let d = Pos::new(x, 0., z).rotated(player.yaw, 0., 0.);
        let q = Pos::new(
            p.x + d.x,
            p.y + if x == 0. && z == 0. { 0.15 } else { 1. },
            p.z + d.z,
        );
        let top = deck(q);
        // Vehicle-only fences (including the road survey boundary) can be
        // solid at every altitude. They are not vertical walls in airspace.
        if top > q.y
            || (q.y - top < 6.
                && world::roof(q).is_none()
                && world::solid(q)
                && !world::solid(Pos { y: q.y + 12., ..q }))
        {
            return true;
        }
    }
    false
}

pub fn ride(g: &mut Game, i: usize, cmd: Input) -> bool {
    let player = &g.players[i];
    let mut p = player.pos;
    if player.car.is_some() || player.train.is_some() || player.gait.airborne || player.perched {
        return false;
    }
    let current = mode(g, i);
    if (current.is_none() && cmd.action != 'e') || crate::city::motor_rider(g, i) {
        return false;
    }
    let Some(mut m) = current else {
        let Some((n, kind, at)) = nearby(p) else {
            return false;
        };
        if busy(g, n, kind) {
            g.players[i].say(g.tick, "Aircraft already out");
            return true;
        }
        set(g, i, "origin", n as i32);
        set(g, i, "nav", ((n + 1) % fields().len()) as i32);
        set(g, i, "mode", kind as i32);
        set(g, i, "speed", 0);
        let b = &mut g.players[i];
        b.pos = at;
        b.yaw = 0.;
        b.vertical_speed = 0.;
        b.jump_floor = None;
        b.drift = [0.; 2];
        b.until = 0;
        return true;
    };
    let yaw = player.yaw;
    let alt = p.y - deck(p);
    if cmd.action == 'x' || alt < -0.5 || !alt.is_finite() {
        recover(g, i);
        return true;
    }
    if cmd.action == 'f' {
        let n = get(g, i, "nav").rem_euclid(fields().len() as i32);
        set(g, i, "nav", (n + 1) % fields().len() as i32);
    }
    let mut speed = get(g, i, "speed").clamp(-120, 1200) as f32 / 10.;
    if cmd.action == 'e' {
        match m {
            Heli | Plane if alt <= 0.2 && speed.abs() < 3. => {
                p.y = deck(p);
                if let Some(q) = landing(g, p) {
                    finish(g, i, q, "Aircraft returned");
                } else {
                    g.players[i].say(g.tick, "No footing • lift or X return");
                }
                return true;
            }
            Heli | Plane if alt >= 12. => m = Suit,
            Suit => m = Chute,
            _ => {}
        }
    }
    if m == Suit && alt < 9. {
        m = Chute;
    }
    if current != Some(m) {
        set(g, i, "mode", m as i32);
    }
    let throttle = cmd.forward;
    let lift = cmd.strafe;
    let vy = match m {
        Heli => {
            let target = if throttle >= 0. {
                throttle * 56.
            } else {
                throttle * 12.
            };
            speed += (target - speed).clamp(-1.5, 1.5);
            lift * 15.
        }
        Plane => {
            speed = (speed + throttle * 0.9).clamp(0., 115.);
            if speed < 18. {
                -5.
            } else if lift != 0. {
                lift * 24.
            } else if alt < 14. && throttle > 0. {
                10.
            } else {
                0.
            }
        }
        Suit => {
            speed = 32. + throttle * 12.;
            -6. - throttle * 3.
        }
        Chute => {
            speed = 6. + throttle * 5.;
            -3. - throttle
        }
    };
    let (s, c) = yaw.sin_cos();
    let steps = (speed.abs() / 12.).ceil().max(1.) as usize;
    let dt = 1. / (steps * 30) as f32;
    for _ in 0..steps {
        let mut q = Pos::new(
            p.x + s * speed * dt,
            (p.y + vy * dt).min(1100.),
            p.z + c * speed * dt,
        );
        let floor = deck(q);
        if q.x.abs() > 9800.
            || q.z.abs() > 9800.
            || floor > p.y + 0.25
            || obstructed(
                g,
                i,
                Pos {
                    y: q.y.max(floor),
                    ..q
                },
                m,
            )
        {
            if matches!(m, Suit | Chute) {
                recover(g, i);
                return true;
            }
            speed = 0.;
            g.players[i].say(g.tick, "Path blocked • turn or climb • X return");
            break;
        }
        if q.y <= floor {
            q.y = floor;
            if matches!(m, Suit | Chute) {
                if let Some(safe) = landing(g, q) {
                    finish(g, i, safe, "Touchdown");
                } else {
                    recover(g, i);
                }
                return true;
            }
            if alt > 0.2 || lift < 0. {
                speed = 0.;
            }
        }
        p = q;
    }
    g.players[i].pos = p;
    set(g, i, "speed", (speed * 10.).round() as i32);
    true
}
