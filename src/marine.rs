//! Called after normal foot yaw, before walking/driving. A true return consumes input.
//! Only the ocean uses this datum; Mill Creek and ferry traffic keep their local tide.
use crate::{
    model::{Block, Game, Input, Player, Pos},
    world,
};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
mod chart;
mod craft;
#[cfg(test)]
mod tests;
mod view;
use chart::{BAYS, Bay};
use craft::Boat;

const DT: f32 = 1. / 30.;
const FLOAT: f32 = -1.15; // feet, not eye level

fn depth(p: Pos) -> f32 {
    // The terrain's ocean flag starts at the deep contour. Include its
    // submerged beach, but not inland cuts, tunnels or the controlled port.
    if p.x < 5140. && p.z > -8240. {
        return 0.;
    }
    let d = -world::height(p.x, p.z);
    if d >= 8. && !world::ocean(p.x, p.z) {
        return 0.;
    }
    d.max(0.)
}
fn immersed(p: &Player) -> bool {
    p.train.is_none() && !p.perched && p.pos.y <= 0. && depth(p.pos) > 0.
}

/// Suppress the standing avatar only where blocks supplies a replacement.
pub fn mounted(g: &Game, i: usize) -> bool {
    let p = &g.players[i];
    p.car.is_none() && (Boat::rider(g, i).is_some() || (immersed(p) && depth(p.pos) >= -FLOAT))
}

fn reset(p: &mut Player) {
    p.gait = Default::default();
    p.vertical_speed = 0.;
    p.jump_floor = None;
    p.perched = false;
    p.drift = [0.; 2];
}

fn escape(g: &mut Game, i: usize, id: usize, cmd: Input) -> bool {
    let Some(car) = g.cars.get_mut(id) else {
        return false;
    };
    let d = depth(car.pos);
    if d == 0. || car.pos.y > 0. {
        return false;
    }
    // Tyres retain authority in the shallows, but lose momentum progressively.
    let drag = 1. - 0.09 * d.min(1.);
    car.speed *= drag;
    car.lateral *= drag;
    if d < -FLOAT && cmd.action != 'e' {
        return false;
    }
    car.traffic = false;
    car.speed = 0.;
    car.lateral = 0.;
    car.yaw_rate = 0.;
    car.vertical = 0.;
    let p = &mut g.players[i];
    reset(p);
    p.car = None;
    p.pos = car.pos;
    let (s, c) = car.yaw.sin_cos();
    let exit = Pos::new(car.pos.x + 1.6 * c, 0., car.pos.z - 1.6 * s);
    if exit.x.abs() <= 10000. && exit.z.abs() <= 9000. && depth(exit) > 0. {
        p.pos = exit;
    }
    p.pos.y = FLOAT.max(-depth(p.pos));
    p.say(g.tick, "Car flooded · swim to shore · hold Space to dive");
    true
}

fn swim(p: &mut Player, cmd: Input, tick: u64) {
    let origin = p.pos;
    let d = depth(origin);
    let speed = if d < -FLOAT {
        2.3
    } else if cmd.run {
        4.5
    } else {
        2.6
    };
    let step = speed * DT / cmd.forward.hypot(cmd.strafe).max(1.);
    let delta = Pos::new(cmd.strafe * step, 0., cmd.forward * step).rotated(p.yaw, 0., 0.);
    let next = Pos::new(
        (origin.x + delta.x).clamp(-10000., 10000.),
        origin.y,
        (origin.z + delta.z).clamp(-9000., 9000.),
    );
    if depth(next) == 0. {
        // Let the terrain solver own the actual transition back to dry support.
        p.pos = world::walk(Pos { y: -d, ..origin }, delta.x, delta.z, tick);
    } else {
        p.pos = next;
    }
    let bed = -depth(p.pos);
    if bed == 0. {
        reset(p);
        return;
    }
    if p.gait.airborne || p.jump_floor.is_some() {
        reset(p);
    }
    p.drift = [0.; 2];
    if bed > FLOAT {
        p.pos.y = bed;
        p.vertical_speed = 0.;
        p.step_gait(origin, false);
    } else {
        // Vertical speed is saved on the player. A damped rise settles at the
        // waterline without oscillation; press down against it to sound the bed.
        let target = if cmd.handbrake {
            -4.5
        } else {
            ((FLOAT - p.pos.y) * 5.).clamp(-3., 3.5)
        };
        p.vertical_speed += (target - p.vertical_speed) * 0.25;
        p.pos.y = (p.pos.y + p.vertical_speed * DT).clamp(bed, 0.);
        if p.pos.y == bed {
            p.vertical_speed = p.vertical_speed.max(0.);
        }
    }
}

pub fn ride(g: &mut Game, i: usize, cmd: Input) -> bool {
    if let Some(boat) = Boat::rider(g, i) {
        boat.drive(g, i, cmd);
        return true;
    }
    Boat::release_stale(g, i);
    let p = &g.players[i];
    if let Some(id) = p.car {
        return escape(g, i, id, cmd);
    }
    if p.train.is_some() || p.perched {
        return false;
    }
    if !p.gait.airborne && matches!(cmd.action, 'e' | 'f') && chart::interact(g, i, cmd.action) {
        return true;
    }
    if !immersed(&g.players[i]) {
        return false;
    }
    swim(&mut g.players[i], cmd, g.tick);
    true
}

pub fn prompt(g: &Game, i: usize) -> Option<String> {
    let p = &g.players[i];
    if p.train.is_some() || p.perched || p.gait.airborne {
        return None;
    }
    if p.car.is_some() {
        return immersed(p).then(|| "Shallows · E escape before flooding".into());
    }
    if let Some(boat) = Boat::rider(g, i) {
        return Some(boat.prompt(g, i));
    }
    if let Some(text) = chart::hint(g, i) {
        return Some(text);
    }
    if !immersed(p) {
        return None;
    }
    let mode = if depth(p.pos) < -FLOAT {
        "Wade"
    } else if p.pos.y < -1.6 {
        "Dive · release Space to rise"
    } else {
        "Swim · hold Space to dive"
    };
    Some(format!(
        "{mode} · {:.1}m · {}",
        -p.pos.y,
        chart::course(g, i)
    ))
}

pub fn blocks(g: &Game, i: usize, out: &mut Vec<Block>) {
    view::draw(g, i, out);
}
