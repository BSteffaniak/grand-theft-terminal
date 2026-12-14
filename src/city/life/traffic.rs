//! Service movements share the fleet's stop lines and obstruction checks.
use super::*;
use crate::city::drive_streets::Crossing;
use std::collections::BTreeMap;

mod lanes;

pub(super) const INCIDENT: &str = "service/street/incident";
pub(super) const SITE: &str = "service/street/site";
const STALL: &str = "service/street/cab-wait";
const RECOVERY: &str = "service/street/recovery";
const DEST: &str = "service/street/bay";
const TOTAL: &str = "service/street/completed";
const CAB_PATH: &[(f32, f32)] = &[
    (4.7, 40.),
    (2.2, 47.),
    (2.2, 71.),
    (2.7, 74.),
    (4., 76.),
    (6., 77.3),
    (9., 77.8),
    (25., 77.8),
    (32., 75.3),
];
const FLOUR: &[(f32, f32)] = &[(2.2, 11.), (2.2, 17.), (4.7, 24.)];
const END: i32 = 320;
// 0.2 m per tick: nose past the stop line through rear axle clear of Jade.
pub(super) const TURN: std::ops::RangeInclusive<i32> = 142..=235;
pub(super) fn turn_clear(g: &Game) -> bool {
    (142..=if get(g, SOUTH) != 0 { 285 } else { 252 })
        .step_by(5)
        .all(|n| {
            let p = moving_cab(g, n).pos;
            !occupied(g, p, 3.6)
                && !g.players.iter().enumerate().any(|(i, q)| {
                    !riding(g, i) && p.dist(q.pos) < 2. && (p.y - q.pos.y).abs() < 1.8
                })
        })
}
const ARRIVE: i32 = 80;
const UNLOAD: i32 = 260;
pub(super) fn junction() -> Crossing {
    static JADE: std::sync::OnceLock<Crossing> = std::sync::OnceLock::new();
    *JADE.get_or_init(|| {
        *streets()
            .crossings
            .iter()
            .find(|j| jade(j.center))
            .expect("Meridian / Jade signal")
    })
}
fn jade(p: Pos) -> bool {
    p.x.abs() < 1. && (p.z - 80.).abs() < 1.
}
pub(super) fn recovering(g: &Game) -> bool {
    get(g, RECOVERY) > 0
}
pub(super) fn request(g: &mut Game) {
    if get(g, WALK) == 0 && get(g, RECOVERY) == 0 {
        set(g, WALK, 345);
    }
}
pub(super) fn walk_now(g: &Game) -> bool {
    (46..=255).contains(&get(g, WALK)) && !jade_reserved(g)
}
pub(in crate::city) fn override_light(g: &Game, p: Pos, base: Light) -> Light {
    if !jade(p) {
        return base;
    }
    // A committed turn reserves the conflict area until the tail exits.
    if jade_reserved(g) {
        return Light::Red;
    }
    if get(g, WALK) == 0 {
        return base;
    }
    if get(g, WALK) > 315 && base != Light::Red {
        Light::Amber
    } else {
        Light::Red
    }
}
fn north_green(g: &Game) -> bool {
    let j = junction();
    let axis = usize::from(j.headings[0].cos().abs() < 0.8);
    override_light(g, j.center, j.light(g.tick, axis)) == Light::Green
}
pub(super) fn red_cycle(g: &Game, p: Pos, q: Pos) -> bool {
    (p.x.abs() < 12.)
        && ((p.z < 71. && q.z >= 71.) || (p.z > 89. && q.z <= 89.))
        && !north_green(g)
        && !walk_now(g)
}
pub(super) fn occupied(g: &Game, p: Pos, r: f32) -> bool {
    g.cars
        .iter()
        .any(|c| (p.y - c.pos.y).abs() < 2. && c.pos.dist(p) < r)
}
fn active_cab(g: &Game) -> Option<Car> {
    if get(g, RIDER) > 0 {
        Some(moving_cab(g, get(g, TAXI)))
    } else {
        (!occupied(g, ground(4.7, 40.), 3.)).then(|| cab(0))
    }
}
pub(in crate::city) fn vehicles(g: &Game) -> [Option<(Car, usize)>; 5] {
    let van_progress = get(g, VAN);
    let park = get(g, PARK);
    [
        active_cab(g).map(|c| (c, 0)),
        (van_progress > 0).then(|| (van(van_progress), 1)),
        (park > 0).then(|| (parking(g, park), 2)),
        response::medic(g).map(|c| (c, 1)),
        response::collector(g).map(|c| (c, 1)),
    ]
}
pub(super) fn service_obstacle(g: &Game, p: Pos) -> bool {
    if curb::dispatch::vehicles(g)
        .into_iter()
        .flatten()
        .any(|(c, _)| p.dist(c.pos) < 2.8 && (p.y - c.pos.y).abs() < 2.)
    {
        return true;
    }
    if p.x.abs() > 44. || !(8.0..88.).contains(&p.z) {
        return false;
    }
    vehicles(g)
        .into_iter()
        .flatten()
        .any(|(c, _)| p.dist(c.pos) < 2.5 && (p.y - c.pos.y).abs() < 2.)
}
fn pose(path: &[(f32, f32)], s: f32) -> Car {
    let w = trip(path, s.max(0.)).unwrap_or_else(|| {
        let &(x, z) = path.last().unwrap();
        let (a, b) = path[path.len() - 2];
        Walker {
            x,
            z,
            yaw: (x - a).atan2(z - b),
            walking: false,
        }
    });
    Car {
        pos: ground(w.x, w.z),
        yaw: w.yaw,
        ..Default::default()
    }
}
pub(super) fn pickup(g: &Game, p: Pos) -> bool {
    near(p, PICKUP) && allocation(ground(4.7, 24.), env::minutes(g.tick)) == Some(Use::Parking)
}
pub(super) fn cab(n: i32) -> Car {
    // Negative progress: deadhead, load at the bakery, then merge into
    // the same northbound approach as the standing rank at tick 37.
    if n <= -80 {
        return pose(FLOUR, (n + 160) as f32 * 0.17);
    }
    pose(CAB_PATH, n as f32 * 0.2)
}
fn moving_cab(g: &Game, n: i32) -> Car {
    if get(g, SOUTH) != 0 {
        // Westbound from the far side of the Jade shelter, then left
        // across the box into the southbound Meridian lane.
        let z = south_stop(g).1;
        return pose(
            &[
                (40., 84.7),
                (33., 82.2),
                (9., 82.2),
                (5., 81.5),
                (2., 80.),
                (-0.6, 77.),
                (-2.2, 72.),
                (-2.2, z + 7.),
                (-4.7, z),
            ],
            n as f32 * 0.2,
        );
    }
    if (-79..37).contains(&n) && (n < 0 || get(g, BAKERY) != 0) {
        pose(&[(4.7, 24.), (2.2, 31.), (2.2, 47.)], (n + 80) as f32 * 0.2)
    } else {
        cab(n)
    }
}
pub(super) const BAKERY: &str = "service/street/cab-origin";
pub(super) fn end_trip(g: &mut Game, i: usize, done: bool) {
    let south = get(g, SOUTH);
    let destination = if south != 0 {
        south_stop(g)
    } else {
        (32., 72.4)
    };
    set(g, SOUTH, 0);
    let origin = if south != 0 {
        ARCADE
    } else if get(g, BAKERY) != 0 {
        PICKUP
    } else {
        RANK
    };
    set(g, BAKERY, 0);
    let p = &mut g.players[i];
    if done {
        p.cash -= FARE;
        p.pos = ground(destination.0, destination.1);
        p.say(
            g.tick,
            match south {
                1 => "Meridian West · $6",
                2 => "First Rise West · $6",
                _ => "Jade Arcade · $6",
            },
        );
    } else {
        p.pos = ground(origin.0, origin.1);
        p.say(g.tick, "Taxi cancelled");
    }
    set(g, STALL, 0);
    set(g, RIDER, 0);
    set(g, TAXI, 0);
}
pub(super) fn advance_cab(g: &mut Game, i: usize) {
    let n = get(g, TAXI);
    let south = get(g, SOUTH) != 0;
    let arrived = if south {
        moving_cab(g, n).pos.dist(ground(-4.7, south_stop(g).1)) < 0.05
    } else {
        n >= END
    };
    if arrived {
        end_trip(g, i, true);
        return;
    }
    // A player can park in the receiving lane after the reservation.
    // Release the junction and refund the ride instead of holding both reds.
    if get(g, STALL) >= 450 {
        end_trip(g, i, false);
        return;
    }
    let wait = get(g, STALL);
    set(g, STALL, wait + 1);
    let mut c = moving_cab(g, n + 1);
    if occupied(g, c.pos, 3.1)
        || (!south && (0..46).contains(&n) && occupied(g, ground(2.2, 45.), 4.))
        || (n <= -80 && occupied(g, ground(4.7, 24.), 3.5))
        || (get(g, INCIDENT) > 0 && c.pos.z < 60.)
    {
        return;
    }
    // Commit only with a clear receiving lane. Once past the stop line,
    // finish the turn even if the phase changes under the rear axle.
    // Reserve from the stop bar, not three metres into the box. Check
    // the swept path and a full car length beyond the exit, on this deck.
    if n == *TURN.start() - 1 {
        let j = junction();
        let axis = usize::from((j.headings[0].cos().abs() < 0.8) != south);
        if override_light(g, j.center, j.light(g.tick, axis)) != Light::Green || !turn_clear(g) {
            return;
        }
    }
    if g.players
        .iter()
        .enumerate()
        .any(|(other, p)| other != i && p.pos.dist(c.pos) < 1.8 && (p.pos.y - c.pos.y).abs() < 1.8)
    {
        return;
    }
    set(g, STALL, 0);
    set(g, TAXI, n + 1);
    if n < -80 {
        return;
    }
    c.pos.y += 0.35;
    g.players[i].pos = c.pos;
    g.players[i].yaw = c.yaw;
}
pub(super) fn van(n: i32) -> Car {
    if n <= UNLOAD {
        pose(FLOUR, n.min(ARRIVE) as f32 * 0.17)
    } else {
        pose(
            &[(4.7, 24.), (2.2, 31.), (2.2, 56.)],
            (n - UNLOAD) as f32 * 0.2,
        )
    }
}
fn freight(g: &mut Game) {
    let day = (g.tick / DAY) as i32 + 1;
    let n = get(g, VAN);
    let bay = ground(4.7, 24.);
    if n == 0
        && (get(g, RECEIPT) >= day || allocation(bay, env::minutes(g.tick)) != Some(Use::Loading))
    {
        return;
    }
    if n <= UNLOAD && allocation(bay, env::minutes(g.tick)) != Some(Use::Loading) {
        set(g, VAN, 0);
        return;
    }
    let next = van(n + 1).pos;
    let taxi = active_cab(g);
    if occupied(g, next, 3.)
        || ((30..=UNLOAD).contains(&n) && occupied(g, bay, 3.5))
        || taxi.is_some_and(|c| (next.x - c.pos.x).abs() < 2.1 && (next.z - c.pos.z).abs() < 5.5)
        || (get(g, INCIDENT) > 0 && (next.z - get(g, SITE) as f32).abs() < 5.)
    {
        return;
    }
    if n == UNLOAD && get(g, RECEIPT) < day {
        let count = get(g, commute::STOCK).clamp(0, 16);
        set(g, commute::STOCK, (count + 4).min(16));
        set(g, RECEIPT, day);
    }
    set(g, VAN, if n >= 422 { 0 } else { n + 1 });
}
// One curb-search trip per headway; only a successful departure counts.
fn parking_path(z: f32) -> [(f32, f32); 4] {
    [(-2.2, 66.), (-2.2, z + 7.), (-4.7, z), (-4.7, z - 0.01)]
}
pub(super) fn parking(g: &Game, n: i32) -> Car {
    let z = get(g, DEST) as f32;
    if n < 600 {
        pose(&parking_path(z), n.min(180) as f32 * 0.2)
    } else {
        pose(
            &[(-4.7, z), (-2.2, z - 7.), (-2.2, 12.)],
            (n - 600) as f32 * 0.2,
        )
    }
}
fn turnover(g: &mut Game) {
    let n = get(g, PARK);
    let m = env::minutes(g.tick);
    if n == 0 {
        if get(g, INCIDENT) > 0 || response::collector(g).is_some() || response::medic(g).is_some()
        {
            return;
        }
        let headway = if matches!(m,420..=539|960..=1110) {
            900
        } else {
            3600
        };
        if !g.tick.is_multiple_of(headway) {
            return;
        }
        let Some(b) = bays().iter().rev().find(|b| {
            b.x < 0.
                && b.role == Use::Parking
                && b.active(m)
                && !occupied(g, ground(b.x, b.z), 3.5)
                && !(b.z == 33. && get(g, "service/street/meter") > (g.tick / 450) as i32)
        }) else {
            return;
        };
        set(g, DEST, b.z as i32);
    }
    let p = parking(g, n + 1).pos;
    if response::reserved_lane(g, p) {
        return;
    }
    if occupied(g, p, 3.) {
        if n < 180 {
            set(g, PARK, 0);
            set(g, DEST, 0);
        }
        return;
    }
    if p.z <= 12.1 {
        set(g, PARK, 0);
        set(g, DEST, 0);
        let done = get(g, TOTAL);
        set(g, TOTAL, done.saturating_add(1));
    } else {
        set(g, PARK, n + 1);
    }
}
pub(in crate::city) fn incident(changes: &mut BTreeMap<String, i32>, _tick: u64, p: Pos) {
    if p.x > 0.
        && p.x < 5.6
        && (22.0..58.).contains(&p.z)
        && (p.y - world::height(p.x, p.z)).abs() < 1.
        && !changes.contains_key(INCIDENT)
        && !changes.contains_key(response::MEDIC)
    {
        changes.insert(SITE.into(), p.z.round() as i32);
        changes.insert(INCIDENT.into(), 630);
    }
}
// Port routes carry surveyed support heights, unlike the parcel road list.
// Keep wheel bodies in the normal fleet so seats, collisions, snapshots and
// drawing all refer to the same handle. Never add a second render-only car.
struct Circuit {
    lane: Vec<Pos>,
    bends: Vec<bool>,
}

fn lane_point(p: Pos, a: Pos, b: Pos, side: f32, along: f32) -> Pos {
    let mut q = drive::offset(p, a, b, side, along);
    q.y = world::drive_height(q.x, q.z, p.y);
    q
}

impl Circuit {
    fn build(road: &[Pos], closed: bool) -> Self {
        let mut lane = Vec::new();
        let mut bends = Vec::new();
        // Open roads return inside their end caps. Widen gradually on the
        // flat approach to give a short wheelbase room to steer around.
        for reverse in [false, true] {
            if closed && reverse {
                break;
            }
            let last = road.len() - 1;
            for i in 0..=last {
                let j = if reverse { last - i } else { i };
                let p = road[j];
                let end = i.min(last - i);
                let edge = if closed { 0 } else { 3 };
                if end < edge {
                    continue;
                }
                let a = road[j.saturating_sub(1)];
                let b = road[(j + 1).min(last)];
                let (a, b) = if reverse { (b, a) } else { (a, b) };
                let side = if closed {
                    2.
                } else {
                    2. + 2. * (1. - (end - edge) as f32 / 4.).max(0.)
                };
                lane.push(lane_point(p, a, b, side, 0.));
                bends.push(if closed { a.dist(b) < 3.9 } else { end < 12 });
                if !closed && i == last - edge {
                    for k in 1..16 {
                        let (s, c) = (PI * k as f32 / 16.).sin_cos();
                        lane.push(lane_point(p, a, b, side * c, side * s));
                        bends.push(true);
                    }
                }
            }
        }
        Self { lane, bends }
    }

    fn locate(&self, c: &Car) -> Option<usize> {
        let (s, k) = c.yaw.sin_cos();
        let mut best = 36.;
        let mut index = None;
        for (i, &p) in self.lane.iter().enumerate() {
            let dx = p.x - c.pos.x;
            let dz = p.z - c.pos.z;
            let d = dx * dx + dz * dz;
            if d >= best || (p.y - c.pos.y).abs() > 0.9 {
                continue;
            }
            let q = self.lane[(i + 1) % self.lane.len()];
            let dot = ((q.x - p.x) * s + (q.z - p.z) * k) / p.dist(q).max(0.001);
            let score = d + 6. * (1. - dot);
            if dot > 0. && score < best {
                best = score;
                index = Some(i);
            }
        }
        index
    }

    fn steer(&self, c: &Car, i: usize) -> Input {
        let bend = (0..7).any(|n| self.bends[(i + n) % self.lane.len()]);
        let mut j = i;
        let mut distance = 0.;
        while distance < if bend { 3. } else { 6. } {
            let next = (j + 1) % self.lane.len();
            distance += self.lane[j].dist(self.lane[next]);
            j = next;
        }
        let aim = self.lane[j];
        let angle = (aim.x - c.pos.x).atan2(aim.z - c.pos.z) - c.yaw;
        let speed = if bend { 2.8 } else { 10. };
        Input {
            turn: (angle.sin() * 3.5).clamp(-1., 1.),
            forward: ((speed - c.speed) * 0.8).clamp(-1., 1.),
            ..Default::default()
        }
    }
}

fn circuits() -> &'static [Circuit] {
    static MAP: std::sync::OnceLock<Vec<Circuit>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        let roads: BTreeMap<_, _> = world::port_routes().collect();
        let mut runs = Vec::new();
        for name in [
            "Quay bypass",
            "Quay service",
            "Harbor crossing",
            "Mill crossing",
        ] {
            runs.push(Circuit::build(roads[name], false));
        }
        // The only connection between the two ridge levels is via the
        // surveyed hairpins. Never link a tunnel to a road directly above.
        let mut ridge: Vec<Pos> = Vec::new();
        for (name, reverse) in [
            ("Stonecut tunnel", false),
            ("East hairpin", false),
            ("Stonecut summit", true),
            ("West hairpin", true),
        ] {
            let road = roads[name];
            if reverse {
                ridge.extend(road.iter().rev().copied());
            } else {
                ridge.extend_from_slice(road);
            }
        }
        ridge.dedup_by(|a, b| a.dist(*b) < 0.01 && (a.y - b.y).abs() < 0.1);
        runs.push(Circuit::build(&ridge, true));
        runs
    })
}

// Old checkpoints predate the port assignment. Use only unclaimed traffic
// handles, outside either end of every player's view, on the first eligible tick.
pub(super) const PORT: [(usize, usize, usize); 6] = [
    (135, 0, 68),
    (117, 1, 12),
    (111, 2, 73),
    (129, 3, 25),
    (125, 4, 48),
    (123, 4, 212),
];

fn open_port(g: &mut Game) {
    if g.cars.len() != 141 || g.changes.contains_key("service/street/port") {
        return;
    }
    for (id, route, start) in PORT {
        let c = &g.cars[id];
        if !c.traffic
            || (g.tick == 1 && c.speed != 7.)
            || c.pos.x > 4480. && circuits()[route].locate(c).is_some()
            || c.color != PAINT[id * 3 % 8]
            || g.players
                .iter()
                .any(|p| p.car == Some(id) || p.owned.contains(&id) || p.pos.dist(c.pos) < 155.)
        {
            continue;
        }
        let lane = &circuits()[route].lane;
        let p = lane[start];
        let q = lane[start + 1];
        let visible = if g.tick == 1 { 6. } else { 155. };
        if occupied(g, p, 9.) || g.players.iter().any(|u| u.pos.dist(p) < visible) {
            continue;
        }
        let mut car = Car {
            pos: p,
            yaw: (q.x - p.x).atan2(q.z - p.z),
            speed: 7.,
            color: c.color,
            traffic: true,
            ..Default::default()
        };
        drive::settle(&mut car, id);
        g.cars[id] = car;
        set(g, "service/street/port", 1);
    }
}

// A privately owned bicycle, not a second copy of a rental. The signed
// counter records direction, including when a shift crosses its end time.
const COMMUTE: &str = "service/street/cyclist";
const HELD: &str = "service/street/cyclist-wait";
fn cycle_point(n: i32) -> Pos {
    let distance = n.abs() as f32 * 0.2;
    ground(
        11.,
        if n > 0 {
            19. + distance
        } else {
            99. - distance
        },
    )
}
pub(super) fn cyclist(g: &Game) -> Option<(Pos, f32)> {
    let n = get(g, COMMUTE);
    (n != 0).then(|| (cycle_point(n), if n > 0 { 0. } else { PI }))
}
fn commute_cycle(g: &mut Game) {
    let n = get(g, COMMUTE);
    let next = if n == 0 {
        if !g.tick.is_multiple_of(900) {
            return;
        }
        match env::minutes(g.tick) {
            420..=599 => 1,
            960..=1110 => -1,
            _ => return,
        }
    } else {
        n + n.signum()
    };
    let wait = get(g, HELD);
    if n.abs() >= 400 || wait >= 1200 {
        if n.abs() == 400 {
            let key = "service/street/cyclist-done";
            let count = get(g, key).saturating_add(1);
            set(g, key, count);
        }
        set(g, COMMUTE, 0);
        set(g, HELD, 0);
        return;
    }
    let p = cycle_point(next);
    let at_line = next == 260 || next == -50;
    // Reserve a full clearance interval before entering either way.
    if at_line && (!walk_now(g) || get(g, WALK) < 140) {
        request(g);
        set(g, HELD, wait + 1);
    } else if occupied(g, p, 2.6)
        || service_obstacle(g, p)
        || g.players
            .iter()
            .any(|q| q.pos.dist(p) < 1.3 && (p.y - q.pos.y).abs() < 1.5)
    {
        if n != 0 {
            set(g, HELD, wait + 1);
        }
    } else {
        set(g, HELD, 0);
        set(g, COMMUTE, next);
    }
}
pub(super) fn step(g: &mut Game) {
    commute_cycle(g);
    open_port(g);
    if get(g, RIDER) == 0 {
        set(g, BAKERY, 0);
        set(g, TAXI, 0);
        set(g, STALL, 0);
    }
    // Give a full cycle to vehicles even if the button is held.
    if get(g, WALK) == 1 {
        set(g, RECOVERY, 601);
    }
    for k in [WALK, INCIDENT, RECOVERY] {
        let n = get(g, k);
        if n > 0 {
            set(g, k, n - 1);
        }
    }
    response::dispatch(g);
    freight(g);
    // Parking has one departure tick per headway; collection can retry
    // throughout its window. An active truck still reserves the curb.
    turnover(g);
    response::collect(g);
    curb::dispatch::step(g);
}
fn ahead(c: &Car, p: Pos) -> Option<f32> {
    let dx = p.x - c.pos.x;
    let dz = p.z - c.pos.z;
    if dx.abs() > 37. || dz.abs() > 37. || (p.y - c.pos.y).abs() > 2.2 {
        return None;
    }
    let (s, k) = c.yaw.sin_cos();
    let d = dx * s + dz * k;
    (d > 0. && (dx * k - dz * s).abs() < 2.05).then_some(d)
}
fn brake(cmd: &mut Input, c: &Car, space: f32) {
    let cap = (space.max(0.) * 5.).sqrt();
    cmd.forward = cmd.forward.min(((cap - c.speed) * 0.8).clamp(-1., 1.));
    cmd.handbrake |= cap == 0.;
}
pub(super) fn bypass_clear(g: &Game, id: usize) -> bool {
    // Include the blind spot behind the merge and the exit, not just
    // the steering target. Never borrow an occupied taxi or loading bay.
    let z = g.cars[id].pos.z;
    (-1..=4).all(|i| {
        let p = ground(4.65, z + i as f32 * 3.);
        !service_obstacle(g, p)
            && !g
                .cars
                .iter()
                .enumerate()
                .any(|(j, c)| j != id && p.dist(c.pos) < 2.4 && (c.pos.y - p.y).abs() < 2.)
            && !g
                .players
                .iter()
                .any(|q| q.pos.dist(p) < 1.8 && (q.pos.y - p.y).abs() < 2.)
    })
}
#[cfg(test)]
pub(in crate::city) fn govern(g: &Game, id: usize, cmd: Input) -> Input {
    govern_fleet(g, id, cmd, &curb::dispatch::vehicles(g))
}
pub(in crate::city) fn govern_fleet(
    g: &Game,
    id: usize,
    mut cmd: Input,
    district: &[Option<(Car, usize)>],
) -> Input {
    let c = &g.cars[id];
    if c.pos.x > 4480.
        && let Some(&(_, route, _)) = PORT.iter().find(|&&(slot, _, _)| slot == id)
    {
        let circuit = &circuits()[route];
        if let Some(i) = circuit.locate(c) {
            cmd = circuit.steer(c, i);
        }
    } else if c.traffic {
        lanes::guide(g, id, &mut cmd, district);
    }
    // Don't enter the box behind a stopped tail that leaves no room to exit.
    let mut gap = f32::INFINITY;
    for b in &g.cars {
        if let Some(d) = ahead(c, b.pos) {
            gap = gap.min(d);
        }
    }
    for (body, _) in district.iter().flatten() {
        if let Some(d) = ahead(c, body.pos) {
            gap = gap.min(d);
        }
    }
    if c.pos.x.abs() < 70. && (-20.0..120.).contains(&c.pos.z) {
        for (body, _) in vehicles(g).into_iter().flatten() {
            if let Some(d) = ahead(c, body.pos) {
                gap = gap.min(d);
            }
        }
        let age = get(g, INCIDENT);
        if age > 0
            && c.yaw.cos() > 0.9
            && c.pos.x > 0.
            && c.pos.x < 5.5
            && (c.pos.y - world::height(c.pos.x, c.pos.z)).abs() < 1.
        {
            let dz = get(g, SITE) as f32 - c.pos.z;
            if (-4.0..24.).contains(&dz) {
                // Temporary bypass on the clear curb shoulder, not across the centre line.
                let clear = bypass_clear(g, id);
                if clear {
                    cmd.turn = ((4.65 - c.pos.x).atan2(6.) - c.yaw.sin()).clamp(-1., 1.);
                    brake(&mut cmd, c, 3.);
                } else if age <= 540 && dz > 0. {
                    brake(&mut cmd, c, dz - 6.);
                }
            }
        }
    }
    if gap.is_finite() {
        brake(&mut cmd, c, gap - 5.8);
    }
    let held = get(g, WALK) > 0 || jade_reserved(g);
    if gap < 34. || held {
        for j in &streets().crossings {
            if (j.center.x - c.pos.x).abs() > 36.
                || (j.center.z - c.pos.z).abs() > 36.
                || (world::height(j.center.x, j.center.z) - c.pos.y).abs() > 2.2
            {
                continue;
            }
            let (s, k) = c.yaw.sin_cos();
            let dx = j.center.x - c.pos.x;
            let dz = j.center.z - c.pos.z;
            let d = s * dx + k * dz;
            if (8.0..36.).contains(&d)
                && (dx * k - dz * s).abs() < 5.5
                && (gap < d + 13. || (jade(j.center) && held))
            {
                brake(&mut cmd, c, d - 10.);
            }
        }
    }
    cmd
}
