//! Two public time trials. Player pose stays authoritative; the ordinary street
//! seat and small integer counters travel in both saves and service snapshots.
use super::*;
mod launch;
mod moto;
#[cfg(test)]
mod tests;
mod water;

const MOTO: i32 = 3;
const BOAT: i32 = 4;
struct Course {
    mode: i32,
    name: &'static str,
    station: (f32, f32),
    gates: &'static [(f32, f32)],
    seconds: i32,
    par: i32,
    radius: f32,
}
const JADE: Course = Course {
    mode: MOTO,
    name: "Jade motorcycle",
    station: (52., 74.8),
    gates: &[
        (76., 78.),
        (105., 82.5),
        (134., 77.),
        (160., 81.),
        (205., 86.),
        (240., 88.),
        (278., 90.),
        (321., 81.),
        (355., 72.),
        (388., 68.),
    ],
    seconds: 40,
    par: 24,
    radius: 3.5,
};
const MILL: Course = Course {
    mode: BOAT,
    name: "Mill motorboat",
    station: water::SHORE,
    gates: water::GATES,
    seconds: 36,
    par: 22,
    radius: 3.,
};
fn course(g: &Game, i: usize) -> Option<&'static Course> {
    match get(g, &mode(i)) {
        MOTO => Some(&JADE),
        BOAT => Some(&MILL),
        _ => None,
    }
}
fn field(i: usize, name: &str) -> String {
    format!("service/street/trial/{i}/{name}")
}
fn speed(g: &Game, i: usize) -> f32 {
    get(g, &field(i, "speed")) as f32 / 1000.
}
fn bank(g: &Game, i: usize) -> f32 {
    get(g, &field(i, "bank")) as f32 / 1000.
}
fn bearing(p: Pos, (x, z): (f32, f32)) -> String {
    let (dx, dz) = (x - p.x, z - p.z);
    let octant = (dx.atan2(dz) / (PI / 4.)).round() as i32;
    let dir = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][octant.rem_euclid(8) as usize];
    format!("{dir} {:.0}m", dx.hypot(dz))
}
fn waterline(x: f32, tick: u64) -> f32 {
    // Match the controlled head upstream of the mill sill (terrain/port).
    let sea = crate::ferry::fleet(tick).next().unwrap().y - 0.4;
    if x < 4624. {
        sea.max(water::SURFACE)
    } else {
        sea
    }
}
impl Course {
    fn start(&self, tick: u64) -> Pos {
        if self.mode == BOAT {
            let (x, z) = water::START;
            Pos::new(x, waterline(x, tick), z)
        } else {
            ground(self.station.0, self.station.1)
        }
    }
    fn yaw(&self) -> f32 {
        if self.mode == BOAT {
            water::YAW
        } else {
            PI / 2. - 0.14
        }
    }
    fn busy(&self, g: &Game) -> bool {
        (0..g.players.len()).any(|j| get(g, &mode(j)) == self.mode)
    }
    fn best(&self, i: usize) -> String {
        field(
            i,
            if self.mode == BOAT {
                "mill-best"
            } else {
                "jade-best"
            },
        )
    }
    fn target(&self, g: &Game, i: usize) -> Option<(f32, f32)> {
        self.gates.get(get(g, &field(i, "gate")) as usize).copied()
    }
}

pub(super) fn discovery(g: &Game, i: usize) -> Option<String> {
    let p = g.players[i].pos;
    let c = [&JADE, &MILL].into_iter().find(|c| {
        let (x, z) = c.station;
        (p.x - x).hypot(p.z - z) < if c.mode == MOTO { 55. } else { 125. }
            && (p.y - world::height(x, z)).abs() < 3.
    })?;
    if !near(p, c.station) {
        // Directions are passive. Don't cover a door, platform or local
        // interaction with a trial several streets away.
        if world::inside(p)
            || crate::transit::prompt(g, i).is_some()
            || crate::people::prompt(g, i).is_some()
            || world::prompt(g, i).is_some()
        {
            return None;
        }
        return Some(format!("{} trial · {}", c.name, bearing(p, c.station)));
    }
    if c.busy(g) {
        return Some(format!("{} out on course", c.name));
    }
    let best = get(g, &c.best(i));
    let record = if best > 0 {
        format!(" · PB {:.1}s", best as f32 / 30.)
    } else {
        String::new()
    };
    Some(format!(
        "E ride {} · {}s · gold {}s $120{record}",
        c.name, c.seconds, c.par
    ))
}
pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    let c = course(g, i)?;
    let exit = if c.mode == BOAT { "E return" } else { "E off" };
    let v = speed(g, i) * 3.6;
    let elapsed = get(g, &field(i, "time"));
    if elapsed == 0 {
        return Some(format!(
            "{} · W/S gas/reverse · A/D steer · Space brake · {exit}",
            c.name
        ));
    }
    if let Some(q) = c.target(g, i) {
        let left = (c.seconds * 30 - elapsed + 29) / 30;
        Some(format!(
            "{left}s · {}/{} {} · {v:.0} km/h · {exit}",
            get(g, &field(i, "gate")) + 1,
            c.gates.len(),
            bearing(g.players[i].pos, q)
        ))
    } else {
        Some(format!("{} free ride · {v:.0} km/h · {exit}", c.name))
    }
}
pub(super) fn board(g: &mut Game, i: usize) -> bool {
    let Some(c) = [&JADE, &MILL]
        .into_iter()
        .find(|c| near(g.players[i].pos, c.station))
    else {
        return false;
    };
    let start = c.start(g.tick);
    if c.busy(g) || (c.mode == MOTO && (occupied(g, start, 2.3) || service_obstacle(g, start))) {
        g.players[i].say(g.tick, "Start busy · wait for clearance");
        return true;
    }
    clear(g, i);
    set(g, &mode(i), c.mode);
    let p = &mut g.players[i];
    p.pos = start;
    p.yaw = c.yaw();
    p.drift = [0.; 2];
    p.say(
        g.tick,
        format!("{} · throttle starts clock · chase the gold gates", c.name),
    );
    true
}
pub(super) fn clear(g: &mut Game, i: usize) {
    for k in ["time", "gate", "speed", "bank", "spin"] {
        set(g, &field(i, k), 0);
    }
    set(g, &mode(i), 0);
}
fn race(g: &mut Game, i: usize, c: &Course) {
    let Some(q) = c.target(g, i) else { return };
    let clock = field(i, "time");
    let t = get(g, &clock) + 1;
    set(g, &clock, t);
    let gate = field(i, "gate");
    if t > c.seconds * 30 {
        set(g, &gate, -1);
        g.players[i].say(g.tick, "Time up · free ride or return to retry");
    } else if g.players[i].pos.dist(Pos::new(q.0, 0., q.1)) < c.radius {
        let n = get(g, &gate) + 1;
        set(g, &gate, n);
        if n as usize == c.gates.len() {
            let key = c.best(i);
            let old = get(g, &key);
            let record = old == 0 || t < old;
            if record {
                set(g, &key, t);
            }
            let (medal, pay) = if t <= c.par * 30 {
                ("Gold", 120)
            } else {
                ("Silver", 60)
            };
            let pb = if record { " · new best" } else { "" };
            let p = &mut g.players[i];
            p.cash = p.cash.saturating_add(pay);
            p.say(
                g.tick,
                format!("{medal} {:.1}s · +${pay}{pb}", t as f32 / 30.),
            );
        }
    }
}
fn pavement(g: &Game, p: Pos, x: f32, z: f32, yaw: f32) -> Option<Pos> {
    let y = world::drive_height(x, z, p.y);
    let q = Pos::new(x, y, z);
    if (y - p.y).abs() > 0.2
        || world::road_distance(x, z) > 6.2
        || world::inside(q)
        || service_obstacle(g, q)
        || occupied(g, q, 2.25)
    {
        return None;
    }
    let (s, c) = yaw.sin_cos();
    for d in [-0.85, 0., 0.85] {
        let (x, z) = (x + s * d, z + c * d);
        if (world::drive_height(x, z, y) - y).abs() > 0.32 || world::solid(Pos::new(x, y + 0.65, z))
        {
            return None;
        }
    }
    Some(q)
}
pub(super) fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    let Some(c) = course(g, i) else { return false };
    let boat = c.mode == BOAT;
    if input.action == 'e' {
        if boat {
            g.players[i].pos = ground(c.station.0, c.station.1);
        }
        clear(g, i);
        return true;
    }
    let p = g.players[i].pos;
    let prev = speed(g, i);
    let throttle = input.forward.clamp(-1., 1.);
    let top = if boat { 15. } else { 23. };
    let target = if input.handbrake {
        0.
    } else if throttle < 0. {
        throttle * 4.
    } else {
        throttle * top
    };
    let grip = if boat {
        1.
    } else {
        world::wet_surface(p.x, p.z, env::wet(g.tick, p.x, p.z)).0
    };
    let accel = if input.handbrake {
        18.
    } else if throttle == 0. {
        if boat { 3. } else { 1.8 }
    } else if throttle * prev < 0. {
        12.
    } else if boat {
        5.8
    } else {
        9.
    };
    let mut v = approach(prev, target, accel * grip * DT);
    // main applies foot yaw before dispatch. Replace it with a speed-limited
    // steering arc, including swapped strafe controls and mouse steering.
    let old = g.players[i].yaw - input.turn * 0.076 - input.look_yaw;
    let steer = (input.turn + input.strafe + input.look_yaw / 0.076).clamp(-1., 1.);
    let rate = if boat {
        1.8
    } else {
        2.6 - 1.35 * (v.abs() / top)
    };
    let yaw = (old + steer * rate * DT).rem_euclid(TAU);
    let lean = -steer * (v.abs() / 10.).min(1.) * if boat { 0.16 } else { 0.49 };
    let roll = approach(bank(g, i), lean, 0.055);
    let (s, k) = yaw.sin_cos();
    let mut pos = p;
    let steps = (v.abs() * DT / 0.19).ceil().max(1.) as usize;
    for _ in 0..steps {
        let step = v * DT / steps as f32;
        let (x, z) = (pos.x + s * step, pos.z + k * step);
        let next = if boat {
            water::safe(x, z, yaw).then(|| Pos::new(x, waterline(x, g.tick), z))
        } else {
            pavement(g, pos, x, z, yaw)
        };
        let Some(q) = next else {
            v = 0.;
            if boat && !water::safe(pos.x, pos.z, yaw) {
                g.players[i].yaw = old.rem_euclid(TAU);
            } else {
                g.players[i].yaw = yaw;
            }
            break;
        };
        pos = q;
        g.players[i].yaw = yaw;
    }
    g.players[i].pos = pos;
    set(g, &field(i, "speed"), (v * 1000.).round() as i32);
    set(g, &field(i, "bank"), (roll * 1000.).round() as i32);
    if !boat {
        let spin = field(i, "spin");
        set(
            g,
            &spin,
            (get(g, &spin) + (v * DT / 0.33 * 1000.).round() as i32) % 6283,
        );
    }
    if throttle != 0. || get(g, &field(i, "time")) != 0 {
        race(g, i, c);
    }
    true
}

pub(crate) fn motor_rider(g: &Game, i: usize) -> bool {
    course(g, i).is_some()
}

pub(in crate::city) fn ride_blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let eye = g.players[seat].pos;
    for c in [&JADE, &MILL] {
        let rider = (0..g.players.len()).find(|&i| get(g, &mode(i)) == c.mode);
        let (p, yaw, lean) = if let Some(i) = rider {
            (g.players[i].pos, g.players[i].yaw, bank(g, i))
        } else {
            (c.start(g.tick), c.yaw(), 0.)
        };
        let d = p.dist(eye);
        if d > 140. {
            continue;
        }
        if c.mode == BOAT {
            launch::draw(
                out,
                p,
                yaw,
                lean,
                rider.map_or(0., |i| speed(g, i)),
                g.tick,
                rider.is_some(),
                d < 48.,
            );
        } else {
            let phase = rider.map_or(0., |i| get(g, &field(i, "spin")) as f32 / 1000.);
            moto::draw(out, p, yaw, lean, phase, rider.is_some(), d < 48.);
        }
        if rider != Some(seat) {
            continue;
        }
        let n = get(g, &field(seat, "gate")) as usize;
        for j in 0..2 {
            let Some(&(x, z)) = c.gates.get(n.saturating_add(j)) else {
                break;
            };
            let y = if c.mode == BOAT {
                waterline(x, g.tick)
            } else {
                world::height(x, z)
            };
            let color = if j == 0 { 0xffc436 } else { 0x62bebe };
            let center = Pos::new(x, y, z);
            for side in [-1., 1.] {
                let z = z + side * c.radius;
                out.push(Block::new(
                    Pos::new(x, y + 0.62, z),
                    0.19,
                    1.24,
                    0.19,
                    color,
                ));
                out.push(
                    Block::new(Pos::new(x, y + 0.18, z), 0.54, 0.36, 0.54, 0xf25932)
                        .shaped(crate::model::Shape::Bevel),
                );
                out.push(Block::new(
                    Pos::new(x, y + 1.25, z + side * 0.26),
                    0.1,
                    0.38,
                    0.62,
                    color,
                ));
            }
            if j == 0 {
                for sign in [-1., 1.] {
                    let mut arrow = Block::part(
                        center,
                        Pos::new(
                            0.,
                            2.7 + 0.12 * ((g.tick % 60) as f32 * TAU / 60.).sin(),
                            sign * 0.28,
                        ),
                        Pos::new(0.14, 0.18, 0.8),
                        color,
                        0.,
                        0.,
                        0.,
                    );
                    arrow.pitch = sign * 0.67;
                    out.push(arrow);
                }
            }
        }
    }
}
