//! Street simulation. Car indices are save/seat handles; never compact the fleet.
mod commute;
mod drive;
mod drive_streets;
mod life;
use crate::{
    env,
    model::{Block, Car, Game, Input, Pos},
    world,
};
pub use commute::passengers;
use drive_streets::streets;
pub(crate) use life::{curb, jade_reserved, motor_rider};
pub use life::{street_prompt, street_ride};
use std::f32::consts::{PI, TAU};

const DT: f32 = 1. / 30.;
const PAINT: [u32; 8] = [
    0xca4938, 0x33a69d, 0xf2b846, 0x4778af, 0xf3e7cd, 0x774a75, 0x668149, 0x424452,
];
fn ground(x: f32, z: f32) -> Pos {
    Pos::new(x, world::height(x, z), z)
}
pub fn cars() -> Vec<Car> {
    let mut fleet = Vec::with_capacity(141);
    drive::seed_routes(&mut fleet);
    for (i, c) in fleet.iter_mut().enumerate() {
        drive::settle(c, i);
    }
    fleet
}

#[derive(PartialEq, Debug, Clone, Copy)]
enum Light {
    Green,
    Amber,
    Red,
}
fn approach(v: f32, target: f32, step: f32) -> f32 {
    v + (target - v).clamp(-step, step)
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
        let (rx, rz) = if (20..25).contains(&(id % (crate::transit::TRAIN_COUNT / 2))) {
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
    life::advance(g);
    // Sample train bounds once, outside the per-car loop.
    let trains: [Pos; crate::transit::TRAIN_COUNT] =
        std::array::from_fn(|id| crate::transit::train_pos(g.tick, id));
    drive::step(g, inputs, &trains);
}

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
// The opening bakery queue is tied to the shop doorway and the delivery clock.
fn bakery(id: u32, t: u64) -> Option<Walker> {
    if id == 0 {
        return None;
    }
    let now = env::minutes(t) as f32 + (t % 450) as f32 / 450.;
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
    Some(w)
}

// The commuter renderer already culls at 90 metres; include carriage detail.
fn pedestrian(out: &mut Vec<Block>, p: Pos, w: Walker, id: u32, t: u64, outside: bool) {
    draw_person(out, p, w, id, t, outside, true);
}
fn draw_person(
    out: &mut Vec<Block>,
    p: Pos,
    w: Walker,
    id: u32,
    t: u64,
    outside: bool,
    near: bool,
) {
    let phase = (t % 30) as f32 * TAU / 30. + (id % 31) as f32;
    crate::people::person(out, p, w.yaw, id, phase, w.walking, near);
    if outside && env::rain_at(t, p.x, p.z) {
        out.push(Block::part(
            p,
            Pos::new(0., 1.94, 0.),
            Pos::new(1.12, 0.13, 1.12),
            PAINT[id as usize % 8],
            w.yaw,
            0.,
            0.,
        ));
    }
}

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let Some(player) = g.players.get(seat) else {
        return;
    };
    let eye = player.pos;
    life::blocks(g, eye, out);
    life::ride_blocks(g, seat, out);
    commute::blocks(g, eye, out);
    for (id, c) in g.cars.iter().enumerate() {
        let d = eye.dist(c.pos);
        if d < 155. {
            drive::fleet_vehicle(out, g, id, d < 65.);
        }
    }
    streets().render(eye, g, out);
    if eye.dist(ground(24., 18.)) < 110. {
        for id in 1..8 {
            if let Some(w) = bakery(id, g.tick) {
                let p = ground(w.x, w.z);
                let d = eye.dist(p);
                if d < 90. {
                    draw_person(out, p, w, 16 + id, g.tick, true, d < 38.);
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
    fn seat_follows_turn_and_transfers_momentum_to_parked_car() {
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
        assert!(g.cars[1].pos.z > 30.);
        assert!(g.cars[1].pos.z - g.cars[0].pos.z > 4.4);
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
        assert!(bakery(0, 2400).is_none());
        assert!(!bakery(1, 2400).unwrap().walking);
    }
}
