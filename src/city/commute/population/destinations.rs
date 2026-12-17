//! Continue the existing pair through both sessions. Most rows exchange
//! learners and workers with the next station on foot; the inner terraces
//! have their own nearer classrooms and counters. No reservation or spawn.
use super::*;
use crate::world;

pub(super) fn household(row: i32, pair: Pair) -> bool {
    matches!((row, pair), (1, Students) | (-1, Staff))
}

fn door(row: i32, pair: Pair) -> f32 {
    match (row, pair) {
        (0, Students) => 184., // Garden terrace
        (0, Staff) => -296.,   // Customs
        (1, Staff) => 424.,    // Fork Hotel
        (-2, Staff) => -536.,  // Grain exchange
        // The eastern three stations form a loop instead of sending
        // two cohorts to the same desks. No route crosses the Ridge cut.
        (9, _) => 10. * 480. + 24.,
        (10, _) => 8. * 480. + 24.,
        _ => (if row % 2 == 0 { row + 1 } else { row - 1 }) as f32 * 480. + 24.,
    }
}

fn pose(row: i32, pair: Pair, side: f32, elapsed: u32, left: u32) -> Walker {
    let start = row as f32 * 480. + 10. + 2. * side;
    let end = door(row, pair) + side.signum() * 0.4;
    // The walking strip lies between track and furnishing strip. The
    // front room has a clear central aisle; keep well back of the leaf.
    let lane = 6.9 + (end - start).signum() * side;
    let stop = if pair == Students { 23.8 } else { 22. };
    let path = [(start, 10. - side), (start, lane), (end, lane), (end, stop)];
    if let Some(mut w) = trip(&path, elapsed.min(left) as f32 / STEP as f32) {
        if left < elapsed {
            w.yaw += PI;
        }
        return w;
    }
    Walker {
        x: end,
        z: stop,
        yaw: side.signum() * PI / 2.,
        walking: false,
    }
}

pub(super) fn blocks(tick: u64, eye: Pos, out: &mut Vec<Block>) {
    if (eye.z - 15.).abs() > 99.
        || eye.y.abs() >= 12.
        || !(465..1024).contains(&env::minutes(tick))
        || places::day(tick) % 7 >= 5
    {
        return;
    }
    // Neighbouring origins and the two-interval return from the eastern
    // terminus. Reject off-screen rooms before expanding either walker.
    let center = (eye.x / 480.).round() as i32;
    if !(-10..=10).contains(&center) {
        return;
    }
    let last = if center == 8 {
        10
    } else {
        (center + 1).min(10)
    };
    for row in (center - 1).max(-10)..=last {
        for group in wave(tick, row.rem_euclid(3)) {
            let Some((elapsed, left)) = group.session else {
                continue;
            };
            if household(row, group.pair) {
                continue;
            }
            let x = door(row, group.pair);
            let start = row as f32 * 480. + 10.;
            if eye.x < start.min(x) - 92. || eye.x > start.max(x) + 92. {
                continue;
            }
            let settled = elapsed.min(left) > ((start - x).abs() as u32 + 26) * STEP;
            if settled && ((eye.x - x).abs() > 12. || eye.z < 18. || eye.y.abs() > 2.) {
                continue;
            }
            for (id, side) in group.ids(row).into_iter().zip([-0.55, 0.55]) {
                let w = pose(row, group.pair, side, elapsed, left);
                let p = Pos::new(w.x, 0., w.z); // level rail apron
                let d = eye.dist(p);
                if d > 90. {
                    continue;
                }
                if !w.walking {
                    if eye.z < 18.
                        || eye.z >= 36.
                        || (eye.x - x).abs() > 12.
                        || eye.y.abs() > 2.
                        || !world::inside(eye)
                    {
                        continue;
                    }
                } else if p.z > 15.5
                    && !crate::districts::approach(out, eye, Pos::new(x, 0., 18.), p)
                {
                    continue;
                }
                super::super::super::draw_person(out, p, w, id, tick, p.z < 18., d < 38.);
                if !w.walking {
                    // Open exercise book or dispatch clipboard, with a page
                    // rocking as the reader checks the next line.
                    let tilt = (tick % 180) as f32 * PI / 90. + side;
                    let color = if group.pair == Students {
                        0x428bb3
                    } else {
                        0xb67849
                    };
                    for (y, width, paint) in [(1.01, 0.4, color), (1.035, 0.35, 0xf6edcf)] {
                        out.push(Block::part(
                            p,
                            Pos::new(0., y, 0.35),
                            Pos::new(width, 0.025, 0.26),
                            paint,
                            w.yaw,
                            0.18 + tilt.sin() * 0.09,
                            0.,
                        ));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Shape;
    use std::collections::BTreeSet;

    fn at(row: i32, minute: u64) -> u64 {
        (minute - 350 + 2 * row.rem_euclid(3) as u64) * 450
    }

    #[test]
    fn every_session_has_one_owner_and_returns_to_the_exact_corner() {
        let mut ids = BTreeSet::new();
        let mut rooms = BTreeSet::new();
        for row in -10..=10 {
            for (pair, start, lunch, end) in [(Students, 465, 690, 900), (Staff, 510, 720, 1020)] {
                if household(row, pair) {
                    continue;
                }
                let x = door(row, pair);
                assert!(rooms.insert((pair as u32, x as i32)));
                let index = pair as usize;
                let group = |tick| wave(tick, row.rem_euclid(3))[index];
                let members = group(at(row, start)).ids(row);
                for id in members {
                    assert!(ids.insert(id));
                }
                for (begin, finish) in [
                    (at(row, start) + u64::from(CORNER), at(row, lunch)),
                    (at(row, lunch + 25), at(row, end)),
                ] {
                    let duration = (finish - begin) as u32;
                    for (local, onward) in [(begin - 1, begin), (finish, finish - 1)] {
                        let home = promote(local, row, 0)[index].unwrap();
                        assert_eq!(home.ids, members);
                        assert!(group(local).session.is_none());
                        let (elapsed, left) = group(onward).session.unwrap();
                        assert_eq!(elapsed + left, duration);
                        assert!(group(onward).street.is_none());
                        for ((_, p), side) in home.poses.into_iter().zip([-0.55, 0.55]) {
                            let w = pose(row, pair, side, elapsed, left);
                            assert!(p.dist(ground(w.x, w.z)) < 0.047);
                        }
                    }
                    let mut out = vec![];
                    blocks(begin + u64::from(duration / 2), ground(x, 26.), &mut out);
                    let color = if pair == Students { 0x428bb3 } else { 0xb67849 };
                    assert_eq!(
                        out.iter()
                            .filter(|b| b.color == color && b.size.x == 0.4)
                            .count(),
                        2
                    );
                    assert!(
                        group(begin + 5 * crate::city::commute::DAY)
                            .session
                            .is_none()
                    );
                }
            }
        }
        assert_eq!(ids.len(), 80);
    }

    #[test]
    fn destination_walk_reverses_through_real_doors_and_culls_per_camera() {
        for (row, pair, minute) in [
            (0, Staff, 510),
            (1, Staff, 510),
            (10, Students, 465),
            (-2, Staff, 510),
        ] {
            let x = door(row, pair);
            let start = at(row, minute) + u64::from(CORNER);
            for side in [-0.55, 0.55] {
                let mut last: Option<Pos> = None;
                let mut crossed = false;
                for dt in 0..24_000 {
                    let w = pose(row, pair, side, dt, 50_000);
                    let p = ground(w.x, w.z);
                    let back = pose(row, pair, side, 50_000, dt);
                    assert_eq!((w.x, w.z), (back.x, back.z));
                    if let Some(q) = last {
                        assert!(p.dist(q) < 0.047);
                        if p.z >= 17. {
                            let reached =
                                world::walk(q, p.x - q.x, p.z - q.z, start + u64::from(dt));
                            assert!(reached.dist(p) < 0.002, "{row}: {q:?} -> {p:?}");
                            if q.z < 18. && p.z >= 18. {
                                crossed = true;
                            }
                        }
                    }
                    last = Some(p);
                    if !w.walking {
                        assert!(world::inside(p));
                        break;
                    }
                }
                assert!(crossed);
            }
            let tick = start + 24_000;
            for (z, visible) in [(26., true), (13., false), (26., true)] {
                let mut out = vec![];
                blocks(tick, ground(x, z), &mut out);
                let stop = if pair == Students { 23.8 } else { 22. };
                assert_eq!(
                    out.iter()
                        .filter(|b| b.shape == Shape::Trousers && b.pos.dist(ground(x, stop)) < 0.6)
                        .count(),
                    if visible { 2 } else { 0 }
                );
            }
        }
    }
}
