//! Fixed-tick jumps. The walking solver remains authoritative for stairs and lifts.
use super::*;
use crate::model::Player;
const DT: f32 = 1. / 30.;
const GRAVITY: f32 = 12.;
const LAUNCH: f32 = 5.9;

// Query the top below a descending foot, not the nearest storey (which
// would teleport a falling player into a room). Guard rails are vaultable.
fn outdoor(q: Pos, feet: f32, tick: u64) -> Option<f32> {
    let mut top = terrain::outdoor_support(Pos { y: feet, ..q }, true)?;
    if let Some(h) = nearby(q) {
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
                return support(h, probe, tick).filter(|y| (*y - roof).abs() < 0.01);
            }
        }
        if h.contains(q, R) {
            // A setback has a real slab below the narrower tower.
            for f in (0..h.floors).rev() {
                if h.plate(f).encloses(x, z, -R) {
                    let slab = h.y(f + 1);
                    return (feet >= slab - 0.01).then_some(slab);
                }
            }
        }
    }
    if let Some(y) = urban::furniture::top(q) {
        top = top.max(y);
    }
    street(cell(q.x), cell(q.z), |r, dy, _| {
        if r.hits(q.x, q.z) {
            let back = dy < 1. && r.2 < 1. && q.x > r.0 + 0.24 - R;
            top = top.max(height(r.0, r.1) + if back { 1.5 } else { dy });
        }
    });
    Some(top)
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
    let launch = pressed && !p.jump_held;
    p.jump_held = pressed;
    if !p.gait.airborne && !p.perched {
        if !launch {
            p.pos = walk_live(p.pos, dx, dz, tick, changes);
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
        p.vertical_speed = LAUNCH;
        p.gait.airborne = true;
        p.perched = false;
        p.drift = [dx, dz];
    }
    // Keep horizontal momentum on release. Steering changes it gradually.
    if !p.gait.airborne {
        p.drift = [dx, dz];
    } else if dx != 0. || dz != 0. {
        for (v, target) in p.drift.iter_mut().zip([dx, dz]) {
            *v += 0.22 * (target - *v);
        }
    }
    let floor = |q: Pos| match p.jump_floor {
        Some(y) => {
            contact_live(Pos::new(q.x, y, q.z), tick, changes).filter(|v| (*v - y).abs() < 0.3)
        }
        None => outdoor(q, p.pos.y, tick),
    };
    let mut q = p.pos;
    let mut top = floor(q).unwrap_or(p.jump_floor.unwrap_or(p.pos.y));
    for (a, b) in [(p.drift[0], 0.), (0., p.drift[1])] {
        let next = Pos::new(
            (q.x + a).clamp(-5000., 5000.),
            q.y,
            (q.z + b).clamp(-4000., 4000.),
        );
        if let Some(y) = floor(next)
            && y <= q.y + 0.01
        {
            q = next;
            top = y;
        }
    }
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
        let damage = ((-p.vertical_speed - 8.).max(0.).powi(2) * 1.6).round() as i32;
        if damage > 0 {
            p.hp -= damage;
            p.say(tick, format!("Hard landing • −{damage} HP"));
        }
        p.gait.airborne = false;
        p.vertical_speed = 0.;
        p.jump_floor = None;
        p.perched = !contact_live(q, tick, changes).is_some_and(|y| (y - q.y).abs() < 0.02);
    } else {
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
