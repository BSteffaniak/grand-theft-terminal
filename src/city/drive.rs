//! Units: metres, seconds and radians. Car.pos is the sprung body's nominal
//! ground point; velocities are in its yaw frame. Wheel order FL, FR, RL, RR.
use super::*;
const G: f32 = 9.81;
const R: f32 = 0.34;
const TRACK: f32 = 0.81;
#[derive(Clone, Copy)]
struct Spec {
    mass: f32,
    axle: f32,
    length: f32,
    power: f32,
    lock: f32,
    grip: f32,
    cg: f32,
}
// Stable fleet handles, not paint, select the mechanical package.
fn spec(id: usize) -> Spec {
    match id % 3 {
        1 => Spec {
            mass: 1920.,
            axle: 1.62,
            length: 2.48,
            power: 96000.,
            lock: 0.49,
            grip: 0.93,
            cg: 0.82,
        },
        2 => Spec {
            mass: 1380.,
            axle: 1.39,
            length: 2.22,
            power: 207000.,
            lock: 0.53,
            grip: 1.19,
            cg: 0.43,
        },
        _ => Spec {
            mass: 1110.,
            axle: 1.26,
            length: 2.05,
            power: 91000.,
            lock: 0.61,
            grip: 1.04,
            cg: 0.54,
        },
    }
}
impl Spec {
    fn arm(self, i: usize) -> (f32, f32) {
        (
            if i.is_multiple_of(2) { -TRACK } else { TRACK },
            if i < 2 { self.axle } else { -self.axle },
        )
    }
    fn inertia(self) -> f32 {
        self.mass * (self.length * self.length + 0.95 * 0.95) / 3.
    }
    fn lock_at(self, v: f32) -> f32 {
        self.lock / (1. + 0.008 * v * v)
    }
}
#[derive(Clone, Copy)]
struct Patch {
    y: f32,
    mu: f32,
    drag: f32,
}
fn patch(p: Pos, t: u64) -> Patch {
    let (dry, drag) = world::surface(p.x, p.z);
    let wet = env::wet(t, p.x, p.z);
    Patch {
        y: world::drive_height(p.x, p.z, p.y),
        mu: dry * (1. - wet * 0.36),
        drag,
    }
}
fn point(c: &Car, x: f32, y: f32, z: f32) -> Pos {
    let v = Pos::new(x, y, z).rotated(c.yaw, c.pitch, c.roll);
    Pos::new(c.pos.x + v.x, c.pos.y + v.y, c.pos.z + v.z)
}
fn supports(c: &Car, s: Spec, sample: impl Fn(Pos) -> Patch) -> [Patch; 4] {
    std::array::from_fn(|i| {
        let (x, z) = s.arm(i);
        sample(point(c, x, 0., z))
    })
}
fn slopes(w: &[Patch; 4], s: Spec) -> (f32, f32) {
    let [a, b, c, d] = w.map(|q| q.y);
    (
        ((a - c + b - d) / (4. * s.axle)).clamp(-0.85, 0.85).asin(),
        ((b - a + d - c) / (4. * TRACK)).clamp(-0.8, 0.8).asin(),
    )
}
pub(super) fn settle(c: &mut Car, id: usize) {
    let s = spec(id);
    let w = supports(c, s, |p| Patch {
        y: world::drive_height(p.x, p.z, p.y),
        mu: 0.,
        drag: 0.,
    });
    if w.iter()
        .all(|q| q.y.is_finite() && (q.y - c.pos.y).abs() < 2.)
    {
        (c.pitch, c.roll) = slopes(&w, s);
        c.pos.y = w.iter().map(|q| q.y).sum::<f32>() * 0.25;
        for (i, q) in w.iter().enumerate() {
            let (x, z) = s.arm(i);
            c.suspension[i] = (q.y - point(c, x, 0., z).y).clamp(-0.19, 0.19);
        }
    }
}

// Solve in acceleration units (forces divided by total mass). Spring preload
// supports a quarter of the car. Drooped wheels cannot propel or brake it.
fn integrate(c: &mut Car, s: Spec, input: Input, w: [Patch; 4], dt: f32) {
    let gas = input.forward.clamp(-1., 1.);
    let lock = s.lock_at(c.speed);
    let turn = (input.turn + input.strafe).clamp(-1., 1.);
    c.steer = approach(
        c.steer,
        lock * turn,
        dt * if turn == 0. { 5.2 } else { 3.6 },
    );
    let braking = gas * c.speed < 0.;
    let gear = if c.speed < 10. {
        1.
    } else if c.speed < 21. {
        0.87
    } else {
        0.75
    };
    let engine = if braking || input.handbrake || (gas < 0. && c.speed < -9.) {
        0.
    } else {
        gas * (s.power / s.mass / c.speed.abs().max(4.)).min(
            gear * if gas < 0. {
                3.5
            } else if input.run {
                7.5
            } else {
                4.6
            },
        )
    };
    let mut loads = [0.; 4];
    let mut bottom = f32::NEG_INFINITY;
    for (i, q) in w.iter().enumerate() {
        let (x, z) = s.arm(i);
        let y = point(c, x, 0., z).y;
        let gap = if q.y.is_finite() { q.y - y } else { -1. };
        bottom = bottom.max(gap - 0.24);
        let stroke = gap.clamp(-0.19, 0.19);
        let rate = ((stroke - c.suspension[i]) / dt).clamp(-2., 2.);
        c.suspension[i] = stroke;
        if gap > -0.19 {
            loads[i] = (G * 0.25 + 40. * stroke + 2.45 * rate + 105. * (stroke - 0.13).max(0.))
                .clamp(0., 13.);
        }
    }
    for i in [0, 2] {
        let transfer =
            ((c.suspension[i] - c.suspension[i + 1]) * 6.).clamp(-loads[i], loads[i + 1]);
        if loads[i] > 0. && loads[i + 1] > 0. {
            loads[i] += transfer;
            loads[i + 1] -= transfer;
        }
    }
    let load = loads.iter().sum::<f32>();
    let (grade, bank) = if w.iter().all(|q| q.y.is_finite()) {
        slopes(&w, s)
    } else {
        (c.pitch, c.roll)
    };
    let (mut fx, mut fz, mut torque, mut nose, mut side) = (0., 0., 0., 0., 0.);
    let mut grip = 0.;
    let mut spin = 0.;
    for (i, q) in w.iter().enumerate() {
        let (x, z) = s.arm(i);
        let normal = loads[i];
        nose += normal * z;
        side += normal * x;
        let rear = i >= 2;
        let skid = rear && input.handbrake;
        let (a, b) = if rear { (0., 1.) } else { c.steer.sin_cos() };
        let vx = c.lateral + c.yaw_rate * z;
        let vz = c.speed - c.yaw_rate * x;
        let along = vz * b + vx * a;
        let across = vx * b - vz * a;
        // Loaded tyres supply both the cornering force and yaw damping.
        let budget = normal * q.mu * s.grip * 1.18;
        grip += budget;
        let budget = if skid { budget * 0.38 } else { budget };
        let brake = if skid {
            4.5
        } else if braking {
            gas.abs() * if rear { 2.9 } else { 4.6 }
        } else {
            0.
        };
        let drag = (q.drag
            + if gas == 0. {
                (0.36 * along.abs()).min(1.35) + 0.052 * along.abs()
            } else {
                0.
            })
            * 0.25;
        let demand = if rear { engine * 0.5 } else { 0. };
        let longitudinal = demand - along.signum() * (brake + drag).min(along.abs() / (4. * dt));
        // City Racer retains lateral authority even under full power. Here
        // traction control trades thrust for it inside the friction circle;
        // locking the rear wheels explicitly disables that intervention.
        let angle = across.atan2(along.abs().max(1.6));
        let peak = if rear { 0.085 } else { 0.105 };
        let corner = -budget * (angle / peak).clamp(-1., 1.);
        let reserve = if skid {
            0.
        } else {
            corner * if rear { 0.96 } else { 0.82 }
        };
        let available = (budget * budget - reserve * reserve).max(0.).sqrt();
        let thrust = longitudinal.clamp(-available, available);
        let remaining = (budget * budget - thrust * thrust).max(0.).sqrt();
        // Cap low-speed correction at the impulse that removes slip. This
        // matters for the coarser traffic step as well as parking manoeuvres.
        let limit = remaining.min(across.abs() / (4. * dt));
        let lateral = corner.clamp(-limit, limit);
        let right = lateral * b + thrust * a;
        let forward = thrust * b - lateral * a;
        fx += right;
        fz += forward;
        torque += right * z - forward * x;
        if !skid {
            spin += along
                + if demand != 0. {
                    (longitudinal - thrust) * 1.4
                } else {
                    0.
                };
        }
    }
    // Implicit rotational damping: balance suspension and tyre moments at the
    // contact arms. No independent visual lean added to the physical pose.
    c.pitch = (c.pitch + dt * (nose + s.cg * fz) / (15. * s.axle * s.axle)).clamp(-1., 1.);
    c.roll = (c.roll + dt * (side + s.cg * fx) / (16. * TRACK * TRACK)).clamp(-0.86, 0.86);
    let supported = (load / G).min(1.);
    c.vertical += dt * (load - G);
    // Limit the predicted drop, not the last frame’s compression.
    let rise = c.vertical * dt;
    c.pos.y += rise.max(bottom);
    if bottom > rise {
        c.vertical = c.vertical.max(0.);
    }
    let mut v =
        c.speed + dt * (fz - G * grade.sin() * supported - 0.00085 * c.speed * c.speed.abs());
    let mut u = c.lateral + dt * (fx - G * bank.sin() * supported);
    if braking && v * c.speed <= 0. {
        v = 0.;
    }
    if input.handbrake && v.hypot(u) < 0.15 && supported > 0.5 {
        v = 0.;
        u = 0.;
        c.yaw_rate = 0.;
    }
    if (gas == 0. || braking) && supported > 0.5 && v.abs() < 0.012 {
        v = 0.;
    }
    if u.abs() < 0.003 && supported > 0.5 {
        u = 0.;
    }
    let damping = if input.handbrake {
        0.35
    } else if turn == 0. {
        4.8
    } else {
        1.55
    };
    let contact = (grip / G).min(1.);
    c.yaw_rate = ((c.yaw_rate + dt * torque * s.mass / s.inertia())
        / (1. + dt * damping * contact))
        .clamp(-3.5, 3.5);
    // On release, settle the last few cm/s without arresting a downhill roll.
    if gas == 0.
        && contact > 0.5
        && grade.abs() < 0.025
        && bank.abs() < 0.025
        && v.hypot(u) < 0.1
        && c.yaw_rate.abs() < 0.15
    {
        v = 0.;
        u = 0.;
        c.yaw_rate = 0.;
    }
    let dy = c.yaw_rate * dt;
    let (sn, cs) = dy.sin_cos();
    c.speed = (v * cs + u * sn).clamp(-65., 65.);
    c.lateral = (u * cs - v * sn).clamp(-55., 55.);
    c.yaw = (c.yaw + dy).rem_euclid(TAU);
    let (sn, cs) = c.yaw.sin_cos();
    c.pos.x += dt * (c.speed * sn + c.lateral * cs);
    c.pos.z += dt * (c.speed * cs - c.lateral * sn);
    c.spin = (c.spin + dt * spin / (4. * R)).rem_euclid(TAU);
}

// Pure pursuit around the block containing the lane. Both near and distant
// traffic use the same controls; only contact resolution changes with range.
fn pilot(c: &Car, t: u64) -> Input {
    let x = c.pos.x;
    let z = c.pos.z;
    let dx = x.rem_euclid(80.) - 40.;
    let dz = z.rem_euclid(80.) - 40.;
    let (s, k) = if dx.abs() > dz.abs() {
        (0., -dx.signum())
    } else {
        (dz.signum(), 0.)
    };
    let d = 40. - dx * s - dz * k;
    let across = dx * k - dz * s + 38.;
    let advance = (d - 2.).min(8.);
    let right = 8. - advance - across;
    let angle = (advance * s + right * k).atan2(advance * k - right * s);
    let turn = ((angle - c.yaw + PI).rem_euclid(TAU) - PI) * 2.4;
    // Leave a margin for finite braking response and a wet approach.
    let stop = d >= 8. && light(t, grid(x + s * d), grid(z + k * d), k != 0.) != Light::Green;
    let mut target = if d < 16. || turn.abs() > 0.35 {
        4.3f32
    } else {
        10.
    };
    if stop {
        target = target.min(((d - 9.25).max(0.) * 5.).sqrt());
    }
    Input {
        forward: ((target - c.speed) * 0.8).clamp(-1., 1.),
        turn: turn.clamp(-1., 1.),
        handbrake: target == 0.,
        ..Default::default()
    }
}

// Separating-axis contact, normal points from b to a. Resolve against the
// projected midpoint of the contacting faces instead of a centre-speed reset.
#[derive(Clone, Copy)]
struct Hit {
    nx: f32,
    nz: f32,
    depth: f32,
}
fn contact(a: &Car, sa: Spec, b: &Car, sb: Spec) -> Option<Hit> {
    let dx = a.pos.x - b.pos.x;
    let dz = a.pos.z - b.pos.z;
    if dx.abs() > 5.5 || dz.abs() > 5.5 || (a.pos.y - b.pos.y).abs() > 1.8 {
        return None;
    }
    let (u, v) = a.yaw.sin_cos();
    let (s, k) = b.yaw.sin_cos();
    let mut best = Hit {
        nx: 0.,
        nz: 0.,
        depth: 10.,
    };
    for (nx, nz) in [(u, v), (v, -u), (s, k), (k, -s)] {
        let offset = dx * nx + dz * nz;
        let depth = sa.length * (u * nx + v * nz).abs()
            + sb.length * (s * nx + k * nz).abs()
            + 0.95 * ((v * nx - u * nz).abs() + (k * nx - s * nz).abs())
            - offset.abs();
        if depth <= 0. {
            return None;
        }
        if depth < best.depth {
            best = Hit {
                nx: nx * offset.signum(),
                nz: nz * offset.signum(),
                depth,
            };
        }
    }
    Some(best)
}
fn impulse(c: &mut Car, s: Spec, h: Hit, arm: f32, j: f32) {
    let (sn, cs) = c.yaw.sin_cos();
    c.speed += j * (sn * h.nx + cs * h.nz) / s.mass;
    c.lateral += j * (cs * h.nx - sn * h.nz) / s.mass;
    c.yaw_rate = (c.yaw_rate + j * arm / s.inertia()).clamp(-3.5, 3.5);
}
fn velocity(c: &Car, h: Hit, arm: f32) -> f32 {
    let (sn, cs) = c.yaw.sin_cos();
    c.speed * (sn * h.nx + cs * h.nz) + c.lateral * (cs * h.nx - sn * h.nz) + arm * c.yaw_rate
}
fn collide(a: &mut Car, sa: Spec, b: &mut Car, sb: Spec, h: Hit) {
    let arm = 0.5 * ((b.pos.z - a.pos.z) * h.nx - (b.pos.x - a.pos.x) * h.nz);
    let into = velocity(a, h, arm) - velocity(b, h, -arm);
    let inv = 1. / sa.mass + 1. / sb.mass;
    let j = (-1.09 * into / (inv + arm * arm * (1. / sa.inertia() + 1. / sb.inertia()))).max(0.);
    impulse(a, sa, h, arm, j);
    impulse(b, sb, h, -arm, -j);
    let tangent = Hit {
        nx: h.nz,
        nz: -h.nx,
        ..h
    };
    let drag =
        ((velocity(b, tangent, 0.) - velocity(a, tangent, 0.)) / inv).clamp(-0.26 * j, 0.26 * j);
    impulse(a, sa, tangent, 0., drag);
    impulse(b, sb, tangent, 0., -drag);
    let correction = (h.depth + 0.001).min(0.45) / inv;
    a.pos.x += h.nx * correction / sa.mass;
    a.pos.z += h.nz * correction / sa.mass;
    b.pos.x -= h.nx * correction / sb.mass;
    b.pos.z -= h.nz * correction / sb.mass;
}
fn blocked(p: Pos) -> bool {
    p.x.abs() > 4960. || p.z.abs() > 3920. || world::solid(p)
}
fn wall(c: &mut Car, old: &Car, s: Spec, trains: &[Pos]) {
    let train = rail_conflict(c, trains);
    for (x, z) in [
        (0., 1.),
        (-1., 1.),
        (1., 1.),
        (0., -1.),
        (-1., -1.),
        (1., -1.),
        (-1., 0.),
        (1., 0.),
        (-1., 0.55),
        (1., 0.55),
        (-1., -0.55),
        (1., -0.55),
    ] {
        let p = point(c, x * 0.94, 0.62, z * s.length);
        if !train && !blocked(p) {
            continue;
        }
        let prev = point(old, x * 0.94, 0.62, z * s.length);
        if !train && blocked(prev) {
            continue;
        }
        let dx = p.x - prev.x;
        let dz = p.z - prev.z;
        let mut nx = if !train && blocked(Pos::new(p.x, p.y, prev.z)) {
            -dx.signum()
        } else {
            0.
        };
        let mut nz = if !train && blocked(Pos::new(prev.x, p.y, p.z)) {
            -dz.signum()
        } else {
            0.
        };
        if nx == 0. && nz == 0. {
            nx = -dx;
            nz = -dz;
        }
        let len = nx.hypot(nz).max(0.00001);
        nx /= len;
        nz /= len;
        let h = Hit { nx, nz, depth: 0. };
        let arm = (p.z - c.pos.z) * nx - (p.x - c.pos.x) * nz;
        let j = (-1.05 * velocity(c, h, arm) / (1. / s.mass + arm * arm / s.inertia())).max(0.);
        impulse(c, s, h, arm, j);
        let tangent = Hit {
            nx: nz,
            nz: -nx,
            ..h
        };
        impulse(
            c,
            s,
            tangent,
            0.,
            (-velocity(c, tangent, 0.) * s.mass).clamp(-0.22 * j, 0.22 * j),
        );
        let depth = (-(dx * nx + dz * nz)).max(0.) + 0.001;
        c.pos.x += nx * depth;
        c.pos.z += nz * depth;
        break;
    }
}

fn substeps(c: &Car) -> usize {
    (c.speed.hypot(c.lateral) * DT / 0.24).ceil().clamp(4., 10.) as usize
}

pub(super) fn step(g: &mut Game, inputs: &[Input], trains: &[Pos]) {
    for id in 0..g.cars.len() {
        let driver = g.players.iter().position(|p| p.car == Some(id));
        let c = &g.cars[id];
        let s = spec(id);
        let near = driver.is_some() || g.players.iter().any(|p| p.pos.dist(c.pos) < 115.);
        let parked = driver.is_none() && !c.traffic;
        // A parked car sleeps only after suspension rebound has settled.
        if parked
            && c.speed.abs() + c.lateral.abs() + c.yaw_rate.abs() + c.vertical.abs() < 0.025
            && (c.pos.y - world::drive_height(c.pos.x, c.pos.z, c.pos.y)).abs() < 0.05
        {
            continue;
        }
        let input = if let Some(i) = driver {
            inputs.get(i).copied().unwrap_or_default()
        } else if parked {
            Input {
                handbrake: true,
                ..Default::default()
            }
        } else {
            pilot(c, g.tick)
        };
        let steps = if near || parked { substeps(c) } else { 1 };
        let dt = DT / steps as f32;
        let mut car = c.clone();
        if driver.is_some() {
            car.traffic = false;
        }
        for _ in 0..steps {
            let old = car.clone();
            let w = supports(&car, s, |p| patch(p, g.tick));
            integrate(&mut car, s, input, w, dt);
            if near || parked || car.pos.x.abs() > 4956. || car.pos.z.abs() > 3916. {
                wall(&mut car, &old, s, trains);
            }
            for (j, b) in g.cars.iter_mut().enumerate() {
                if j == id || (b.pos.x - car.pos.x).abs() > 5.5 {
                    continue;
                }
                if let Some(h) = contact(&car, s, b, spec(j)) {
                    collide(&mut car, s, b, spec(j), h);
                }
            }
        }
        g.cars[id] = car;
    }
    for p in &mut g.players {
        if let Some(c) = p.car.and_then(|i| g.cars.get(i)) {
            p.pos = c.pos;
            p.yaw = c.yaw;
        }
    }
}

pub(super) fn vehicle(out: &mut Vec<Block>, c: &Car, id: usize, near: bool) {
    let s = spec(id);
    let van = id % 3 == 1;
    let roof = if van {
        2.18
    } else if id % 3 == 2 {
        1.34
    } else {
        1.54
    };
    use crate::model::Shape::{Bevel, Chassis, Glass, Roof};
    let mut part = |shape, x, y, z, w, h, d, color| {
        out.push(
            Block::part(
                c.pos,
                Pos::new(x, y, z),
                Pos::new(w, h, d),
                color,
                c.yaw,
                c.pitch,
                c.roll,
            )
            .shaped(shape),
        )
    };
    let coupe = id % 3 == 2;
    let glass_length = if coupe { 2.88 } else { 2.61 };
    let center = if van { 0.42 } else { -0.15 };
    part(Chassis, 0., 0.755, 0., 1.89, 0.48, s.length * 2., c.color);
    part(Bevel, 0., 0.43, 0., 1.82, 0.27, 2. * s.axle - 0.85, c.color);
    part(
        Glass,
        0.,
        (roof + 0.94) / 2.,
        center,
        1.76,
        roof - 0.94,
        glass_length,
        0x49718a,
    );
    part(
        Roof,
        0.,
        roof,
        center - 0.045 * glass_length,
        1.48,
        0.115,
        glass_length * 0.61,
        c.color,
    );
    if van {
        part(Bevel, 0., 1.54, -1.23, 1.84, 1.36, 2.21, c.color);
    }
    if near {
        part(Bevel, 0., 0.68, s.length, 0.85, 0.17, 0.045, 0x182231);
        part(Bevel, 0., 0.72, -s.length, 0.36, 0.13, 0.045, 0xeedab4);
        if coupe {
            part(
                Roof,
                0.,
                1.025,
                -s.length + 0.22,
                1.63,
                0.09,
                0.24,
                0x292737,
            );
        }
        for side in [-1., 1.] {
            part(
                Bevel,
                side * 0.59,
                0.79,
                s.length - 0.01,
                0.45,
                0.12,
                0.08,
                0xfff1b2,
            );
            part(
                Bevel,
                side * 0.59,
                0.78,
                -s.length + 0.01,
                0.49,
                0.135,
                0.08,
                if c.speed < 0. { 0xffeece } else { 0xff3727 },
            );
            part(
                Bevel,
                0.,
                0.48,
                side * (s.length - 0.16),
                1.8,
                0.22,
                0.32,
                0x343744,
            );
            part(
                Bevel,
                side * 0.94,
                1.05,
                center + 0.73,
                0.245,
                0.115,
                0.18,
                c.color,
            );
            part(
                Bevel,
                side * 0.81,
                (roof + 0.94) / 2.,
                center - 0.2,
                0.15,
                roof - 0.94,
                0.105,
                0x23303e,
            );
            part(
                Bevel,
                side * 0.914,
                0.38,
                0.,
                0.06,
                0.075,
                2. * s.axle - 0.83,
                0x293445,
            );
        }
    }
    for i in 0..4 {
        let (x, z) = s.arm(i);
        let y = R + c.suspension[i];
        let mut tire = Block::part(
            c.pos,
            Pos::new(x, y, z),
            Pos::new(0.30, 2. * R, 2. * R),
            0x191922,
            c.yaw,
            c.pitch,
            c.roll,
        );
        // Compose the steered axle with the body, not a second world yaw.
        let steer = if i < 2 { c.steer } else { 0. };
        let rotate = |p: Pos| p.rotated(steer, 0., 0.).rotated(c.yaw, c.pitch, c.roll);
        let forward = rotate(Pos::new(0., 0., 1.));
        let axle = rotate(Pos::new(1., 0., 0.));
        tire.yaw = forward.x.atan2(forward.z);
        tire.pitch = forward.y.clamp(-1., 1.).asin();
        tire.roll = axle.y.atan2(rotate(Pos::new(0., 1., 0.)).y);
        tire.wheel = true;
        out.push(tire);
        if near {
            let mut hub = Block::part(
                tire.pos,
                Pos::new(0.16 * x.signum(), 0., 0.),
                Pos::new(0.04, 0.4, 0.4),
                0xaaaeb2,
                tire.yaw,
                tire.pitch,
                tire.roll,
            );
            hub.wheel = true;
            out.push(hub);
            let (sn, cs) = c.spin.sin_cos();
            out.push(Block::part(
                hub.pos,
                Pos::new(0.023 * x.signum(), 0.12 * cs, 0.12 * sn),
                Pos::new(0.025, 0.07, 0.07),
                0x343444,
                tire.yaw,
                tire.pitch,
                tire.roll,
            ));
        }
    }
}

#[cfg(test)]
#[path = "drive_tests.rs"]
mod tests;
