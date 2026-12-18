//! A gate, not a seat, owns the cheering section. Publish only its public
//! location and gathering clock; observers don't receive other seats' jobs.
use super::*;
use crate::jobs::keys::{STREET_RIDER, SeatKeys};
use std::ops::Bound::{Included, Unbounded};

const PREFIX: &str = "service/district/gallery/";
const WALK_IN: i32 = 60;

fn galleries(g: &Game) -> impl Iterator<Item = (&String, i32)> {
    g.changes
        .range::<str, _>((Included(PREFIX), Unbounded))
        .take_while(|(key, _)| key.starts_with(PREFIX))
        .map(|(k, &v)| (k, v))
}

fn gate(g: &Game, i: usize) -> Option<Pos> {
    let p = &g.players[i];
    let job = p.job.as_str();
    if p.train.is_some() || p.job_start > g.tick {
        return None;
    }
    if p.car.is_some()
        && (matches!(job, "Gate 1" | "Gate 2" | "Finish")
            || job.starts_with("Thorn • ")
            || job.starts_with("Lantern #"))
    {
        return p.goal;
    }
    if p.car.is_none() && matches!(job, "Sprint turn" | "Sprint home") {
        return p.goal;
    }
    // Jade's public start straight; the clock starts on first throttle.
    static TIME: SeatKeys<String> = SeatKeys::new(|i| format!("service/street/trial/{i}/time"));
    static GATE: SeatKeys<String> = SeatKeys::new(|i| format!("service/street/trial/{i}/gate"));
    if g.changes.get(STREET_RIDER.get(i).as_str()) == Some(&3)
        && g.changes
            .get(TIME.get(i).as_str())
            .is_some_and(|&n| (1..=1200).contains(&n))
        && g.changes.get(GATE.get(i).as_str()).copied().unwrap_or(0) == 0
    {
        return Some(ground(76., 78.));
    }
    None
}

pub(super) fn advance(g: &mut Game) {
    let mut active = std::collections::BTreeSet::new();
    for i in 0..g.players.len() {
        if let Some(p) = gate(g, i)
            && p.x.abs() <= 5000.
            && p.z.abs() <= 4000.
            && (p.y - world::height(p.x, p.z)).abs() < 1.8
        {
            active.insert(format!(
                "{PREFIX}{}/{}",
                p.x.round() as i32,
                p.z.round() as i32
            ));
        }
    }
    let mut expired = Vec::new();
    for (k, v) in g
        .changes
        .range_mut::<str, _>((Included(PREFIX), Unbounded))
        .take_while(|(key, _)| key.starts_with(PREFIX))
    {
        let step = if active.remove(k) { 1 } else { -1 };
        let next = ((*v).clamp(0, WALK_IN) + step).clamp(0, WALK_IN);
        if next == 0 {
            expired.push(k.clone());
        } else {
            *v = next;
        }
    }
    for k in expired {
        g.changes.remove(&k);
    }
    for k in active {
        g.changes.insert(k, 1);
    }
}

// Search outwards for a short, walkable verge away from lanes, cuts and
// buildings. Never put a crowd on the gate itself, even at an intersection.
fn verge(center: Pos, slot: usize) -> Option<(Pos, f32)> {
    for n in 0..4 {
        let angle = (slot * 4 + n) as f32 * TAU / 16.;
        let (s, c) = angle.sin_cos();
        for r in [11., 15., 19., 23.] {
            let p = ground(center.x + r * s, center.z + r * c);
            if (p.y - center.y).abs() > 2. || world::road_distance(p.x, p.z) < 9. {
                continue;
            }
            let safe = |q: Pos| !world::solid(q) && !transit::trench(q.x, q.z);
            if !safe(p) {
                continue;
            }
            let q = world::walk(p, 2. * s, 2. * c, 0);
            if q.dist(p) > 1.99 && safe(q) && world::road_distance(q.x, q.z) > 9. {
                return Some((p, angle));
            }
        }
    }
    None
}

pub(in crate::districts) fn draw(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    for (key, clock) in galleries(g) {
        let Some((x, z)) = key[PREFIX.len()..].split_once('/') else {
            continue;
        };
        let (Ok(x), Ok(z)) = (x.parse::<i32>(), z.parse::<i32>()) else {
            continue;
        };
        if x.unsigned_abs() > 5000 || z.unsigned_abs() > 4000 || !(1..=WALK_IN).contains(&clock) {
            continue;
        }
        let center = ground(x as f32, z as f32);
        if center.dist(eye) > 87. || (center.y - eye.y).abs() > 20. {
            continue;
        }
        let rain = env::rain_at(g.tick, center.x, center.z);
        for slot in 0..4 {
            let Some((at, angle)) = verge(center, slot) else {
                continue;
            };
            let (s, c) = angle.sin_cos();
            let back = 2. * (1. - clock as f32 / WALK_IN as f32);
            let p = ground(at.x + s * back, at.z + c * back);
            if p.dist(eye) > 62. || calls(g).any(|q| p.dist(q) < 10. && (p.y - q.y).abs() < 1.8) {
                continue;
            }
            let id = 610_000
                + (x as u32).wrapping_mul(31).wrapping_add(z as u32) % 10_000 * 4
                + slot as u32;
            let phase = (g.tick % 30) as f32 * TAU / 30. + slot as f32;
            let yaw = look(g, p).unwrap_or(angle + PI);
            people::person(out, p, yaw, id, phase, back > 0., p.dist(eye) < 22.);
            if rain {
                out.push(Block::part(
                    p,
                    Pos::new(0., 1.94, 0.),
                    Pos::new(1.12, 0.13, 1.12),
                    0x397d90,
                    yaw,
                    0.,
                    0.,
                ));
            } else if back == 0. {
                out.push(Block::part(
                    p,
                    Pos::new(0., 1.95 + 0.1 * phase.sin(), 0.2),
                    Pos::new(0.95, 0.16, 0.06),
                    0xffbc42,
                    yaw,
                    0.,
                    0.,
                ));
            }
        }
    }
}
