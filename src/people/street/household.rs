//! School Row's two neighbours. The same roster owns both rooms and the walk;
//! the second walker follows through the one-person door, never a second spawn.
use super::*;
use std::f32::consts::{FRAC_PI_2, PI};

const MINUTE: u32 = 450;
const GAP: u32 = 26;
const HOME: f32 = 80.;
const TRAVEL: u32 = 1840; // 92 m, twenty ticks/metre
const LUNCH: u32 = 204;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Place {
    Home,
    Walk,
    Class,
    Meal,
    Games,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Resident {
    pub id: u32,
    pub at: Place,
    pub u: f32,
    pub d: f32,
    pub yaw: f32,
    pub moving: bool,
}

// School and home have identical front offsets. The front moves smoothly
// between the two parallel walking lines, but not through a building corner.
fn shelter(tick: u64) -> f32 {
    let sample = |t| f32::from(u8::from(env::rain_at(t, SCHOOL.x, SCHOOL.z)));
    let edge = tick / 90 * 90;
    let previous = sample(edge.saturating_sub(90));
    previous + (sample(edge) - previous) * (tick % 90) as f32 / 90.
}
fn resident(now: u32, weekend: bool, slot: u32, wet: f32) -> Resident {
    let (start, finish) = if weekend { (835, 1020) } else { (465, 900) };
    let start = start * MINUTE + slot * GAP;
    let finish = finish * MINUTE + slot * GAP;
    let side = if slot == 0 { -1. } else { 1. };
    let id = 317_000 + slot;
    let pose = |at, u, d, yaw, moving| Resident {
        id,
        at,
        u,
        d,
        yaw,
        moving,
    };
    let room = |at, u, remaining: u32, leaving| {
        let step = (remaining as f32 / 20.).min(1.45);
        pose(
            at,
            u + side * step,
            -1.3,
            if step >= 1.45 {
                PI
            } else if leaving {
                -side * FRAC_PI_2
            } else {
                side * FRAC_PI_2
            },
            step < 1.45,
        )
    };
    if now < start || now >= finish + TRAVEL {
        return room(
            Place::Home,
            HOME,
            if now < start {
                start - now
            } else {
                now - finish - TRAVEL
            },
            now < start,
        );
    }
    if now < start + TRAVEL || now >= finish {
        let back = now >= finish;
        let distance = (if back {
            TRAVEL - (now - finish)
        } else {
            now - start
        }) as f32
            / 20.;
        let turn = if back { PI } else { 0. };
        let lane = 4.7 - 1.1 * wet;
        let ramp = lane + 1.3;
        let (u, d, yaw) = if distance < 6. {
            (HOME, -1.3 + ramp * distance / 6., PI)
        } else if distance < 86. {
            (86. - distance, lane, -FRAC_PI_2)
        } else {
            (0., lane - ramp * (distance - 86.) / 6., 0.)
        };
        return pose(Place::Walk, u, d, yaw + turn, true);
    }
    let out = if weekend {
        842 * MINUTE + slot * GAP
    } else {
        720 * MINUTE + slot * GAP
    };
    let back = if weekend {
        1018 * MINUTE + slot * GAP
    } else {
        750 * MINUTE + slot * GAP
    };
    if now < out || now >= back {
        let (since, until) = if now < out {
            (now - start - TRAVEL, out - now)
        } else {
            (now - back, finish - now)
        };
        return room(Place::Class, 0., since.min(until), until < since);
    }
    let elapsed = now - out;
    let remaining = back - now;
    let step = elapsed.min(remaining).min(LUNCH) as f32 / 20.;
    let turn = if remaining < elapsed { PI } else { 0. };
    let (u, d, yaw) = if step < 4.3 {
        (0., step - 1.3, PI + turn)
    } else if step < 8.3 {
        (side * (step - 4.3), 3., side * FRAC_PI_2 + turn)
    } else {
        (
            side * 4.,
            3. + (step - 8.3) * (1. - 1.65 * wet),
            if wet > 0.6 { turn } else { PI + turn },
        )
    };
    let moving = elapsed.min(remaining) < LUNCH;
    pose(
        if weekend { Place::Games } else { Place::Meal },
        u,
        d,
        if moving { yaw } else { -side * FRAC_PI_2 },
        moving,
    )
}
pub(super) fn roster(tick: u64) -> [Resident; 2] {
    let now = env::minutes(tick) * MINUTE + (tick % 450) as u32;
    let weekend = places::day(tick) % 7 >= 5;
    let wet = shelter(tick);
    std::array::from_fn(|i| resident(now, weekend, i as u32, wet))
}

pub(super) fn draw(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    let pair = roster(g.tick);
    for u in [0., HOME] {
        if env::light(g.tick) < 0.44 && eye.dist(SCHOOL.point(u, 0.)) < 42. {
            for (slot, r) in pair.iter().enumerate() {
                let occupied = r.d < 0. && (r.u - u).abs() < 2.;
                SCHOOL.put(
                    out,
                    [u + if slot == 0 { -3. } else { 3. }, 2.28, 0.09],
                    [1.31, 0.65, 0.05],
                    if occupied { GOLD } else { STEEL },
                );
            }
        }
    }
    for r in pair {
        let p = SCHOOL.point(r.u, r.d);
        if eye.dist(p) > 55. || (eye.y - p.y).abs() > 12. {
            continue;
        }
        let door = SCHOOL.point(if r.u > HOME / 2. { HOME } else { 0. }, 0.);
        if !districts::approach(out, eye, door, p) {
            continue;
        }
        let phase = (g.tick % 30) as f32 * TAU / 30. + (r.id % 2) as f32 * PI;
        person(out, p, r.yaw, r.id, phase, r.moving, eye.dist(p) < 20.);
        if r.at == Place::Walk && r.d > 0. && env::rain_at(g.tick, p.x, p.z) {
            out.push(
                Block::part(
                    p,
                    Pos::new(0., 2.02, 0.),
                    Pos::new(1., 0.19, 1.),
                    BLUE,
                    r.yaw,
                    0.,
                    0.,
                )
                .shaped(crate::model::Shape::Dome),
            );
        } else if r.at == Place::Meal && r.d > 0. {
            out.push(Block::part(
                p,
                Pos::new(0.31, 0.86, 0.1),
                Pos::new(0.19, 0.21, 0.27),
                GOLD,
                r.yaw,
                0.,
                0.,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn doorway_conservation_and_weekend_release() {
        for weekend in [false, true] {
            for wet in [0., 1.] {
                for i in 0..2 {
                    let at = |t| resident(t, weekend, i, wet);
                    let (start, end) = if weekend { (835, 1020) } else { (465, 900) };
                    let mut doors = 0;
                    let events = if weekend {
                        [start, 842, 1018, end]
                    } else {
                        [start, 720, 750, end]
                    };
                    for m in events {
                        let t = m * MINUTE + i * GAP;
                        let duration = if m == start || m == end {
                            TRAVEL
                        } else {
                            LUNCH
                        };
                        for n in t - 40..=t + duration + 40 {
                            let (a, b) = (at(n), at(n + 1));
                            assert_eq!(a.id, b.id);
                            assert!((b.u - a.u).hypot(b.d - a.d) < 0.051, "{n} {a:?} {b:?}");
                            if (a.d < 0.) != (b.d < 0.) {
                                doors += 1;
                                assert!(a.u == 0. || a.u == HOME);
                            }
                        }
                    }
                    assert_eq!(doors, 6);
                    assert_eq!(
                        at(730 * MINUTE).at,
                        if weekend { Place::Home } else { Place::Meal }
                    );
                    assert_eq!(
                        at(910 * MINUTE).at,
                        if weekend { Place::Games } else { Place::Home }
                    );
                }
            }
        }
    }
    #[test]
    fn rain_reserves_two_places_under_cover() {
        for i in 0..2 {
            let dry = resident(733 * MINUTE, false, i, 0.);
            let wet = resident(733 * MINUTE, false, i, 1.);
            assert_eq!(dry.id, wet.id);
            assert!(dry.d > 4. && wet.d < 2. && wet.u.abs() > 2.);
            let trip = 465 * MINUTE + 400;
            assert!(resident(trip, false, i, 1.).d < resident(trip, false, i, 0.).d);
        }
    }
}
