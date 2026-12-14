//! Service movements share the fleet's stop lines and obstruction checks.
use super::*;
use crate::city::drive_streets::Crossing;
use std::collections::BTreeMap;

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
const TURN: std::ops::RangeInclusive<i32> = 157..=235;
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
    (46..=255).contains(&get(g, WALK)) && !TURN.contains(&get(g, TAXI))
}
pub(in crate::city) fn override_light(g: &Game, p: Pos, base: Light) -> Light {
    if !jade(p) {
        return base;
    }
    // A committed turn reserves the conflict area until the tail exits.
    if TURN.contains(&get(g, TAXI)) {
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
pub(in crate::city) fn vehicles(g: &Game) -> [Option<(Car, usize)>; 3] {
    let taxi = get(g, TAXI);
    let van_progress = get(g, VAN);
    let park = get(g, PARK);
    [
        (get(g, RIDER) > 0 || !occupied(g, ground(4.7, 40.), 3.)).then(|| (cab(taxi), 0)),
        (van_progress > 0).then(|| (van(van_progress), 1)),
        (park > 0).then(|| (parking(g, park), 2)),
    ]
}
pub(super) fn service_obstacle(g: &Game, p: Pos) -> bool {
    if p.x.abs() > 40. || !(8.0..83.).contains(&p.z) {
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
pub(super) fn cab(n: i32) -> Car {
    pose(CAB_PATH, n as f32 * 0.2)
}
pub(super) fn end_trip(g: &mut Game, i: usize, done: bool) {
    let p = &mut g.players[i];
    if done {
        p.cash -= FARE;
        p.pos = ground(32., 72.4);
        p.say(g.tick, "Jade Arcade · $6");
    } else {
        p.pos = ground(RANK.0, RANK.1);
        p.say(g.tick, "Taxi cancelled");
    }
    set(g, STALL, 0);
    set(g, RIDER, 0);
    set(g, TAXI, 0);
}
pub(super) fn advance_cab(g: &mut Game, i: usize) {
    let n = get(g, TAXI);
    if n >= END {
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
    let mut c = cab(n + 1);
    if occupied(g, c.pos, 3.1)
        || (n < 46 && occupied(g, ground(2.2, 45.), 4.))
        || (get(g, INCIDENT) > 0 && c.pos.z < 60.)
    {
        return;
    }
    // Commit only with a clear receiving lane. Once past the stop line,
    // finish the turn even if the phase changes under the rear axle.
    if n < *TURN.start()
        && (68.0..70.).contains(&c.pos.z)
        && (!north_green(g)
            || occupied(g, ground(11., 77.8), 5.)
            || occupied(g, ground(5., 76.), 4.5))
    {
        return;
    }
    set(g, STALL, 0);
    set(g, TAXI, n + 1);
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
    let cab_pos = cab(get(g, TAXI)).pos;
    if occupied(g, next, 3.)
        || ((30..=UNLOAD).contains(&n) && occupied(g, bay, 3.5))
        || ((next.x - cab_pos.x).abs() < 2.1 && (next.z - cab_pos.z).abs() < 5.5)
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
    {
        changes.insert(SITE.into(), p.z.round() as i32);
        changes.insert(INCIDENT.into(), 630);
    }
}
pub(super) fn step(g: &mut Game) {
    if get(g, RIDER) == 0 {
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
            if n == 1 && k == INCIDENT {
                set(g, SITE, 0);
            }
        }
    }
    freight(g);
    turnover(g);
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
pub(in crate::city) fn govern(g: &Game, id: usize, mut cmd: Input) -> Input {
    let c = &g.cars[id];
    // Don't enter the box behind a stopped tail that leaves no room to exit.
    let mut gap = f32::INFINITY;
    for b in &g.cars {
        if let Some(d) = ahead(c, b.pos) {
            gap = gap.min(d);
        }
    }
    if c.pos.x.abs() < 70. && (-20.0..120.).contains(&c.pos.z) {
        for (key, f) in [(TAXI, cab as fn(i32) -> Car), (VAN, van)] {
            let n = get(g, key);
            if n > 0
                && let Some(d) = ahead(c, f(n).pos)
            {
                gap = gap.min(d);
            }
        }
        let n = get(g, PARK);
        if n > 0
            && let Some(d) = ahead(c, parking(g, n).pos)
        {
            gap = gap.min(d);
        }
        let age = get(g, INCIDENT);
        if age > 0 && c.yaw.cos() > 0.9 && c.pos.x > 0. && c.pos.x < 5.5 {
            let dz = get(g, SITE) as f32 - c.pos.z;
            if (-4.0..24.).contains(&dz) {
                // Temporary bypass on the clear curb shoulder, not across the centre line.
                let shoulder = ground(4.65, c.pos.z + 6.);
                let clear = !occupied(g, shoulder, 2.4) && !service_obstacle(g, shoulder);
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
    let held = get(g, WALK) > 0 || TURN.contains(&get(g, TAXI));
    if gap < 34. || held {
        for j in &streets().crossings {
            if (j.center.x - c.pos.x).abs() > 36. || (j.center.z - c.pos.z).abs() > 36. {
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
