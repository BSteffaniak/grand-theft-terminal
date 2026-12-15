//! Cross-street relief when every ordinary post is cut. The fleet's compiled
//! pocket and turn are sampled by distance, then we follow the receiving lane.
use super::*;
use std::sync::LazyLock;

struct Approach {
    handle: i32,
    sign: f32,
    merge: f32,
    room: f32,
    path: Vec<Pos>,
    metres: Vec<f32>,
}

fn distances(path: &[Pos]) -> Vec<f32> {
    let mut metres = vec![0.];
    for w in path.windows(2) {
        metres.push(metres.last().unwrap() + w[0].dist(w[1]));
    }
    metres
}

static APPROACHES: LazyLock<Vec<Approach>> = LazyLock::new(|| {
    let movements: Vec<_> = traffic::service_turns().collect();
    let mut turns: Vec<_> = movements
        .iter()
        .map(|m| {
            let (id, first, last) = m.survey;
            let (at, sign) = (m.at, m.sign);
            let road = &roads(false)[id];
            let path = m.path.to_vec();
            let merge = road.metres[first] + at + sign * 10.;
            let limit = road.metres[if sign > 0. { last } else { first }];
            Approach {
                handle: -(2 * id as i32 + 1),
                metres: distances(&path),
                sign,
                merge,
                room: (limit - merge) * sign,
                path,
            }
        })
        .collect();

    // Preserve all one-turn post indices. Compile only one extra block,
    // independent of current cuts and occupancy, in fleet survey order.
    let mut pairs = Vec::new();
    for (last, dest) in turns.iter().zip(&movements) {
        for (first, source) in turns.iter().zip(&movements) {
            // Join only adjacent, directed arms in the fleet graph. The
            // first turn ends 10 m past its box; the next starts 32 m out.
            let Some((edge, distance)) = source.next else {
                continue;
            };
            if edge != dest.inbound {
                continue;
            }
            let gap = distance - 42.;
            if gap < 0. || gap + 32. > first.room || first.length() + gap + last.length() > 123. {
                continue;
            }
            let mut path = first.path.clone();
            for m in 1..gap.ceil() as usize {
                path.push(
                    first
                        .road()
                        .lane(first.merge + first.sign * m as f32, first.sign)
                        .pos,
                );
            }
            path.extend_from_slice(&last.path);
            pairs.push(Approach {
                handle: last.handle,
                metres: distances(&path),
                sign: last.sign,
                merge: last.merge,
                room: last.room,
                path,
            });
        }
    }
    turns.extend(pairs);
    turns
});

impl Approach {
    fn road(&self) -> &'static Road {
        &roads(false)[(-self.handle / 2) as usize]
    }

    fn length(&self) -> f32 {
        *self.metres.last().unwrap()
    }
}

// Nonnegative posts remain ordinary survey stations. -1 would serialize as
// zero (missing); -2 and below identify a committed movement in survey order.
fn approach(run: Run) -> Option<&'static Approach> {
    let index = (-2_i32).checked_sub(run.post)?;
    APPROACHES.get(index as usize)
}

pub(super) fn valid(run: Run) -> bool {
    (1..=246).contains(&run.travel)
        && approach(run).is_some_and(|a| {
            a.handle == run.handle
                && (0.0..=a.room).contains(&(run.travel as f32 * 0.5 - a.length()))
        })
}

pub(super) fn car(run: Run, step: i32) -> Option<Car> {
    let a = approach(run)?;
    let m = step as f32 * 0.5;
    if m >= a.length() {
        return Some(
            run.road()?
                .lane(a.merge + a.sign * (m - a.length()), a.sign),
        );
    }
    let i = a.metres.partition_point(|&d| d <= m);
    let (p, q) = (a.path[i - 1], a.path[i]);
    let t = (m - a.metres[i - 1]) / (a.metres[i] - a.metres[i - 1]);
    Some(Car {
        pos: ground(p.x + t * (q.x - p.x), p.z + t * (q.z - p.z)),
        yaw: (q.x - p.x).atan2(q.z - p.z),
        color: 0xf7f1da,
        ..Default::default()
    })
}

pub(super) fn route(g: &Game, handle: i32, site: f32, p: Pos, cuts: &[Pos]) -> Option<Run> {
    let mut candidates = Vec::new();
    for (i, a) in APPROACHES.iter().enumerate() {
        let distance = (site - a.merge) * a.sign;
        if a.handle != handle || !(7.0..=a.room).contains(&distance) {
            continue;
        }
        let run = Run {
            handle,
            post: -2 - i as i32,
            travel: ((a.length() + distance - 7.) * 2.).round() as i32,
        };
        if valid(run) && clear(a.path[0]) && !cuts.iter().any(|&cut| near(a.path[0], cut)) {
            candidates.push(run);
        }
    }
    candidates.sort_by_key(|r| r.travel);
    candidates
        .into_iter()
        .find(|&r| launchable(g, r, p) && accessible(r, p, cuts))
}
