//! Timetabled buses. No render-side state. `places` is private to a seat;
//! `service/` is the existing replicated public world namespace.
use crate::{model::*, world};
use std::sync::LazyLock;
#[cfg(any(test, feature = "client"))]
pub(crate) mod access;
#[cfg(feature = "client")]
pub mod atlas;
mod dispatch;
#[cfg(feature = "client")]
pub(crate) mod planner;
mod routes;
mod shift;
#[cfg(test)]
mod tests;
mod transfers;
mod view;
pub(crate) use dispatch::ridge_board;
use dispatch::*;
use routes::{Pose, ROUTES, Route, offset};
pub use view::blocks;

// Same public decimetre snapshot as the atlas. Warnings suspend new
// boardings too, but never prevent a passenger from getting off.
pub(crate) fn regional_closures(g: &Game) -> impl Iterator<Item = (Pos, i32)> + '_ {
    use std::ops::Bound::{Included, Unbounded};
    const PREFIX: &str = "service/street/closure/";
    g.changes
        .range::<str, _>((Included(PREFIX), Unbounded))
        .take_while(|(key, _)| key.starts_with(PREFIX))
        .filter_map(|(key, left)| {
            let mut fields = key[PREFIX.len()..].split('/');
            let mut coordinate = || Some(fields.next()?.parse::<i32>().ok()? as f32 / 10.);
            let p = Pos::new(coordinate()?, coordinate()?, coordinate()?);
            (fields.next().is_none() && (1..=630).contains(left)).then_some((p, *left))
        })
}

fn closures(g: &Game) -> impl Iterator<Item = Pos> + '_ {
    let incident = g
        .changes
        .get("service/street/site")
        .copied()
        .filter(|site| {
            (22..=58).contains(site)
                && g.changes
                    .get("service/street/incident")
                    .is_some_and(|&t| t > 0)
        });
    incident
        .into_iter()
        .map(|site| Pos::new(2.9, world::height(2.9, site as f32), site as f32))
        .chain(regional_closures(g).map(|(p, _)| p))
}

fn closed(g: &Game, p: Pos) -> bool {
    closures(g).any(|c| p.dist(c) < 4. && (p.y - c.y).abs() < 1.8)
}

// Surveyed transfers are axis-aligned ground walks. Check the nearest
// point on every leg, not just the two flags or a chord across a corner.
fn walk_closed(g: &Game, points: &[(f32, f32)]) -> bool {
    closures(g).any(|c| {
        points.windows(2).any(|leg| {
            let [(x, z), (u, v)] = [leg[0], leg[1]];
            let px = c.x.clamp(x.min(u), x.max(u));
            let pz = c.z.clamp(z.min(v), z.max(v));
            (px - c.x).hypot(pz - c.z) < 4. && (world::height(px, pz) - c.y).abs() < 1.8
        })
    })
}

pub(crate) fn near_stop(p: Pos) -> bool {
    ROUTES
        .iter()
        .flat_map(|r| &r.stops)
        .any(|s| s.p.dist(p) < 14.)
}

#[cfg(test)]
pub(crate) fn switchback_bay() -> Pos {
    ROUTES[0].stops[3].p
}

pub fn lantern() -> Pos {
    ROUTES[0].stops[1].p
}

const CAPACITY: usize = 12;
fn key(i: usize) -> String {
    format!("places:{i}:jade")
}
fn field(i: usize, name: &str) -> String {
    format!("places:{i}:bus:{name}")
}
fn read(g: &Game, i: usize, name: &str) -> i32 {
    g.changes.get(&field(i, name)).copied().unwrap_or_default()
}
fn route(id: usize) -> Option<&'static Route> {
    ROUTES
        .iter()
        .find(|r| (r.first..r.first + r.fleet).contains(&id))
}
fn load(g: &Game, id: usize) -> usize {
    g.changes
        .get(&format!("service/bus/{id}/load"))
        .copied()
        .unwrap_or(0)
        .max(0) as usize
        + transfers::count(g, id)
}
fn change_load(g: &mut Game, id: usize, n: i32) {
    let key = format!("service/bus/{id}/load");
    let count = g.changes.entry(key.clone()).or_default();
    *count += n;
    if *count <= 0 {
        g.changes.remove(&key);
    }
}
fn bay(r: &Route, k: usize) -> usize {
    1 + r.first * 16 + k
}

// Quay 6 is on the lower service road, not the freight deck. Follow the
// clear strip at z=199 past both cranes, then cross to the west curb.
pub(crate) fn quay_bay() -> Pos {
    ROUTES.iter().find(|r| r.quay()).unwrap().stops[0].p
}

fn quay_walk_closed(g: &Game, gate: Pos) -> bool {
    let p = quay_bay();
    walk_closed(g, &[(p.x, p.z), (p.x, gate.z), (gate.x, gate.z)])
}

fn ferry_hint(g: &Game) -> String {
    if quay_walk_closed(g, crate::ferry::crane_quay()) {
        return "Ferry walk closed · check map".into();
    }
    crate::ferry::connection(g)
}

pub(crate) fn quay_connection(g: &Game, gate: Pos) -> String {
    let r = ROUTES.iter().find(|r| r.quay()).unwrap();
    let p = r.stops[0].p;
    if closed(g, p) {
        return "Quay 6 bay closed · check map".into();
    }
    if quay_walk_closed(g, gate) {
        return "Quay 6 walk closed · check map".into();
    }
    let walk = (p.x - gate.x).abs() + (p.z - gate.z).abs();
    let ready = g.tick + (walk * 10.).ceil() as u64 + 1;
    let wait = r.next_boarding(g, 0, ready) - ready;
    let (_, c) = r.doors(0, ready + wait).unwrap();
    let close =
        ready + wait + (c.close - c.start) - if wait == 0 { ready % DAY - c.start } else { 0 };
    let status = if wait > 0 { "next" } else { "catch" };
    format!(
        "{status} {} · {:.0}m west along water · closes {}s",
        r.name,
        walk,
        (close - g.tick).div_ceil(30)
    )
}

pub fn board(tick: u64, p: Pos) -> String {
    let (r, k) = nearest(p);
    let s = &r.stops[k];
    format!(
        "{} {:.0}m · bay {} · {} → {} via {} · {}",
        s.name,
        p.dist(s.p),
        bay(r, k),
        r.name,
        r.destination_at(k, tick),
        r.stops[r.next(k)].name,
        times(r, k, tick)
    )
}

// A closure suspends boarding, never the stop itself. Report the bay
// we are actually serving (or approaching), not a nearby parallel deck.
fn exit_only(g: &Game, r: &Route, c: Call) -> bool {
    let k = if g.tick % DAY < c.close || c.last {
        c.k
    } else {
        r.next(c.k)
    };
    closed(g, r.stops[k].p)
}

fn movement_hint(r: &Route, c: Call, tick: u64) -> &'static str {
    if let Some((_, arrive, go)) = r.signal(c)
        && (arrive..go).contains(&(tick % DAY))
    {
        " · Signal hold"
    } else if c.bypass > 0 {
        " · Meridian incident · shoulder detour"
    } else {
        ""
    }
}

// A Works departure near closing can turn in before the advertised
// terminal. Check the same vehicle's calls, including its final drop-off.
// At most one cycle per vehicle after a binary search; never scan a day.
fn through(r: &Route, k: usize, ready: u64, skip: Option<usize>) -> Option<(u64, u64)> {
    let half = r.stops.len() / 2;
    let legs = half - k % half;
    r.calls
        .iter()
        .enumerate()
        .filter_map(|(vehicle, calls)| {
            let i = calls.partition_point(|c| c.close <= ready);
            let first = calls.get(i)?;
            let mut index = i + (k + r.stops.len() - first.k) % r.stops.len();
            if skip == Some(r.first + vehicle) {
                index += r.stops.len();
            }
            let arrival = calls.get(index + legs)?;
            Some((calls[index].start.max(ready), arrival.start))
        })
        .min()
}

fn works_hint(g: &Game, seat: usize, r: &Route, k: usize) -> String {
    let works = &ROUTES[1];
    let (j, walk, flag) = if r.first == works.first {
        (k, 0, String::new())
    } else if r.first == 0 && matches!(k, 0 | 1 | 3) {
        let j = if k == 3 { 2 } else { k };
        let p = r.stops[k].p;
        let q = works.stops[j].p;
        let metres = ((q.x - p.x).abs() + (q.z - p.z).abs()).ceil() as u64;
        let dir = if q.x > p.x { "E" } else { "W" };
        let flag = format!("{}m {dir} to Works 5 bay {} · ", metres, bay(works, j));
        (j, metres * 10, flag)
    } else {
        return String::new();
    };
    if closed(g, works.stops[j].p) {
        return " · Works 5 bay closed".into();
    }
    let now = g.tick % DAY;
    let ready = now + walk + 1;
    let first = ready + works.arrivals(j, ready)[0];
    let skip = works
        .doors(j, first)
        .filter(|(id, call)| {
            (call.start <= now && first < DAY && load(g, *id) >= CAPACITY)
                || !priority(g, seat, works, j)
        })
        .map(|(id, _)| id);
    let end = works.destination(j);
    let Some((board, arrival)) = through(works, j, ready, skip) else {
        return format!(" · No through run to {end} today · walk or bike");
    };
    let wait = (board - now).div_ceil(30);
    let eta = (arrival - now).div_ceil(30);
    format!(" · {flag}through to {end} · board {wait}s / arrive {eta}s")
}

pub fn prompt(g: &Game, i: usize) -> Option<String> {
    let player = g.players.get(i)?;
    if let Some(text) = shift::prompt(g, i) {
        return Some(text);
    }
    if let Some(&id) = g.changes.get(&key(i)) {
        let r = route(id as usize)?;
        let c = r.live(g, id as usize, r.call(id as usize, g.tick)?);
        if g.tick % DAY < c.close {
            if exit_only(g, r, c) {
                return Some(format!(
                    "E leave · {} · Exit only · bay closed",
                    r.stops[c.k].name
                ));
            }
            if r.quay() && c.k == 0 {
                return Some(format!("E leave · {}", ferry_hint(g)));
            }
            if r.first == ROUTES[1].first && !c.last {
                let runs = &r.calls[id as usize - r.first];
                let here = runs.partition_point(|call| call.start < c.start);
                let half = r.stops.len() / 2;
                let target = (here + half - c.k % half).min(runs.len() - 1);
                let end = runs[target];
                return Some(format!(
                    "E leave · {} · stay for {} in {}s",
                    r.stops[c.k].name,
                    r.stops[end.k].name,
                    (end.start - g.tick % DAY).div_ceil(30)
                ));
            }
            return Some(format!("E leave · {}", r.stops[c.k].name));
        }
        let next = r.stops[r.next(c.k)].name;
        let mut cue = format!("{} → {next}", r.name);
        if exit_only(g, r, c) {
            cue += " · Exit only · bay closed";
        }
        let left = c.end - g.tick % DAY;
        if left <= 90 {
            cue += &format!(" · Arriving in {}s · E when stopped", left.div_ceil(30));
        } else if r.first != 0 {
            let status = if read(g, i, "bell") > 0 {
                "Stop requested"
            } else {
                "E request"
            };
            cue += &format!(
                " · {}s · {status} · {}/{} · +{}s",
                left.div_ceil(30),
                load(g, id as usize),
                CAPACITY,
                c.delay / 30
            );
        }
        cue += movement_hint(r, c, g.tick);
        return Some(cue);
    }
    let (r, k) = nearby(player.pos)?;
    if closed(g, r.stops[k].p) {
        return Some(format!("Bay closed · {} · check map", r.name));
    }
    let next = r.stops[r.next(k)].name;
    let status = match r.doors(k, g.tick) {
        Some((id, _)) if load(g, id) >= CAPACITY => "Full · E queue",
        Some(_) if !priority(g, i, r, k) => "Queue ahead · E join",
        Some(_) => "E board",
        None if read(g, i, "queue") != 0 => "Queued · E when open",
        None => "E queue",
    };
    let incident = if r.name == "Garden 3X" && matches!(k, 2 | 3) {
        " · Express skips West Allotments and Orchard Bend · Garden 3 for local stops"
    } else if r.circular
        && k == 0
        && g.changes
            .get("service/street/incident")
            .is_some_and(|&t| t > 0)
    {
        " · Meridian incident · shoulder detour"
    } else {
        ""
    };
    let shift = if k == 0 && shift::available(g, r) {
        " · J drive relief · W+J full circuit"
    } else {
        ""
    };
    Some(format!(
        "{status} {} → {next}{incident} · bay {}{} · {}{shift}",
        r.name,
        bay(r, k),
        works_hint(g, i, r, k),
        times(r, k, g.tick)
    ))
}

fn waiting(g: &Game, i: usize, r: &Route, k: usize) -> bool {
    read(g, i, "queue") == bay(r, k) as i32
        && g.players[i].car.is_none()
        && !g.players[i].perched
        && !g.players[i].gait.airborne
        && g.players[i].train.is_none()
        && !g.changes.contains_key(&key(i))
        && nearby(g.players[i].pos).is_some_and(|(line, s)| line.first == r.first && s == k)
}
fn queue_age(g: &Game, j: usize) -> u64 {
    // New tickets carry the day too, so a rider waiting across the
    // service reset never loses priority to someone who just arrived.
    let day = g.changes.get(&field(j, "day")).copied();
    let time = read(g, j, "time") as u64 % DAY;
    match day {
        Some(d) => g.tick.saturating_sub(d as u32 as u64 * DAY + time),
        None => (g.tick % DAY + DAY - time) % DAY,
    }
}
fn priority(g: &Game, i: usize, r: &Route, k: usize) -> bool {
    let ticket = |j| (queue_age(g, j), std::cmp::Reverse(j));
    !(0..g.players.len())
        .any(|j| j != i && waiting(g, j, r, k) && (!waiting(g, i, r, k) || ticket(j) > ticket(i)))
}
fn cancel(g: &mut Game, i: usize) {
    for f in ["queue", "time", "day"] {
        g.changes.remove(&field(i, f));
    }
}
fn leave(g: &mut Game, i: usize, id: usize, r: &Route, k: usize) {
    let p = r.stops[k].p;
    g.players[i].pos = p;
    // Older saves have no street heading; keep their current view.
    if let Some(yaw) = g.changes.remove(&field(i, "street_yaw")) {
        let yaw = f32::from_bits(yaw as u32);
        if yaw.is_finite() {
            g.players[i].yaw = yaw;
        }
    }
    g.players[i].drift = [0.; 2];
    g.changes.remove(&key(i));
    for f in ["x", "z", "bell", "seat"] {
        g.changes.remove(&field(i, f));
    }
    change_load(g, id, -1);
    if r.quay() && k == 0 {
        let text = ferry_hint(g);
        g.players[i].say(g.tick, text);
        return;
    }
    if let Some((x, walk)) = interchange(p) {
        // The combined forecast promises both platforms.
        let text = if [-6., 6.]
            .into_iter()
            .any(|z| walk_closed(g, &ridge_path(x, z, p)))
        {
            "Rail walk disrupted · check map".into()
        } else {
            crate::transit::ridge_connection(g, x, walk + 1)
        };
        g.players[i].say(g.tick, text);
    }
}

pub fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    if shift::active(g, i) {
        return shift::drive(g, i, input);
    }
    let aboard = g.changes.get(&key(i)).copied();
    let id = if let Some(id) = aboard {
        id as usize
    } else {
        let p = &g.players[i];
        if !matches!(input.action, 'e' | 'j')
            || p.train.is_some()
            || p.car.is_some()
            || p.perched
            || p.gait.airborne
        {
            return false;
        }
        let Some((r, k)) = nearby(p.pos) else {
            return false;
        };
        if closed(g, r.stops[k].p) {
            g.players[i].say(g.tick, "Bay closed · choose another stop");
            return true;
        }
        if input.action == 'j' {
            if k != 0 {
                return false;
            }
            cancel(g, i);
            return shift::start(g, i, r, input.forward > 0.);
        }
        let Some((id, _)) = r
            .doors(k, g.tick)
            .filter(|(id, _)| load(g, *id) < CAPACITY && priority(g, i, r, k))
        else {
            if !waiting(g, i, r, k) {
                g.changes.insert(field(i, "queue"), bay(r, k) as i32);
                g.changes.insert(field(i, "time"), (g.tick % DAY) as i32);
                g.changes.insert(field(i, "day"), (g.tick / DAY) as i32);
            }
            g.players[i].say(g.tick, "Queued · E at open door · walk away to cancel");
            return true;
        };
        cancel(g, i);
        // Pick an unoccupied starting position rather than stacking split seats
        // at the centre. The aisle remains freely traversable after boarding.
        let seat = (0..CAPACITY)
            .find(|&n| {
                !transfers::occupied(g, id, n)
                    && !(0..g.players.len()).any(|other| {
                        g.changes.get(&key(other)) == Some(&(id as i32))
                            && read(g, other, "seat") == n as i32
                    })
            })
            .unwrap_or(0);
        g.changes.insert(field(i, "seat"), seat as i32);
        g.changes
            .insert(field(i, "x"), if seat % 2 == 0 { -52 } else { 52 });
        g.changes
            .insert(field(i, "z"), 310 - (seat / 2) as i32 * 130);
        g.changes.remove(&field(i, "bell"));
        g.players[i].drift = [0.; 2];
        g.changes.insert(key(i), id as i32);
        change_load(g, id, 1);
        g.players[i].say(g.tick, "Aboard · move in aisle · E request / leave at stop");
        id
    };
    let Some(r) = route(id) else {
        g.changes.remove(&key(i));
        return false;
    };
    let Some(c) = r.call(id, g.tick) else {
        let k = r.calls[id - r.first].last().unwrap().k;
        leave(g, i, id, r, k);
        return true;
    };
    let t = g.tick % DAY;
    if c.last || (aboard.is_some() && input.action == 'e' && t < c.close) {
        leave(g, i, id, r, c.k);
        return true;
    }
    if aboard.is_some() && input.action == 'e' {
        g.changes.insert(field(i, "bell"), 1);
        g.players[i].say(
            g.tick,
            format!(
                "Stop requested · {} · E to leave",
                r.stops[r.next(c.k)].name
            ),
        );
    } else if t < c.close && g.changes.remove(&field(i, "bell")).is_some() {
        g.players[i].say(
            g.tick,
            format!("Requested stop · {} · E to leave", r.stops[c.k].name),
        );
    }
    let live = r.live(g, id, c);
    let pose = r.pose(live, t);
    // The aisle camera follows turns independently of the walking heading.
    if aboard.is_none() {
        g.changes
            .insert(field(i, "street_yaw"), g.players[i].yaw.to_bits() as i32);
        g.players[i].yaw = pose.yaw.rem_euclid(std::f32::consts::TAU);
    } else if t > c.close {
        let previous = r.horizontal(live, t - 1).1;
        g.players[i].yaw =
            (g.players[i].yaw + (pose.yaw - previous)).rem_euclid(std::f32::consts::TAU);
    }
    let (sin, cos) = (g.players[i].yaw - pose.yaw).sin_cos();
    let step = 6. / input.forward.hypot(input.strafe).max(1.);
    let x = (read(g, i, "x") + ((sin * input.forward + cos * input.strafe) * step).round() as i32)
        .clamp(-75, 75);
    let z = (read(g, i, "z") + ((cos * input.forward - sin * input.strafe) * step).round() as i32)
        .clamp(-470, 420);
    if input.forward != 0. || input.strafe != 0. {
        g.changes.insert(field(i, "x"), x);
        g.changes.insert(field(i, "z"), z);
    }
    g.players[i].pos = pose.local(x as f32 / 100., 0.47, z as f32 / 100.);
    true
}

/// Host only, once after incrementing the clock, before player interaction.
pub fn advance(g: &mut Game) {
    // A job recovery can remove a private rider without going through leave().
    // Reconcile public occupancy before rail transfers take a vacant seat.
    // Never do this on an observer's partial snapshot.
    let mut loads = vec![0; ROUTES.last().map_or(0, |r| r.first + r.fleet)];
    for i in 0..g.players.len() {
        if let Some(&id) = g.changes.get(&key(i))
            && let Some(count) = loads.get_mut(id as usize)
        {
            *count += 1;
        }
        let q = read(g, i, "queue");
        if q != 0 && !nearby(g.players[i].pos).is_some_and(|(r, k)| waiting(g, i, r, k)) {
            cancel(g, i);
        }
    }
    for (id, n) in loads.into_iter().enumerate() {
        let key = format!("service/bus/{id}/load");
        if n == 0 {
            g.changes.remove(&key);
        } else if g.changes.get(&key) != Some(&n) {
            g.changes.insert(key, n);
        }
    }
    transfers::step(g);
    // Reserve the swept rear of the coach, including its pull-out. Keep cross
    // traffic and vehicles on another deck out of the longitudinal brake test.
    for r in ROUTES.iter() {
        for id in r.first..r.first + r.fleet {
            let Some(c) = r.call(id, g.tick) else {
                continue;
            };
            let c = r.update(g, id, c);
            let (p, yaw) = r.horizontal(c, g.tick % DAY);
            protect_lane(&mut g.cars, p, yaw);
        }
    }
    if let Some((_, b, _, _)) = shift::bus(g) {
        protect_lane(&mut g.cars, b.p, b.yaw);
    }
}

fn protect_lane(cars: &mut [Car], p: Pos, yaw: f32) {
    let mut height = None;
    for car in cars {
        if !car.traffic
            || (car.pos.x - p.x).abs() > 35.
            || (car.pos.z - p.z).abs() > 35.
            || (car.yaw - yaw).cos() < 0.8
        {
            continue;
        }
        let (s, h) = car.yaw.sin_cos();
        let (x, z) = (p.x - car.pos.x, p.z - car.pos.z);
        let gap = x * s + z * h;
        if gap > 0.
            && (x * h - z * s).abs() < 2.65
            && (car.pos.y - *height.get_or_insert_with(|| world::height(p.x, p.z))).abs() < 2.5
        {
            car.speed = car.speed.min(((gap - 9.).max(0.) * 5.).sqrt());
        }
    }
}
