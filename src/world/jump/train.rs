//! Ride the carriage frame without claiming a passenger seat.
use super::*;
use crate::transit;

// transit::fittings::carriage: 18 x 3.6 m vault, crest 2.91 + 0.19 above floor.
const HEIGHT: f32 = 3.10;
const EDGE: f32 = 1.8 - R;
const END: f32 = 9. - R;

struct Roof {
    id: usize,
    origin: Pos,
    yaw: f32,
    pitch: f32,
}

impl Roof {
    fn new(id: usize, tick: u64, origin: Pos) -> Self {
        // Sample the same rigid floor chord as passengers, not a velocity
        // estimate (which loses orientation during dwells and reversals).
        let a = transit::passenger(tick, id, -8., 0.);
        let b = transit::passenger(tick, id, 8., 0.);
        Self {
            id,
            origin,
            yaw: (b.x - a.x).atan2(b.z - a.z),
            pitch: (b.y - a.y).atan2(a.dist(b)),
        }
    }

    fn point(&self, side: f32, along: f32) -> Pos {
        let v = Pos::new(side, HEIGHT, along).rotated(self.yaw, self.pitch, 0.);
        Pos::new(
            self.origin.x + v.x,
            self.origin.y + v.y,
            self.origin.z + v.z,
        )
    }

    // Project vertically onto the pitched roof, independent of fall height.
    fn footprint(&self, q: Pos) -> (f32, f32) {
        let v = Pos::new(q.x - self.origin.x, 0., q.z - self.origin.z).unrotated(self.yaw, 0., 0.);
        (v.x, (v.z + HEIGHT * self.pitch.sin()) / self.pitch.cos())
    }
}

fn nearby_roofs(q: Pos, tick: u64) -> impl Iterator<Item = Roof> {
    // Ridge, Coast and North corridors. Avoid sampling the fleet on street jumps.
    let near = q.z.abs() < 6. || (q.z + 960.).abs() < 6. || (q.x + 480.).abs() < 6.;
    let count = if near { transit::TRAIN_COUNT } else { 0 };
    (0..count).filter_map(move |id| {
        let origin = transit::train_pos(tick, id);
        (q.dist(origin) < 10.).then(|| Roof::new(id, tick, origin))
    })
}

fn clear(q: Pos) -> bool {
    terrain::outdoor_support(q, true).is_some_and(|y| y <= q.y)
        && terrain::ceiling(q).is_none_or(|y| q.y <= y)
        && !nearby(q).is_some_and(|h| h.contains(q, R))
        && fixture_top(q).is_none_or(|y| y <= q.y)
}

pub(super) fn top(q: Pos, tick: u64) -> Option<f32> {
    nearby_roofs(q, tick)
        .filter_map(|roof| {
            let (side, along) = roof.footprint(q);
            if side.abs() > EDGE || along.abs() > END {
                return None;
            }
            let y = roof.point(side, along).y;
            (y <= q.y && clear(Pos { y, ..q })).then_some(y)
        })
        .max_by(f32::total_cmp)
}

pub(super) fn carry(p: &mut Player, tick: u64) -> bool {
    if !p.perched || p.gait.airborne {
        return false;
    }
    for old in nearby_roofs(p.pos, tick.saturating_sub(1)) {
        let (side, along) = old.footprint(p.pos);
        if side.abs() > EDGE
            || along.abs() > END
            || (old.point(side, along).y - p.pos.y).abs() > 0.01
        {
            continue;
        }
        let now = Roof::new(old.id, tick, transit::train_pos(tick, old.id));
        let mut next = now.point(side, along);
        // Use the rounded world coordinates for the same plane query as top.
        let (x, z) = now.footprint(next);
        next.y = now.point(x, z).y;
        // Even at cruise a single tick is well under a metre. Never follow
        // a discontinuity or push the rider into a low span or cutting.
        if next.dist(p.pos) > 0.75 || (next.y - p.pos.y).abs() > 0.1 || !clear(next) {
            return false;
        }
        p.pos = next;
        return true;
    }
    false
}

// Consume one tick of a held mantle. Keep the rising jump active until
// both feet clear the edge; releasing the key resumes ordinary gravity.
pub(super) fn catch(p: &mut Player, dx: f32, dz: f32, tick: u64) -> bool {
    if !p.jump_held
        || !p.gait.airborne
        || p.jump_floor.is_some()
        || p.vertical_speed <= 0.
        || p.vertical_speed > 1.5
        || !(0.03..=0.201).contains(&dx.hypot(dz))
    {
        return false;
    }
    for roof in nearby_roofs(p.pos, tick) {
        let (side, along) = roof.footprint(p.pos);
        let push = Pos::new(dx, 0., dz).unrotated(roof.yaw, 0., 0.).x;
        if along.abs() > END
            || !(1.0..=2.5).contains(&side.abs())
            || push * side.signum() > -0.03
            || roof.origin != transit::train_pos(tick - tick % transit::LEG, roof.id)
        {
            continue;
        }
        // Only the platform-facing side, not the gap between paired trains.
        let axis = if roof.yaw.cos().abs() > 0.5 {
            -480. - roof.origin.x
        } else if roof.origin.z < -480. {
            roof.origin.z + 960.
        } else {
            roof.origin.z
        };
        if axis * side > 0. {
            continue;
        }
        let target = roof.point(side.clamp(-1.4, 1.4), along);
        let gap = target.y - p.pos.y;
        if gap <= 0.
            || gap > 2.9
            || !clear(p.pos)
            || !clear(target)
            || terrain::ceiling(p.pos).is_some_and(|y| target.y > y)
        {
            continue;
        }
        // Move in past the platform canopy before the rider's head reaches it.
        let fraction = (0.16 / p.pos.dist(target).max(0.16)).min(1.);
        let next = Pos::new(
            p.pos.x + fraction * (target.x - p.pos.x),
            (p.pos.y + 0.16).min(target.y),
            p.pos.z + fraction * (target.z - p.pos.z),
        );
        if next.dist(p.pos) > 0.2
            || !clear(next)
            || (next.y == target.y && next.dist(target) > 0.001)
        {
            continue;
        }
        p.pos = next;
        p.drift = [0.; 2];
        if next.y == target.y {
            p.vertical_speed = 0.;
            p.gait.airborne = false;
            p.perched = true;
        }
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roof_is_one_way_and_bounded() {
        let mut q = transit::train_pos(0, 0);
        q.y += HEIGHT;
        assert_eq!(top(q, 0), Some(q.y));
        assert_eq!(top(Pos { y: q.y - 0.05, ..q }, 0), None);
        assert_eq!(top(Pos { x: q.x + 9.1, ..q }, 0), None);
        assert_eq!(top(Pos { z: q.z + 2., ..q }, 0), None);
    }

    #[test]
    fn rider_keeps_offset_on_grade_but_airborne_player_does_not_move() {
        let tick = 700;
        let at = |t| Roof::new(0, t, transit::train_pos(t, 0)).point(0.5, 4.);
        let mut p = Player {
            pos: at(tick - 1),
            perched: true,
            ..Default::default()
        };
        p.gait.airborne = true;
        assert!(!carry(&mut p, tick));
        p.gait.airborne = false;
        assert!(carry(&mut p, tick));
        assert!(p.pos.dist(at(tick)) < 0.001 && (p.pos.y - at(tick).y).abs() < 0.001);
    }

    #[test]
    fn held_jump_from_switchback_reaches_roof() {
        let mut p = Player {
            pos: Pos::new(0., height(0., 6.), 6.),
            ..Default::default()
        };
        for tick in 1..=40 {
            motion(&mut p, 0., -3.1 * DT, true, tick);
            if p.perched {
                assert_eq!(top(p.pos, tick), Some(p.pos.y));
                return;
            }
        }
        panic!("missed roof: {:?}", p.pos);
    }

    #[test]
    fn platform_mantle_needs_held_inward_rise_and_takes_multiple_ticks() {
        let mut p = Player {
            pos: Pos::new(0., 1.35, 4.5),
            vertical_speed: 0.3,
            ..Default::default()
        };
        p.gait.airborne = true;
        assert!(!catch(&mut p, 0., -0.1, 1));
        p.jump_held = true;
        assert!(!catch(&mut p, 0., 0.1, 1));
        p.vertical_speed = -10.;
        assert!(!catch(&mut p, 0., -0.1, 1));
        p.vertical_speed = 0.3;
        for tick in 1..=20 {
            let before = p.pos;
            assert!(catch(&mut p, 0., -0.1, tick));
            assert!(p.pos.dist(before) <= 0.2 && p.pos.y - before.y <= 0.161);
            if p.perched {
                break;
            }
        }
        assert!(p.perched && !p.gait.airborne && p.train.is_none());
        assert_eq!(top(p.pos, 20), Some(p.pos.y));
    }
}
