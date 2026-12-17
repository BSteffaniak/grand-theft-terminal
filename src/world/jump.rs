//! Fixed-tick jumps. The walking solver remains authoritative for stairs and lifts.
use super::*;
use crate::model::Player;
mod steel;
mod train;
mod wall;
pub(crate) use steel::escape_blocks;
#[cfg(test)]
mod routes;
const DT: f32 = 1. / 30.;
const GRAVITY: f32 = 12.;
const LAUNCH: f32 = 5.9;
const VAULT: f32 = 5.35; // ~1.1 m apex, clears a seat wall at running pace
const PULL: f32 = 0.30;

// Query the top below a descending foot, not the nearest storey (which
// would teleport a falling player into a room). Guard rails are vaultable.
fn outdoor(q: Pos, tick: u64, changes: &Changes) -> Option<f32> {
    let feet = q.y;
    let mut top = terrain::outdoor_support(q, true)?;
    if let Some(y) = train::top(q, tick, changes) {
        top = top.max(y);
    }
    if let Some(h) = nearby(q) {
        if let Some(deck) = steel::platform(h, q) {
            top = top.max(deck);
        }
        let roof = h.y(h.floors);
        let (x, z) = h.metric(q);
        let Rect(_, _, w, d) = h.plate(h.floors - 1);
        let edge = (w * 0.5 - x.abs()).min(d * 0.5 - z.abs());
        if edge >= -R && feet >= roof - 0.01 {
            if edge.abs() < R + 0.1 {
                return Some(roof + 1.);
            }
            if edge > 0. {
                let probe = Pos::new(q.x, roof, q.z);
                return support_live(h, probe, tick, changes).filter(|y| (*y - roof).abs() < 0.01);
            }
        }
        if h.contains(q, R) {
            // A setback has a real slab below the narrower tower.
            for f in (0..h.floors).rev() {
                if h.plate(f).encloses(x, z, -R) {
                    let slab = h.y(f + 1);
                    return (feet >= slab - 0.01).then_some(slab.max(top));
                }
            }
        }
    }
    Some(fixture_top(q, changes).map_or(top, |y| top.max(y)))
}

fn fixture_top(q: Pos, changes: &Changes) -> Option<f32> {
    let mut top = crate::impact::top(q, changes);
    street(cell(q.x), cell(q.z), |r, dy, _| {
        if r.hits(q.x, q.z) {
            let back = dy < 1. && r.2 < 1. && q.x > r.0 + 0.24 - R;
            let y = height(r.0, r.1) + if back { 1.5 } else { dy };
            top = Some(top.map_or(y, |old| old.max(y)));
        }
    });
    top
}

// Only street solids qualify. Check the lip and a foothold beyond the
// capsule margin. Never move to the probe or search up through a slab.
fn ledge(from: Pos, next: Pos, changes: &Changes) -> Option<f32> {
    let distance = from.dist(next);
    if !(0.03..=0.201).contains(&distance) || nearby(from).is_some() {
        return None;
    }
    let y = fixture_top(next, changes)?;
    if y <= from.y || terrain::ceiling(from).is_some_and(|limit| limit < y) {
        return None;
    }
    for depth in [0., R * 0.6, R * 1.2] {
        let q = Pos::new(
            next.x + (next.x - from.x) * depth / distance,
            from.y,
            next.z + (next.z - from.z) * depth / distance,
        );
        if nearby(q).is_some()
            || fixture_top(q, changes)? != y
            || terrain::outdoor_support(q, true)? > from.y + 0.01
            || terrain::ceiling(q).is_some_and(|limit| limit < y)
        {
            return None;
        }
    }
    Some(y)
}

// Evaluate impact at contact, not one full gravity tick past the surface.
fn landing_damage(speed: f32, gap: f32) -> i32 {
    if speed <= 8. {
        return 0;
    }
    let fraction = (gap / (speed * DT)).clamp(0., 1.);
    let impact = speed - GRAVITY * DT * (1. - fraction);
    ((impact - 8.).max(0.).powi(2) * 1.6).round() as i32
}

#[cfg(test)]
pub(crate) fn motion(p: &mut Player, dx: f32, dz: f32, pressed: bool, tick: u64) {
    motion_live(p, dx, dz, pressed, tick, &Changes::new());
}
pub(crate) fn motion_live(
    p: &mut Player,
    dx: f32,
    dz: f32,
    pressed: bool,
    tick: u64,
    changes: &Changes,
) {
    let was_airborne = p.gait.airborne;
    let launch = pressed && !p.jump_held;
    p.jump_held = pressed;
    let on_train = train::carry(p, tick, changes);
    if wall::step(p, dx, dz, pressed, launch, changes)
        || (!launch && wall::terrace(p, dx, dz, pressed, changes))
        || train::catch(p, dx, dz, tick, changes)
    {
        return;
    }
    if !p.gait.airborne && !p.perched {
        if !launch {
            // Brake hard out of a sprint by reversing. Ground actions reuse
            // the otherwise idle speed as signed time remaining, never as
            // vertical impulse. Always go through ordinary walking contacts.
            let (s, c) = p.yaw.sin_cos();
            if p.vertical_speed == 0.
                && p.gait.run == crate::model::Gait::STEPS
                && p.drift[0] * s + p.drift[1] * c > 0.15
                && dx * s + dz * c < -0.08
                && !inside(p.pos)
            {
                p.vertical_speed = -1.;
                p.drift = [0.23 * s, 0.23 * c];
            }
            if crate::people::ground_action(p) {
                let t = p.vertical_speed;
                let (x, z) = (p.drift[0], p.drift[1]);
                p.pos = walk_live(p.pos, x, z, tick, changes);
                p.drift = [x * 0.94, z * 0.94];
                p.vertical_speed = t.signum() * (t.abs() - 1. / 15.).max(0.);
                if p.vertical_speed == 0. {
                    p.drift = [0.; 2];
                }
            } else {
                let old = p.pos;
                p.pos = walk_live(p.pos, dx, dz, tick, changes);
                // Only actual forward travel primes a braking slide. A
                // sustained backpedal (including Chimney Dash) never does.
                p.drift = if !pressed && (p.pos.x - old.x) * s + (p.pos.z - old.z) * c > 0.15 {
                    [p.pos.x - old.x, p.pos.z - old.z]
                } else {
                    [0.; 2]
                };
            }
            return;
        }
        let base = walk_live(p.pos, 0., 0., tick, changes);
        p.pos = base;
        p.jump_floor = inside(base).then_some(base.y);
        if let Some(h) = nearby(base)
            && let Some((x, z, r)) = h.vertical(base)
            && r.encloses(x, z, 0.)
        {
            return;
        }
    }
    if launch && !p.gait.airborne {
        let vault = !p.perched
            && p.jump_floor.is_none()
            && dx.hypot(dz) > 0.15
            && ledge(
                p.pos,
                Pos::new(p.pos.x + dx, p.pos.y, p.pos.z + dz),
                changes,
            )
            .is_some_and(|y| (0.35..=0.9).contains(&(y - p.pos.y)));
        // A sprint off an exposed edge carries across narrow streets;
        // preserve the flat jump arc used by the marked rooftop courses.
        let leap = dx.hypot(dz) > 0.18
            && nearby(p.pos).is_some_and(|h| {
                let (x, z) = h.metric(p.pos);
                let next = Pos::new(p.pos.x + dx * 9., p.pos.y, p.pos.z + dz * 9.);
                let (u, v) = h.metric(next);
                let plate = h.plate(h.floors - 1);
                h.on_roof(p.pos) && plate.encloses(x, z, -0.45) && !plate.encloses(u, v, 0.)
            });
        p.vertical_speed = if leap {
            7.2
        } else if vault {
            VAULT
        } else {
            LAUNCH
        };
        p.gait.airborne = true;
        p.perched = false;
        let boost = if leap { 1.8 } else { 1. };
        p.drift = [dx * boost, dz * boost];
    }
    // Keep horizontal momentum on release. Steering changes it gradually.
    if !p.gait.airborne {
        p.drift = [dx, dz];
    } else if dx != 0. || dz != 0. {
        let steer = if p.drift[0].hypot(p.drift[1]) > 0.21 {
            0.025
        } else {
            0.22
        };
        for (v, target) in p.drift.iter_mut().zip([dx, dz]) {
            *v += steer * (target - *v);
        }
    }
    let floor = |q: Pos| match p.jump_floor {
        Some(y) => {
            contact_live(Pos::new(q.x, y, q.z), tick, changes).filter(|v| (*v - y).abs() < 0.3)
        }
        None => outdoor(q, tick, changes),
    };
    let mut q = p.pos;
    let mut top = floor(q).unwrap_or(p.jump_floor.unwrap_or(p.pos.y));
    // Only the last rising tick can turn a held, directed jump into a
    // pull-up. A falling player cannot cancel damage by brushing a wall.
    let pulling = pressed
        && p.jump_floor.is_none()
        && p.vertical_speed > 0.
        && p.vertical_speed <= GRAVITY * DT;
    for (a, b) in [(p.drift[0], 0.), (0., p.drift[1])] {
        if a == 0. && b == 0. {
            continue;
        }
        let next = Pos::new(q.x + a, q.y, q.z + b);
        if on_train
            && !launch
            && let Some(y) = train::top(
                Pos {
                    y: q.y + 0.03,
                    ..next
                },
                tick,
                changes,
            )
            && (q.y - y).abs() < 0.03
        {
            q = Pos { y, ..next };
            top = y;
        } else if let Some(y) = floor(next)
            && y <= q.y + 0.01
        {
            q = next;
            top = y;
        } else if pulling
            && a * dx + b * dz > 0.
            && let Some(y) = ledge(q, next, changes)
            && y - q.y <= PULL
        {
            q = Pos { y, ..next };
            top = y;
            p.vertical_speed = 0.;
            break;
        }
    }
    let gap = q.y - top;
    p.vertical_speed = (p.vertical_speed - GRAVITY * DT).max(-55.);
    let overhead = terrain::ceiling(q);
    q.y += p.vertical_speed * DT;
    if let Some(limit) = overhead
        && q.y > limit
    {
        q.y = limit;
        p.vertical_speed = p.vertical_speed.min(0.);
    }
    if let Some(safe) = terrain::rescue(q) {
        p.pos = safe;
        p.drift = [0.; 2];
        p.vertical_speed = 0.;
        p.gait.airborne = false;
        p.perched = false;
        p.jump_floor = None;
        p.say(tick, "Back on the quay • deep water");
        return;
    }
    if let Some(y) = p.jump_floor
        && let Some(h) = nearby(q)
    {
        let ceiling = h.y(h.floor(y) + 1) - 2.04;
        if q.y > ceiling {
            q.y = ceiling.max(y);
            p.vertical_speed = p.vertical_speed.min(0.);
        }
    }
    if q.y <= top && p.vertical_speed <= 0. {
        q.y = top;
        let roll = dx.hypot(dz) > 0.16
            && (-13.0..=-7.0).contains(&p.vertical_speed)
            && p.jump_floor.is_none()
            && contact_live(q, tick, changes).is_some_and(|y| (q.y - y).abs() < 0.02);
        let damage = landing_damage(-p.vertical_speed, gap) / if roll { 3 } else { 1 };
        if damage > 0 {
            p.hp -= damage;
            p.say(tick, format!("Hard landing • −{damage} HP"));
        }
        p.gait.airborne = false;
        p.vertical_speed = 0.;
        p.jump_floor = None;
        p.drift = [0.; 2];
        p.perched = !contact_live(q, tick, changes).is_some_and(|y| (y - q.y).abs() < 0.02);
        if roll {
            p.vertical_speed = 1.;
            p.drift = [dx, dz];
        }
        // Consume an edge on the actual impact tick, not a held takeoff.
        if launch && was_airborne && p.hp > 0 && p.vertical_speed == 0. && damage == 0 {
            p.jump_held = false;
            p.pos = q;
            motion_live(p, dx, dz, true, tick, changes);
            return;
        }
    } else {
        // Keep a late press armed through the last four falling ticks.
        // Holding through takeoff never repeats; a released key cancels.
        if launch
            && was_airborne
            && p.vertical_speed < 0.
            && q.y - top <= (2. * GRAVITY * DT - p.vertical_speed) * 4. * DT
        {
            p.jump_held = false;
        }
        p.gait.airborne = true;
        p.perched = false;
    }
    p.pos = q;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Input;
    fn start(x: f32, y: f32, z: f32) -> Game {
        let mut g = crate::fresh(1);
        g.players[0].pos = Pos::new(x, y, z);
        g.players[0].yaw = 0.;
        g
    }
    fn step(g: &mut Game, forward: f32, key: bool) {
        crate::advance(
            g,
            &[Input {
                forward,
                handbrake: key,
                ..Default::default()
            }],
        );
    }
    #[test]
    fn jump_ledge_hold_and_drop() {
        let mut g = start(24., height(24., 37.5), 37.5);
        for _ in 0..40 {
            step(&mut g, 1., false);
        }
        assert!(g.players[0].pos.z < 39.1, "{:?}", g.players[0].pos);
        for i in 0..50 {
            step(&mut g, if i < 14 { 1. } else { -0.04 }, true);
        }
        let p = &g.players[0];
        assert!(p.perched && !p.gait.airborne, "{:?}", p.pos);
        assert!((p.pos.y - height(24., 40.) - 0.85).abs() < 0.01);
        for _ in 0..40 {
            step(&mut g, 1., false);
        }
        let p = &g.players[0];
        assert!(!p.gait.airborne && !p.perched && p.hp == 100);
    }
    #[test]
    fn run_vault_clears_courtyard_without_relaunch() {
        let mut p = Player {
            pos: Pos::new(24., height(24., 38.9), 38.9),
            hp: 100,
            ..Default::default()
        };
        let mut peak = p.pos.y;
        for tick in 0..35 {
            motion(&mut p, 0., 0.2, true, tick);
            peak = peak.max(p.pos.y);
            assert!(!p.perched);
            if (39.0..=41.).contains(&p.pos.z) {
                assert!(p.pos.y >= height(24., 40.) + 0.85);
            }
        }
        assert!((1.0..1.2).contains(&(peak - height(24., 40.))));
        assert!(p.pos.z > 41.1 && !p.gait.airborne && p.hp == 100);
        assert_eq!(p.drift, [0.; 2]);
    }

    #[test]
    fn directed_hold_pulls_onto_court_but_not_tall_kiosk() {
        // The 1.60 m court is just above a normal jump. The adjacent
        // kiosk is 2.30 m tall and must not grant a second impulse.
        for (z, hold, push, climbs) in [
            (56., true, true, true),
            (56., false, true, false),
            (56., true, false, false),
            (37., true, true, false),
        ] {
            let mut p = Player {
                pos: Pos::new(9.5, height(9.5, z), z - 1.6),
                hp: 100,
                ..Default::default()
            };
            for tick in 0..40 {
                let dz = if tick == 0 || (push && tick < 16) {
                    0.1
                } else {
                    0.
                };
                motion(&mut p, 0., dz, hold || tick == 0, tick);
            }
            assert_eq!(p.perched, climbs, "{z} {hold} {push}: {:?}", p.pos);
            assert!(!p.gait.airborne && p.hp == 100);
            let rise = if climbs { 1.6 } else { 0. };
            assert!((p.pos.y - height(9.5, z) - rise).abs() < 0.01);
        }
    }

    #[test]
    fn falling_past_lip_cannot_mantle_or_erase_impact() {
        let mut p = Player {
            pos: Pos::new(9.5, 1.4, 54.4),
            hp: 100,
            vertical_speed: -10.,
            ..Default::default()
        };
        p.gait.airborne = true;
        for tick in 0..8 {
            motion(&mut p, 0., 0.2, true, tick);
        }
        assert!(p.pos.z < 54.48 && !p.gait.airborne && !p.perched);
        assert!(p.hp < 100);
        assert_eq!(landing_damage(8.7, 0.01), 0);
        assert_eq!(landing_damage(8.7, 8.7 * DT), 1);
    }

    #[test]
    fn hard_landing_costs_health_without_respawn() {
        let mut g = start(0., height(0., 0.) + 5., 0.);
        g.players[0].gait.airborne = true;
        for _ in 0..40 {
            step(&mut g, 0., false);
            if !g.players[0].gait.airborne {
                break;
            }
        }
        let p = &g.players[0];
        assert!(!p.gait.airborne && (1..100).contains(&p.hp));
        assert_eq!(p.pos.y, height(0., 0.));
    }

    #[test]
    fn jump_off_first_rise() {
        let mut g = start(24., roof(spawn()).unwrap(), 35.);
        for _ in 0..22 {
            step(&mut g, 1., true);
        }
        assert!(g.players[0].pos.z > 36.5 && g.players[0].gait.airborne);
        for _ in 0..100 {
            step(&mut g, 0., false);
        }
        let p = &g.players[0];
        assert!(
            p.pos.dist(spawn()) < 0.1 && p.hp == 100 && !p.gait.airborne,
            "{:?}",
            p.pos
        );
    }
    #[test]
    fn jump_in_apartment_stays_on_floor() {
        let mut g = crate::fresh(1);
        let y = g.players[0].pos.y;
        for _ in 0..12 {
            step(&mut g, 0., true);
        }
        assert!(g.players[0].pos.y > y + 0.8);
        for i in 0..45 {
            step(&mut g, 0., i != 0);
        }
        assert_eq!(g.players[0].pos.y, y);
    }
}
