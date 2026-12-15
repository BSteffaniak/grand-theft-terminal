//! Client edges from the host's ramp clock, tickets and surveyed footways.
use super::*;
use crate::{transit::planner::Ride, world};
use std::sync::OnceLock;

const STOPS: [Stop; 4] = [Steps, Works, Mouth, Relief];

pub(crate) fn stops() -> Vec<(&'static str, Pos)> {
    STOPS.map(|s| (s.name(), s.gate())).to_vec()
}

pub(crate) fn rides(g: &Game, seat: usize, from: Option<usize>, ready: u64) -> Vec<Ride> {
    if seat >= g.players.len() || g.tick == u64::MAX {
        return vec![];
    }
    let ready = ready.max(g.tick + 1);
    let rider = ticket(g, seat).map(|n| n / SEATS);
    let mut boarded = [None; COLORS.len()];
    let mut reason = "Wait";
    let start = match from {
        Some(i) => {
            let Some(&stop) = STOPS.get(i) else {
                return vec![];
            };
            if ready % LEG >= DWELL {
                reason = "Missed";
            } else if stop == Steps && alongside(stop, ready).is_none() {
                reason = "Closed";
            }
            Some(stop)
        }
        None => {
            let Some(id) = rider else { return vec![] };
            boarded[id] = Some((ready, "Aboard"));
            None
        }
    };

    // Maintenance guarantees West Pier once per 24 slots per launch.
    // Allow a whole flood window on either side of boarding for Steps.
    // Scan in arrival order: a later launch can reach the spare pier first.
    let mut edges = Vec::new();
    for slot in ready / LEG..=ready / LEG + 2 * (24 + TIDE / LEG / 4) {
        let Some(t) = slot.checked_mul(LEG) else {
            break;
        };
        let at = t.max(ready);
        if at % LEG >= DWELL {
            continue;
        }
        for (id, entry) in boarded.iter().enumerate() {
            let Some((board, why)) = *entry else { continue };
            let stop = call(id, slot);
            let end = STOPS.iter().position(|&s| s == stop).unwrap();
            if Some(end) == from || edges.iter().any(|r: &Ride| r.end == end) {
                continue;
            }
            let cue = if at == ready {
                "E exit".into()
            } else if start.is_none() {
                format!("Aboard · next {}", call(id, ready / LEG + 1).name())
            } else if board == ready {
                "E board".into()
            } else {
                format!("{why} {}s · E board", (board - ready).div_ceil(30))
            };
            edges.push(Ride {
                end,
                board,
                arrive: at,
                line: format!("Ferry {}", id + 1),
                cue,
            });
        }
        if edges.len() + usize::from(start.is_some()) == STOPS.len() {
            break;
        }
        // E cannot also alight on the boarding tick. Keep other players'
        // tickets indefinitely; only this seat releases its own on transfer.
        if let Some(id) = start.and_then(|s| alongside(s, at))
            && boarded[id].is_none()
        {
            if rider == Some(id) || vacant(g, id).is_some() {
                boarded[id] = Some((at, reason));
            } else {
                reason = "Full";
            }
        }
    }
    edges
}

// All these routes are level at quay datum, including the timber decks
// above negative terrain. Reject sliding, recovery, steps and wading.
fn clear(a: Pos, b: Pos) -> bool {
    [(a, b), (b, a)].into_iter().all(|(p, q)| {
        let feet = world::walk(p, q.x - p.x, q.z - p.z, 0);
        feet.dist(q) < 0.002 && feet.y == 0.
    })
}

fn survey(turns: &[Pos]) -> Option<Vec<Pos>> {
    let mut path = vec![turns[0]];
    for pair in turns.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let n = (a.dist(b) * 2.).ceil() as usize;
        for i in 1..=n {
            let u = i as f32 / n as f32;
            let q = Pos::new(a.x + (b.x - a.x) * u, 0., a.z + (b.z - a.z) * u);
            if !clear(*path.last()?, q) {
                return None;
            }
            path.push(q);
        }
    }
    Some(path)
}

/// Static geometry only; the atlas applies live closures. Paths include both ends.
pub(crate) fn walk(a: Pos, b: Pos) -> Option<Vec<Pos>> {
    if a == b || a.y != 0. || b.y != 0. || a.x.min(b.x) < 4650. {
        return None;
    }
    let p = |x, z| Pos::new(x, 0., z);
    let [steps, quay, mouth, west] = STOPS.map(Stop::gate);
    let bay = crate::buses::quay_bay();
    // The estuary widens: keep inland under Harbor crossing. Round the
    // freight fill at x=4824 and the buffer stops for the far platform.
    let links: [&[Pos]; 6] = [
        &[steps, p(steps.x, PROMENADE_Z), p(west.x, PROMENADE_Z), west],
        &[steps, p(steps.x, 292.), p(mouth.x, 292.), mouth],
        &[west, p(west.x, 292.), p(mouth.x, 292.), mouth],
        &[quay, p(bay.x, quay.z), bay],
        &[
            quay,
            p(quay.x, 120.),
            p(4824., 120.),
            p(4824., 60.),
            p(4800., 60.),
            p(4800., 6.),
        ],
        &[
            quay,
            p(quay.x, 120.),
            p(4824., 120.),
            p(4824., 60.),
            p(4800., 60.),
            p(4800., 6.),
            p(4815., 6.),
            p(4815., -6.),
            p(4800., -6.),
        ],
    ];
    static PATHS: [OnceLock<Option<Vec<Pos>>>; 6] = [const { OnceLock::new() }; 6];
    for (turns, cache) in links.into_iter().zip(&PATHS) {
        let (first, last) = (turns[0], *turns.last()?);
        if (a, b) == (first, last) || (b, a) == (first, last) {
            let mut path = cache.get_or_init(|| survey(turns)).clone()?;
            if a == last {
                path.reverse();
            }
            return Some(path);
        }
    }
    None
}
