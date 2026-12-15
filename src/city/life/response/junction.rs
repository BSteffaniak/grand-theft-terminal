//! Cross-street relief when every ordinary post is cut. The fleet's compiled
//! pocket and turn are sampled by distance, then we follow the receiving lane.
use super::*;
use std::sync::LazyLock;

struct Approach {
    handle: i32,
    sign: f32,
    merge: f32,
    room: f32,
    path: &'static [Pos],
    metres: Vec<f32>,
}

static APPROACHES: LazyLock<Vec<Approach>> = LazyLock::new(|| {
    traffic::service_turns()
        .map(|(id, first, last, at, sign, path)| {
            let road = &roads(false)[id];
            // Movement::build finishes its cubic ten metres past the box
            // centre. Drop the straight exit samples; use the survey there.
            let path = &path[..24];
            let merge = road.metres[first] + at + sign * 10.;
            let limit = road.metres[if sign > 0. { last } else { first }];
            let mut metres = vec![0.];
            for w in path.windows(2) {
                metres.push(metres.last().unwrap() + w[0].dist(w[1]));
            }
            Approach {
                handle: -(2 * id as i32 + 1),
                sign,
                merge,
                room: (limit - merge) * sign,
                path,
                metres,
            }
        })
        .collect()
});

impl Approach {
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

pub(super) fn route(handle: i32, site: f32, p: Pos, cuts: &[Pos]) -> Option<Run> {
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
    candidates.into_iter().find(|&r| accessible(r, p, cuts))
}
