//! Street simulation. Car indices are save/seat handles; never compact the fleet.
mod commute;
use crate::{
    env,
    model::{Block, Car, Game, Input, Pos},
    world,
};
pub use commute::passengers;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const DT: f32 = 1. / 30.;
const PAINT: [u32; 8] = [
    0xca4938, 0x33a69d, 0xf2b846, 0x4778af, 0xf3e7cd, 0x774a75, 0x668149, 0x424452,
];
fn ground(x: f32, z: f32) -> Pos {
    Pos::new(x, world::height(x, z), z)
}
fn grid(x: f32) -> f32 {
    (x / 80.).round() * 80.
}

pub fn cars() -> Vec<Car> {
    let mut fleet = Vec::new();
    let mut put = |x, z, yaw, traffic| {
        fleet.push(Car {
            pos: ground(x, z),
            yaw,
            speed: if traffic { 7. } else { 0. },
            traffic,
            color: PAINT[fleet.len() * 3 % 8],
        })
    };
    for n in [16., 32., 48., 64.] {
        put(n, 6., -FRAC_PI_2, false);
        put(6., n, 0., false);
    }
    // Station districts have paired circulating taxis and curbside rentals.
    for i in -10..=10 {
        let x = i as f32 * 480.;
        put(x - 26., -6., FRAC_PI_2, false);
        put(x - 6., 38., PI, false);
        let x = if i == -1 { x + 160. } else { x };
        put(x + 2., 102., 0., true);
        put(x + 78., 135., PI, true);
        put(x - 36., -82., FRAC_PI_2, true);
    }
    for (x, z, yaw) in [
        (42., 158., FRAC_PI_2),
        (57., 82., -FRAC_PI_2),
        (-2., 100., PI),
        (2., -107., 0.),
    ] {
        put(x, z, yaw, true);
    }
    for i in 0..24 {
        let x = ((i * 37) % 119 - 59) as f32 * 80.;
        let z = (i % 16 * 6 - 45) as f32 * 80.;
        put(x + 6., z + 34., 0., false);
    }
    fleet
}

#[derive(PartialEq, Debug, Clone, Copy)]
enum Light {
    Green,
    Amber,
    Red,
}
fn light(t: u64, x: f32, z: f32, along_z: bool) -> Light {
    let shift = ((x / 80.) as i32 * 79 + (z / 80.) as i32 * 137).rem_euclid(600) as u64;
    match (t % 600 + shift + if along_z { 0 } else { 300 }) % 600 {
        0..=233 => Light::Green,
        234..=269 => Light::Amber,
        _ => Light::Red,
    }
}
fn approach(v: f32, target: f32, step: f32) -> f32 {
    v + (target - v).clamp(-step, step)
}
fn drive(c: &mut Car, input: Input, grip: f32) {
    let gas = input.forward.clamp(-1., 1.);
    let target = if gas < 0. {
        8. * gas
    } else {
        gas * if input.run { 36. } else { 26. }
    };
    let accel = if gas == 0. {
        4.
    } else if gas * c.speed < 0. {
        20.
    } else {
        10.
    };
    c.speed = approach(c.speed, target, accel * grip * DT);
    let turn = (input.turn + input.strafe).clamp(-1., 1.);
    c.yaw = (c.yaw + turn * (c.speed / 5.).clamp(-1., 1.) * 1.95 * grip * DT).rem_euclid(TAU);
    let (s, k) = c.yaw.sin_cos();
    c.pos = ground(c.pos.x + s * c.speed * DT, c.pos.z + k * c.speed * DT);
}

// Right turns around each block; derive the next corner from the pose alone.
fn autopilot(c: &mut Car, t: u64, grip: f32) {
    let (s, k) = c.yaw.sin_cos();
    let (s, k) = (s.round(), k.round());
    let d = (-(s * c.pos.x + k * c.pos.z)).rem_euclid(80.);
    let (x, z) = (grid(c.pos.x + s * d), grid(c.pos.z + k * d));
    let mut target: f32 = if d < 13. { 6. } else { 12. };
    let stop = d >= 9. && light(t, x, z, k != 0.) != Light::Green;
    if stop {
        target = target.min(((d - 9.) * 14. * grip).sqrt());
    }
    c.speed = approach(
        c.speed,
        target,
        DT * grip * if c.speed > target { 9. } else { 4. },
    );
    if stop {
        c.speed = c.speed.min((d - 9.) / DT);
    }
    let step = c.speed * DT;
    if d <= 2. + step {
        c.yaw = (c.yaw + FRAC_PI_2).rem_euclid(TAU);
        let extra = 2. + step - d;
        c.pos = ground(x - s * 2. + k * (2. + extra), z - k * 2. - s * (2. + extra));
    } else {
        c.pos = ground(c.pos.x + s * step, c.pos.z + k * step);
    }
}

// Test both vehicles' local axes (oriented rectangles, half extents 0.95 x 2.1).
fn overlaps(a: &Car, b: &Car) -> bool {
    let dx = b.pos.x - a.pos.x;
    let dz = b.pos.z - a.pos.z;
    if dx * dx + dz * dz > 22. {
        return false;
    }
    let (s, k) = (a.yaw - b.yaw).sin_cos();
    [a, b].iter().all(|car| {
        let (u, v) = car.yaw.sin_cos();
        (dx * v - dz * u).abs() < 0.95 * (1. + k.abs()) + 2.1 * s.abs()
            && (dx * u + dz * v).abs() < 2.1 * (1. + k.abs()) + 0.95 * s.abs()
    })
}
fn on_street(c: &Car) -> bool {
    let (s, k) = c.yaw.sin_cos();
    [-2.1, 2.1].into_iter().all(|a| {
        [-0.95, 0.95].into_iter().all(|b| {
            let x = c.pos.x + a * s + b * k;
            let z = c.pos.z + a * k - b * s;
            x.abs() <= 4960.
                && z.abs() <= 3920.
                && !crate::transit::trench(x, z)
                && (x - grid(x)).abs().min((z - grid(z)).abs()) < 8.85
        })
    })
}

// Only low trains block roads. On the Ridge the elevated segments are
// driveable underneath. North runs along Z, Ridge and Coast along X.
fn rail_conflict(c: &Car, trains: &[Pos]) -> bool {
    let p = c.pos;
    if p.z.abs() > 7. && (p.x + 480.).abs() > 7. && (p.z + 960.).abs() > 7. {
        return false;
    }
    let (s, k) = c.yaw.sin_cos();
    let w = 2.1 * s.abs() + 0.95 * k.abs();
    let d = 2.1 * k.abs() + 0.95 * s.abs();
    trains.iter().enumerate().any(|(id, r)| {
        let (rx, rz) = if (20..25).contains(&id) {
            (1.85, 9.2)
        } else {
            (9.2, 1.85)
        };
        (r.x - p.x).abs() < rx + w
            && (r.z - p.z).abs() < rz + d
            && r.y - p.y < 2.3
            && p.y - r.y < 3.
    })
}

pub fn tick(g: &mut Game, inputs: &[Input]) {
    commute::trade(g);
    // Sample train bounds once, outside the per-car loop.
    let trains: [Pos; crate::transit::TRAIN_COUNT] =
        std::array::from_fn(|id| crate::transit::train_pos(g.tick, id));
    // Stable index order also breaks ties when two cars want the same space.
    for i in 0..g.cars.len() {
        let driver = g.players.iter().position(|p| p.car == Some(i));
        let mut next = g.cars[i].clone();
        if driver.is_none() && !next.traffic {
            g.cars[i].speed = 0.;
            continue;
        }
        let grip = 1. - 0.34 * env::wet(g.tick, next.pos.x, next.pos.z);
        if let Some(id) = driver {
            next.traffic = false;
            drive(&mut next, inputs.get(id).copied().unwrap_or_default(), grip);
        } else {
            autopilot(&mut next, g.tick, grip);
        }
        if !on_street(&next)
            || rail_conflict(&next, &trains)
            || g.cars
                .iter()
                .enumerate()
                .any(|(j, b)| i != j && overlaps(&next, b))
        {
            next.pos = g.cars[i].pos;
            next.yaw = g.cars[i].yaw;
            next.speed = 0.;
        }
        if let Some(p) = driver {
            g.players[p].pos = next.pos;
            g.players[p].yaw = next.yaw;
        }
        g.cars[i] = next;
    }
}

fn vehicle(out: &mut Vec<Block>, c: &Car, near: bool) {
    let (s, k) = c.yaw.sin_cos();
    let mut part = |x: f32, y: f32, z: f32, w, h, d, color| {
        let mut b = Block::new(
            Pos::new(
                c.pos.x + k * x + s * z,
                c.pos.y + y,
                c.pos.z - s * x + k * z,
            ),
            w,
            h,
            d,
            color,
        );
        b.yaw = c.yaw;
        out.push(b);
    };
    part(0., 0.64, 0., 1.86, 0.72, 4.1, c.color);
    part(0., 1.23, -0.17, 1.58, 0.53, 2.3, 0x264156);
    if near {
        part(0., 1.52, -0.17, 1.59, 0.11, 2.32, c.color);
        for side in [-1., 1.] {
            part(side * 0.63, 0.74, 2.06, 0.43, 0.19, 0.05, 0xfff1b2);
            part(side * 0.63, 0.74, -2.06, 0.45, 0.2, 0.05, 0xff3727);
            for axle in [-1.31, 1.31] {
                part(side * 0.86, 0.34, axle, 0.25, 0.65, 0.69, 0x20202a);
            }
        }
    }
}

fn signals(out: &mut Vec<Block>, t: u64, x: f32, z: f32) {
    for (dx, dz) in [(1., 1.), (-1., -1.), (1., -1.), (-1., 1.)] {
        let p = ground(x + dx * 6.45, z + dz * 6.45);
        let along_z = dx != dz;
        let color = match light(t, x, z, along_z) {
            Light::Green => 0x42ff87,
            Light::Amber => 0xffbd27,
            Light::Red => 0xff2924,
        };
        out.push(Block::new(
            Pos::new(p.x, p.y + 1.6, p.z),
            0.12,
            3.2,
            0.12,
            0x39404b,
        ));
        out.push(Block::new(
            Pos::new(p.x, p.y + 3.35, p.z),
            0.5,
            0.84,
            0.5,
            0x252937,
        ));
        let (lx, lz) = if along_z { (0., dz) } else { (dx, 0.) };
        out.push(Block::new(
            Pos::new(p.x + lx * 0.26, p.y + 3.35, p.z + lz * 0.26),
            0.33,
            0.37,
            0.33,
            color,
        ));
    }
}

// A home block and slot are the permanent citizen ID. The clock alone recovers
// the trip after a save, or for any number of observers. Indoor time is omitted.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Walker {
    x: f32,
    z: f32,
    yaw: f32,
    walking: bool,
}
fn trip(path: &[(f32, f32)], mut meters: f32) -> Option<Walker> {
    if meters < 0. {
        return None;
    }
    for edge in path.windows(2) {
        let (x, z) = edge[0];
        let (dx, dz) = (edge[1].0 - x, edge[1].1 - z);
        let length = dx.hypot(dz);
        if meters < length {
            return Some(Walker {
                x: x + dx * meters / length,
                z: z + dz * meters / length,
                yaw: dx.atan2(dz),
                walking: true,
            });
        }
        meters -= length;
    }
    None
}
fn resident(i: i32, j: i32, id: u32, t: u64) -> Option<Walker> {
    let now = env::minutes(t) as f32 + (t % 450) as f32 / 450.;
    // The clerk and express courier belong only to the rail roster.
    if i == 0 && j == 0 && id < 8 {
        if id == 0 {
            return None;
        }
        let start = 350. + id as f32 * 0.36;
        let leave = 350. + commute::sale(id as u64) as f32 / 450.;
        let end = 17.5 - id as f32;
        let path = [(8., 8.), (24., 8.), (24., end)];
        let length = 16. + end - 8.;
        let progress = if now < leave {
            ((now - start) * 19.).min(length)
        } else {
            length - (now - leave) * 19.
        };
        if progress == length {
            return Some(Walker {
                x: 24.,
                z: end,
                yaw: 0.,
                walking: false,
            });
        }
        let mut w = trip(&path, progress)?;
        if now >= leave {
            w.yaw += PI;
        }
        return Some(w);
    }
    let seed = ((i + 62) * 101 + j + 49) as u32;
    let hash = (seed * 64 + id).wrapping_mul(0x9e3779b9);
    let hash = hash ^ (hash >> 16);
    let lane = 7.45 + (hash % 5) as f32 * 0.26;
    let home = 16. + ((hash >> 8) % 48) as f32;
    let dest = 15. + ((hash >> 16) % 50) as f32;
    let station = j == 0 && i % 6 == 0 && id < 20;
    // Local couriers have repeated rounds while commuters keep one daily shift.
    let courier = id >= 40;
    let start = if courier {
        ((now + (hash % 24) as f32) / 24.).floor() * 24. - (hash % 24) as f32
    } else if station {
        345. + (id % 12) as f32 * 0.94
    } else {
        match id % 4 {
            0 => 340. + (hash % 45) as f32,
            1 => 390. + (hash % 175) as f32,
            2 => 640. + (hash % 200) as f32,
            _ => 925. + (hash % 190) as f32,
        }
    };
    if courier {
        // Decide once per round, not every frame: a shower cannot erase a trip in progress.
        let elapsed = (env::minutes(t) - start.max(0.) as u32) as u64 * 450 + t % 450;
        if !(330.0..1320.).contains(&start)
            || (id.is_multiple_of(2)
                && env::rain_at(t.saturating_sub(elapsed), i as f32 * 80., j as f32 * 80.))
        {
            return None;
        }
    }
    let back = start
        + if courier {
            12.
        } else if station {
            600.
        } else {
            240. + (hash % 65) as f32
        };
    let speed = 18. + (hash % 7) as f32;
    let path = [
        (home, lane),
        (lane, lane),
        (lane, if station { lane } else { dest }),
    ];
    let distance = home - lane + if station { 0. } else { dest - lane };
    let returning = now >= back;
    let progress = if returning {
        distance - (now - back) * speed
    } else {
        (now - start) * speed
    };
    let mut w = trip(&path, progress)?;
    if returning {
        w.yaw += PI;
    }
    if !station {
        for _ in 0..(hash >> 24) % 4 {
            (w.x, w.z) = (w.z, 80. - w.x);
            w.yaw += FRAC_PI_2;
        }
    }
    Some(w)
}
fn pedestrian(out: &mut Vec<Block>, p: Pos, w: Walker, id: u32, t: u64, outside: bool) {
    let coat = PAINT[id as usize % 8];
    let mut part = |y: f32, width, height, depth, color| {
        let mut b = Block::new(Pos::new(p.x, p.y + y, p.z), width, height, depth, color);
        b.yaw = w.yaw;
        out.push(b);
    };
    part(1.03, 0.53, 0.76, 0.36, coat);
    part(
        1.59,
        0.34,
        0.35,
        0.34,
        if id.is_multiple_of(2) {
            0x945c44
        } else {
            0xd49c73
        },
    );
    if outside && env::rain_at(t, p.x, p.z) {
        part(1.94, 1.12, 0.13, 1.12, coat);
    }
    let (s, k) = w.yaw.sin_cos();
    let stride = if w.walking {
        ((t % 30) as f32 * TAU / 30. + id as f32).sin() * 0.14
    } else {
        0.
    };
    for leg in [-1., 1.] {
        let mut b = Block::new(
            Pos::new(
                p.x + leg * (k * 0.14 + s * stride),
                p.y + 0.34,
                p.z + leg * (k * stride - s * 0.14),
            ),
            0.19,
            0.68,
            0.24,
            0x343448,
        );
        b.yaw = w.yaw;
        out.push(b);
    }
}

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let Some(player) = g.players.get(seat) else {
        return;
    };
    let eye = player.pos;
    commute::blocks(g, eye, out);
    for c in &g.cars {
        let d = eye.dist(c.pos);
        if d < 155. {
            vehicle(out, c, d < 65.);
        }
    }
    let cx = (eye.x / 80.).floor() as i32;
    let cz = (eye.z / 80.).floor() as i32;
    for i in cx - 2..=cx + 2 {
        for j in cz - 2..=cz + 2 {
            let x = i as f32 * 80.;
            let z = j as f32 * 80.;
            if (eye.x - x).hypot(eye.z - z) < 100. {
                signals(out, g.tick, x, z);
            }
            if !(-62..62).contains(&i)
                || !(-49..49).contains(&j)
                || (eye.x - x - 40.).hypot(eye.z - z - 40.) > 145.
            {
                continue;
            }
            for id in 0..56 {
                if let Some(w) = resident(i, j, id, g.tick) {
                    let p = ground(x + w.x, z + w.z);
                    if eye.dist(p) < 90. {
                        pedestrian(out, p, w, id, g.tick, true);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Player;
    #[test]
    fn parked_and_traffic_indices_are_stable() {
        let mut g = Game {
            cars: cars(),
            ..Default::default()
        };
        assert!(g.cars.len() < 150);
        let before = g.cars.clone();
        tick(&mut g, &[]);
        assert_eq!(before.len(), g.cars.len());
        for (a, b) in before.iter().zip(&g.cars) {
            assert_eq!(a.color, b.color);
            if !a.traffic {
                assert_eq!(a.pos, b.pos);
            }
        }
        assert!(
            before
                .iter()
                .zip(&g.cars)
                .any(|(a, b)| a.traffic && a.pos != b.pos)
        );
    }
    #[test]
    fn seat_follows_turn_and_stops_for_parked_car() {
        let mut g = Game {
            cars: vec![
                Car {
                    pos: ground(0., 20.),
                    ..Default::default()
                },
                Car {
                    pos: ground(0., 30.),
                    ..Default::default()
                },
            ],
            players: vec![Player {
                car: Some(0),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut gas = Input {
            forward: 1.,
            ..Default::default()
        };
        for _ in 0..75 {
            tick(&mut g, &[gas]);
        }
        assert!((25.0..25.81).contains(&g.cars[0].pos.z));
        assert!(!overlaps(&g.cars[0], &g.cars[1]));
        gas.forward = -1.;
        gas.turn = 1.;
        for _ in 0..15 {
            tick(&mut g, &[gas]);
        }
        assert_ne!(g.players[0].yaw, 0.);
        assert_eq!(g.players[0].pos, g.cars[0].pos);
        assert_eq!(g.players[0].yaw, g.cars[0].yaw);
    }
    #[test]
    fn red_holds_then_releases() {
        let mut c = Car {
            pos: ground(2., -9.),
            traffic: true,
            ..Default::default()
        };
        for t in 300..600 {
            autopilot(&mut c, t, 1.);
            assert_eq!(c.pos.z, -9.);
        }
        for t in 600..690 {
            autopilot(&mut c, t, 1.);
        }
        assert!(c.pos.x > 2.);
        assert_eq!(c.yaw, FRAC_PI_2);
    }
    #[test]
    fn trains_block_grade_crossings_but_not_overpasses() {
        let car = Car {
            pos: ground(0., 2.),
            ..Default::default()
        };
        assert!(rail_conflict(&car, &[crate::transit::train_pos(0, 0)]));
        assert!(!rail_conflict(&car, &[Pos::new(0., 6.45, 2.)]));
        let mut g = Game {
            cars: cars(),
            ..Default::default()
        };
        for t in 0..600 {
            g.tick = t;
            tick(&mut g, &[]);
            for car in g.cars.iter().filter(|c| c.traffic) {
                assert!(car.pos.z.abs() > 7. && (car.pos.x + 480.).abs() > 7.);
            }
        }
    }
    #[test]
    fn bakery_queue_does_not_clone_the_clerk() {
        assert!(resident(0, 0, 0, 2400).is_none());
        assert!(!resident(0, 0, 1, 2400).unwrap().walking);
    }
}
