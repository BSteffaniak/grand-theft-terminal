//! Service movements share the fleet's stop lines and obstruction checks.
use super::*;
use crate::city::drive_streets::Crossing;
use std::collections::BTreeMap;

mod lanes;
pub(super) use lanes::service_turns;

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
// Keep Meridian, regional courts and Copper Quay on one demand clock.
// Copper has fewer off-peak releases than the surface bays.
pub(super) fn parking_headway(tick: u64, off_peak: u64) -> u64 {
    match (crate::places::day(tick) % 7 < 5, env::minutes(tick)) {
        (true, 420..=539 | 960..=1110) => 900,
        (false, 600..=959) => 1800,
        _ => off_peak,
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
        if !g.tick.is_multiple_of(parking_headway(g.tick, 3600)) {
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
pub(in crate::city) fn incident(changes: &mut BTreeMap<String, i32>, tick: u64, p: Pos) {
    response::incident(changes, tick, p);
}
// Port routes carry surveyed support heights, unlike the parcel road list.
// Keep wheel bodies in the normal fleet so seats, collisions, snapshots and
// drawing all refer to the same handle. Never add a second render-only car.
struct Circuit {
    lane: Vec<Pos>,
    bends: Vec<bool>,
    nearby: std::collections::HashMap<(i32, i32), Vec<usize>>,
}

fn lane_point(p: Pos, a: Pos, b: Pos, side: f32, along: f32) -> Pos {
    let mut q = drive::offset(p, a, b, side, along);
    q.y = world::drive_height(q.x, q.z, p.y);
    q
}

impl Circuit {
    fn cell(p: Pos) -> (i32, i32) {
        ((p.x / 16.).floor() as i32, (p.z / 16.).floor() as i32)
    }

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
        // A winning point must pass d < 36 (six metres). Scatter into
        // adjacent cells in survey order so ties still pick the first point.
        let mut nearby = std::collections::HashMap::new();
        for (i, &p) in lane.iter().enumerate() {
            let (x, z) = Self::cell(p);
            for a in x - 1..=x + 1 {
                for b in z - 1..=z + 1 {
                    nearby.entry((a, b)).or_insert_with(Vec::new).push(i);
                }
            }
        }
        Self {
            lane,
            bends,
            nearby,
        }
    }

    fn locate(&self, c: &Car) -> Option<usize> {
        let points = self.nearby.get(&Self::cell(c.pos))?;
        self.locate_in(c, points.iter().copied())
    }

    fn locate_in(&self, c: &Car, points: impl Iterator<Item = usize>) -> Option<usize> {
        let (s, k) = c.yaw.sin_cos();
        let mut best = 36.;
        let mut index = None;
        for i in points {
            let p = self.lane[i];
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

#[test]
fn port_index_matches_ordered_full_scan() {
    for circuit in circuits() {
        let lane = &circuit.lane;
        for (i, &p) in lane.iter().enumerate() {
            let q = lane[(i + 1) % lane.len()];
            let yaw = (q.x - p.x).atan2(q.z - p.z);
            for (dx, dy, dz, turn) in [
                (0., 0., 0., 0.),
                (5.999, 0., 0., PI),
                (-6., 0.9, 0., 0.),
                (0., -0.91, -5.999, PI),
                (0., 0., 6., 0.),
            ] {
                let c = Car {
                    pos: Pos::new(p.x + dx, p.y + dy, p.z + dz),
                    yaw: yaw + turn,
                    ..Default::default()
                };
                assert_eq!(
                    circuit.locate(&c),
                    circuit.locate_in(&c, 0..lane.len()),
                    "point {i}"
                );
            }
        }
    }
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
// One unclaimed coupe, three straight-in stalls at Copper Quay. Positive
// state selects the inbound gate, negative the same gate in reverse. The
// wheel solver owns the pose throughout entry, dwell and departure.
const COPPER: usize = 137;
const GATE: &str = "service/copper/gate";
const DWELL: &str = "service/copper/dwell";
const PARKED: &str = "service/copper/parked";
const EXITED: &str = "service/copper/done";
const RETRIES: &str = "service/copper/retries";

fn increment(g: &mut Game, key: &str) {
    if let Some(n) = g.changes.get_mut(key) {
        *n = n.saturating_add(1);
    } else {
        set(g, key, 1);
    }
}

fn copper(g: &mut Game) {
    let Some(c) = g.cars.get(COPPER) else {
        return;
    };
    let gate = get(g, GATE);
    if gate == 0 && (g.tick == 0 || !g.tick.is_multiple_of(150)) {
        return;
    }
    if !c.traffic
        || c.color != PAINT[COPPER * 3 % 8]
        || g.players
            .iter()
            .any(|p| p.car == Some(COPPER) || p.owned.contains(&COPPER))
    {
        if gate != 0 {
            set(g, GATE, 0);
            set(g, DWELL, 0);
        }
        return;
    }
    if gate == 0 {
        let slot = g.tick / 900 * 900;
        let interval = parking_headway(slot, 7200);
        if g.tick - slot > 300 || !slot.is_multiple_of(interval) {
            return;
        }
        // As with port dispatch, never replace a visible or claimed car.
        // Check the entire ramp plus the stall on its actual level, not
        // the projected footprint of parked cars two storeys away.
        if g.players.iter().any(|p| p.pos.dist(c.pos) < 115.) {
            return;
        }
        for offset in 0..3 {
            let lane = ((slot / 900 + offset) % 3) as i32;
            let side = (lane - 1) as f32;
            let x = -84. + 8. * side;
            let entry = ground(x, -74.);
            let blocks = |p: Pos| {
                (p.x - x).abs() < 2.5
                    && (-79.0..=-31.).contains(&p.z)
                    && (p.y - side * ((p.z + 68.) / 6.).clamp(0., 4.)).abs() < 2.
            };
            if g.cars
                .iter()
                .enumerate()
                .any(|(i, b)| i != COPPER && blocks(b.pos))
                || g.players
                    .iter()
                    .any(|p| blocks(p.pos) || p.pos.dist(entry) < 115.)
                || world::solid(Pos { y: 0.62, ..entry })
            {
                continue;
            }
            let mut car = Car {
                pos: entry,
                color: c.color,
                traffic: true,
                ..Default::default()
            };
            drive::settle(&mut car, COPPER);
            g.cars[COPPER] = car;
            set(g, GATE, lane + 1);
            return;
        }
        increment(g, RETRIES);
        return;
    }
    if !(-3..=3).contains(&gate) {
        set(g, GATE, 0);
        set(g, DWELL, 0);
        return;
    }
    let side = (gate.abs() - 2) as f32;
    if (c.pos.x + 84. - side * 8.).abs() > 2. || !(-80.0..-28.).contains(&c.pos.z) {
        set(g, GATE, 0);
        set(g, DWELL, 0);
        return;
    }
    if gate > 0 && c.pos.z >= -37. && (c.pos.y - side * 4.).abs() < 0.1 && c.speed.abs() < 0.05 {
        let n = get(g, DWELL);
        if n == 0 {
            increment(g, PARKED);
        }
        if n >= 120 {
            set(g, GATE, -gate);
            set(g, DWELL, 0);
        } else {
            increment(g, DWELL);
        }
    } else if gate < 0 && c.pos.z < -72. && c.pos.y.abs() < 0.1 && c.speed.abs() < 0.05 {
        increment(g, EXITED);
        set(g, GATE, 0);
    }
}

fn copper_input(g: &Game, gate: i32, district: &[Option<(Car, usize)>]) -> Input {
    let c = &g.cars[COPPER];
    let dir = if gate > 0 { 1. } else { -1. };
    let remaining = if gate > 0 {
        -36. - c.pos.z
    } else {
        c.pos.z + 73.
    };
    let obstacle = |p: Pos| {
        let dz = (p.z - c.pos.z) * dir;
        (p.x - c.pos.x).abs() < 2.4 && (p.y - c.pos.y).abs() < 2. && (0.0..8.).contains(&dz)
    };
    let stop = remaining <= 0.75
        || g.cars
            .iter()
            .enumerate()
            .any(|(id, b)| id != COPPER && obstacle(b.pos))
        || g.players.iter().any(|p| obstacle(p.pos))
        || district.iter().flatten().any(|(b, _)| obstacle(b.pos));
    let target = if stop {
        0.
    } else {
        (remaining * 3.).sqrt().min(4.5) * dir
    };
    Input {
        forward: ((target - c.speed) * 1.4).clamp(-1., 1.),
        handbrake: stop && c.speed.abs() < 0.25,
        ..Default::default()
    }
}

pub(super) fn step(g: &mut Game) {
    copper(g);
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
    lanes::plan(g);
    freight(g);
    // Parking has one departure tick per headway; collection can retry
    // throughout its window. An active truck still reserves the curb.
    turnover(g);
    response::collect(g);
    curb::dispatch::step(g);
}
fn ahead(c: &Car, p: Pos, (s, k): (f32, f32)) -> Option<f32> {
    let dx = p.x - c.pos.x;
    let dz = p.z - c.pos.z;
    if dx.abs() > drive::HEADWAY || dz.abs() > drive::HEADWAY || (p.y - c.pos.y).abs() > 2.2 {
        return None;
    }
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
// Loaded vehicles need a clear receiving length as well as a gap in
// crossing traffic. Reserve the major road first. On the open span the
// two streams have independent reservations, even at identical X/Z.
fn freight_conflict(a: Pos, b: Pos) -> bool {
    (a.y - b.y).abs() < 2.2 && (a.x - b.x).abs() < 8. && (a.z - b.z).abs() < 8.
}

fn quay_yield(g: &Game, id: usize, cmd: &mut Input) {
    let c = &g.cars[id];
    let p = c.pos;
    if !(4490.0..=4870.).contains(&p.x) || !(50.0..=158.).contains(&p.z) {
        return;
    }
    let (s, k) = c.yaw.sin_cos();
    // The service road crosses both collector pairs. The long east/west
    // bypass also has slip traffic joining in the two flat end tapers.
    let north = k.abs() > 0.9 && (p.x - 4680.).abs() < 5.;
    let slip =
        s.abs() > 0.75 && k.abs() > 0.05 && (p.x - 4680.).abs() > 130. && (p.z - 100.).abs() > 4.;
    if !north && !slip {
        return;
    }
    for b in &g.cars {
        if (b.pos.x - p.x).abs() > 36. || (b.pos.z - p.z).abs() > 36. {
            continue;
        }
        let (bs, bk) = b.yaw.sin_cos();
        if bs.abs() < 0.9 || (slip && (b.pos.z - 100.).abs() > 4.) {
            continue;
        }
        let d = if north {
            (b.pos.z - p.z) / k
        } else {
            (100. - p.z) / k
        };
        if !(5.0..30.).contains(&d) {
            continue;
        }
        let at = Pos::new(p.x + s * d, p.y, p.z + k * d);
        // Reserve the whole crossing, not just the instant our centre
        // reaches it. A laden van braking at the yield line still needs
        // time to clear its rear before the next priority vehicle arrives.
        let speed = c.speed.max(5.);
        let t = d / speed;
        let other = Pos::new(
            b.pos.x + bs * b.speed * t,
            b.pos.y,
            b.pos.z + bk * b.speed * t,
        );
        let crossing = if north && (at.y - b.pos.y).abs() < 2.2 {
            // Project the major vehicle's swept X interval while our
            // centre traverses the 8 m clearance cell on either side.
            let vx = bs * b.speed;
            let start = b.pos.x + vx * (d - 8.).max(0.) / speed;
            let end = b.pos.x + vx * (d + 8.) / speed;
            start.min(end) < at.x + 8. && start.max(end) > at.x - 8.
        } else {
            false
        };
        if crossing || freight_conflict(at, other) {
            brake(cmd, c, d - 8.);
        }
    }
}

#[test]
fn loaded_quay_merge_throughput_and_tail_against_at_grade() {
    // Equal 30 Hz arrivals of loaded 4.96 m vans. Follow the surveyed
    // centrelines with a common longitudinal model (8 m/s cruise, 2 m/s²
    // laden acceleration, 5 m/s² braking). Only the control flattens the
    // overpass. Keep waiting arrivals in the tail until there is space.
    let roads: BTreeMap<_, _> = world::port_routes().collect();
    let upper = roads["Quay bypass"];
    let lower = roads["Quay service"];
    assert_eq!((upper[90].x, lower[22].z), (4680., 100.));
    assert!(upper[90].y - lower[22].y > 5.);
    let run = |flat: bool| {
        let mut g = Game::default();
        let mut queues: [Vec<usize>; 2] = Default::default();
        let mut passed = [0_usize; 2];
        let mut waiting = [0_usize; 2];
        let mut tail = 0;
        let mut offered = 0;
        for tick in 0..3600 {
            for lane in 0..2 {
                let major = lane == 0;
                let (start, yaw) = if major {
                    (upper[70], PI / 2.)
                } else {
                    (lower[2], 0.)
                };
                if tick % 42 == 0 {
                    offered += 1;
                    waiting[lane] += 1;
                }
                let q = &mut queues[lane];
                if waiting[lane] > 0 && q.last().is_none_or(|&id| g.cars[id].pos.dist(start) >= 12.)
                {
                    let id = g.cars.len();
                    g.cars.push(Car {
                        pos: Pos {
                            y: if flat { 0. } else { start.y },
                            ..start
                        },
                        speed: 8.,
                        yaw,
                        ..Default::default()
                    });
                    q.push(id);
                    waiting[lane] -= 1;
                }
                let mut front = None;
                for &id in q.iter() {
                    let mut cmd = Input {
                        forward: 1.,
                        ..Default::default()
                    };
                    if !major {
                        quay_yield(&g, id, &mut cmd);
                    }
                    let c = &mut g.cars[id];
                    if let Some(p) = front {
                        brake(&mut cmd, c, c.pos.dist(p) - 8.);
                    }
                    let accel = if cmd.handbrake {
                        -5.
                    } else if cmd.forward < 0. {
                        5. * cmd.forward
                    } else {
                        2. * cmd.forward
                    };
                    c.speed = (c.speed + accel / 30.).clamp(0., 8.);
                    if major {
                        c.pos.x += c.speed / 30.;
                        if !flat {
                            c.pos.y = world::drive_height(c.pos.x, c.pos.z, c.pos.y);
                        }
                    } else {
                        c.pos.z += c.speed / 30.;
                    }
                    front = Some(c.pos);
                }
                if let Some(&id) = q.first()
                    && g.cars[id].pos.dist(start) > 56.
                {
                    passed[lane] += 1;
                    q.remove(0);
                    g.cars[id].pos = Pos::default();
                }
                let slow = q.iter().filter(|&&id| g.cars[id].speed < 4.).count();
                tail = tail.max((waiting[lane] + slow) * 8);
            }
        }
        let pending = waiting.iter().sum::<usize>() + queues.iter().map(Vec::len).sum::<usize>();
        assert_eq!(offered, passed.iter().sum::<usize>() + pending);
        (offered, passed, tail)
    };
    let (a, through, tail) = run(false);
    let (b, control, flat_tail) = run(true);
    eprintln!(
        "{a} offered: elevated {through:?}, tail {tail}m; flat {control:?}, tail {flat_tail}m"
    );
    assert_eq!(a, b);
    assert!(through[0] == control[0] && through[1] > control[1] && tail < flat_tail);

    // West yard slip converges on the bypass. A following truck inside
    // the taper has priority; a distant one must not hold the collector.
    let slip = roads["West yard slip"];
    let p = slip[13];
    let q = slip[12];
    let yaw = (q.x - p.x).atan2(q.z - p.z);
    let (s, k) = yaw.sin_cos();
    let d = (100. - p.z) / k;
    assert!((5.0..30.).contains(&d));
    let mut merge = Game::default();
    merge.cars.resize(5, Car::default());
    merge.cars[1] = Car {
        pos: p,
        yaw,
        speed: 8.,
        ..Default::default()
    };
    for offset in [0., 24.] {
        merge.cars[4] = Car {
            pos: Pos::new(p.x + s * d + d + offset, 0., 100.),
            yaw: -PI / 2.,
            speed: 8.,
            ..Default::default()
        };
        let cmd = govern(
            &merge,
            1,
            Input {
                forward: 1.,
                ..Default::default()
            },
        );
        assert_eq!(cmd.forward < 0., offset == 0.);
    }

    // Live governor: a truck closing on the lower slip must give way;
    // the same pair at the bridge must not stop for the other layer.
    let mut g = Game::default();
    g.cars.resize(5, Car::default());
    for (z, y, yield_now) in [(72., 0., true), (100., upper[90].y, false)] {
        g.cars[1] = Car {
            pos: Pos::new(4680., 0., z - 12.),
            speed: 8.,
            ..Default::default()
        };
        g.cars[4] = Car {
            pos: Pos::new(4668., y, z),
            yaw: PI / 2.,
            speed: 8.,
            ..Default::default()
        };
        let cmd = govern(
            &g,
            1,
            Input {
                forward: 1.,
                ..Default::default()
            },
        );
        assert_eq!(cmd.forward < 0., yield_now);
        // At centre arrival the next truck is still 12 m short. It
        // reaches the clearance envelope before our rear clears it.
        for (behind, overlaps) in [(12., true), (20., false)] {
            g.cars[4].pos.x = 4668. - behind;
            let mut input = Input {
                forward: 1.,
                ..Default::default()
            };
            quay_yield(&g, 1, &mut input);
            assert_eq!(input.forward < 0., yield_now && overlaps);
        }
    }
}

#[test]
fn regional_completed_court_turnover_tracks_peak_and_weekend() {
    // Follow actual dispatch bodies through dwell and release, not the
    // demand weights. Equal 16-minute windows start on a service boundary.
    let audit = |day: u64, minute: u64| {
        let mut g = Game::default();
        let start = day * DAY + (minute - 350) * 450;
        let mut regions = BTreeMap::new();
        let mut approach = None;
        let mut destination = None;
        for tick in start..start + 7200 {
            g.tick = tick;
            let before = get(&g, "service/street/court-done");
            step(&mut g);
            let n = get(&g, "service/street/court");
            if matches!(n, 1 | 200 | 500) {
                let bodies = curb::dispatch::round_bodies(&g);
                let pos = bodies[0].as_ref().unwrap().0.pos;
                match n {
                    1 => {
                        approach = Some(pos);
                        destination = None;
                    }
                    200 => {
                        assert!(pos.dist(approach.unwrap()) > 12.);
                        destination = Some((world::neighborhood(pos), pos));
                    }
                    _ => assert!(pos.dist(destination.unwrap().1) > 10.),
                }
            }
            if get(&g, "service/street/court-done") > before {
                assert_eq!(n, 0);
                assert!(curb::dispatch::round_bodies(&g)[0].is_none());
                let (area, _) = destination.take().expect("completed without parking");
                *regions.entry(area).or_insert(0) += 1;
            }
        }
        let total = get(&g, "service/street/court-done");
        assert_eq!(total, regions.values().sum::<i32>());
        let meridian = get(&g, TOTAL);
        eprintln!(
            "day {day} minute {minute}: {total} courts {regions:?}, {meridian} Meridian releases"
        );
        assert_eq!(
            meridian, total,
            "unobstructed releases at day {day}, minute {minute}"
        );
        total
    };
    let morning = audit(0, 478);
    let evening = audit(0, 1022);
    let saturday = audit(5, 478);
    let lunch = audit(5, 718);
    assert!(morning > saturday && evening > saturday && lunch > saturday && saturday > 0);
}

#[cfg(test)]
pub(in crate::city) fn govern(g: &Game, id: usize, cmd: Input) -> Input {
    govern_fleet(
        g,
        id,
        cmd,
        &curb::dispatch::vehicles(g).collect::<Vec<_>>(),
        0..g.cars.len(),
    )
}
pub(in crate::city) fn govern_fleet(
    g: &Game,
    id: usize,
    mut cmd: Input,
    district: &[Option<(Car, usize)>],
    nearby: impl Iterator<Item = usize>,
) -> Input {
    let c = &g.cars[id];
    if id == COPPER {
        let gate = get(g, GATE);
        if gate != 0 {
            return copper_input(g, gate, district);
        }
    }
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
    if c.pos.x > 4480. {
        quay_yield(g, id, &mut cmd);
    }
    // Don't enter the box behind a stopped tail that leaves no room to exit.
    let heading = c.yaw.sin_cos();
    let mut gap = f32::INFINITY;
    for j in nearby {
        if let Some(d) = ahead(c, g.cars[j].pos, heading) {
            gap = gap.min(d);
        }
    }
    for (body, _) in district.iter().flatten() {
        if let Some(d) = ahead(c, body.pos, heading) {
            gap = gap.min(d);
        }
    }
    if c.pos.x.abs() < 70. && (-20.0..120.).contains(&c.pos.z) {
        for (body, _) in vehicles(g).into_iter().flatten() {
            if let Some(d) = ahead(c, body.pos, heading) {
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
    // A car already beyond the last diversion waits for timed reopening.
    for p in response::cordons(g) {
        if let Some(d) = ahead(c, p, heading) {
            gap = gap.min(d);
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
            let (s, k) = heading;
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
