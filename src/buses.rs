//! Timetabled buses. No render-side state. `places` is private to a seat;
//! `service/` is the existing replicated public world namespace.
use crate::{model::*, world};
use std::sync::LazyLock;
#[cfg(feature = "client")]
pub mod atlas;
mod dispatch;
mod routes;
mod shift;
#[cfg(test)]
mod tests;
mod transfers;
mod view;
use dispatch::*;
use routes::{Pose, ROUTES, Route, offset};
pub use view::blocks;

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

pub fn board(tick: u64, p: Pos) -> String {
    let (r, k) = nearest(p);
    let s = &r.stops[k];
    format!(
        "{} {:.0}m · bay {} · {} → {} via {} · {}",
        s.name,
        p.dist(s.p),
        bay(r, k),
        r.name,
        r.destination(k),
        r.stops[r.next(k)].name,
        times(r, k, tick)
    )
}

pub fn prompt(g: &Game, i: usize) -> Option<String> {
    let player = g.players.get(i)?;
    if let Some(text) = shift::prompt(g, i) {
        return Some(text);
    }
    if let Some(&id) = g.changes.get(&key(i)) {
        let r = route(id as usize)?;
        let c = r.call(id as usize, g.tick)?;
        if g.tick % DAY < c.close {
            return Some(format!("E leave · {}", r.stops[c.k].name));
        }
        let next = r.stops[r.next(c.k)].name;
        let mut cue = format!("{} → {next}", r.name);
        if r.first != 0 {
            let status = if read(g, i, "bell") > 0 {
                "Stop requested"
            } else {
                "E request"
            };
            cue += &format!(
                " · {status} · {}/{} · +{}s",
                load(g, id as usize),
                CAPACITY,
                c.delay / 30
            );
        }
        return Some(cue);
    }
    let (r, k) = nearby(player.pos)?;
    let next = r.stops[r.next(k)].name;
    let status = match r.doors(k, g.tick) {
        Some((id, _)) if load(g, id) >= CAPACITY => "Full · E queue",
        Some(_) if !priority(g, i, r, k) => "Queue ahead · E join",
        Some(_) => "E board",
        None if read(g, i, "queue") != 0 => "Queued · E when open",
        None => "E queue",
    };
    let shift = if k == 0 && shift::available(g, r) {
        " · J drive relief"
    } else {
        ""
    };
    Some(format!(
        "{status} {} → {next} · {}{shift}",
        r.name,
        times(r, k, g.tick)
    ))
}

fn waiting(g: &Game, i: usize, r: &Route, k: usize) -> bool {
    read(g, i, "queue") == bay(r, k) as i32
        && g.players[i].car.is_none()
        && g.players[i].train.is_none()
        && !g.changes.contains_key(&key(i))
        && nearby(g.players[i].pos).is_some_and(|(line, s)| line.first == r.first && s == k)
}
fn priority(g: &Game, i: usize, r: &Route, k: usize) -> bool {
    let ticket = |j| {
        (
            (g.tick % DAY + DAY - read(g, j, "time") as u64 % DAY) % DAY,
            std::cmp::Reverse(j),
        )
    };
    !(0..g.players.len())
        .any(|j| j != i && waiting(g, j, r, k) && (!waiting(g, i, r, k) || ticket(j) > ticket(i)))
}
fn cancel(g: &mut Game, i: usize) {
    for f in ["queue", "time"] {
        g.changes.remove(&field(i, f));
    }
}
fn leave(g: &mut Game, i: usize, id: usize, r: &Route, k: usize) {
    let p = r.stops[k].p;
    g.players[i].pos = p;
    g.players[i].drift = [0.; 2];
    g.changes.remove(&key(i));
    for f in ["x", "z", "bell", "seat"] {
        g.changes.remove(&field(i, f));
    }
    change_load(g, id, -1);
    // Ridge interchanges served by these routes (stations() is client-only).
    if let Some((q, name)) = [
        (Pos::new(0., 0., 0.), "Salt Exchange"),
        (Pos::new(-480., 0., 0.), "Switchback"),
        (Pos::new(480., 0., 0.), "High Lantern"),
    ]
    .into_iter()
    .min_by(|a, b| a.0.dist(p).total_cmp(&b.0.dist(p)))
        && q.dist(p) < 130.
    {
        g.players[i].say(
            g.tick,
            format!("Rail · {name} {:.0}m · E at platform", q.dist(p)),
        );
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
        if input.action == 'j' {
            if k != 0 {
                return false;
            }
            cancel(g, i);
            return shift::start(g, i, r);
        }
        let Some((id, _)) = r
            .doors(k, g.tick)
            .filter(|(id, _)| load(g, *id) < CAPACITY && priority(g, i, r, k))
        else {
            if !waiting(g, i, r, k) {
                g.changes.insert(field(i, "queue"), bay(r, k) as i32);
                g.changes.insert(field(i, "time"), (g.tick % DAY) as i32);
            }
            g.players[i].say(g.tick, "Queued · E at open door · walk away to cancel");
            return true;
        };
        cancel(g, i);
        // Pick an unoccupied starting position rather than stacking split seats
        // at the centre. The aisle remains freely traversable after boarding.
        let seat = (0..CAPACITY)
            .find(|&n| {
                !(0..g.players.len()).any(|other| {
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
        g.players[i].say(g.tick, "Requested stop · E to leave");
    }
    let pose = r.pose(c, t);
    let (sin, cos) = (g.players[i].yaw - pose.yaw).sin_cos();
    let x = (read(g, i, "x") + ((sin * input.forward + cos * input.strafe) * 6.).round() as i32)
        .clamp(-75, 75);
    let z = (read(g, i, "z") + ((cos * input.forward - sin * input.strafe) * 6.).round() as i32)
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
    // Old Jade saves predate the public load counter. Bootstrap from the
    // authoritative seat records, never from an observer's partial snapshot.
    for i in 0..g.players.len() {
        if let Some(&id) = g.changes.get(&key(i))
            && (0..2).contains(&id)
        {
            let counter = format!("service/bus/{id}/load");
            if !g.changes.contains_key(&counter) {
                let n = (0..g.players.len())
                    .filter(|&j| g.changes.get(&key(j)) == Some(&id))
                    .count();
                g.changes.insert(counter, n as i32);
            }
        }
        let q = read(g, i, "queue");
        if q != 0 && !nearby(g.players[i].pos).is_some_and(|(r, k)| waiting(g, i, r, k)) {
            cancel(g, i);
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
            let (p, yaw) = r.horizontal(c, g.tick % DAY);
            let mut height = None;
            for car in &mut g.cars {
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
                    && (car.pos.y - *height.get_or_insert_with(|| world::height(p.x, p.z))).abs()
                        < 2.5
                {
                    car.speed = car.speed.min(((gap - 9.).max(0.) * 5.).sqrt());
                }
            }
        }
    }
}
