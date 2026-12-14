//! Jade Street local. A single clock drives the departure board, doors, riders and street poses.
use crate::{model::*, world};
use std::sync::LazyLock;
const DWELL: u64 = 150;
const RUN: u64 = 780;
const LEG: u64 = RUN + DWELL;
const NAMES: [&str; 4] = [
    "Salt Exchange North",
    "Lantern Court",
    "Chinatown Gate",
    "Switchback North",
];
struct Line {
    path: Vec<(f32, Pos)>,
    stops: [f32; 4],
}
static LINE: LazyLock<Line> = LazyLock::new(|| {
    let points = world::road_routes()
        .find(|(name, _)| *name == "Jade Street")
        .unwrap()
        .1;
    let mut path = Vec::new();
    let mut dist = 0.;
    let mut last = None;
    for &p in points.iter().rev() {
        if let Some(a) = last {
            dist += p.dist(a);
        }
        path.push((dist, p));
        last = Some(p);
    }
    let stops = [25., -135., -295., -449.].map(|target: f32| {
        path.iter()
            .min_by(|a, b| (a.1.x - target).abs().total_cmp(&(b.1.x - target).abs()))
            .unwrap()
            .0
    });
    Line { path, stops }
});
fn at(d: f32, dir: f32, offset: f32) -> (Pos, f32) {
    let path = &LINE.path;
    let i = path
        .partition_point(|(v, _)| *v < d)
        .clamp(1, path.len() - 1);
    let (l, a) = path[i - 1];
    let (r, b) = path[i];
    let t = (d - l) / (r - l);
    let yaw = ((b.x - a.x) * dir).atan2((b.z - a.z) * dir);
    let (s, c) = yaw.sin_cos();
    let x = a.x + (b.x - a.x) * t + c * offset;
    let z = a.z + (b.z - a.z) * t - s * offset;
    (Pos::new(x, world::height(x, z), z), yaw)
}
fn stop(k: usize) -> usize {
    if k <= 3 { k } else { 6 - k }
}
fn dir(k: usize) -> f32 {
    if k < 3 { 1. } else { -1. }
}
fn platform(k: usize) -> (Pos, f32) {
    at(LINE.stops[stop(k)], dir(k), 7.6)
}
struct Bus {
    p: Pos,
    yaw: f32,
    k: usize,
    open: bool,
}
fn bus(tick: u64, id: usize) -> Bus {
    let time = tick + id as u64 * LEG * 3;
    let k = ((time / LEG) % 6) as usize;
    let t = time % LEG;
    // Turn beyond the terminal instead of jumping across both lanes at the tick boundary.
    let terminal = matches!(k, 2 | 5);
    let travel = RUN - if terminal { 120 } else { 0 };
    let elapsed = t.saturating_sub(DWELL);
    let u = (elapsed as f32 / travel as f32).min(1.);
    let a = LINE.stops[stop(k)];
    let b = LINE.stops[stop(k + 1)];
    let (mut p, mut yaw) = at(a + (b - a) * u * u * (3. - 2. * u), dir(k), 4.3);
    if elapsed > travel {
        let angle = std::f32::consts::PI * (elapsed - travel) as f32 / 120.;
        let (s, c) = yaw.sin_cos();
        let (forward, across) = (4.3 * angle.sin(), 4.3 * (angle.cos() - 1.));
        p.x += forward * s + across * c;
        p.z += forward * c - across * s;
        p.y = world::height(p.x, p.z);
        yaw -= angle;
    }
    Bus {
        p,
        yaw,
        k,
        open: t < DWELL,
    }
}
fn key(i: usize) -> String {
    format!("places:{i}:jade")
}
fn nearby(p: Pos) -> Option<usize> {
    (0..6).find(|&k| {
        let q = platform(k).0;
        p.dist(q) < 3. && (p.y - q.y).abs() < 0.5
    })
}
pub fn prompt(g: &Game, i: usize) -> Option<String> {
    if let Some(&id) = g.changes.get(&key(i)) {
        let b = bus(g.tick, id as usize);
        return Some(if b.open {
            format!("E leave · {}", NAMES[stop(b.k)])
        } else {
            format!("Jade 1 → {}", NAMES[stop(b.k + 1)])
        });
    }
    let k = nearby(g.players[i].pos)?;
    let wait = (k as u64 * LEG + 3 * LEG - g.tick % (3 * LEG)) % (3 * LEG);
    let next = NAMES[stop(k + 1)];
    Some(
        if (0..2).any(|id| {
            let b = bus(g.tick, id);
            b.open && b.k == k
        }) {
            format!("E board Jade 1 → {next}")
        } else {
            format!(
                "Jade 1 → {next} · {}s / {}s",
                wait.div_ceil(30),
                (wait + 3 * LEG).div_ceil(30)
            )
        },
    )
}
pub fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    let key = key(i);
    let aboard = g.changes.get(&key).copied();
    let id = if let Some(id) = aboard {
        id as usize
    } else {
        if input.action != 'e' || g.players[i].train.is_some() {
            return false;
        }
        let Some(k) = nearby(g.players[i].pos) else {
            return false;
        };
        let Some(id) = (0..2).find(|&id| {
            let b = bus(g.tick, id);
            b.k == k && b.open
        }) else {
            return false;
        };
        g.changes.insert(key.clone(), id as i32);
        id
    };
    let b = bus(g.tick, id);
    if aboard.is_some() && input.action == 'e' && b.open {
        g.changes.remove(&key);
        g.players[i].pos = platform(b.k).0;
    } else {
        g.players[i].pos = Pos::new(b.p.x, b.p.y + 0.47, b.p.z);
    }
    true
}
pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let eye = g.players[seat].pos;
    for k in 0..6 {
        let (p, yaw) = platform(k);
        if eye.dist(p) > 115. {
            continue;
        }
        let mut add = |x, y, z, w, h, d, color| {
            out.push(Block::part(
                p,
                Pos::new(x, y, z),
                Pos::new(w, h, d),
                color,
                yaw,
                0.,
                0.,
            ))
        };
        for z in [-2., 2.] {
            add(1., 1.3, z, 0.11, 2.6, 0.11, 0x263747);
        }
        add(0.4, 2.65, 0., 2.35, 0.18, 4.7, 0x14857a);
        add(0.7, 0.45, 0., 0.45, 0.13, 2.6, 0xb48652);
        add(0.8, 1.65, 1.2, 0.13, 0.85, 1.1, 0xf4e0b7);
        add(-0.72, 2.45, 0., 0.12, 0.24, 3.8, 0xffcc66);
        let queue = ((g.tick + 3 * LEG - (k as u64 % 3) * LEG) % (3 * LEG)) / (LEG / 2);
        for n in 0..queue {
            let z = n as f32 * 0.65 - 1.5;
            let (s, c) = yaw.sin_cos();
            crate::people::person(
                out,
                Pos::new(p.x + s * z, p.y, p.z + c * z),
                yaw - 1.57,
                20000 + 10 * k as u32 + n as u32,
                0.,
                false,
                eye.dist(p) < 30.,
            );
        }
    }
    for id in 0..2 {
        let b = bus(g.tick, id);
        if eye.dist(b.p) > 140. {
            continue;
        }
        let mut add = |x, y, z, w, h, d, color| {
            out.push(Block::part(
                b.p,
                Pos::new(x, y, z),
                Pos::new(w, h, d),
                color,
                b.yaw,
                0.,
                0.,
            ))
        };
        add(0., 0.83, 0., 2.42, 0.8, 9., 0x118576);
        add(0., 2.94, 0., 2.45, 0.25, 9., 0xf0e5c8);
        add(0., 1.92, -4.44, 2.4, 1.55, 0.1, 0x264152);
        for s in [-1., 1.] {
            for j in -3..=3 {
                if b.open && s > 0. && j == 3 {
                    continue;
                }
                add(s * 1.16, 2., j as f32 * 1.25, 0.12, 1.58, 1.16, 0x284653);
            }
            for z in [-2.85, 2.85] {
                add(1.14 * s, 0.42, z, 0.3, 0.84, 0.86, 0x252935);
            }
            add(s * 0.82, 0.82, 4.52, 0.5, 0.22, 0.05, 0xffefb6);
        }
        add(0., 2.58, 4.45, 2.3, 0.39, 0.12, 0x243239);
        add(0., 2.61, 4.53, 1.3, 0.11, 0.04, 0xffb440);
    }
}
#[test]
fn jade_round_trip() {
    for t in 1..=6 * LEG {
        assert!(
            bus(t, 0).p.dist(bus(t - 1, 0).p) < 0.8,
            "bus discontinuity at {t}"
        );
    }
    let mut g = crate::fresh(1);
    g.tick = 5;
    g.players[0].pos = platform(0).0;
    let e = Input {
        action: 'e',
        ..Default::default()
    };
    for k in 0..6 {
        let p = platform(k).0;
        assert!(
            !world::inside(p) && !world::solid(Pos::new(p.x, p.y + 0.6, p.z)),
            "{k}: {p:?}"
        );
    }
    assert!(ride(&mut g, 0, e));
    g.tick = DWELL + 1;
    assert!(ride(&mut g, 0, e));
    assert!(g.changes.contains_key(&key(0)));
    g.tick = LEG;
    assert!(ride(&mut g, 0, e));
    assert_eq!(g.players[0].pos, platform(1).0);
    assert!(!g.changes.contains_key(&key(0)));
}
