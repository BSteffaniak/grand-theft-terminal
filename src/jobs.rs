//! Authoritative street rules. Player.job is also the persisted contract stage.
use crate::model::{Block, Car, Game, Player, Pos};
use crate::world::{district, drive_height, height, solid, spawn};

mod business;
mod common;
mod crew;
#[cfg(test)]
mod economy_tests;
mod explore;
mod flags;
mod garage;
mod ice;
pub(crate) mod keys;
mod parkour;
mod rounds;
mod street_race;
mod tandem;
pub(crate) use rounds::ferry_call;

const HZ: u64 = 30;
const PRICE: i32 = 350;
const DEED: i32 = 750;
const MENU: &[&str] = &[
    ice::PICKUP,
    "Taxi",
    "Circuit",
    "Boost",
    "Rail mail",
    "Crew",
    "Pixel Pop",
    "Relay",
    "Lantern Drive",
    rounds::MARKET,
    rounds::NIGHT,
    rounds::ROOF,
    rounds::HARBOR,
    rounds::PARCEL,
    common::COURT,
    common::RACE,
    "Duel",
];

// Use the terrain author's actual Hermite stations, in route order.
const LANTERN: &[(f32, f32, f32, f32)] = &include!("../data/terrain-lantern.in");
fn lantern(index: usize) -> Pos {
    let (x, z, _, _) = LANTERN[index];
    street(x, z)
}
fn pilot_gate(job: &str) -> Option<usize> {
    let k = job.strip_prefix("Lantern #")?.parse::<usize>().ok()?;
    (1..LANTERN.len()).contains(&k).then_some(k)
}
fn street(x: f32, z: f32) -> Pos {
    Pos::new(x, height(x, z), z)
}
fn near(a: Pos, b: Pos, r: f32) -> bool {
    a.dist(b) <= r && (a.y - b.y).abs() < 4.0
}
// Route samples are X/Z only. Keep each leg on one ordered polyline, and
// resolve the surface at the destination rather than inheriting its zero Y.
#[derive(Clone, Copy)]
struct RoadPoint {
    route: &'static [Pos],
    index: usize,
}
impl RoadPoint {
    fn ground(self) -> Pos {
        let a = self.route[self.index];
        street(a.x, a.z)
    }
    fn heading(self) -> f32 {
        let a = self.route[self.index.saturating_sub(1)];
        let b = self.route[(self.index + 1).min(self.route.len() - 1)];
        (b.x - a.x).atan2(b.z - a.z)
    }
    fn advance(self, distance: f32, forward: bool) -> Option<Pos> {
        let mut index = self.index;
        let mut left = distance;
        loop {
            let next = if forward {
                index + 1
            } else {
                index.checked_sub(1)?
            };
            let b = *self.route.get(next)?;
            left -= self.route[index].dist(b);
            index = next;
            if left <= 0. && self.route[self.index].dist(b) >= distance.min(24.) * 0.8 {
                let dest = street(b.x, b.z);
                if !solid(dest) {
                    return Some(dest);
                }
            }
        }
    }
}
fn closest_road(p: Pos) -> RoadPoint {
    let mut best = None;
    let mut dist = f32::INFINITY;
    for (_, route) in crate::world::road_routes() {
        for (index, a) in route.iter().enumerate() {
            let d = (p.x - a.x).powi(2) + (p.z - a.z).powi(2);
            if d < dist {
                let sample = RoadPoint { route, index };
                if d == 0. {
                    return sample;
                }
                best = Some(sample);
                dist = d;
            }
        }
    }
    best.expect("the road survey includes Lantern Drive")
}
// A low viaduct can obstruct the nearest stake without moving the junction.
// Only a pickup needs a clear standing place; keep leg origins and headings
// anchored to the survey even when the centreline is blocked.
fn pickup_road(p: Pos) -> RoadPoint {
    let at = closest_road(p);
    if !solid(at.ground()) {
        return at;
    }
    (0..at.route.len())
        .map(|index| RoadPoint { index, ..at })
        .filter(|r| !solid(r.ground()))
        .min_by(|a, b| {
            p.dist(a.route[a.index])
                .total_cmp(&p.dist(b.route[b.index]))
        })
        .unwrap_or(at)
}
// Signed metres along the survey, independent of the compass heading.
fn leg(a: Pos, metres: f32) -> Pos {
    let at = closest_road(a);
    let distance = metres.abs();
    let forward = metres > 0.;
    // A short spur may not fit a full fare. Use its farthest clear end
    // rather than completing a contract at its pickup location.
    at.advance(distance, forward)
        .or_else(|| at.advance(distance, !forward))
        .or_else(|| {
            at.route
                .iter()
                .filter(|b| a.dist(**b) > 16.)
                .map(|b| street(b.x, b.z))
                .filter(|&b| !solid(b))
                .max_by(|b, c| a.dist(*b).total_cmp(&a.dist(*c)))
        })
        .unwrap_or_else(|| at.ground())
}
fn curb(p: Pos) -> Pos {
    let at = closest_road(p);
    let a = at.ground();
    [3., -3.]
        .into_iter()
        .map(|side| support(a, at.heading(), side, 0.))
        .filter(|&b| !solid(b))
        .min_by(|a, b| p.dist(*a).total_cmp(&p.dist(*b)))
        .unwrap_or(a)
}
fn nearest(g: &Game, i: usize) -> Option<usize> {
    let p = g.players[i].pos;
    g.cars
        .iter()
        .enumerate()
        .filter(|(_, c)| near(p, c.pos, 5.5) && reachable(p, c.pos))
        .min_by(|(_, a), (_, b)| p.dist(a.pos).total_cmp(&p.dist(b.pos)))
        .map(|(n, _)| n)
}
fn reserved(g: &Game, i: usize, n: usize) -> bool {
    g.players
        .iter()
        .enumerate()
        .any(|(s, p)| s != i && (p.car == Some(n) || p.owned.contains(&n)))
}
// Stop dynamics without changing the settled contact pose or the wheel phase.
fn park(c: &mut Car) {
    c.speed = 0.;
    c.lateral = 0.;
    c.vertical = 0.;
    c.yaw_rate = 0.;
    c.steer = 0.;
    c.traffic = false;
}
fn support(p: Pos, yaw: f32, right: f32, forward: f32) -> Pos {
    let (s, c) = yaw.sin_cos();
    let x = p.x + c * right + s * forward;
    let z = p.z - s * right + c * forward;
    Pos::new(x, drive_height(x, z, p.y), z)
}
fn grade(p: Pos, yaw: f32) -> (f32, f32) {
    let rise = |x, z| support(p, yaw, x, z).y - support(p, yaw, -x, -z).y;
    let pitch = rise(0., 1.32).atan2(2.64);
    (pitch, (rise(1., 0.) * pitch.cos()).atan2(2.))
}
// Reject different decks, cliffs and blocked approaches, not just blocked endpoints.
fn reachable(from: Pos, to: Pos) -> bool {
    if (drive_height(from.x, from.z, from.y) - from.y).abs() > 0.65 {
        return false;
    }
    let count = (from.dist(to) / 0.25).ceil().max(1.) as usize;
    let mut y = from.y;
    for k in 0..=count {
        let f = k as f32 / count as f32;
        let x = from.x + (to.x - from.x) * f;
        let z = from.z + (to.z - from.z) * f;
        let h = drive_height(x, z, y);
        if (h - y).abs() > 0.4 || solid(Pos::new(x, h, z)) {
            return false;
        }
        y = h;
    }
    (to.y - y).abs() < 0.5
}
fn clear_footprint(a: Pos, yaw: f32) -> bool {
    // Cover the longest fleet body, including narrow street posts between corners.
    (-6..=6).all(|x| {
        (-13..=13).all(|z| {
            let b = support(a, yaw, x as f32 * 0.2, z as f32 * 0.2);
            b.x.is_finite() && b.z.is_finite() && (b.y - a.y).abs() < 1.1 && !solid(b)
        })
    })
}
fn exit_point(g: &Game, i: usize, n: usize) -> Option<Pos> {
    let c = &g.cars[n];
    [
        (2., 0.),
        (-2., 0.),
        (2., -1.),
        (-2., -1.),
        (0., -3.1),
        (0., 3.1),
    ]
    .into_iter()
    .map(|(x, z)| support(c.pos, c.yaw, x, z))
    .find(|&a| {
        reachable(c.pos, a)
            && [-0.35, 0., 0.35].into_iter().all(|x| {
                [-0.35, 0., 0.35]
                    .into_iter()
                    .all(|z| !solid(support(a, 0., x, z)))
            })
            && !g
                .cars
                .iter()
                .enumerate()
                .any(|(k, v)| k != n && near(a, v.pos, 2.8))
            && !g
                .players
                .iter()
                .enumerate()
                .any(|(s, p)| s != i && near(a, p.pos, 0.8))
    })
}
fn delivery(g: &Game, i: usize, ignore: Option<usize>) -> Option<(Pos, f32)> {
    let p = &g.players[i];
    if let Some((a, yaw)) = crate::city::curb::garage(p.pos) {
        return (g
            .cars
            .iter()
            .enumerate()
            .all(|(k, c)| Some(k) == ignore || !near(c.pos, a, 5.5))
            && g.players.iter().all(|q| !near(q.pos, a, 2.9))
            && !crate::city::curb::reserved(g, a)
            && reachable(p.pos, a)
            && clear_footprint(a, yaw))
        .then_some((a, yaw));
    }
    // Search beside the caller, including open ground far from any road.
    for turn in [0., 1., 2., 3., 0.5, 1.5, 2.5, 3.5] {
        let yaw = p.yaw + turn * std::f32::consts::FRAC_PI_2;
        for offset in [3.2, 5.] {
            let a = support(p.pos, yaw, offset, 0.);
            if !g
                .cars
                .iter()
                .enumerate()
                .any(|(k, c)| Some(k) != ignore && near(c.pos, a, 5.5))
                && !g.players.iter().any(|q| near(q.pos, a, 2.9))
                && !crate::city::curb::restricted(a, g.tick)
                && !crate::city::curb::reserved(g, a)
                && reachable(p.pos, a)
                && clear_footprint(a, yaw)
            {
                return Some((a, yaw));
            }
        }
    }
    None
}
fn place(c: &mut Car, a: Pos, yaw: f32) {
    park(c);
    c.pos = a;
    c.yaw = yaw;
    (c.pitch, c.roll) = grade(a, yaw);
    c.suspension = [0.; 4];
}
fn enter_exit(g: &mut Game, i: usize) {
    let t = g.tick;
    if let Some(n) = g.players[i].car {
        let c = &g.cars[n];
        if c.speed.hypot(c.lateral) > 1.5 || c.vertical.abs() > 0.8 || c.yaw_rate.abs() > 0.6 {
            return g.players[i].say(t, "Stop before exiting");
        }
        let Some(exit) = exit_point(g, i, n) else {
            return g.players[i].say(t, "No safe exit • move to open ground");
        };
        park(&mut g.cars[n]);
        let p = &mut g.players[i];
        p.car = None;
        p.pos = exit;
        if gate(&p.job) || matches!(p.job.as_str(), "Fare" | "Getaway") {
            cancel(p);
            p.say(t, "Ride abandoned • J for another shift");
        }
        ice::dismount(g, i);
        return;
    }
    let Some(n) = nearest(g, i) else {
        return g.players[i].say(t, "Move closer to a car");
    };
    if reserved(g, i, n) {
        return g.players[i].say(t, "Private or occupied");
    }
    if garage::held(g, i, n) {
        return g.players[i].say(t, "Impounded • K to release");
    }
    let c = &mut g.cars[n];
    let p = &mut g.players[i];
    let stolen = c.traffic && !p.owned.contains(&n);
    park(c);
    p.car = Some(n);
    p.pos = c.pos;
    p.yaw = c.yaw;
    if stolen {
        wanted(g, i, 2);
        g.players[i].say(t, "Hot ride! Lose the patrol • F pulse")
    } else {
        p.say(
            t,
            if p.owned.contains(&n) {
                "Your ride"
            } else {
                "Loaner • B to keep it"
            },
        )
    }
}
fn garage(g: &mut Game, i: usize, buy: bool) {
    let t = g.tick;
    let p = &g.players[i];
    if p.heat > 0 {
        return g.players[i].say(t, "Lose heat first");
    }
    if buy && garage::repair(g, i) {
        return;
    }
    let p = &g.players[i];
    if buy {
        let target = p.car.or_else(|| nearest(g, i));
        if let Some(n) = target
            && (reserved(g, i, n) || p.owned.contains(&n))
        {
            return g.players[i].say(t, "Already claimed");
        }
        if p.cash < PRICE {
            return g.players[i].say(t, format!("Need ${PRICE} • J for work"));
        }
        let n = if let Some(n) = target {
            if p.car.is_none() {
                park(&mut g.cars[n]);
            }
            n
        } else {
            let Some((a, yaw)) = delivery(g, i, None) else {
                return g.players[i].say(t, "No clear delivery space");
            };
            let mut c = Car {
                color: 0xffac35,
                ..Car::default()
            };
            place(&mut c, a, yaw);
            g.cars.push(c);
            g.cars.len() - 1
        };
        let p = &mut g.players[i];
        p.cash -= PRICE;
        p.owned.push(n);
        p.say(t, format!("Ride #{} • -${PRICE} • K recall", n + 1));
    } else {
        if p.car.is_some() {
            return g.players[i].say(t, "Exit to call garage");
        }
        let Some(&n) = p.owned.first() else {
            return g.players[i].say(t, format!("Garage empty • B buy ${PRICE}"));
        };
        if n >= g.cars.len() || reserved(g, i, n) {
            return g.players[i].say(t, "Ride unavailable");
        }
        let Some((pos, yaw)) = delivery(g, i, Some(n)) else {
            return g.players[i].say(t, "No clear space for recall");
        };
        let receipt = match garage::release(g, i, n) {
            Ok(receipt) => receipt,
            Err(reason) => return g.players[i].say(t, reason),
        };
        place(&mut g.cars[n], pos, yaw);
        let p = &mut g.players[i];
        p.owned.rotate_left(1);
        p.say(
            t,
            format!(
                "Ride #{} delivered{receipt} • {:.0}m • K cycle",
                n + 1,
                p.pos.dist(pos)
            ),
        );
    }
}
fn property(g: &mut Game, i: usize) {
    let t = g.tick;
    let p = &g.players[i];
    if p.heat > 0 || p.car.is_some() {
        return g.players[i].say(t, "Home • on foot without heat");
    }
    if p.job == "Duel" {
        return g.players[i].say(t, "X leave Duel before resting");
    }
    if crew::rest(g, i) {
        return;
    }
    if let Some(h) = g.players[i].home {
        let p = &mut g.players[i];
        if near(p.pos, h, 8.) {
            p.hp = 100;
            p.say(t, "Home • fully rested")
        } else {
            p.say(
                t,
                format!(
                    "Home • {} • {:.0}m • ΔX {:+.0} ΔZ {:+.0}",
                    district(h),
                    p.pos.dist(h),
                    h.x - p.pos.x,
                    h.z - p.pos.z
                ),
            )
        }
    } else {
        let h = curb(g.players[i].pos);
        if !near(g.players[i].pos, h, 8.) || solid(h) {
            return g.players[i].say(t, "Find a street to buy a flat");
        }
        if g.players
            .iter()
            .any(|q| q.home.is_some_and(|a| near(a, h, 12.)))
        {
            return g.players[i].say(t, "Lot taken");
        }
        let p = &mut g.players[i];
        if p.cash < DEED {
            return p.say(t, format!("Flat ${DEED} • earn $30 rent per job"));
        }
        p.cash -= DEED;
        p.home = Some(h);
        p.say(t, "Flat bought • H rest here • +$30/job");
    }
}

fn cancel(p: &mut Player) {
    p.job.clear();
    p.goal = None;
    p.job_start = 0;
}
fn cycle(g: &mut Game, i: usize) {
    let paired = crew::partner(g, i).is_some();
    let p = &mut g.players[i];
    let count = MENU.len() - usize::from(!g.pvp);
    let next = MENU
        .iter()
        .position(|&j| j == p.job)
        .map_or(0, |k| (k + 1) % count);
    cancel(p);
    p.job = MENU[next].into();
    p.job_start = g.tick;
    p.goal = match p.job.as_str() {
        "Rail mail" => Some(street((p.pos.x / 480.).round().clamp(-10., 10.) * 480., 8.)),
        "Lantern Drive" => Some(lantern(0)),
        rounds::MARKET | rounds::NIGHT | rounds::PARCEL => Some(crate::buses::lantern()),
        common::COURT | common::RACE => Some(common::start()),
        rounds::ROOF => Some(crate::places::market_roof()),
        rounds::HARBOR => Some(crate::ferry::landing()),
        "Crew" | "Duel" | "Boost" => None,
        "Pixel Pop" => Some(leg(p.pos, 10.)),
        _ => Some(pickup_road(p.pos).ground()),
    };
    if p.job == rounds::MARKET {
        p.say(g.tick, "Market setup • K run roll cart • J next");
    } else if p.job == rounds::ROOF {
        p.say(g.tick, "Roof to quay • K postcard hunt • J next");
    } else if p.job == "Boost" {
        p.say(
            g.tick,
            "Boost • F on foot: district flags • in car: getaway",
        );
    } else if p.job == "Lantern Drive" {
        p.say(
            g.tick,
            "Lantern Drive • F in car at gate • F on foot away: Thorn race",
        );
    } else if p.job == common::RACE {
        p.say(
            g.tick,
            "Park sprint • F at Common • F away on foot: rooftop dash",
        );
    } else if p.job == "Relay" && paired {
        p.say(
            g.tick,
            "Relay • F regular • K Skyhook with Crew on foot at gate",
        );
    } else if p.job == "Relay" {
        p.say(g.tick, "Relay • F public • pair in Crew for Skyhook relay");
    } else if p.job == "Crew" && paired {
        p.say(
            g.tick,
            "Private escort • follow gold gate • stay within 12m • X leave",
        );
    } else if p.job == "Crew" {
        p.say(g.tick, "Crew • both K within 8m to pair • F heal • X leave");
    } else {
        p.say(g.tick, format!("{} • J next • X cancel", p.job));
    }
}
fn stage(p: &mut Player, name: &str, goal: Pos, t: u64) {
    p.job = name.into();
    p.goal = Some(goal);
    p.say(t, format!("{name} → {}", district(goal)));
}
fn limit(job: &str) -> u64 {
    match job {
        ice::PICKUP | "Taxi" | "Circuit" => 90,
        "Rail mail" => 180,
        "Lantern Drive" => 600,
        j if pilot_gate(j).is_some() => 300,
        "Fare" => 45,
        "Gate 1" | "Gate 2" | "Finish" => 40,
        "Getaway" => 30,
        "Express" => 240,
        "Pixel Pop" | "Pop 2" | "Pop 3" => 35,
        "Relay" | "Exchange" | "Anchor" => 90,
        _ => 0,
    }
}
fn pay(g: &mut Game, i: usize, base: i32) {
    garage::wear(g, i);
    let t = g.tick;
    let pos = g.players[i].pos;
    let helpers: Vec<_> = g
        .players
        .iter()
        .enumerate()
        .filter(|(s, q)| {
            *s != i && crew::eligible(g, *s) && near(q.pos, pos, 12.) && crew::compatible(g, i, *s)
        })
        .map(|(s, _)| s)
        .collect();
    let crew = !helpers.is_empty();
    for s in helpers {
        let q = &mut g.players[s];
        let cut = base / 2;
        q.cash = q.cash.saturating_add(cut);
        q.score = q.score.saturating_add(1);
        q.say(t, format!("Crew assist +${cut}"));
    }
    let p = &mut g.players[i];
    let amount = base + if crew { 40 } else { 0 } + if p.home.is_some() { 30 } else { 0 };
    p.cash = p.cash.saturating_add(amount);
    p.score = p.score.saturating_add(1);
    let label = if crew { "Crew bonus!" } else { "Complete!" };
    p.say(t, format!("{} • {label} +${amount} • J more", p.job));
    cancel(p);
}
fn gate(job: &str) -> bool {
    matches!(job, "Gate 1" | "Gate 2" | "Finish") || pilot_gate(job).is_some()
}
fn checkpoint(g: &mut Game, i: usize) {
    if garage::needs_service(g, i) {
        let hint = prompt(g, i);
        return g.players[i].say(g.tick, hint);
    }
    let t = g.tick;
    let p = &mut g.players[i];
    let Some(a) = p.goal else { return };
    let dir = if p.score.is_multiple_of(2) { 1. } else { -1. };
    let elapsed = t.saturating_sub(p.job_start) / HZ;
    if p.car.is_none()
        && (matches!(
            p.job.as_str(),
            "Taxi" | "Circuit" | "Lantern Drive" | "Fare" | "Getaway"
        ) || gate(&p.job))
    {
        return p.say(t, "Bring a car");
    }
    if MENU.contains(&p.job.as_str()) && p.job != ice::PICKUP {
        p.job_start = t;
    }
    match p.job.as_str() {
        "Lantern Drive" => stage(p, "Lantern #1", lantern(1), t),
        j if pilot_gate(j).is_some() => {
            let next = pilot_gate(j).unwrap() + 1;
            if next == LANTERN.len() {
                pay(g, i, if elapsed < 180 { 900 } else { 700 })
            } else {
                stage(p, &format!("Lantern #{next}"), lantern(next), t)
            }
        }
        "Relay" => stage(p, "Exchange", leg(a, 80. * dir), t),
        "Exchange" => {
            let partner = g
                .players
                .iter()
                .enumerate()
                .find(|(s, q)| {
                    *s != i
                        && crew::eligible(g, *s)
                        && near(q.pos, a, 8.)
                        && crew::compatible(g, i, *s)
                })
                .map(|(s, _)| s);
            if let Some(s) = partner {
                crew::withdraw(g, s);
                let finish = leg(a, 80. * dir);
                // Transfer, don't clone, the last leg. The original runner can escort.
                let runner = &mut g.players[i];
                runner.goal = None;
                runner.job = "Crew".into();
                runner.say(t, "Baton passed! Escort for half pay");
                let anchor = &mut g.players[s];
                anchor.job_start = t;
                stage(anchor, "Anchor", finish, t);
            } else {
                g.players[i].say(t, "Bring a Crew partner to this gate");
            }
        }
        "Anchor" => pay(g, i, 360),
        ice::PICKUP => ice::pickup(g, i, a, dir),
        "Rail mail" => {
            let step = if a.x.abs() >= 4800. {
                -a.x.signum()
            } else {
                dir
            };
            stage(p, "Express", street(a.x + 480. * step, a.z), t)
        }
        "Taxi" => stage(p, "Fare", leg(a, 240. * dir), t),
        "Circuit" => stage(p, "Gate 1", leg(a, 160. * dir), t),
        "Gate 1" => stage(p, "Gate 2", leg(a, 80.), t),
        "Gate 2" => stage(p, "Finish", leg(a, -160. * dir), t),
        ice::DROP => ice::deliver(g, i, a, elapsed),
        "Express" => pay(g, i, 315),
        "Fare" => pay(g, i, 180 + 2 * (45 - elapsed as i32)),
        "Finish" => pay(g, i, if elapsed < 25 { 320 } else { 235 }),
        "Getaway" => pay(g, i, 380),
        _ => (),
    }
}

// Patrol positions and the remaining ticks per star survive snapshots in changes.
fn patrol(g: &Game, i: usize) -> Pos {
    let p = g.players[i].pos;
    let coord = |axis: &str, default: f32| {
        g.changes
            .get(&format!("jobs:{i}:{axis}"))
            .map_or(default, |v| f32::from_bits(*v as u32))
    };
    let x = coord("x", p.x);
    let z = coord("z", p.z - 22.);
    Pos::new(x, drive_height(x, z, coord("y", p.y)), z)
}
fn store(g: &mut Game, i: usize, a: Pos) {
    for (axis, value) in [("x", a.x), ("y", a.y), ("z", a.z)] {
        g.changes
            .insert(format!("jobs:{i}:{axis}"), value.to_bits() as i32);
    }
}
fn wanted(g: &mut Game, i: usize, stars: u32) {
    let p = &mut g.players[i];
    p.heat = (p.heat + stars).min(5);
    let a = p.pos;
    store(g, i, street(a.x, a.z - 22.));
    g.changes.insert(format!("jobs:{i}:clock"), 300);
}
fn recover(g: &mut Game, i: usize) {
    ice::abandon(g, i);
    if g.players[i].job == "Crew" {
        crew::withdraw(g, i);
    }
    crate::ferry::release(g, i);
    let impounded = garage::arrest(g, i);
    let p = &mut g.players[i];
    let fine = (p.heat as i32 * 35).min(p.cash.max(0));
    p.cash -= fine;
    if let Some(n) = p.car.take() {
        park(&mut g.cars[n]);
    }
    let busted = p.heat > 0;
    let duel = p.job == "Duel";
    p.cooldown = 0;
    p.train = None;
    g.changes.remove(&format!("places:{i}:jade"));
    p.pos = p.home.unwrap_or_else(spawn);
    p.gait = Default::default();
    p.vertical_speed = 0.;
    p.perched = false;
    p.jump_floor = None;
    p.drift = [0.; 2];
    p.hp = 100;
    p.heat = 0;
    cancel(p);
    p.say(
        g.tick,
        if impounded {
            format!("Busted • -${fine} • ride impounded • K release")
        } else if busted {
            format!("Busted • -${fine} • K recall owned ride")
        } else if duel {
            "Round over • restored to 100 HP • J rematch".into()
        } else {
            "Clinic • restored to 100 HP • no charge".into()
        },
    );
}
fn chase(g: &mut Game, i: usize) {
    let t = g.tick;
    let a = patrol(g, i);
    let p = &mut g.players[i];
    let d = a.dist(p.pos);
    let step = ((5. + p.heat as f32) / HZ as f32 / d.max(0.01)).min(1.);
    let b = support(a, 0., (p.pos.x - a.x) * step, (p.pos.z - a.z) * step);
    if p.train.is_none() && near(b, p.pos, 3.) && t.is_multiple_of(HZ) {
        p.hp -= 10 + p.heat as i32 * 2;
        p.say(t, "Patrol tag! F pulse or keep moving");
    }
    let clock = g.changes.entry(format!("jobs:{i}:clock")).or_insert(300);
    *clock -= if d > 35. { 2 } else { 1 };
    if *clock <= 0 {
        p.heat -= 1;
        *clock = 300;
        if p.heat == 0 {
            p.say(t, "Patrol lost • all clear");
        }
    }
    store(g, i, b);
}
fn duelist(p: &Player) -> bool {
    p.job == "Duel"
        && p.heat == 0
        && p.car.is_none()
        && p.train.is_none()
        && p.hp > 0
        && !p.gait.airborne
        && !p.perched
        && p.home.is_none_or(|home| !near(p.pos, home, 8.))
        && p.pos.dist(spawn()) > 35.
}
fn action(g: &mut Game, i: usize) {
    let t = g.tick;
    let p = &g.players[i];
    if let Some(a) = p.goal.filter(|_| pop(&p.job) && p.heat == 0) {
        if t < p.cooldown || !near(p.pos, a, 16.) {
            return g.players[i].say(t, "Prism • recharge or get within 16m");
        }
        flash(g, i, a, 0xff55da);
        let p = &mut g.players[i];
        p.cooldown = t + 15;
        return match p.job.as_str() {
            "Pixel Pop" => stage(p, "Pop 2", leg(a, 34.), t),
            "Pop 2" => stage(p, "Pop 3", leg(a, 28.), t),
            _ => pay(g, i, 120),
        };
    }
    if p.job != "Crew" && !pop(&p.job) && p.goal.is_some_and(|a| near(p.pos, a, 8.)) {
        return checkpoint(g, i);
    }
    if p.job == "Boost" {
        if p.car.is_none_or(|n| p.owned.contains(&n)) {
            return g.players[i].say(t, "Find a non-owned ride • E then F");
        }
        let a = p.pos;
        let p = &mut g.players[i];
        p.job_start = t;
        stage(p, "Getaway", leg(a, 240.), t);
        wanted(g, i, 3);
        return;
    }
    if t < p.cooldown {
        return;
    }
    if p.heat > 0 {
        let a = patrol(g, i);
        if !near(a, p.pos, 15.) {
            return g.players[i].say(t, "Patrol outside pulse range");
        }
        let b = p.pos;
        let d = a.dist(b).max(0.1);
        store(
            g,
            i,
            street(
                a.x + (a.x - b.x) * 18. / d,
                a.z + if d <= 0.1 { 18. } else { (a.z - b.z) * 18. / d },
            ),
        );
        flash(g, i, a, 0x48efff);
        let p = &mut g.players[i];
        p.cooldown = t + 90;
        p.say(t, "Prism burst! Patrol repelled • 3s recharge");
        return;
    }
    if p.job == "Crew" {
        let ally = g
            .players
            .iter()
            .enumerate()
            .filter(|(s, q)| {
                *s != i
                    && q.job != "Duel"
                    && q.hp > 0
                    && q.hp < 100
                    && crew::compatible(g, i, *s)
                    && q.train.is_none()
                    && near(p.pos, q.pos, 8.)
            })
            .min_by_key(|(_, q)| q.hp)
            .map(|(s, _)| s);
        let Some(s) = ally else {
            return g.players[i].say(t, "No injured teammate within 8m");
        };
        let pos = g.players[s].pos;
        flash(g, i, pos, 0x45ff97);
        let q = &mut g.players[s];
        let gain = 30.min(100 - q.hp);
        q.hp += gain;
        q.say(t, format!("Crew restore +{gain} HP"));
        let p = &mut g.players[i];
        p.cooldown = t + 5 * HZ;
        return p.say(t, format!("Mint Pixel +{gain} HP • recharge 5s"));
    }
    if g.pvp && duelist(p) {
        let target = g
            .players
            .iter()
            .enumerate()
            .filter(|(s, q)| *s != i && duelist(q) && near(q.pos, p.pos, 14.))
            .min_by(|(_, a), (_, b)| p.pos.dist(a.pos).total_cmp(&p.pos.dist(b.pos)))
            .map(|(s, _)| s);
        let Some(s) = target else {
            return g.players[i].say(t, "No consenting player nearby");
        };
        let pos = g.players[s].pos;
        flash(g, i, pos, 0xff55da);
        let q = &mut g.players[s];
        q.hp -= 25;
        q.say(t, "Duel tag -25 • X leave");
        let win = q.hp <= 0;
        if win {
            recover(g, s);
        }
        let p = &mut g.players[i];
        p.cooldown = t + 24;
        if win {
            p.score = p.score.saturating_add(1);
            p.say(t, "Duel won • +1")
        } else {
            p.say(t, "Prism • -25 HP")
        }
    } else {
        let hint = prompt(g, i);
        g.players[i].say(t, hint);
    }
}

pub fn act(g: &mut Game, i: usize, action_key: char) {
    if i >= g.players.len() {
        return;
    }
    if g.players[i].job == "Crew" && (matches!(action_key, 'x' | 'j') || g.players[i].hp <= 0) {
        crew::withdraw(g, i);
    }
    if action_key == 'x' {
        crew::leave(g, i);
    }
    dispatch(g, i, action_key);
    crew::guide(g, i);
}
fn dispatch(g: &mut Game, i: usize, action_key: char) {
    let t = g.tick;
    static BURST: keys::SeatKeys<String> = keys::SeatKeys::new(|i| format!("jobs:{i}:burst"));
    if let Some(life) = g.changes.get_mut(BURST.get(i).as_str()) {
        *life = (*life - 1).max(0);
    }
    ice::advance(g, i);
    business::advance(g, i);
    explore::advance(g, i);
    rounds::advance(g, i);
    common::advance(g, i);
    let p = &mut g.players[i];
    let seconds = limit(&p.job);
    if seconds > 0 && t.saturating_sub(p.job_start) >= seconds * HZ {
        cancel(p);
        p.say(t, "Window missed • J retry");
    }
    if p.job == "Duel" && !g.pvp {
        cancel(p);
    }
    if p.heat > 0 {
        chase(g, i);
    }
    if matches!(action_key, 'x' | 'j') {
        ice::abandon(g, i);
    }
    let pair = action_key == 'k' && crew::partner(g, i).is_none();
    let p = &mut g.players[i];
    if p.hp <= 0 {
        return recover(g, i);
    }
    if p.heat == 0 && p.job != "Duel" && t.is_multiple_of(HZ) {
        p.hp = (p.hp + 2).min(100);
    }
    if garage::control(g, i, action_key) {
        return;
    }
    let p = &mut g.players[i];
    if action_key == 'x' {
        cancel(p);
        return p.say(t, "Free roam");
    }
    if action_key == 'j' {
        return cycle(g, i);
    }
    // Event clocks run even without input. Never forward a finish-tick F to
    // free roam or the next stage, or pay a seat that cancelled this tick.
    let job = p.job.as_str();
    let previous = (action_key == 'f').then(|| p.job.clone());
    if street_race::active(job) {
        street_race::advance(g, i);
    } else if parkour::active(job) {
        parkour::advance(g, i);
    } else if tandem::active(job) {
        tandem::advance(g, i);
    } else if flags::active(job) {
        flags::advance(g, i);
    }
    if previous.is_some_and(|name| name != g.players[i].job) {
        return;
    }
    let p = &g.players[i];
    if p.train.is_some() {
        return;
    }
    if gate(&p.job) && p.goal.is_some_and(|a| near(p.pos, a, 8.)) {
        return checkpoint(g, i);
    }
    match action_key {
        'e' => enter_exit(g, i),
        'f' if p.job == "Boost" && p.car.is_none() => flags::start(g, i),
        'f' if p.job == "Lantern Drive" && p.car.is_none() && !near(p.pos, lantern(0), 8.) => {
            street_race::start(g, i)
        }
        'f' if p.job == common::RACE && p.car.is_none() && p.pos.dist(common::start()) > 12. => {
            parkour::start(g, i)
        }
        'f' if street_race::active(&p.job) => street_race::interact(g, i),
        'f' if parkour::active(&p.job) => parkour::interact(g, i),
        'f' if flags::active(&p.job) => flags::interact(g, i),
        'f' if tandem::active(&p.job) => tandem::interact(g, i),
        'f' if business::active(&p.job) => business::interact(g, i),
        'f' if explore::active(&p.job) => explore::interact(g, i),
        'f' if common::active(&p.job) => common::interact(g, i),
        'f' if rounds::active(&p.job) => rounds::interact(g, i),
        'f' if p.job.is_empty() => {
            if !crate::places::invest(g, i) {
                action(g, i);
            }
        }
        'f' => action(g, i),
        'b' => garage(g, i, true),
        'k' if p.job == "Relay"
            && p.car.is_none()
            && p.goal.is_some_and(|a| near(p.pos, a, 8.))
            && crew::partner(g, i).is_some_and(|s| g.players[s].job == "Crew") =>
        {
            tandem::start(g, i)
        }
        'k' if p.job == rounds::MARKET => business::start(g, i),
        'k' if p.job == rounds::ROOF => explore::start(g, i),
        'k' if p.job == "Crew" && pair => crew::invite(g, i),
        'k' if p.job == "Crew" => {
            if !ice::collect(g, i) {
                garage(g, i, false);
            }
        }
        'k' => garage(g, i, false),
        'h' => property(g, i),
        _ => (),
    }
}

pub fn prompt(g: &Game, i: usize) -> String {
    let Some(p) = g.players.get(i) else {
        return String::new();
    };
    if let Some(offer) = crate::places::share_prompt(g, i) {
        return offer;
    }
    if (p.job.is_empty() || garage::needs_service(g, i))
        && p.train.is_none()
        && p.heat == 0
        && let Some(hint) = garage::prompt(g, i)
    {
        return hint;
    }
    if street_race::active(&p.job) {
        return street_race::prompt(g, i);
    }
    if parkour::active(&p.job) {
        return parkour::prompt(g, i);
    }
    if tandem::active(&p.job) {
        return tandem::prompt(g, i);
    }
    if flags::active(&p.job) {
        return flags::prompt(g, i);
    }
    if p.job == "Crew" && p.heat == 0 {
        return crew::prompt(g, i);
    }
    if let Some(a) = p.goal {
        if matches!(p.job.as_str(), ice::PICKUP | ice::DROP) {
            return ice::prompt(g, i, a);
        }
        if business::active(&p.job) {
            return business::prompt(g, i, a);
        }
        if explore::active(&p.job) {
            return explore::prompt(g, i, a);
        }
        if p.job == common::RACE && p.car.is_none() && p.pos.dist(a) > 12. {
            return format!(
                "F rooftop dash • park sprint at Common {:.0}m",
                p.pos.dist(a)
            );
        }
        if common::active(&p.job) {
            return common::prompt(g, i, a);
        }
        if rounds::active(&p.job) {
            let hint = rounds::prompt(g, i, a);
            return match p.job.as_str() {
                rounds::MARKET => format!("{hint} • K roll cart"),
                rounds::ROOF => format!("{hint} • K postcards"),
                _ => hint,
            };
        }
        let left = limit(&p.job).saturating_sub(g.tick.saturating_sub(p.job_start) / HZ);
        let instruction = match p.job.as_str() {
            "Lantern Drive" if p.car.is_none() && !near(p.pos, a, 8.) => {
                "F Thorn race • pilot by car"
            }
            "Relay" if crew::partner(g, i).is_some() => {
                "F regular • K Skyhook at gate on foot + Crew"
            }
            "Taxi" | "Circuit" | "Lantern Drive" if p.car.is_none() => "Need car",
            j if pop(j) => "F Prism ≤16m",
            "Exchange" => "F + Crew",
            j if gate(j) => "Drive through",
            _ if p.train.is_some() => "Exit at stop",
            _ => "F",
        };
        return format!(
            "{} {left}s • {instruction} {:.0}m ΔX{:+.0} Z{:+.0}",
            p.job,
            p.pos.dist(a),
            a.x - p.pos.x,
            a.z - p.pos.z
        );
    }
    if p.job == "Boost" {
        if p.car.is_none() {
            return "F district flag recovery • E borrow/steal for Boost".into();
        }
        return "Boost • E borrow/steal • F start $380".into();
    }
    if p.heat > 0 {
        return format!(
            "Patrol {:.0}m • F pulse <15m • flee",
            patrol(g, i).dist(p.pos)
        );
    }
    if p.job == "Duel" {
        return if duelist(p) {
            format!("Prism • F tag 14m • {} HP • X leave", p.hp)
        } else {
            "Duel • on foot away from home & spawn • X leave".into()
        };
    }
    if p.train.is_some() {
        return "J jobs • X cancel".into();
    }
    if p.car.is_some() {
        return "E exit • J shifts • B buy".into();
    }
    if let Some(n) = nearest(g, i) {
        return if reserved(g, i, n) {
            "Private ride"
        } else if g.cars[n].traffic {
            "E steal (+heat) • B buy $350"
        } else {
            "E drive • B buy $350"
        }
        .into();
    }
    crate::districts::prompt(g, i).unwrap_or_else(|| {
        "J jobs/drive relief at Salt Exchange North • B car $350 • K garage • H flat $750".into()
    })
}

fn pop(job: &str) -> bool {
    matches!(job, "Pixel Pop" | "Pop 2" | "Pop 3")
}

// A fixed-size snapshot per seat keeps bursts visible after a target moves or resets.
fn flash(g: &mut Game, i: usize, end: Pos, color: i32) {
    let a = g.players[i].pos;
    for (k, v) in [a.x, a.y, a.z, end.x, end.y, end.z].into_iter().enumerate() {
        g.changes
            .insert(format!("jobs:{i}:fx{k}"), v.to_bits() as i32);
    }
    g.changes.insert(format!("jobs:{i}:tint"), color);
    g.changes.insert(format!("jobs:{i}:burst"), 12);
}
fn pixels(g: &Game, i: usize, out: &mut Vec<Block>) {
    let Some(&life) = g.changes.get(&format!("jobs:{i}:burst")) else {
        return;
    };
    if life <= 0 {
        return;
    }
    let read = |k| {
        f32::from_bits(
            g.changes
                .get(&format!("jobs:{i}:fx{k}"))
                .copied()
                .unwrap_or_default() as u32,
        )
    };
    let color = g.changes[&format!("jobs:{i}:tint")] as u32;
    let a = Pos::new(read(0), read(1) + 1.35, read(2));
    let b = Pos::new(read(3), read(4) + 1.35, read(5));
    let radius = 0.25 + (12 - life) as f32 * 0.085;
    for k in 0..8 {
        let theta = k as f32 * std::f32::consts::FRAC_PI_4;
        let (s, c) = theta.sin_cos();
        out.push(Block::new(
            Pos::new(b.x + c * radius, b.y + s * radius, b.z + c * radius),
            0.2,
            0.2,
            0.2,
            color,
        ));
        if life > 5 {
            let f = (k + 1) as f32 / 9.;
            out.push(Block::new(
                Pos::new(
                    a.x + (b.x - a.x) * f,
                    a.y + (b.y - a.y) * f,
                    a.z + (b.z - a.z) * f,
                ),
                0.18,
                0.18,
                0.18,
                if k % 2 == 0 { color } else { 0xffffff },
            ));
        }
    }
}
fn cruiser(a: Pos, target: Pos, t: u64, out: &mut Vec<Block>) {
    let yaw = (target.x - a.x).atan2(target.z - a.z);
    let (pitch, roll) = grade(a, yaw);
    let mut part = |x, y, z, w, h, d, color| {
        let mut b = Block::part(
            a,
            Pos::new(x, y, z),
            Pos::new(w, h, d),
            color,
            yaw,
            pitch,
            roll,
        );
        b.wheel = color == 0x121224;
        out.push(b);
    };
    part(0., 0.62, 0., 2., 0.7, 4.2, 0x182449);
    part(0., 1.22, -0.16, 1.72, 0.64, 2.18, 0x50789a);
    part(0., 1.56, -0.16, 1.8, 0.12, 2.28, 0xe1edff);
    for side in [-1., 1.] {
        part(side * 1.01, 0.8, 0., 0.05, 0.23, 3.9, 0xe1edff);
        part(side * 0.68, 0.72, 2.12, 0.46, 0.26, 0.1, 0xfff3a0);
        part(side * 0.68, 0.72, -2.12, 0.46, 0.26, 0.1, 0xff364f);
        for axle in [-1.32, 1.32] {
            part(side, 0.36, axle, 0.26, 0.72, 0.72, 0x121224);
        }
        part(
            side * 0.42,
            1.75,
            0.,
            0.78,
            0.24,
            0.46,
            if (side > 0.) == (t % 12 < 6) {
                0xff3855
            } else {
                0x449aff
            },
        );
    }
}

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let Some(p) = g.players.get(seat) else { return };
    ice::blocks(g, seat, out);
    common::blocks(g, seat, out);
    crew::marker(g, seat, out);
    if street_race::active(&p.job) {
        street_race::draw(g, seat, out);
    }
    if flags::active(&p.job) {
        flags::draw(g, seat, out);
    }
    if parkour::active(&p.job) {
        parkour::draw(g, seat, out);
    }
    let pilot = if p.job == "Lantern Drive" {
        Some(0)
    } else {
        pilot_gate(&p.job)
    };
    let road_heading = |a: Pos| closest_road(a).heading();
    let heading = pilot.map_or_else(
        || {
            if business::active(&p.job)
                || explore::active(&p.job)
                || rounds::active(&p.job)
                || common::active(&p.job)
                || parkour::active(&p.job)
                || matches!(p.job.as_str(), "Rail mail" | "Express")
            {
                0.
            } else {
                p.goal.map_or(0., road_heading)
            }
        },
        |index| {
            let (_, _, dx, dz) = LANTERN[index];
            dx.atan2(dz)
        },
    );
    for (marker, color, yaw) in [
        (
            p.goal.filter(|_| !parkour::active(&p.job)),
            0xffdd45,
            heading,
        ),
        (p.home, 0x55ffbf, p.home.map_or(0., road_heading)),
    ] {
        if let Some(a) = marker {
            let (pitch, roll) = grade(a, yaw);
            for dx in [-4., 4.] {
                out.push(Block::part(
                    a,
                    Pos::new(dx, 2.5, 0.),
                    Pos::new(0.2, 5., 0.2),
                    color,
                    yaw,
                    pitch,
                    roll,
                ));
            }
            out.push(Block::part(
                a,
                Pos::new(0., 5.1, 0.),
                Pos::new(8.2, 0.3, 0.3),
                color,
                yaw,
                pitch,
                roll,
            ));
        }
    }
    if let Some(a) = p.goal.filter(|_| pop(&p.job)) {
        let y = a.y + 1.35 + (g.tick as f32 * 0.12).sin() * 0.22;
        out.push(Block::new(Pos::new(a.x, y, a.z), 1.1, 1.1, 1.1, 0xff55da));
        out.push(Block::new(Pos::new(a.x, y, a.z), 1.55, 0.3, 1.55, 0xffed93));
    }
    for (i, q) in g.players.iter().enumerate() {
        pixels(g, i, out);
        // A hovering pixel familiar changes colour while its charge refills.
        if q.train.is_none()
            && q.pos.dist(p.pos) < 45.
            && (pop(&q.job) || q.job == "Crew" || q.heat > 0 || (g.pvp && duelist(q)))
        {
            let (s, c) = q.yaw.sin_cos();
            let lift = if q.car.is_some() { 2.1 } else { 1.42 };
            let tint = if g.tick < q.cooldown {
                0x716288
            } else if q.heat > 0 {
                0x48efff
            } else if q.job == "Crew" {
                0x45ff97
            } else {
                0xff55da
            };
            for (offset, width, color) in [
                (0., 0.38, tint),
                (0.23, 0.16, 0xffef99),
                (-0.23, 0.16, 0xffffff),
            ] {
                let mut pixel = Block::new(
                    Pos::new(
                        q.pos.x + c * 0.52 + s * 0.26,
                        q.pos.y + lift + offset,
                        q.pos.z - s * 0.52 + c * 0.26,
                    ),
                    width,
                    width,
                    width,
                    color,
                );
                pixel.yaw = q.yaw;
                out.push(pixel);
            }
        }
        if g.pvp && duelist(q) && duelist(p) && q.pos.dist(p.pos) < 18. {
            let width = q.hp as f32 / 100.;
            out.push(Block::new(
                Pos::new(q.pos.x, q.pos.y + 2.25, q.pos.z),
                width,
                0.13,
                0.18,
                if q.hp > 25 { 0x45ff97 } else { 0xff3855 },
            ));
        }
        if q.heat > 0 {
            cruiser(patrol(g, i), q.pos, g.tick, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        let pos = street(160., 0.);
        Game {
            players: vec![
                Player {
                    pos,
                    hp: 100,
                    ..Player::default()
                };
                2
            ],
            cars: vec![Car {
                pos,
                ..Car::default()
            }],
            ..Game::default()
        }
    }

    #[test]
    fn idle_dispatch_keeps_zero_burst_and_reads_live_crew_links() {
        let mut g = game();
        g.players[1].job = "Crew".into();
        g.players[0].goal = Some(street(180., 0.));
        g.changes.insert("jobs:0:burst".into(), 2);
        g.changes.insert("jobs:0:shop".into(), 0);
        g.changes.insert("jobs:0:partner".into(), 1);
        for left in [1, 0, 0] {
            g.tick += 1;
            act(&mut g, 0, '\0');
            assert_eq!(g.changes.len(), 2);
            assert_eq!(g.changes.get("jobs:0:burst"), Some(&left));
            assert_eq!(g.players[1].goal, g.players[0].goal);
        }
        g.changes.remove("jobs:0:partner");
        g.players[0].goal = None;
        act(&mut g, 0, '\0');
        assert_eq!(g.players[1].goal, Some(street(180., 0.)));
    }

    #[test]
    fn relief_controls_own_j_and_skip_cannot_earn_or_cycle_jobs() {
        use crate::{advance, fresh, model::Input};
        let mut g = fresh(1);
        g.players[0].pos = street(25., 87.6);
        g.tick = 600;
        let cash = g.players[0].cash;
        let key = |action| Input {
            action,
            ..Default::default()
        };
        advance(&mut g, &[key('j')]);
        assert!(g.players[0].job.is_empty());
        assert!(crate::prompt(&g, 0).contains("E board before moving"));
        advance(
            &mut g,
            &[Input {
                forward: 1.,
                ..Default::default()
            }],
        );
        assert_eq!(g.players[0].cash, cash);
        assert!(!crate::prompt(&g, 0).contains("E board before moving"));
        advance(&mut g, &[key('j')]);
        advance(&mut g, &[key('e')]);
        assert!(crate::prompt(&g, 0).contains("Doors open"));
        advance(&mut g, &[key('j')]);
        assert!(g.players[0].job.is_empty());
        assert_eq!(g.players[0].cash, cash);
    }

    #[test]
    fn survey_targets_stay_on_roads_at_bends_and_ends() {
        let mut checked = 0;
        for (name, route) in crate::world::road_routes() {
            for start in [route[0], route[route.len() / 2], route[route.len() - 1]] {
                checked += 1;
                let a = closest_road(start).ground();
                assert!(a.dist(start) < 4., "{name}: {a:?}");
                assert!(a.dist(curb(a)) < 4.);
                for metres in [80., -80., 240., -160., 160., 10.] {
                    let b = leg(a, metres);
                    assert!(b.dist(a) > 7. && !solid(b), "{name}: {a:?} -> {b:?}");
                    assert!(
                        crate::world::road_routes()
                            .any(|(_, points)| points.iter().any(|q| q.dist(b) < 0.01)),
                        "{name}: {b:?}"
                    );
                    assert_eq!(height(b.x, b.z), b.y);
                }
            }
        }
        assert!(checked >= 3);
    }
    #[test]
    fn remote_race_tracks_the_survey_and_pays() {
        let mut g = game();
        let pos = street(1920., -1120.);
        g.players[0].pos = pos;
        g.cars[0].pos = pos;
        act(&mut g, 0, 'e');
        for _ in 0..3 {
            act(&mut g, 0, 'j');
        }
        act(&mut g, 0, 'f');
        for _ in 0..3 {
            let a = g.players[0].goal.unwrap();
            assert!(crate::world::road_distance(a.x, a.z) < 0.1);
            assert!(!solid(a));
            let mut out = Vec::new();
            blocks(&g, 0, &mut out);
            assert_eq!(out[0].yaw, closest_road(a).heading());
            g.players[0].pos = a;
            g.cars[0].pos = a;
            g.tick += 5 * HZ;
            act(&mut g, 0, '\0');
        }
        assert_eq!(g.players[0].cash, 320);
    }
    #[test]
    fn town_pickups_and_drops_use_survey_samples() {
        for (x, z) in [
            (-720., -160.),
            (-720., 160.),
            (720., -160.),
            (720., 160.),
            (157., 39.),
            (-252., -71.),
            (-406., 70.),
            (226., -118.),
        ] {
            let mut g = game();
            g.players[0].pos = street(x, z);
            act(&mut g, 0, 'j');
            let pickup = g.players[0].goal.unwrap();
            let nearest = crate::world::road_routes()
                .flat_map(|(_, r)| r)
                .map(|q| q.dist(g.players[0].pos))
                .fold(f32::INFINITY, f32::min);
            assert!((pickup.dist(g.players[0].pos) - nearest).abs() < 0.01);
            g.players[0].pos = pickup;
            act(&mut g, 0, 'f');
            let drop = g.players[0].goal.unwrap();
            assert!(pickup.dist(drop) > 16. && !solid(drop));
            assert!(
                crate::world::road_routes()
                    .any(|(_, points)| points.iter().any(|q| q.dist(drop) < 0.01))
            );
        }
    }
    #[test]
    fn offroad_recall_exit_and_recovery_keep_parked_contact() {
        let mut g = game();
        g.players[0].owned.push(0);
        let ground = (10..70)
            .flat_map(|z| (10..70).map(move |x| street(x as f32 + 320., z as f32 + 320.)))
            .find(|&p| {
                crate::world::road_distance(p.x, p.z) > 14.
                    && clear_footprint(p, 0.)
                    && clear_footprint(support(p, 0., 3.2, 0.), 0.)
            })
            .unwrap();
        g.players[0].pos = ground;
        act(&mut g, 0, 'k');
        let pos = g.cars[0].pos;
        assert!(pos.dist(ground) < 5.5);
        assert!(clear_footprint(pos, g.cars[0].yaw));
        act(&mut g, 0, 'e');
        assert_eq!(g.players[0].car, Some(0));
        g.cars[0].lateral = 4.;
        act(&mut g, 0, 'e');
        assert_eq!(g.players[0].car, Some(0));
        g.cars[0].lateral = 0.1;
        g.cars[0].suspension = [0.03; 4];
        g.cars[0].yaw_rate = 0.2;
        act(&mut g, 0, 'e');
        assert_eq!(g.players[0].car, None);
        assert!(!solid(g.players[0].pos));
        assert_eq!(g.cars[0].pos, pos);
        assert_eq!(g.cars[0].suspension, [0.03; 4]);
        assert_eq!(g.cars[0].lateral, 0.);
        act(&mut g, 0, 'e');
        assert_eq!(g.players[0].car, Some(0));
        g.players[0].hp = 0;
        act(&mut g, 0, '\0');
        assert_eq!(g.cars[0].pos, pos);
        assert_eq!(g.players[0].owned, vec![0]);
    }
    #[test]
    fn blocked_delivery_and_cross_deck_entry_are_refused() {
        let mut g = game();
        g.players[0].owned.push(0);
        let old = g.cars[0].pos;
        g.players[0].pos = spawn();
        act(&mut g, 0, 'k');
        assert_eq!(g.cars[0].pos, old);
        let below = street(0., 120.);
        let upper = Pos::new(0., drive_height(0., 120., below.y + 5.), 120.);
        assert!(!reachable(below, upper));
        g.players[0].pos = below;
        g.cars[0].pos = upper;
        act(&mut g, 0, 'e');
        assert_eq!(g.players[0].car, None);
    }
    #[test]
    fn pilot_uses_every_terrain_station() {
        let mut g = game();
        g.players[0].pos = lantern(0);
        g.cars[0].pos = lantern(0);
        for _ in 0..9 {
            act(&mut g, 0, 'j');
        }
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, "Lantern Drive");
        act(&mut g, 0, 'e');
        act(&mut g, 0, 'f');
        for index in 1..LANTERN.len() {
            let a = lantern(index);
            assert!(!solid(a));
            assert_eq!(g.players[0].goal, Some(a));
            g.tick += 10 * HZ;
            g.players[0].pos = a;
            g.cars[0].pos = a;
            act(&mut g, 0, '\0');
        }
        assert_eq!(g.players[0].cash, 900);
        assert!(g.players[0].job.is_empty());
    }
    #[test]
    fn mail_allows_a_full_wait_and_leg_at_terminal() {
        let mut g = game();
        g.players[0].pos = street(4800., 8.);
        for _ in 0..5 {
            act(&mut g, 0, 'j');
        }
        act(&mut g, 0, 'f');
        g.tick = 180 * HZ;
        act(&mut g, 0, '\0');
        assert_eq!(g.players[0].goal, Some(street(4320., 8.)));
        g.tick += 30 * HZ;
        g.players[0].pos = street(4320., 8.);
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].cash, 315);
    }
    #[test]
    fn exclusive_purchase_and_recall() {
        let mut g = game();
        for p in &mut g.players {
            p.cash = PRICE;
        }
        act(&mut g, 0, 'b');
        act(&mut g, 1, 'b');
        act(&mut g, 1, 'e');
        assert_eq!(g.players[0].cash, 0);
        assert_eq!(g.players[1].cash, PRICE);
        assert_eq!(g.players[1].car, None);
        assert!(g.players[1].owned.is_empty());
        g.players[0].pos = street(320., 0.);
        act(&mut g, 0, 'k');
        act(&mut g, 0, 'e');
        assert_eq!(g.players[0].car, Some(0));
        assert_eq!(g.players[0].heat, 0);
    }

    #[test]
    fn paid_shift_requires_one_stopped_repair_before_next_pickup() {
        let mut g = game();
        g.players[0].cash = PRICE;
        for key in ['b', 'e', 'j', 'j', 'f'] {
            act(&mut g, 0, key);
        }
        assert_eq!(g.players[0].job, "Fare");
        let end = g.players[0].goal.unwrap();
        g.players[0].pos = end;
        g.cars[0].pos = end;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].cash, 270);
        assert!(prompt(&g, 0).contains("B repair"));
        for key in ['j', 'j', 'f'] {
            act(&mut g, 0, key);
        }
        assert_eq!(g.players[0].job, "Taxi");
        for key in ['b', 'b', 'f'] {
            act(&mut g, 0, key);
        }
        assert_eq!(g.players[0].cash, 245);
        assert_eq!(g.players[0].job, "Fare");
    }

    #[test]
    fn busted_owner_cannot_bypass_impound_or_pay_for_failed_delivery() {
        let mut g = game();
        g.players[0].cash = PRICE + 100;
        act(&mut g, 0, 'b');
        act(&mut g, 0, 'e');
        g.players[0].heat = 1;
        g.players[0].hp = 0;
        act(&mut g, 0, '\0');
        assert_eq!(g.players[0].pos, spawn());
        act(&mut g, 0, 'k'); // no delivery space upstairs
        assert_eq!(g.players[0].cash, 65);
        g.players[0].pos = g.cars[0].pos;
        act(&mut g, 0, 'e');
        assert_eq!(g.players[0].car, None);
        g.players[0].pos = street(320., 0.);
        act(&mut g, 0, 'k');
        act(&mut g, 0, 'e');
        assert_eq!(g.players[0].cash, 15);
        assert_eq!(g.players[0].car, Some(0));
    }

    #[test]
    fn delivery_can_change_modes_and_pays_once() {
        for mode in 0..3 {
            let mut g = game();
            act(&mut g, 0, 'j');
            act(&mut g, 0, 'f');
            if mode == 1 {
                act(&mut g, 0, 'e');
            }
            if mode == 2 {
                g.players[0].train = Some(0);
            }
            let end = g.players[0].goal.unwrap();
            g.players[0].pos = end;
            if mode == 2 {
                act(&mut g, 0, 'f');
                assert_eq!(g.players[0].cash, 0);
                g.players[0].train = None;
            }
            g.players[1].pos = end;
            g.players[1].job = "Crew".into();
            act(&mut g, 0, 'f');
            act(&mut g, 0, 'f');
            assert_eq!(g.players[0].cash, 185);
            assert_eq!(g.players[1].cash, 72);
            assert!(g.players[0].goal.is_none());
        }
    }

    #[test]
    fn pickup_expires_even_on_idle_tick() {
        let mut g = game();
        act(&mut g, 0, 'j');
        g.tick = 90 * HZ;
        act(&mut g, 0, '\0');
        assert!(g.players[0].job.is_empty());
        assert_eq!(g.players[0].cash, 0);
    }

    #[test]
    fn race_requires_car_and_all_gates() {
        let mut g = game();
        for _ in 0..3 {
            act(&mut g, 0, 'j');
        }
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, "Circuit");
        act(&mut g, 0, 'e');
        act(&mut g, 0, 'f');
        for expected in ["Gate 1", "Gate 2", "Finish"] {
            assert_eq!(g.players[0].job, expected);
            assert_eq!(g.players[0].cash, 0);
            let a = g.players[0].goal.unwrap();
            g.players[0].pos = a;
            g.cars[0].pos = a;
            g.tick += 5 * HZ;
            act(&mut g, 0, '\0');
        }
        assert_eq!(g.players[0].cash, 320);
    }

    #[test]
    fn theft_then_broke_recovery_or_escape() {
        let mut g = game();
        g.cars[0].traffic = true;
        act(&mut g, 0, 'e');
        assert_eq!(g.players[0].heat, 2);
        assert!(!g.cars[0].traffic);
        let mut escaped = g.clone();
        escaped.players[0].pos = street(480., 0.);
        for tick in 1..=300 {
            escaped.tick = tick;
            act(&mut escaped, 0, '\0');
        }
        assert_eq!(escaped.players[0].heat, 0);
        assert_eq!(escaped.players[0].car, Some(0));
        for tick in 1..=450 {
            g.tick = tick;
            act(&mut g, 0, '\0');
        }
        let p = &g.players[0];
        assert_eq!((p.hp, p.heat, p.cash, p.car), (100, 0, 0, None));
        assert_eq!(p.pos, spawn());
    }

    #[test]
    fn duel_needs_policy_and_two_consents() {
        let mut g = game();
        for p in &mut g.players {
            p.job = "Duel".into();
        }
        act(&mut g, 0, 'f');
        assert_eq!(g.players[1].hp, 100);
        g.pvp = true;
        g.players[0].job = "Duel".into();
        act(&mut g, 0, 'f');
        assert_eq!(g.players[1].hp, 75);
        act(&mut g, 1, 'x');
        g.tick = 30;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[1].hp, 75);
    }

    #[test]
    fn prism_stages_and_fades() {
        let mut g = game();
        for _ in 0..7 {
            act(&mut g, 0, 'j');
        }
        assert_eq!(g.players[0].job, "Pixel Pop");
        act(&mut g, 0, 'f');
        let mut v = vec![];
        pixels(&g, 0, &mut v);
        assert!(!v.is_empty());
        for tick in 1..=15 {
            g.tick = tick;
            act(&mut g, 0, '\0');
        }
        v.clear();
        pixels(&g, 0, &mut v);
        assert!(v.is_empty());
        for _ in 0..2 {
            let a = g.players[0].goal.unwrap();
            g.players[0].pos = a;
            act(&mut g, 0, 'f');
            g.tick += 15;
        }
        assert_eq!(g.players[0].cash, 120);
        assert_eq!(g.players[1].hp, 100);
    }
    #[test]
    fn relay_transfers_only_once() {
        let mut g = game();
        for _ in 0..8 {
            act(&mut g, 0, 'j');
        }
        act(&mut g, 0, 'f');
        let a = g.players[0].goal.unwrap();
        g.players[0].pos = a;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, "Exchange");
        g.players[1].job = "Crew".into();
        g.players[1].pos = a;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, "Crew");
        assert!(g.players[0].goal.is_none());
        let b = g.players[1].goal.unwrap();
        for p in &mut g.players {
            p.pos = b;
        }
        act(&mut g, 1, 'f');
        act(&mut g, 1, 'f');
        assert_eq!((g.players[0].cash, g.players[1].cash), (180, 400));
    }
    #[test]
    fn crew_restore_respects_cooldown_and_duels() {
        let mut g = game();
        g.players[0].job = "Crew".into();
        g.players[1].hp = 45;
        act(&mut g, 0, 'f');
        act(&mut g, 0, 'f');
        assert_eq!(g.players[1].hp, 75);
        g.tick = 151;
        g.players[1].job = "Duel".into();
        act(&mut g, 0, 'f');
        assert_eq!(g.players[1].hp, 75);
    }
    #[test]
    fn flat_is_exclusive_and_pays_rent() {
        let mut g = game();
        for p in &mut g.players {
            p.cash = DEED;
        }
        act(&mut g, 0, 'h');
        act(&mut g, 1, 'h');
        assert!(g.players[0].home.is_some());
        assert_eq!(g.players[1].cash, DEED);
        act(&mut g, 0, 'j');
        act(&mut g, 0, 'f');
        let end = g.players[0].goal.unwrap();
        g.players[0].pos = end;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].cash, 175);
    }
}
