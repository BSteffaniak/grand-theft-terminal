//! The v6 writer (cb6f931) already knew the expanded map. Never apply the
//! pre-expansion bounds or reseed the fleet when upgrading its street survey.
use super::*;
use crate::model::Car;

// Frozen source catchments, including the street approaches. Test each
// anchor separately: a downtown player can own a car or a home out here.
fn affected(p: Pos) -> bool {
    const CENTRES: [(f32, f32); 12] = [
        (3200., -6500.),
        (-7200., 800.),
        (-7300., 3650.),
        (4300., 6000.),
        (-2350., 5450.),
        (1700., 5150.),
        (-7120., -1950.),
        (-4800., 5400.),
        (-220., 6750.),
        (-5500., -3550.),
        (330., -7300.),
        (500., -4930.),
    ];
    !legacy_region(p)
        && CENTRES
            .iter()
            .enumerate()
            .any(|(i, &(x, z))| (p.x - x).hypot(p.z - z) <= if i < 2 { 2200. } else { 950. })
}

// The job writer uses ground survey samples, not arbitrary open ground.
// Search in distance order so even a removed street or flooded valley can
// recover locally. Only pay for the full survey on a failed placement.
fn street(origin: Pos, accepts: impl Fn(Pos, f32) -> bool) -> io::Result<(Pos, f32)> {
    let mut candidates = Vec::new();
    for (_, road) in world::road_routes() {
        for pair in road.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let d = origin.dist(a);
            if d < 2000. {
                candidates.push((d, a, b));
            }
        }
    }
    candidates.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    for (_, a, b) in candidates {
        let q = Pos {
            y: world::height(a.x, a.z),
            ..a
        };
        let yaw = (b.x - a.x).atan2(b.z - a.z);
        if dry(q) && !world::solid(q) && accepts(q, yaw) {
            return Ok((q, yaw));
        }
    }
    Err(invalid("no safe street near expanded checkpoint anchor"))
}

fn dry(p: Pos) -> bool {
    world::water_level(p.x, p.z).is_none_or(|level| p.y > level)
}

fn anchor(g: &Game, p: Pos, road: bool) -> io::Result<Pos> {
    if !affected(p) {
        return Ok(p);
    }
    let relocate = |q| world::relocate_live(q, g.tick, &g.changes);
    let q = relocate(p);
    if q != world::spawn()
        && dry(q)
        && (!road || (world::road_distance(q.x, q.z) < 4. && !world::solid(q)))
    {
        return Ok(q);
    }
    street(p, |q, _| relocate(q) == q).map(|(q, _)| q)
}

fn fleet(g: &mut Game) -> io::Result<Vec<bool>> {
    let mut moved = vec![false; g.cars.len()];
    let mut claimed = vec![false; g.cars.len()];
    for p in &g.players {
        for &id in p.owned.iter().chain(&p.car) {
            claimed[id] = true;
        }
    }
    for id in 0..g.cars.len() {
        let c = &g.cars[id];
        if !affected(c.pos) {
            continue;
        }
        let traffic = c.traffic && !claimed[id];
        let clear = footprint(c.pos, c.yaw, true)
            .filter(|q| !traffic || world::road_distance(q.x, q.z) < 5.);
        if clear.is_some_and(|q| (q.y - c.pos.y).abs() <= 0.5) {
            g.cars[id].traffic = traffic;
            continue;
        }
        let free = |q: Pos| {
            !g.cars.iter().enumerate().any(|(j, other)| {
                j != id && q.dist(other.pos) < 6.5 && (q.y - other.pos.y).abs() < 3.
            })
        };
        let (pos, yaw) = match clear.filter(|&q| free(q)) {
            Some(q) => (q, c.yaw),
            None => street(c.pos, |q, yaw| {
                free(q) && footprint(q, yaw, true) == Some(q)
            })?,
        };
        g.cars[id] = Car {
            pos,
            yaw,
            traffic,
            color: c.color,
            ..Default::default()
        };
        moved[id] = true;
        // Suspension and wheel momentum are split across Car and drive_state.
        for prefix in [
            "drive/body",
            "drive/0",
            "drive/1",
            "drive/fraction",
            "service/wheels",
        ] {
            g.changes.remove(&format!("{prefix}/{id}"));
        }
    }
    Ok(moved)
}

pub(super) fn migrate(g: &mut Game) -> io::Result<()> {
    let moved = fleet(g)?;
    for i in 0..g.players.len() {
        let p = &g.players[i];
        let home = p.home.map(|q| anchor(g, q, false)).transpose()?;
        let goal = p
            .goal
            .map(|q| anchor(g, q, !p.job.is_empty()))
            .transpose()?;
        let mut yaw = p.yaw;
        let pos = if let Some(id) = p.car {
            if moved[id] || (affected(p.pos) && p.pos != g.cars[id].pos) {
                yaw = g.cars[id].yaw;
                g.cars[id].pos
            } else {
                p.pos
            }
        } else if !affected(p.pos)
            || p.train.is_some()
            || g.changes.contains_key(&format!("places:{i}:jade"))
            || g.changes.contains_key(&format!("service/ferry/{i}"))
            || crate::flight::mounted(g, i)
            // New rivers can classify a buried v6 walker as a swimmer.
            // Only an explicit boat seat should bypass dry recovery.
            || (0..6).any(|boat| g.changes.get(&format!("service/marine/{boat}/seat")) == Some(&(i as i32 + 1)))
            || crate::machines::mounted(g, i)
        {
            p.pos
        } else {
            anchor(g, p.pos, false)?
        };
        let p = &mut g.players[i];
        p.home = home;
        p.goal = goal;
        p.yaw = yaw;
        if pos != p.pos {
            p.pos = pos;
            p.vertical_speed = 0.;
            p.jump_floor = None;
            p.jump_held = false;
            p.perched = false;
            p.drift = [0.; 2];
            p.gait = Default::default();
            p.moving = false;
        }
        for prefix in [
            format!("jobs:{i}:"),
            format!("jobs:{i}:ice:"),
            format!("places:{i}:flat:"),
            format!("service/street/lock/{i}/"),
        ] {
            coordinates(g, &prefix)?;
        }
    }
    let counters: Vec<_> = g
        .changes
        .keys()
        .filter_map(|key| {
            let district = key
                .strip_prefix("service/ice/market/")?
                .strip_suffix("/x")?;
            (!district.contains('/')).then(|| format!("service/ice/market/{district}/"))
        })
        .collect();
    for prefix in counters {
        coordinates(g, &prefix)?;
    }
    incidents(g)
}

// Only the named writer triplets are coordinates. Never rewrite arbitrary
// service keys: e.g. light switches, workshop tiers, stock and visit receipts.
fn coordinates(g: &mut Game, prefix: &str) -> io::Result<()> {
    let cm = prefix.starts_with("service/street/lock/");
    let read = |axis| {
        g.changes.get(&format!("{prefix}{axis}")).map(|&v| {
            if cm {
                v as f32 / 100.
            } else {
                f32::from_bits(v as u32)
            }
        })
    };
    if let (Some(x), Some(y), Some(z)) = (read('x'), read('y'), read('z')) {
        let p = Pos::new(x, y, z);
        if !affected(p) || !y.is_finite() {
            return Ok(());
        }
        let q = anchor(g, p, !cm && !prefix.starts_with("places:"))?;
        for (axis, v) in [('x', q.x), ('y', q.y), ('z', q.z)] {
            let n = if cm {
                (v * 100.).round() as i32
            } else {
                v.to_bits() as i32
            };
            g.changes.insert(format!("{prefix}{axis}"), n);
        }
    }
    Ok(())
}

// Closure suffixes are decimetres. Keep the remaining clock, but invalidate
// the responder's obsolete road index. Do not dispatch a completed unit again.
fn incidents(g: &mut Game) -> io::Result<()> {
    const CUT: &str = "service/street/closure/";
    const UNIT: &str = "service/street/responder/";
    let calls: Vec<_> = g
        .changes
        .iter()
        .filter_map(|(key, &left)| {
            let suffix = key.strip_prefix(CUT)?;
            let mut parts = suffix.split('/');
            let mut next = || Some(parts.next()?.parse::<i32>().ok()? as f32 / 10.);
            let p = Pos::new(next()?, next()?, next()?);
            (parts.next().is_none() && affected(p) && (1..=630).contains(&left))
                .then(|| (suffix.to_owned(), p, left))
        })
        .collect();
    for (old, p, left) in calls {
        let suffix = |q: Pos| {
            format!(
                "{}/{}/{}",
                (q.x * 10.).round() as i32,
                (q.y * 10.).round() as i32,
                (q.z * 10.).round() as i32
            )
        };
        let available = |q: Pos| {
            let s = suffix(q);
            s == old
                || (!g.changes.contains_key(&format!("{CUT}{s}"))
                    && !g.changes.contains_key(&format!("{UNIT}{s}")))
        };
        let q = anchor(g, p, true)?;
        let new = suffix(if available(q) {
            q
        } else {
            street(p, |q, _| available(q))?.0
        });
        g.changes.remove(&format!("{CUT}{old}"));
        g.changes.insert(format!("{CUT}{new}"), left);
        if let Some(handle) = g.changes.remove(&format!("{UNIT}{old}")) {
            // Returning crews have already incremented regional-assisted.
            let field = |name| {
                g.changes
                    .get(&format!("{UNIT}{old}/{name}"))
                    .copied()
                    .unwrap_or(0)
            };
            let travel = if handle > 0 {
                60
            } else {
                field("travel").saturating_abs()
            };
            let paid = field("progress") >= travel.saturating_add(120);
            for field in ["travel", "post", "extension", "progress"] {
                g.changes.remove(&format!("{UNIT}{old}/{field}"));
            }
            if !paid {
                g.changes.insert(format!("{UNIT}{new}"), i32::MIN);
            }
        }
    }
    Ok(())
}
