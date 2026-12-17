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
fn shelter_at(tick: u64, x: f32, z: f32) -> f32 {
    let sample = |t| f32::from(u8::from(env::rain_at(t, x, z)));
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
    let wet = shelter_at(tick, SCHOOL.x, SCHOOL.z);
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
        let task = match r.at {
            Place::Class => Task::Study,
            Place::Meal if r.d > 0. => Task::Lunch,
            _ => Task::Free,
        };
        draw_body(
            out,
            p,
            r.yaw,
            r.id,
            phase,
            street_motion(g.tick, r.moving, task, 30. / 20.),
            eye.dist(p) < 20.,
        );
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
        }
    }
}

// Complement city::commute::population's half-open street windows. The
// local roster still owns the lobby exit, court lunch and return to home.
// Only rows with a surveyed onward frontage get a continuation. No extra
// save keys, camera timers or second population of students/workers.
const STEP: u32 = 22;
const CORNER: u32 = 24 * STEP;

#[derive(Clone, Copy)]
struct Transfer {
    row: i32,
    staff: bool,
    destination: f32,
}

const TRANSFERS: [Transfer; 2] = [
    Transfer {
        row: 1,
        staff: false,
        destination: SCHOOL.x,
    }, // Market arcade → School Row
    Transfer {
        row: -1,
        staff: true,
        destination: -376.,
    }, // Brine Hall → Canal cold store
];

impl Transfer {
    fn times(self) -> [u32; 4] {
        let shift = if self.staff {
            [510, 720, 745, 1020]
        } else {
            [465, 690, 715, 900]
        };
        shift.map(|m| (m + self.row.rem_euclid(3) as u32 * 2) * MINUTE)
    }

    fn pose(self, now: u32, slot: u32, wet: f32) -> Option<(u32, Pos, f32, bool)> {
        let [leave, lunch, resume, finish] = self.times();
        let base = self.row as f32 * 480.;
        let id = 321_000 + (self.row + 10) as u32 * 6 + u32::from(self.staff) * 2 + slot;
        let side = if slot == 0 { -0.55 } else { 0.55 };
        // The corner pose is exactly 24 metres along the bent home path.
        // Its two offsets enter twice in X, once in Z. Keep both members
        // on their own walking lines through the bend and the open leaf.
        let (elapsed, left) = if (leave + CORNER..lunch).contains(&now) {
            (now - leave - CORNER, lunch - now)
        } else if (resume..finish).contains(&now) {
            (now - resume, finish - now)
        } else {
            return None;
        };
        let back = left < elapsed;
        let mut distance = elapsed.min(left) as f32 / STEP as f32;
        let x = base + 10. + 2. * side;
        let lane = 13. + side + wet * 0.9;
        let door = self.destination + side;
        let points = [(x, 10. - side), (x, lane), (door, lane), (door, 19.3)];
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let (dx, dz) = (b.0 - a.0, b.1 - a.1);
            let length = dx.hypot(dz);
            if distance < length {
                let t = distance / length;
                let (x, z) = (a.0 + dx * t, a.1 + dz * t);
                let p = Pos::new(x, world::height(x, z), z);
                return Some((id, p, dx.atan2(dz) + if back { PI } else { 0. }, true));
            }
            distance -= length;
        }
        Some((id, Pos::new(door, 0., 19.3), PI, false))
    }
}

pub(super) fn transfers(tick: u64, eye: Pos, out: &mut Vec<Block>) {
    if (eye.z - 15.).abs() > 65. || places::day(tick) % 7 >= 5 {
        return;
    }
    for leg in TRANSFERS {
        if (eye.x - (leg.destination - 47.)).abs() > 112. {
            continue;
        }
        let now = env::minutes(tick) * MINUTE + (tick % 450) as u32;
        let [leave, lunch, resume, finish] = leg.times();
        if !(leave + CORNER..lunch).contains(&now) && !(resume..finish).contains(&now) {
            continue;
        }
        let remaining = if (leave + CORNER..lunch).contains(&now) {
            (now - leave - CORNER).min(lunch - now)
        } else {
            (now - resume).min(finish - now)
        };
        if remaining > 110 * STEP && (eye.z < 18. || (eye.x - leg.destination).abs() > 16.) {
            continue;
        }
        let door = Pos::new(leg.destination, 0., 18.); // level historic rail apron
        let wet = shelter_at(tick, door.x, door.z);
        for slot in 0..2 {
            let Some((id, p, yaw, moving)) = leg.pose(now, slot, wet) else {
                continue;
            };
            // Once parked in the room, do not open a closed door for a
            // viewer on the apron. The moving handoff still owns the leaf.
            if !moving && (eye.z < door.z || eye.dist(door) > 16. || !world::inside(eye)) {
                continue;
            }
            let d = eye.dist(p);
            if d > 60.
                || (eye.y - p.y).abs() > 12.
                || (moving && !districts::approach(out, eye, door, p))
            {
                continue;
            }
            let phase = (tick % 30) as f32 * TAU / 30. + (id % 31) as f32;
            let task = if leg.staff { Task::Cold } else { Task::Study };
            draw_body(
                out,
                p,
                yaw,
                id,
                phase,
                street_motion(tick, moving, task, 30. / STEP as f32),
                d < 22.,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn station_pairs_cross_real_doors_between_corner_handoffs() {
        for leg in TRANSFERS {
            let [start, lunch, resume, finish] = leg.times();
            for wet in [0., 1.] {
                for slot in 0..2 {
                    let at = |t| leg.pose(t, slot, wet);
                    let mut doors = [0, 0];
                    for (begin, end) in [(start + CORNER, lunch), (resume, finish)] {
                        assert!(at(begin - 1).is_none() && at(end).is_none());
                        let (id, corner, _, _) = at(begin).unwrap();
                        assert!(!world::inside(corner));
                        let room = at(begin + 2600).unwrap().1;
                        assert!(world::inside(room));
                        for range in [begin..begin + 2600, end - 2600..end - 1] {
                            let mut p = at(range.start).unwrap().1;
                            for t in range {
                                let (same, q, _, _) = at(t + 1).unwrap();
                                assert_eq!(same, id);
                                assert!(p.dist(q) < 0.047);
                                let tick = u64::from(t - 350 * MINUTE);
                                let next = world::walk(p, q.x - p.x, q.z - p.z, tick);
                                assert!(
                                    next.dist(q) < 0.002 && (next.y - q.y).abs() < 0.002,
                                    "{id} at {t}: {p:?} -> {q:?} reached {next:?}"
                                );
                                if (p.z < 18.) != (q.z < 18.) {
                                    assert!((q.x - leg.destination).abs() < 0.6);
                                    doors[usize::from(q.z < 18.)] += 1;
                                }
                                p = next;
                            }
                        }
                        assert!(at(end - 1).unwrap().1.dist(corner) < 0.047);
                    }
                    assert_eq!(doors, [2, 2]);
                }
            }
        }
    }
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
    fn corner_owner_switches_once_across_views_and_real_home_leaf() {
        use crate::model::{Player, Shape};
        for leg in TRANSFERS {
            let home = leg.row as f32 * 480. + 24.;
            let mut g = Game {
                players: vec![Player {
                    pos: Pos::new(home, 0., 15.),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let [start, lunch, resume, finish] = leg.times();
            let tick = |now: u32| u64::from(now - 350 * MINUTE);
            for (time, returning) in [(start, false), (finish, true)] {
                for side in [-0.55, 0.55] {
                    let mut p = Pos::new(home + side, 0., if returning { 16. } else { 20. });
                    assert_eq!(world::inside(p), !returning);
                    for dt in 0..4 * STEP {
                        let dz = (if returning { 1. } else { -1. }) / STEP as f32;
                        p = world::walk(p, 0., dz, tick(time + dt));
                    }
                    assert_eq!(world::inside(p), returning);
                }
            }
            for boundary in [start + CORNER, lunch, resume, finish] {
                for now in [boundary - 1, boundary] {
                    g.tick = tick(now);
                    let eye = g.players[0].pos;
                    let sample = |eye| {
                        let mut out = Vec::new();
                        transfers(g.tick, eye, &mut out);
                        out
                    };
                    let near = sample(eye);
                    assert!(sample(Pos::default()).is_empty());
                    let mut out = sample(eye);
                    assert_eq!(near.len(), out.len());
                    crate::city::blocks(&g, 0, &mut out);
                    let faces = out
                        .iter()
                        .filter(|b| {
                            b.shape == Shape::Face
                                && b.pos.dist(Pos::new(home - 14., 0., 10.)) < 1.6
                        })
                        .count();
                    assert_eq!(faces, 2, "row {} tick {now}", leg.row);
                }
            }
            g.tick = tick(start + CORNER) + 5 * 1440 * 450;
            let mut out = Vec::new();
            transfers(g.tick, g.players[0].pos, &mut out);
            assert!(out.is_empty());
        }
    }

    #[test]
    fn storm_diversion_preserves_pair_while_gutters_dry() {
        use world::urban::{Use, ground};
        let mut gutters = 0;
        for (name, road) in world::road_routes() {
            let mut sampled = false;
            for edge in road.windows(2) {
                let (a, b) = (edge[0], edge[1]);
                let d = a.dist(b);
                if d < 0.01 {
                    continue;
                }
                let x = (a.x + b.x) * 0.5 + 5.8 * (b.z - a.z) / d;
                let z = (a.z + b.z) * 0.5 - 5.8 * (b.x - a.x) / d;
                if !world::downtown(x, z) || ground(x, z).usage != Use::Gutter {
                    continue;
                }
                let end = (24_300 + 4780 + (x * 2. + z * 0.7).round() as i64) as u64;
                assert!(env::rain_at(end, x, z));
                assert!(!env::rain_at(end + 1, x, z));
                let wet = [0, 900, 1800, 3600].map(|dt| env::wet(end + dt, x, z));
                assert_eq!(wet, [1., 0.75, 0.5, 0.], "{name} at {x},{z}");
                sampled = true;
                break;
            }
            gutters += usize::from(sampled);
        }
        assert!(gutters > 1);
        for leg in TRANSFERS {
            let now = leg.times()[0] + CORNER + 500;
            for slot in 0..2 {
                let dry = leg.pose(now, slot, 0.).unwrap();
                let wet = leg.pose(now, slot, 1.).unwrap();
                assert_eq!(dry.0, wet.0);
                assert!(wet.1.z > dry.1.z + 0.8);
                assert!(!world::solid(wet.1));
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
