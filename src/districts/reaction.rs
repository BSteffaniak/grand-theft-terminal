//! Local witnesses. Keep only the district's response, never a second copy of
//! a closure or passenger schedule. Both cameras read the same public clock.
use super::*;

mod gallery;
#[cfg(test)]
mod tests;
pub(super) use gallery::draw;

// Closest point on the approaching car's next second of travel, including
// reverse and sideways slides. Ignore parallel traffic a lane away and decks.
pub(crate) fn look(g: &Game, p: Pos) -> Option<f32> {
    let mut best = 1.25;
    let mut facing = None;
    for c in &g.cars {
        let (x, z) = (c.pos.x - p.x, c.pos.z - p.z);
        if x.abs() > 19. || z.abs() > 19. || (c.pos.y - p.y).abs() >= 1.8 {
            continue;
        }
        let speed2 = c.speed * c.speed + c.lateral * c.lateral;
        if speed2 < 4. {
            continue;
        }
        let (s, k) = c.yaw.sin_cos();
        let (vx, vz) = (s * c.speed + k * c.lateral, k * c.speed - s * c.lateral);
        let t = -(x * vx + z * vz) / speed2;
        if t > 0. && t < best && (x + vx * t).hypot(z + vz * t) < 3.6 {
            best = t;
            facing = Some(x.atan2(z));
        }
    }
    facing
}

const MEMORY: &str = "service/district/watch/";
const RECOVERY: i32 = 450;
const WALK: i32 = 90;

const KINDS: usize = Arcade as usize + 1;
fn key(site: Site) -> &'static str {
    static KEYS: LazyLock<[String; KINDS]> =
        LazyLock::new(|| std::array::from_fn(|n| format!("{MEMORY}{n}")));
    &KEYS[site.kind as usize]
}

pub(super) fn watch(g: &Game, site: Site) -> i32 {
    g.changes
        .get(key(site))
        .copied()
        .unwrap_or_default()
        .clamp(0, RECOVERY + WALK)
}

// Walk in along each guest's reserved wet-weather path. Even an early
// all-clear (or a new call during recovery) must not teleport the party.
pub(super) fn shelter(clock: i32) -> f32 {
    clock.min(RECOVERY + WALK - clock).min(WALK) as f32 / WALK as f32
}

pub(super) fn cue(clock: i32) -> &'static str {
    match clock {
        0 => "",
        1..WALK => " · street reopening · returning from cover",
        WALK..RECOVERY => " · street reopening · waiting under cover",
        _ => " · street alert · stand back",
    }
}

fn calls(g: &Game) -> impl Iterator<Item = Pos> + '_ {
    let primary = g.changes.get("service/street/site").copied().filter(|z| {
        (22..=58).contains(z)
            && g.changes
                .get("service/street/incident")
                .is_some_and(|&n| n > 0)
    });
    primary
        .into_iter()
        .map(|z| ground(2.9, z as f32))
        .chain(crate::buses::regional_closures(g).map(|(p, _)| p))
}

pub(super) fn advance(g: &mut Game) {
    gallery::advance(g);
    // Closures are independent of watch updates. Parse them once, then apply
    // the resulting alarms in the original site order.
    let mut alarms = [false; KINDS];
    let mut any_call = false;
    for p in calls(g) {
        any_call = true;
        for &site in SITES.iter() {
            let alarm = &mut alarms[site.kind as usize];
            if !*alarm && site.distance(p) < 44. && (ground(p.x, p.z).y - p.y).abs() < 1.8 {
                *alarm = true;
            }
        }
    }
    if !any_call
        && !g
            .changes
            .range::<str, _>((
                std::ops::Bound::Included(MEMORY),
                std::ops::Bound::Unbounded,
            ))
            .next()
            .is_some_and(|(k, _)| k.starts_with(MEMORY))
    {
        return;
    }
    for &site in SITES.iter() {
        let alarm = alarms[site.kind as usize];
        let left = watch(g, site);
        let next = if alarm {
            match left {
                0..WALK => RECOVERY + WALK - left - 1,
                WALK..=RECOVERY => RECOVERY,
                _ => left - 1,
            }
        } else {
            left.saturating_sub(1).max(0)
        };
        if next != left {
            if next == 0 {
                g.changes.remove(key(site));
            } else {
                crate::jobs::keys::store(g, key(site), next);
            }
        }
    }
}
