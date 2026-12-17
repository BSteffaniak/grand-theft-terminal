//! Exterior riders can jump off without taking a passenger seat. Transit
//! owns the usable deck, its slope, end stops and tunnel exclusions.
use super::*;
use crate::transit::{self, roof};

fn nearby_runs(q: Pos, tick: u64) -> impl Iterator<Item = (usize, Pos)> {
    // The rail survey includes the bends, unlike a straight strip around
    // each line's station coordinates. A grabbable edge can be just outside
    // the ballast, so also probe one stride to either side.
    let near = [(0., 0.), (1., 0.), (-1., 0.), (0., 1.), (0., -1.)]
        .into_iter()
        .any(|(x, z)| transit::rail_deck(Pos::new(q.x + x, q.y, q.z + z)).is_some());
    let count = if near { transit::TRAIN_COUNT } else { 0 };
    (0..count).filter_map(move |id| {
        let origin = transit::train_pos(tick, id);
        (q.dist(origin) < 10.).then_some((id, origin))
    })
}

fn clear(q: Pos, changes: &Changes) -> bool {
    terrain::outdoor_support(q, true).is_some_and(|y| y <= q.y)
        && terrain::ceiling(q).is_none_or(|y| q.y <= y)
        && !nearby(q).is_some_and(|h| h.contains(q, R))
        && fixture_top(q, changes).is_none_or(|y| y <= q.y)
}

pub(super) fn top(q: Pos, tick: u64, changes: &Changes) -> Option<f32> {
    nearby_runs(q, tick)
        .filter_map(|(id, _)| roof::support(tick, id, q))
        .filter(|&y| y <= q.y && clear(Pos { y, ..q }, changes))
        .max_by(f32::total_cmp)
}

// Passenger samples describe the rigid carriage axes, including the
// change in heading on a bend. They never decide whether a roof exists.
fn angles(tick: u64, id: usize) -> (f32, f32) {
    let a = transit::passenger(tick, id, -8., 0.);
    let b = transit::passenger(tick, id, 8., 0.);
    ((b.x - a.x).atan2(b.z - a.z), (b.y - a.y).atan2(a.dist(b)))
}

pub(super) fn carry(p: &mut Player, tick: u64, changes: &Changes) -> bool {
    if !p.perched || p.gait.airborne {
        return false;
    }
    let prev = tick.saturating_sub(1);
    for (id, old) in nearby_runs(p.pos, prev) {
        if !roof::on_roof(prev, id, p.pos) {
            continue;
        }
        let (yaw, pitch) = angles(prev, id);
        let mut local =
            Pos::new(p.pos.x - old.x, p.pos.y - old.y, p.pos.z - old.z).unrotated(yaw, pitch, 0.);
        // Match Frame::rider's millimetre grid so world rounding doesn't
        // slowly walk a stationary rider down the length of the car.
        local.x = (local.x * 1000.).round() / 1000.;
        local.z = (local.z * 1000.).round() / 1000.;
        let (yaw, pitch) = angles(tick, id);
        let now = transit::train_pos(tick, id);
        // A bend can sweep the outer shoulder past a frontage. Allow a
        // walking-sized sidestep toward the centre, never through the wall
        // or onto a different run. Keep the original offset when clear.
        for inset in [0_f32, 0.10, 0.20] {
            let mut corrected = local;
            corrected.x -= local.x.clamp(-inset, inset);
            let delta = corrected.rotated(yaw, pitch, 0.);
            let mut next = Pos::new(now.x + delta.x, now.y + delta.y, now.z + delta.z);
            let Some(y) = roof::support(tick, id, next) else {
                continue;
            };
            next.y = y;
            if next.dist(p.pos) <= 0.75 && (next.y - p.pos.y).abs() <= 0.1 && clear(next, changes) {
                p.pos = next;
                return true;
            }
        }
        return false;
    }
    false
}

// Consume one tick of a held mantle. Releasing restores ordinary gravity.
pub(super) fn catch(p: &mut Player, dx: f32, dz: f32, tick: u64, changes: &Changes) -> bool {
    if !p.jump_held
        || !p.gait.airborne
        || p.jump_floor.is_some()
        || p.vertical_speed <= 0.
        || p.vertical_speed > 1.5
        || !(0.03..=0.201).contains(&dx.hypot(dz))
    {
        return false;
    }
    for (id, origin) in nearby_runs(p.pos, tick) {
        if origin != transit::train_pos(tick - tick % transit::LEG, id) {
            continue;
        }
        let (yaw, _) = angles(tick, id);
        let (s, c) = yaw.sin_cos();
        let side = (p.pos.x - origin.x) * c - (p.pos.z - origin.z) * s;
        let push = dx * c - dz * s;
        if !(1.0..=2.5).contains(&side.abs()) || push * side.signum() > -0.03 {
            continue;
        }
        // Station tangents are straight. Approach from the platform,
        // not from the gap between two stopped cars.
        let axis = if c.abs() > 0.5 {
            -480. - origin.x
        } else if origin.z < -480. {
            origin.z + 960.
        } else {
            origin.z
        };
        if axis * side > 0. {
            continue;
        }
        let inward = side - side.clamp(-1.1, 1.1);
        let mut target = Pos::new(p.pos.x - c * inward, p.pos.y, p.pos.z + s * inward);
        let Some(y) = roof::support(tick, id, target) else {
            continue;
        };
        target.y = y;
        let gap = y - p.pos.y;
        if gap <= 0.
            || gap > 2.9
            || !clear(p.pos, changes)
            || !clear(target, changes)
            || terrain::ceiling(p.pos).is_some_and(|limit| y > limit)
        {
            continue;
        }
        let fraction = 0.16 / p.pos.dist(target).max(0.16);
        let next = Pos::new(
            p.pos.x + fraction * (target.x - p.pos.x),
            (p.pos.y + 0.16).min(y),
            p.pos.z + fraction * (target.z - p.pos.z),
        );
        if !clear(next, changes) || (next.y == y && !roof::on_roof(tick, id, next)) {
            continue;
        }
        p.pos = next;
        p.drift = [0.; 2];
        if next.y == y {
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
    use crate::model::Input;

    #[test]
    fn roof_is_one_way_and_bounded() {
        let changes = Changes::new();
        let mut q = transit::train_pos(0, 0);
        q.y = roof::support(0, 0, q).unwrap();
        assert_eq!(top(q, 0, &changes), Some(q.y));
        for probe in [
            Pos { y: q.y - 0.05, ..q },
            Pos { x: q.x + 8.5, ..q },
            Pos { z: q.z + 1.3, ..q },
        ] {
            assert_eq!(top(probe, 0, &changes), None);
        }
        let t = transit::LEG + 1020;
        let mut tunnel = transit::train_pos(t, 0);
        tunnel.y += 5.;
        assert_eq!(roof::support(t, 0, tunnel), None);
        assert_eq!(top(tunnel, t, &changes), None);
    }

    #[test]
    fn mount_walk_ride_curve_then_jump_off() {
        let mut g = crate::fresh(1);
        g.players[0].pos = Pos::new(0., height(0., 6.), 6.);
        g.players[0].yaw = std::f32::consts::PI;
        for _ in 0..40 {
            crate::advance(
                &mut g,
                &[Input {
                    forward: 1.,
                    handbrake: true,
                    ..Default::default()
                }],
            );
            if g.players[0].perched {
                break;
            }
        }
        let p = &mut g.players[0];
        assert!(p.perched && roof::on_roof(g.tick, 0, p.pos), "{p:?}");
        let start = p.pos;
        p.yaw = std::f32::consts::FRAC_PI_2;
        for _ in 0..30 {
            crate::advance(
                &mut g,
                &[Input {
                    forward: 1.,
                    ..Default::default()
                }],
            );
        }
        let p = &mut g.players[0];
        assert!((p.pos.x - start.x - 3.1).abs() < 0.01);
        let mut t = g.tick;
        // Ride past the first frontage and jump at the crest, before
        // the next historic block intrudes across the whole running line.
        while t < 1020 {
            t += 1;
            motion(p, 0., 0., false, t);
            assert!(
                p.perched && !p.gait.airborne && roof::on_roof(t, 0, p.pos),
                "{t}: {p:?}"
            );
        }
        assert!(p.pos.z.abs() > 10. && p.pos.x > 180. && p.pos.y > start.y + 5.);
        let (yaw, pitch) = angles(t, 0);
        let origin = transit::train_pos(t, 0);
        let local = Pos::new(p.pos.x - origin.x, p.pos.y - origin.y, p.pos.z - origin.z)
            .unrotated(yaw, pitch, 0.);
        assert!((local.z - 3.1).abs() < 0.04, "{local:?}");
        // A rider who stays aboard must be stopped outside the next
        // building, not carried through its wall by the moving support.
        let mut rider = p.clone();
        for tick in t + 1..=1060 {
            motion(&mut rider, 0., 0., false, tick);
            assert!(!inside(rider.pos), "{tick}: {:?}", rider.pos);
            if rider.gait.airborne {
                break;
            }
        }
        motion(p, 0., 0.2, true, t + 1);
        assert!(p.gait.airborne && !p.perched && !carry(p, t + 2, &g.changes));
    }

    #[test]
    fn land_on_distinct_moving_roofs() {
        for id in [0, 1, 2] {
            let tick = 410;
            let mut q = transit::train_pos(tick, id);
            q.y = roof::support(tick, id, q).unwrap() + 0.05;
            let mut p = Player {
                pos: q,
                vertical_speed: -3.,
                hp: 100,
                ..Default::default()
            };
            p.gait.airborne = true;
            for t in tick..tick + 30 {
                motion(&mut p, 0., 0., false, t);
                assert!(p.perched && roof::on_roof(t, id, p.pos), "{id} {t}: {p:?}");
            }
            assert!(q.dist(p.pos) > 0.5);
        }
    }

    #[test]
    fn platform_mantle_needs_held_inward_rise_and_takes_multiple_ticks() {
        let changes = Changes::new();
        let mut p = Player {
            pos: Pos::new(0., 1.35, 4.5),
            vertical_speed: 0.3,
            ..Default::default()
        };
        p.gait.airborne = true;
        assert!(!catch(&mut p, 0., -0.1, 1, &changes));
        p.jump_held = true;
        assert!(!catch(&mut p, 0., 0.1, 1, &changes));
        p.vertical_speed = -10.;
        assert!(!catch(&mut p, 0., -0.1, 1, &changes));
        p.vertical_speed = 0.3;
        for tick in 1..=20 {
            let before = p.pos;
            assert!(catch(&mut p, 0., -0.1, tick, &changes));
            assert!(p.pos.dist(before) <= 0.2 && p.pos.y - before.y <= 0.161);
            if p.perched {
                break;
            }
        }
        assert!(p.perched && !p.gait.airborne && p.train.is_none());
        assert!(roof::on_roof(20, 0, p.pos));
    }
}
