//! Units: metres, seconds and radians. Car.pos is the sprung body's nominal
//! ground point; velocities are in its yaw frame. Wheel order FL, FR, RL, RR.
use super::*;
#[path = "drive_state.rs"]
mod state;
use state::Dynamics;
const G: f32 = 9.81;
const R: f32 = 0.34;
#[path = "drive_catalog.rs"]
mod catalog;
#[path = "drive_controls.rs"]
mod controls;
#[path = "drive_fleet.rs"]
mod fleet;
pub(super) use fleet::HEADWAY;
#[path = "drive_handling.rs"]
mod handling;
use handling::Mode;
#[derive(Clone, Copy)]
struct Spec {
    mode: Mode,
    track: f32,
    mass: f32,
    axle: f32,
    length: f32,
    power: f32,
    drive_ratio: f32,
    lock: f32,
    grip: f32,
    cg: f32,
    wheel_inertia: f32, // kg m²
    front_drive: f32,
}
// Stable fleet handles, not paint, select the mechanical package.
fn spec(id: usize) -> Spec {
    catalog::model(id).spec
}
// Garage packages change both the low-speed torque limit and peak power.
// Keep geometry, mass and reverse unchanged for parked cars and collisions.
fn tuned(g: &Game, id: usize) -> Spec {
    let mut s = spec(id);
    if let Some(i) = g.players.iter().position(|p| p.car == Some(id)) {
        s.mode = controls::mode(g, i);
    }
    let (drive, grip) = match state::package(g, id, "service/tune/") {
        1 => (1.25, 0.85),
        2 => (0.80, 1.18),
        _ => return s,
    };
    s.drive_ratio = drive;
    s.power *= drive;
    s.grip *= grip;
    s
}

impl Spec {
    const fn width(self) -> f32 {
        (self.track + 0.14).max(0.36)
    }
    fn arm(self, i: usize) -> (f32, f32) {
        (
            if i.is_multiple_of(2) {
                -self.track
            } else {
                self.track
            },
            if i < 2 { self.axle } else { -self.axle },
        )
    }
    // Ackermann rack: both front wheels aim around one rear-axle centre.
    // Return sin/cos directly for the tyre solver, including straight ahead.
    fn steering(self, i: usize, steer: f32) -> (f32, f32) {
        if i >= 2 || steer == 0. {
            return (0., 1.);
        }
        let (sn, cs) = steer.sin_cos();
        let forward = cs - self.arm(i).0 * sn / (2. * self.axle);
        let scale = (forward * forward + sn * sn).sqrt().recip();
        (sn * scale, forward * scale)
    }
    fn inertia(self) -> f32 {
        self.mass * (self.length * self.length + self.width().powi(2)) / 3.
    }
    fn lock_at(self, v: f32) -> f32 {
        // Street retains rack travel at road speed. Simulation (including
        // pilots) keeps the original speed-sensitive steering stops.
        let falloff = if self.mode == Mode::Street {
            0.006
        } else {
            0.008
        };
        self.lock / (1. + falloff * v * v)
    }
}
#[derive(Clone, Copy)]
struct Patch {
    y: f32,
    mu: f32,
    drag: f32,
}
fn patch(p: Pos, t: u64) -> Patch {
    let (y, material) = world::tyre_contact(p);
    let mut wet = env::wet(t, p.x, p.z);
    if wet > 0. && env::covered(Pos::new(p.x, y, p.z)) {
        wet = 0.;
    }
    let (mu, drag) = material.contact(wet);
    Patch { y, mu, drag }
}

#[test]
fn combined_patch_matches_independent_weather_probes() {
    for p in [
        Pos::new(0., 0., 120.),
        Pos::new(0., 5., 120.),
        Pos::new(-84., -4., -32.),
        Pos::new(40., 0., 40.),
        Pos::new(4680., 5.8, 100.),
    ] {
        for tick in [0, 3000, 7200] {
            let y = world::drive_height(p.x, p.z, p.y);
            let mut wet = env::wet(tick, p.x, p.z);
            if wet > 0. && env::covered(Pos::new(p.x, y, p.z)) {
                wet = 0.;
            }
            let (mu, drag) = world::wet_surface(p.x, p.z, wet);
            let q = patch(p, tick);
            assert_eq!(
                [q.y, q.mu, q.drag].map(f32::to_bits),
                [y, mu, drag].map(f32::to_bits),
                "{p:?} tick={tick}"
            );
        }
    }
}

#[test]
fn sheltered_tyres_stay_dry_below_a_wet_deck() {
    let base = world::height(0., 120.);
    let lower = Pos::new(0., base, 120.);
    let deck = Pos::new(0., base + 5., 120.);
    assert_eq!(patch(lower, 0).mu, patch(lower, 3000).mu);
    assert!(patch(deck, 3000).mu < patch(deck, 0).mu);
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
// Sweep the leading arc of a rolling tyre along its actual path (including
// sideslip and yaw). The outer probe reaches the 24 cm substep travel bound;
// a narrow lip between wheel centres can therefore load the spring. Keep the
// layer hint at the wheel, and never climb a wall or bridge above the axle.
fn rolling_supports(
    c: &Car,
    s: Spec,
    sample: impl Fn(Pos) -> Patch,
    height: impl Fn(Pos) -> f32,
) -> [Patch; 4] {
    let (sn, cs) = c.yaw.sin_cos();
    std::array::from_fn(|i| {
        let (x, z) = s.arm(i);
        let p = point(c, x, 0., z);
        let mut q = sample(p);
        let right = c.lateral + c.yaw_rate * z;
        let forward = c.speed - c.yaw_rate * x;
        let speed = right.hypot(forward);
        if speed < 0.05 || !q.y.is_finite() {
            return q;
        }
        let dx = (right * cs + forward * sn) / speed;
        let dz = (forward * cs - right * sn) / speed;
        for d in [0.08, 0.16, 0.24] {
            let at = Pos::new(p.x + dx * d, p.y, p.z + dz * d);
            let y = height(at);
            let support = y - (R - (R * R - d * d).sqrt());
            if y <= p.y + R && support > q.y {
                q = sample(at);
                q.y = support;
            }
        }
        q
    })
}
fn slopes(w: &[Patch; 4], s: Spec) -> (f32, f32) {
    let [a, b, c, d] = w.map(|q| q.y);
    (
        ((a - c + b - d) / (4. * s.axle)).clamp(-0.85, 0.85).asin(),
        ((b - a + d - c) / (4. * s.track.max(0.1)))
            .clamp(-0.8, 0.8)
            .asin(),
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

// Integrate the wheel torque and tyre spring together (backward Euler).
// I/R² is the inertial mass seen at the tread. In the linear region,
// F = cap * (omega_new*R - along) / peak; beyond it the wheel can run
// away, but the road impulse is still bounded by the friction circle.
fn traction(
    tread: &mut f32,
    along: f32,
    request: f32,
    cap: f32,
    inertia: f32,
    powered: bool,
) -> f32 {
    let peak = 0.12 * along.abs().max(1.);
    let free = *tread + request / inertia;
    let force = (free - along) * inertia * cap / (cap + inertia * peak);
    let mut thrust = force.clamp(-cap, cap);
    let mut next = free - thrust / inertia;
    if cap > 0. {
        if powered && force.abs() > cap {
            // Progressive traction control. Keep some overspeed on loose ground.
            let excess = ((next - along).abs() - peak)
                .max(0.)
                .min(0.68 * along.abs().max(2.));
            thrust *= 1. - 0.18 * excess / along.abs().max(2.);
            next = along + force.signum() * (peak + excess);
        } else if !powered && request * along < 0. && force * along < 0. {
            // ABS releases brake torque before the tread reverses.
            next = along + (next - along).clamp(-peak, peak);
        }
    }
    *tread = next.clamp(-105., 105.);
    thrust
}

// Solve in acceleration units (forces divided by total mass). Spring preload
// supports a quarter of the car. Drooped wheels cannot propel or brake it.
fn advance(c: &mut Car, d: &mut Dynamics, s: Spec, input: Input, w: [Patch; 4], dt: f32) {
    let gas = input.forward.clamp(-1., 1.);
    let turn = (input.turn + input.strafe).clamp(-1., 1.);
    handling::steer(c, s, input, dt);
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
                7.5 * s.drive_ratio
            } else {
                4.6 * s.drive_ratio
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
        // A stepped height sample must not deliver a full-speed damper hit
        // when crawling over a kerb. Bound closing rate by wheel approach
        // plus body descent, so a vertical landing still uses full damping.
        let speed = (c.speed - c.yaw_rate * x).hypot(c.lateral + c.yaw_rate * z);
        let descent = -(c.vertical + d.pitch_rate * z + d.roll_rate * x);
        let closing = (speed.min(2.) + descent.max(0.)).clamp(0.25, 6.);
        let rate = ((stroke - c.suspension[i]) / dt).clamp(-2., closing);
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
    #[cfg(test)]
    {
        d.loads = loads.map(|a| a * s.mass);
    }
    let load = loads.iter().sum::<f32>();
    // A drop below full extension is not a ramp. A dangling axle must
    // not contribute a fictitious downhill thrust from the valley floor.
    let (grade, bank) = if w
        .iter()
        .enumerate()
        .all(|(i, q)| q.y.is_finite() && c.suspension[i] > -0.19)
    {
        slopes(&w, s)
    } else {
        (c.pitch, c.roll)
    };
    let (mut fx, mut fz, mut torque, mut nose, mut side) = (0., 0., 0., 0., 0.);
    let mut grip = 0.;
    let mut spin = 0.;
    let lateral_grip = handling::cornering(s, c.speed, input.handbrake);
    for (i, q) in w.iter().enumerate() {
        let (x, z) = s.arm(i);
        let normal = loads[i];
        nose += normal * z;
        side += normal * x;
        let rear = i >= 2;
        let skid = rear && input.handbrake;
        let (a, b) = s.steering(i, c.steer);
        let vx = c.lateral + c.yaw_rate * z;
        let vz = c.speed - c.yaw_rate * x;
        // Lift the steering direction into the support plane. Construct
        // its perpendicular there, not on the horizontal map. Each axle's
        // crossfall and each side's grade can differ over a crown or lip.
        // Disconnected samples must not tilt the remaining contact patch.
        let slope = |other: usize, span: f32, fallback: f32| {
            if span != 0. && normal > 0. && loads[other] > 0. {
                ((q.y - w[other].y) / span).clamp(-0.85, 0.85)
            } else {
                fallback
            }
        };
        let sx = slope(i ^ 1, 2. * x, bank.sin());
        let sz = slope(i ^ 2, 2. * z, grade.sin());
        let up = sx * a + sz * b;
        let inv = (1. + up * up).sqrt().recip();
        let normal_y = (1. + sx * sx + sz * sz).sqrt().recip();
        let (tx, tz) = (a * inv, b * inv);
        let (rx, rz) = (
            (b + sz * up) * inv * normal_y,
            -(a + sx * up) * inv * normal_y,
        );
        let vy = vx * sx + vz * sz;
        let along = vx * tx + vz * tz + vy * up * inv;
        let across = vx * rx + vz * rz + vy * (sx * rx + sz * rz);
        // Loaded tyres supply both the cornering force and yaw damping.
        let budget = normal * normal_y * q.mu * s.grip * 1.18;
        grip += budget;
        let budget = if skid { budget * 0.38 } else { budget };
        let brake = if skid {
            4.5
        } else if braking {
            gas.abs() * if rear { 2.9 } else { 4.6 }
        } else {
            0.
        };
        let drag = (q.drag * normal * (4. / G)
            + if gas == 0. {
                (0.36 * along.abs()).min(1.35) + 0.052 * along.abs()
            } else {
                0.
            })
            * 0.25;
        let demand = engine
            * 0.5
            * if rear {
                1. - s.front_drive
            } else {
                s.front_drive
            };
        // Bearing and engine losses cannot drive a free wheel backwards
        // in flight. Apply brake torque to tread speed, not chassis speed.
        let longitudinal = if normal == 0. {
            let inv_dt_mass = s.wheel_inertia / (R * R * s.mass * dt);
            demand - d.tread[i].signum() * (brake + 0.015).min(d.tread[i].abs() * inv_dt_mass)
        } else {
            demand - along.signum() * (brake + drag).min(along.abs() / (4. * dt))
        };
        // City Racer retains lateral authority even under full power. Here
        // traction control trades thrust for it inside the friction circle;
        // locking the rear wheels explicitly disables that intervention.
        // Camber thrust from body roll relative to the wheel's crossfall.
        let camber = c.roll - sx.atan();
        let angle = across.atan2(along.abs().max(1.6)) + 0.07 * camber * (along.abs() / 3.).min(1.);
        let peak = if rear { 0.085 } else { 0.105 };
        let corner = -budget * (angle / peak).clamp(-1., 1.);
        // Sliding rubber opposes the patch velocity, not just forward
        // motion. Reserve some lateral force as sideslip builds, so a
        // sustained handbrake rotates the car without an unrecoverable spin.
        let reserve = if skid {
            -budget * across / along.hypot(across).max(1.)
        } else {
            corner * if rear { 0.96 } else { 0.82 }
        };
        let available = (budget * budget - reserve * reserve).max(0.).sqrt();
        let inertia = s.wheel_inertia / (R * R * s.mass * dt);
        let thrust = if skid {
            d.tread[i] = 0.;
            -along.signum() * available.min(along.abs() / (4. * dt))
        } else {
            traction(
                &mut d.tread[i],
                along,
                longitudinal,
                available,
                inertia,
                demand != 0.,
            )
        };
        #[cfg(test)]
        {
            d.slip[i] = (d.tread[i] - along) / along.abs().max(1.);
        }
        d.phase[i] = (d.phase[i] + dt * d.tread[i] / R).rem_euclid(TAU);
        spin += d.tread[i];
        let remaining = (budget * budget - thrust * thrust).max(0.).sqrt();
        // Cap low-speed correction at the impulse that removes slip. This
        // matters for the coarser traffic step as well as parking manoeuvres.
        // Stretch only the lateral axis of the friction ellipse. No extra
        // acceleration, stopping power or traction on unloaded wheels.
        let limit = (remaining * lateral_grip).min(across.abs() / (4. * dt));
        let lateral = if skid { reserve } else { corner * lateral_grip }.clamp(-limit, limit);
        let right = lateral * rx + thrust * tx;
        let forward = thrust * tz + lateral * rz;
        fx += right;
        fz += forward;
        torque += right * z - forward * x;
    }
    // Moments divided by mass about the sprung body's principal axes.
    // Damper force already acts at each corner. A small bearing loss only
    // acts under load; in flight angular momentum carries through the crest.
    let bearing = 1. + dt * 1.6 * (load / G).min(1.);
    let pitch_inertia = (s.length * s.length + s.cg * s.cg) / 3.;
    let roll_inertia = (s.width().powi(2) + s.cg * s.cg) / 3.;
    d.pitch_rate =
        ((d.pitch_rate + dt * (nose + s.cg * fz) / pitch_inertia) / bearing).clamp(-4., 4.);
    d.roll_rate = ((d.roll_rate + dt * (side + s.cg * fx) / roll_inertia) / bearing).clamp(-5., 5.);
    // A bike has two coincident contact pairs, not a sprung track. Balance
    // into the bend; retain angular momentum when both tyres are airborne.
    if s.track == 0. && load > 0. {
        let lean = (c.speed * c.yaw_rate / G).atan().clamp(-0.74, 0.74);
        d.roll_rate = approach(d.roll_rate, (c.roll - lean) * -9., dt * 45.).clamp(-3., 3.);
    }
    c.pitch = (c.pitch + dt * d.pitch_rate).clamp(-1., 1.);
    c.roll = (c.roll + dt * d.roll_rate).clamp(-0.86, 0.86);
    let supported = (load / G).min(1.);
    c.vertical += dt * (load - G);
    // In linear travel, opposite spring deflections from pitch and roll
    // cancel. Summing four rounded loads can still excite tiny heave on
    // level ground. Settle that mode alone, leaving angular rebound live.
    if c.vertical.abs() < 1e-5
        && loads.iter().all(|&n| n > 0.)
        && c.suspension.iter().all(|&stroke| stroke < 0.13)
    {
        let equilibrium = w.iter().map(|q| q.y).sum::<f32>() * 0.25;
        if (c.pos.y - equilibrium).abs() < 1e-6 {
            c.pos.y = equilibrium;
            c.vertical = 0.;
        }
    }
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
    // Static hold must have enough loaded rubber to oppose downhill gravity.
    // A velocity dead zone alone pins cars even on grades with no grip.
    let slope_force = G * supported * grade.sin().hypot(bank.sin());
    if input.handbrake && v.hypot(u) < 0.15 && supported > 0.5 && grip >= slope_force {
        v = 0.;
        u = 0.;
        c.yaw_rate = 0.;
    }
    if braking && supported > 0.5 && v.abs() < 0.012 && grip >= slope_force {
        v = 0.;
    }
    if u.abs() < 0.003 && supported > 0.5 && grip >= slope_force {
        u = 0.;
    }
    let damping = if input.handbrake {
        0.35 + 3. * (c.yaw_rate.abs() - 1.).max(0.)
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
    handling::assist(c, s, input, grip, dt);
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

// Build directed lanes once from the same chords used by the ground mesh.
// A pose and heading identify a lane after reload; no mutable cursor per car.
struct LanePoint {
    pos: Pos,
    length: f32,
    yaw: f32,
}
#[derive(Default)]
struct Lanes {
    loops: Vec<Vec<LanePoint>>,
    bins: std::collections::HashMap<(i32, i32), Vec<(usize, usize)>>,
}
fn bin(p: Pos) -> (i32, i32) {
    ((p.x / 24.).floor() as i32, (p.z / 24.).floor() as i32)
}
pub(super) fn offset(p: Pos, a: Pos, b: Pos, side: f32, along: f32) -> Pos {
    let len = a.dist(b).max(0.001);
    let (s, k) = ((b.x - a.x) / len, (b.z - a.z) / len);
    Pos::new(p.x + k * side + s * along, 0., p.z - s * side + k * along)
}
fn clear_of_rails(p: Pos) -> bool {
    p.z.abs() > 12. && (p.z + 960.).abs() > 12. && (p.x + 480.).abs() > 12.
}
// Open roads flare from the running lane to a semicircular return.
const RETURN_RADIUS: f32 = 5.8;

impl Lanes {
    fn add(&mut self, road: &[Pos]) {
        if road.len() < 3 {
            return;
        }
        let last = road.len() - 1;
        let closed = road[0].dist(road[last]) < 0.1;
        let mut distance = vec![0.];
        for pair in road.windows(2) {
            distance.push(distance.last().unwrap() + pair[0].dist(pair[1]));
        }
        let length = distance[last];
        if length < 110. {
            return;
        }
        let first = distance.partition_point(|&d| d < 12.);
        let end_index = distance
            .partition_point(|&d| d <= length - 12.)
            .saturating_sub(1);
        let mut lane = Vec::new();
        for reverse in [false, true] {
            for n in 0..=last {
                let i = if reverse { last - n } else { n };
                let end = distance[i].min(length - distance[i]);
                if !closed && end < 12. {
                    continue;
                }
                let (a, b) = (road[i.saturating_sub(1)], road[(i + 1).min(last)]);
                let (a, b) = if reverse { (b, a) } else { (a, b) };
                let radius = if closed {
                    2.2
                } else {
                    2.2 + (RETURN_RADIUS - 2.2) * ((40. - end) / 28.).clamp(0., 1.)
                };
                lane.push(offset(road[i], a, b, radius, 0.));
                // Wrap open roads onto their opposite lane with a low speed
                // semicircle, never a straight chord between distant ends.
                let terminal = if reverse { first } else { end_index };
                if !closed && i == terminal {
                    for step in 1..12 {
                        let theta = PI * step as f32 / 12.;
                        lane.push(offset(
                            road[i],
                            a,
                            b,
                            radius * theta.cos(),
                            radius * theta.sin(),
                        ));
                    }
                }
            }
            if closed {
                self.index(std::mem::take(&mut lane));
            }
        }
        if !closed {
            self.index(lane);
        }
    }
    fn index(&mut self, lane: Vec<Pos>) {
        if lane.len() < 4 {
            return;
        }
        for (i, &p) in lane.iter().enumerate() {
            self.bins
                .entry(bin(p))
                .or_default()
                .push((self.loops.len(), i));
        }
        // Cache only the outgoing segment, including the closing edge. Keep
        // lookahead sums in traversal order rather than subtracting prefix sums.
        self.loops.push(
            lane.iter()
                .enumerate()
                .map(|(i, &pos)| {
                    let next = lane[(i + 1) % lane.len()];
                    LanePoint {
                        pos,
                        length: pos.dist(next),
                        yaw: (next.x - pos.x).atan2(next.z - pos.z),
                    }
                })
                .collect(),
        );
    }
    fn nearest(&self, c: &Car) -> Option<(&[LanePoint], usize)> {
        let (x, z) = bin(c.pos);
        let (s, k) = c.yaw.sin_cos();
        let mut best = 18. * 18.;
        let mut result = None;
        for i in x - 1..=x + 1 {
            for j in z - 1..=z + 1 {
                let Some(points) = self.bins.get(&(i, j)) else {
                    continue;
                };
                for &(route, n) in points {
                    let lane = &self.loops[route];
                    let p = lane[n].pos;
                    let dx = p.x - c.pos.x;
                    let dz = p.z - c.pos.z;
                    let distance = dx * dx + dz * dz;
                    if distance >= best {
                        continue;
                    }
                    let q = lane[(n + 1) % lane.len()].pos;
                    let dot = ((q.x - p.x) * s + (q.z - p.z) * k) / lane[n].length.max(0.001);
                    // Never relocalize onto an opposing lane just because
                    // its centre line happens to be closer at a turn.
                    if dot < 0. {
                        continue;
                    }
                    let cost = distance + 18. * (1. - dot);
                    if cost < best {
                        best = cost;
                        result = Some((lane.as_slice(), n));
                    }
                }
            }
        }
        result
    }
}
fn lanes() -> &'static Lanes {
    static MAP: std::sync::OnceLock<Lanes> = std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        let mut lanes = Lanes::default();
        for (_, road) in world::road_routes() {
            for stretch in road.split(|&p| !clear_of_rails(p)) {
                lanes.add(stretch);
            }
        }
        lanes
    })
}
fn seed_candidate(fleet: &[Car], p: Pos, yaw: f32, traffic: bool) -> Option<Car> {
    let d = world::road_distance(p.x, p.z);
    if (!traffic && life::reserved(p))
        || d > 6.01
        || (!traffic && d < 4.8)
        || (traffic && d > 3.)
        || fleet.iter().any(|c| c.pos.dist(p) < 9.)
    {
        return None;
    }
    let car = Car {
        pos: ground(p.x, p.z),
        yaw,
        speed: if traffic { 7. } else { 0. },
        traffic,
        color: PAINT[fleet.len() * 3 % 8],
        ..Default::default()
    };
    let s = spec(fleet.len());
    if [-s.width(), 0., s.width()].iter().any(|&x| {
        [-s.length, 0., s.length]
            .iter()
            .any(|&z| blocked(point(&car, x, 0.6, z)))
    }) {
        return None;
    }
    Some(car)
}
// Project the original eight pickup bays onto the nearest surveyed curb.
fn opening(fleet: &[Car], anchor: Pos) -> Option<Car> {
    let mut best = None;
    let mut distance = 32.;
    for (_, road) in world::road_routes() {
        for pair in road.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a.dist(anchor) > distance + 8. {
                continue;
            }
            for (a, b) in [(a, b), (b, a)] {
                let p = offset(a, a, b, 6., 0.);
                let d = p.dist(anchor);
                if d < distance
                    && let Some(c) = seed_candidate(fleet, p, (b.x - a.x).atan2(b.z - a.z), false)
                {
                    best = Some(c);
                    distance = d;
                }
            }
        }
    }
    best
}
pub(super) fn seed_routes(fleet: &mut Vec<Car>) {
    let loops = &lanes().loops;
    let (town, country): (Vec<_>, Vec<_>) = loops
        .iter()
        .partition(|lane| lane.iter().any(|p| world::downtown(p.pos.x, p.pos.z)));
    for id in 0..141 {
        if id < 8 {
            let along = 16. + 16. * (id / 2) as f32;
            let anchor = if id % 2 == 0 {
                ground(along, 6.)
            } else {
                ground(6., along)
            };
            if let Some(c) = opening(fleet, anchor) {
                fleet.push(c);
                continue;
            }
        }
        // Keep one driver per country pair. Check both rear-axle turning
        // radii before using the catalog preference: the large slot can
        // have a tighter parking circle than its partner.
        let traffic = match id {
            0..8 => false,
            8..23 => (id - 8) % 5 >= 2,
            23..27 => true,
            _ if id % 2 == 1 => {
                let [first, second] =
                    [spec(id), spec(id + 1)].map(|s| 2. * s.axle / s.lock.tan() <= RETURN_RADIUS);
                if first == second { id % 3 != 1 } else { first }
            }
            _ => !fleet[id - 1].traffic,
        };
        let urban = id < 27;
        let routes = if urban { &town } else { &country };
        let slot = if urban { id } else { (id - 27) / 2 };
        let start = if !urban && routes.len() > 57 {
            slot * routes.len() / 57
        } else {
            slot
        };
        let car = routes
            .iter()
            .copied()
            .cycle()
            .skip(start)
            .take(routes.len())
            .chain(loops.iter())
            .find_map(|lane| {
                let begin = (id * 173 + lane.len() / 3) % lane.len();
                (0..lane.len().min(96)).find_map(|n| {
                    let i = (begin + n * 7) % lane.len();
                    let a = lane[i].pos;
                    let b = lane[(i + 1) % lane.len()].pos;
                    if lane[i].length < 0.01 {
                        return None;
                    }
                    let p = if traffic { a } else { offset(a, a, b, 3.3, 0.) };
                    if !clear_of_rails(p)
                        || world::downtown(p.x, p.z) != urban
                        || streets().crossings.iter().any(|j| j.center.dist(p) < 14.)
                    {
                        return None;
                    }
                    seed_candidate(fleet, p, lane[i].yaw, traffic)
                })
            });
        fleet.push(car.expect("survey must supply a clear bay for each stable fleet ID"));
    }
}
fn follow(c: &Car, lane: &[LanePoint], i: usize) -> Input {
    let mut length = 0.;
    let mut aim = None;
    let mut angle = 0f32;
    for n in 0..lane.len() {
        let edge = &lane[(i + n) % lane.len()];
        length += edge.length;
        if length >= 5. && aim.is_none() {
            aim = Some(lane[(i + n + 1) % lane.len()].pos);
        }
        if edge.length > 0.01 {
            let yaw = edge.yaw;
            angle = angle.max(((yaw - c.yaw + PI).rem_euclid(TAU) - PI).abs());
        }
        if length > 18. {
            break;
        }
    }
    let p = aim.unwrap_or(lane[i].pos);
    let angle_to = (p.x - c.pos.x).atan2(p.z - c.pos.z);
    let turn = ((angle_to - c.yaw + PI).rem_euclid(TAU) - PI) * 3.4;
    let target = if angle > 0.65 { 3.1 } else { 12. - angle * 11. };
    Input {
        turn: turn.clamp(-1., 1.),
        forward: ((target - c.speed) * 0.8).clamp(-1., 1.),
        ..Default::default()
    }
}

fn pilot(c: &Car, t: u64) -> Input {
    let Some((lane, i)) = lanes().nearest(c) else {
        return Input {
            handbrake: true,
            ..Default::default()
        };
    };
    let mut cmd = follow(c, lane, i);
    for junction in &streets().crossings {
        if let Some(limit) = junction.limit(c, t) {
            cmd.forward = cmd.forward.min(((limit - c.speed) * 0.8).clamp(-1., 1.));
            cmd.handbrake |= limit == 0.;
        }
    }
    cmd
}

// Separating-axis contact, normal points from b to a. Resolve against the
// projected midpoint of the contacting faces instead of a centre-speed reset.
#[derive(Clone, Copy)]
struct Hit {
    nx: f32,
    nz: f32,
    depth: f32,
}
// A rotated corner can reach the full half-diagonal along either axis.
// Compute one fleet-wide bound at compile time for the hot pair loop.
const PAIR_REACH: f32 = catalog::pair_reach();
fn contact(a: &Car, sa: Spec, b: &Car, sb: Spec) -> Option<Hit> {
    let dx = a.pos.x - b.pos.x;
    let dz = a.pos.z - b.pos.z;
    if dx.abs() > PAIR_REACH || dz.abs() > PAIR_REACH || (a.pos.y - b.pos.y).abs() > 1.8 {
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
            + sa.width() * (v * nx - u * nz).abs()
            + sb.width() * (k * nx - s * nz).abs()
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
#[test]
fn long_vans_contact_beyond_the_old_pair_cutoff() {
    let s = spec(55);
    for yaw in [0., PI / 2.] {
        let a = Car {
            yaw,
            ..Default::default()
        };
        let mut b = a.clone();
        b.pos = point(&a, 0., 0., 5.55);
        assert!(contact(&a, s, &b, s).is_some());
        b.pos = point(&a, 0., 0., 2. * s.length + 0.01);
        assert!(contact(&a, s, &b, s).is_none());
    }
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
    // The same midpoint supplies the friction arm, not the centre of mass.
    let lever = 0.5 * ((b.pos.z - a.pos.z) * tangent.nx - (b.pos.x - a.pos.x) * tangent.nz);
    let slip = velocity(b, tangent, -lever) - velocity(a, tangent, lever);
    let drag = (slip / (inv + lever * lever * (1. / sa.inertia() + 1. / sb.inertia())))
        .clamp(-0.26 * j, 0.26 * j);
    impulse(a, sa, tangent, lever, drag);
    impulse(b, sb, tangent, -lever, -drag);
    let correction = (h.depth + 0.001).min(0.45) / inv;
    a.pos.x += h.nx * correction / sa.mass;
    a.pos.z += h.nz * correction / sa.mass;
    b.pos.x -= h.nx * correction / sb.mass;
    b.pos.z -= h.nz * correction / sb.mass;
}
fn blocked(p: Pos) -> bool {
    world::solid(p) || crate::impact::rigid(p)
}

// Sweep only the accepted motion, including one-step distant traffic. The
// ordinary wall probes can straddle a trunk; project its centre onto the
// actual body instead. Do not run this from speculative driver_paths.
fn street_impact(g: &mut Game, old: &Car, car: &mut Car, s: Spec, d: &mut Dynamics) -> bool {
    let radius = s.length.hypot(s.width());
    let travel = old.pos.dist(car.pos);
    let reach = travel + radius + 1.4;
    let nearby = || world::urban::furniture::local(old.pos, reach);
    if nearby().next().is_none() {
        return false;
    }
    let turn = (car.yaw - old.yaw + PI).rem_euclid(TAU) - PI;
    // Bound corner travel below half the narrowest pole, including rotation
    // through north. Keep the accepted destination unless a rigid body stops it.
    let distance = travel.hypot(car.pos.y - old.pos.y) + radius * turn.abs();
    let steps = (distance / 0.14).ceil().clamp(1., 64.) as usize;
    let mut probe = car.clone();
    let mut safe = old.pos;
    let mut safe_yaw = old.yaw;
    let mut changed = false;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        probe.pos = Pos::new(
            old.pos.x + (car.pos.x - old.pos.x) * t,
            old.pos.y + (car.pos.y - old.pos.y) * t,
            old.pos.z + (car.pos.z - old.pos.z) * t,
        );
        probe.yaw = old.yaw + turn * t;
        let mut loose = false;
        for f in nearby() {
            let (w, h, depth) = f.size();
            let dy = probe.pos.y - f.foot.y;
            if dy + 1.45 < 0. || dy + 0.1 > h {
                continue;
            }
            let offset = Pos::new(f.foot.x - probe.pos.x, 0., f.foot.z - probe.pos.z)
                .unrotated(probe.yaw, 0., 0.);
            if f.material().is_some() {
                // A rotated fence can touch a corner even when its centre's
                // nearest point misses. Check both sets of separating axes;
                // bikes in particular are narrower than the default chassis.
                let (sin, cos) = (probe.yaw - f.yaw).sin_cos();
                let (a, b) = (sin.abs(), cos.abs());
                let local = offset.rotated(probe.yaw - f.yaw, 0., 0.);
                loose |= offset.x.abs() <= s.width() + (w * b + depth * a) * 0.5
                    && offset.z.abs() <= s.length + (w * a + depth * b) * 0.5
                    && local.x.abs() <= w * 0.5 + s.width() * b + s.length * a
                    && local.z.abs() <= depth * 0.5 + s.width() * a + s.length * b;
                continue;
            }
            let x = offset.x.clamp(-s.width(), s.width());
            let z = offset.z.clamp(-s.length, s.length);
            let edge = Pos::new(x - offset.x, 0., z - offset.z).rotated(probe.yaw, 0., 0.);
            let q = edge.unrotated(f.yaw, 0., 0.);
            if q.x.abs() > w * 0.5 + 0.08 || q.z.abs() > depth * 0.5 + 0.08 {
                continue;
            }
            let p = Pos::new(f.foot.x + edge.x, probe.pos.y + 0.62, f.foot.z + edge.z);
            if !crate::impact::rigid(p) {
                continue;
            }
            let len = edge.x.hypot(edge.z);
            if len < 0.0001 {
                continue;
            }
            let hit = Hit {
                nx: edge.x / len,
                nz: edge.z / len,
                depth: 0.,
            };
            let arm = (p.z - probe.pos.z) * hit.nx - (p.x - probe.pos.x) * hit.nz;
            let closing = -velocity(&probe, hit, arm);
            if closing <= 0. {
                continue;
            }
            let j = 1.05 * closing / (1. / s.mass + arm * arm / s.inertia());
            impulse(&mut probe, s, hit, arm, j);
            d.impact = d.impact.max(j / s.mass);
            probe.pos = safe;
            probe.yaw = safe_yaw;
            *car = probe;
            return true;
        }
        if loose && crate::impact::collide(&mut g.changes, g.tick, &mut probe, s.length, s.mass) {
            changed = true;
        }
        safe = probe.pos;
        safe_yaw = probe.yaw;
    }
    if changed {
        car.speed = probe.speed;
        car.lateral = probe.lateral;
        car.yaw_rate = probe.yaw_rate;
    }
    changed
}
fn wall(c: &mut Car, old: &Car, s: Spec, trains: &[Pos], blocked: impl Fn(Pos) -> bool) -> f32 {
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
        let p = point(c, x * (s.width() - 0.01), 0.62, z * s.length);
        if !train && !blocked(p) {
            continue;
        }
        let prev = point(old, x * (s.width() - 0.01), 0.62, z * s.length);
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
        let lever = (p.z - c.pos.z) * tangent.nx - (p.x - c.pos.x) * tangent.nz;
        let drag = -velocity(c, tangent, lever) / (1. / s.mass + lever * lever / s.inertia());
        impulse(c, s, tangent, lever, drag.clamp(-0.22 * j, 0.22 * j));
        let depth = (-(dx * nx + dz * nz)).max(0.) + 0.001;
        c.pos.x += nx * depth;
        c.pos.z += nz * depth;
        return j / s.mass;
    }
    0.
}

fn substeps(c: &Car) -> usize {
    (c.speed.hypot(c.lateral) * DT / 0.24).ceil().clamp(4., 10.) as usize
}

#[derive(Clone, Copy)]
struct RoadStep<'a> {
    s: Spec,
    tick: u64,
    dt: f32,
    full: bool,
    stopping: bool,
    trains: &'a [Pos],
}
impl RoadStep<'_> {
    fn substep(self, car: &mut Car, d: &mut Dynamics, input: &mut Input) {
        let Self {
            s,
            tick,
            dt,
            full,
            stopping,
            trains,
        } = self;
        let old = car.clone();
        let sample = |p| patch(p, tick);
        let w = if full {
            rolling_supports(car, s, sample, |p| world::drive_height(p.x, p.z, p.y))
        } else {
            supports(car, s, sample)
        };
        advance(car, d, s, *input, w, dt);
        if stopping && car.speed == 0. {
            input.forward = 0.;
            input.handbrake = true;
        }
        // Distant traffic skips the expensive perimeter solver. Don't let
        // its centre cut through a pier or a building on a bend. Slide
        // along the clear axis, keeping suspension on its prior layer.
        if !full {
            let occupied = |p: Pos| world::solid(Pos::new(p.x, p.y + 0.6, p.z));
            if occupied(car.pos) && !occupied(old.pos) {
                let along_x = Pos {
                    x: car.pos.x,
                    ..old.pos
                };
                let along_z = Pos {
                    z: car.pos.z,
                    ..old.pos
                };
                car.pos = if !occupied(along_x) {
                    along_x
                } else if !occupied(along_z) {
                    along_z
                } else {
                    car.speed = 0.;
                    car.lateral = 0.;
                    old.pos
                };
            }
        }
        if full {
            d.impact = d.impact.max(wall(car, &old, s, trains, world::solid));
        }
    }
}

// Only player controls are independent of earlier fleet updates. Compute their
// tyre and wall queries concurrently, but consume every intermediate state in
// fleet order. Any contact invalidates the remaining path of both participants.
type Path = Vec<(Car, Dynamics, Input)>;
fn driver_paths(g: &Game, inputs: &[Input], trains: &[Pos]) -> Vec<Option<Path>> {
    const MIN_JOBS: usize = 12;
    if g.players.len() < MIN_JOBS {
        return Vec::new();
    }
    let mut jobs: Vec<_> = g
        .players
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let id = p.car?;
            g.cars.get(id)?;
            Some((id, inputs.get(i).copied().unwrap_or_default(), Vec::new()))
        })
        .collect();
    if jobs.len() < MIN_JOBS {
        return Vec::new();
    }
    const MAX_WORKERS: usize = 6;
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_WORKERS);
    if workers == 1 {
        return Vec::new();
    }
    let chunk = jobs.len().div_ceil(workers);
    #[cfg(test)]
    let mut trace = crate::net::workers::Scope::<MAX_WORKERS>::start();
    std::thread::scope(|scope| {
        #[cfg(test)]
        let mut slots = trace.as_mut().map(|t| t.slots());
        for batch in jobs.chunks_mut(chunk) {
            #[cfg(test)]
            let slot = slots.as_mut().map(|s| s.next().unwrap());
            // Thread pressure is not a simulation error; an unstarted batch
            // simply takes the ordinary serial path.
            let _ = std::thread::Builder::new().spawn_scoped(scope, move || {
                #[cfg(test)]
                let timer = slot.map(|s| s.start());
                for (id, input, path) in batch {
                    let mut car = g.cars[*id].clone();
                    let mut d = Dynamics::read(g, *id);
                    car.traffic = false;
                    let steps = substeps(&car);
                    let road = RoadStep {
                        s: tuned(g, *id),
                        tick: g.tick,
                        dt: DT / steps as f32,
                        full: true,
                        stopping: input.forward * car.speed < 0.,
                        trains,
                    };
                    path.reserve(steps);
                    for _ in 0..steps {
                        road.substep(&mut car, &mut d, input);
                        path.push((car.clone(), d, *input));
                    }
                }
                #[cfg(test)]
                if let Some(timer) = timer {
                    timer.finish();
                }
            });
        }
    });
    #[cfg(test)]
    if let Some(trace) = trace {
        trace.finish();
    }
    let mut paths = vec![None; g.cars.len()];
    for (id, _, path) in jobs {
        if !path.is_empty() {
            paths[id].get_or_insert(path);
        }
    }
    paths
}

pub(super) fn step(g: &mut Game, inputs: &[Input], trains: &[Pos]) {
    let inputs = controls::update(g, inputs);
    let paths = driver_paths(g, &inputs, trains);
    resolve(g, &inputs, trains, paths);
}

fn resolve(g: &mut Game, inputs: &[Input], trains: &[Pos], paths: Vec<Option<Path>>) {
    resolve_fleet(g, inputs, trains, paths, fleet::Fleet::new(&g.cars));
}

fn resolve_fleet(
    g: &mut Game,
    inputs: &[Input],
    trains: &[Pos],
    mut paths: Vec<Option<Path>>,
    mut fleet: fleet::Fleet,
) {
    let service = life::vehicles(g);
    // Five scheduled rounds fit inline. Keep the exact snapshot (including
    // empty slots) if regional responders extend it.
    let rounds = life::curb::dispatch::round_bodies(g);
    let mut district = std::borrow::Cow::Borrowed(&rounds[..]);
    for body in life::curb::dispatch::responders(g) {
        district.to_mut().push(body);
    }
    for id in 0..g.cars.len() {
        let driver = g.players.iter().position(|p| p.car == Some(id));
        let c = &g.cars[id];
        let s = if driver.is_some() {
            tuned(g, id)
        } else {
            Spec {
                mode: Mode::Simulation,
                ..spec(id)
            }
        };
        let near = driver.is_some() || g.players.iter().any(|p| p.pos.dist(c.pos) < 115.);
        let parked = driver.is_none() && !c.traffic;
        let mut d = Dynamics::read(g, id);
        // A parked car sleeps only after suspension rebound has settled.
        if parked
            && d.pitch_rate.abs() + d.roll_rate.abs() < 0.025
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
            life::govern_fleet(g, id, pilot(c, g.tick), &district, fleet.nearby(c.pos, 0))
        };
        let steps = if near || parked { substeps(c) } else { 1 };
        let dt = DT / steps as f32;
        let mut car = c.clone();
        // Keep a full authority sample at zero between braking and reverse.
        // Otherwise the sign can change inside one tick, depending on substeps.
        let stopping = input.forward * c.speed < 0.;
        let mut input = input;
        if driver.is_some() {
            car.traffic = false;
        }
        let road = RoadStep {
            s,
            tick: g.tick,
            dt,
            full: near || parked,
            stopping,
            trains,
        };
        let mut predicted = paths.get_mut(id).and_then(Option::take);
        for k in 0..steps {
            let old = car.clone();
            if let Some(path) = predicted.as_ref() {
                (car, d, input) = path[k].clone();
            } else {
                road.substep(&mut car, &mut d, &mut input);
            }
            if street_impact(g, &old, &mut car, s, &mut d) {
                predicted = None;
            }
            // Guided services hold their reservation. Resolve wheel traffic
            // against their actual oriented bodies, including across a reload.
            if car.pos.x.abs() < 42. && (5.0..85.).contains(&car.pos.z)
                || district
                    .iter()
                    .flatten()
                    .any(|(body, _)| car.pos.dist(body.pos) < 7.)
            {
                for (body, class) in service.iter().chain(district.iter()).flatten() {
                    if let Some(h) = contact(&car, s, body, spec(*class)) {
                        predicted = None;
                        let closing = velocity(&car, h, 0.);
                        if closing < -7. {
                            d.impact = d.impact.max(-closing);
                            life::incident(&mut g.changes, g.tick, car.pos);
                        }
                        car.pos.x += h.nx * h.depth;
                        car.pos.z += h.nz * h.depth;
                        if closing < 0. {
                            impulse(&mut car, s, h, 0., -closing * s.mass);
                        }
                    }
                }
            }
            let mut candidates = fleet.nearby(car.pos, 0);
            while let Some(j) = candidates.next() {
                let b = &mut g.cars[j];
                if j == id
                    || (b.pos.x - car.pos.x).abs() > PAIR_REACH
                    || (b.pos.z - car.pos.z).abs() > PAIR_REACH
                {
                    continue;
                }
                if let Some(h) = contact(&car, s, b, spec(j)) {
                    let closing = velocity(b, h, 0.) - velocity(&car, h, 0.);
                    if closing > 7. {
                        controls::damage(&mut g.changes, j, closing);
                        d.impact = d.impact.max(closing);
                        life::incident(&mut g.changes, g.tick, car.pos);
                    }
                    predicted = None;
                    if let Some(path) = paths.get_mut(j) {
                        *path = None;
                    }
                    collide(&mut car, s, b, spec(j), h);
                    fleet.record(j, b.pos);
                    // Correction can move us across a bin boundary. Resume
                    // strictly after j, just like the original ordered scan.
                    candidates = fleet.nearby(car.pos, j + 1);
                }
            }
        }
        controls::damage(&mut g.changes, id, d.impact);
        d.save(g, id, &car);
        fleet.record(id, car.pos);
        g.cars[id] = car;
    }
    for p in &mut g.players {
        if let Some(c) = p.car.and_then(|i| g.cars.get(i)) {
            p.pos = c.pos;
            p.yaw = c.yaw;
        }
    }
}

#[cfg(test)]
mod impact_tests {
    use super::*;

    fn sweep(x: f32, z: f32, y: f32) -> (Game, Car) {
        let mut g = Game::default();
        let old = Car {
            pos: Pos::new(x, y, z - 3.),
            speed: 30.,
            ..Default::default()
        };
        let mut car = old.clone();
        car.pos.z = z + 3.;
        let mut d = Dynamics::new(&car);
        let hit = street_impact(&mut g, &old, &mut car, spec(0), &mut d);
        assert_eq!(hit, y < world::height(x, z) + 1.);
        (g, car)
    }

    #[test]
    fn crossed_planter_yields_but_an_overpass_does_not_touch_it() {
        let y = world::height(22., 11.);
        let (g, car) = sweep(22., 11., y);
        assert!((27.0..30.).contains(&car.speed));
        assert_eq!(car.pos.z, 14.);
        assert!(crate::impact::top(Pos::new(22., y, 11.), &g.changes).is_none());
        let (high, car) = sweep(22., 11., y + 6.);
        assert!(high.changes.is_empty());
        assert_eq!(car.speed, 30.);
    }

    #[test]
    fn trunk_between_bumper_probes_stops_the_sweep() {
        let (g, car) = sweep(14.46, 11., world::height(14., 11.));
        assert!(g.changes.is_empty());
        assert!(car.pos.z < 9. && car.speed < 10.);
    }

    #[test]
    fn committed_hit_discards_stale_prediction() {
        let y = world::height(22., 11.);
        let mut g = Game::default();
        let mut car = Car {
            pos: Pos::new(22., y, 8.5),
            speed: 10.,
            ..Default::default()
        };
        g.cars.push(car.clone());
        let mut path = Vec::new();
        for i in 0..substeps(&car) {
            car.pos.z = if i == 0 { 8.6 } else { 50. };
            path.push((car.clone(), Dynamics::new(&car), Input::default()));
        }
        resolve(&mut g, &[], &[], vec![Some(path)]);
        assert!(g.cars[0].pos.z < 10.);
        assert!(crate::impact::top(Pos::new(22., y, 11.), &g.changes).is_none());
    }
}

#[path = "drive_view.rs"]
mod view;
pub(super) use view::vehicle;
pub(super) fn fleet_vehicle(out: &mut Vec<Block>, g: &Game, id: usize, near: bool) {
    let c = &g.cars[id];
    view::assembly(out, c, id, near, state::phases(g, id, c));
    view::livery(out, c, id, state::package(g, id, "service/stripe/"));
    view::condition(out, g, id, near);
}
#[cfg(test)]
#[path = "drive_racer.rs"]
mod racer;
#[cfg(test)]
#[path = "drive_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "drive_course.rs"]
mod course;
