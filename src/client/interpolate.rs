//! Terminal-only resampling. The two endpoints are completed publications, never
//! predictions. Only the disposable paint copy may contain fractional poses.
use super::{CameraMode, Delivery, Floor, Game, Panel, Pos, STEP, Snapshot, mailbox};
use std::{
    f32::consts::{PI, TAU},
    time::Instant,
};

// Number of display slots per simulation interval. None keeps the original
// blocking, zero-copy mailbox path (including for malformed settings).
pub(super) fn rate(value: Option<&str>) -> Option<u32> {
    match value {
        Some("60") => Some(2),
        Some("120") => Some(4),
        _ => None,
    }
}

pub(super) fn source(
    rx: mailbox::Receiver<Delivery>,
    slots: Option<u32>,
) -> impl FnMut(Option<Delivery>) -> Option<Delivery> {
    source_with_clock(rx, slots, Instant::now)
}

fn source_with_clock(
    mut rx: mailbox::Receiver<Delivery>,
    slots: Option<u32>,
    now: impl Fn() -> Instant,
) -> impl FnMut(Option<Delivery>) -> Option<Delivery> {
    let mut deadline = now();
    let mut prior: Option<Delivery> = None;
    let mut target: Option<Delivery> = None;
    let mut phase = 0;
    move |mut finished: Option<Delivery>| {
        let Some(count) = slots else {
            return rx.next(finished);
        };
        let period = STEP / count;
        // Once the endpoint was shown, sleep until the next real publication.
        // A newer publication always supersedes unfinished intermediate work.
        let incoming = rx.slot(deadline, target.is_none())?;
        let now = now();
        // Keep the clock anchored through small timer errors. Rebase on
        // starvation or a slow write rather than bunching draws together.
        deadline = if now.saturating_duration_since(deadline) >= period / 2 {
            now + period
        } else {
            deadline + period
        };
        if let Some(new) = incoming {
            // If output never finishes a pair before the next publication,
            // prefer a fresh endpoint over starving camera/replay history.
            let interrupted = target.is_some();
            let old = target.take().or_else(|| finished.take());
            phase = 0;
            rx.recycle(prior.take());
            let Some(old) = old else { return Some(new) };
            if interrupted || !continuous(&old, &new) {
                rx.recycle(Some(old));
                return Some(new);
            }
            prior = Some(old);
            target = Some(new);
            // Never reuse the paint copy (in particular its discrete world
            // state) across publications, even after a superseded target.
            finished = None;
        }
        let new = target.as_ref()?;
        phase = advance(phase, count, now, new.ready?);
        if phase == count {
            rx.recycle(prior.take());
            return target.take();
        }
        // Clone the full changes map at most once per publication. Reset
        // just the fields blend writes before resampling the same pair.
        let mut out = if let Some(mut scratch) = finished {
            scratch
                .frame
                .game
                .players
                .clone_from(&new.frame.game.players);
            scratch.frame.game.cars.clone_from(&new.frame.game.cars);
            scratch.frame.views.clone_from(&new.frame.views);
            scratch
        } else {
            new.clone()
        };
        out.lag_quarters = ((count - phase) * 4 / count) as u8;
        blend(
            &mut out.frame,
            &prior.as_ref()?.frame,
            &new.frame.game,
            phase as f32 / count as f32,
        );
        Some(out)
    }
}

// Show 1/2, 1 or 1/4, 1/2, 3/4, 1. Skip stale phases in O(1), even after
// suspension; never enqueue catch-up draws or extrapolate past the endpoint.
fn advance(phase: u32, count: u32, now: Instant, ready: Instant) -> u32 {
    let age = now.saturating_duration_since(ready).min(STEP);
    let passed = age.as_nanos() / (STEP / count).as_nanos();
    (phase.max(passed as u32) + 1).min(count)
}

fn continuous(a: &Delivery, b: &Delivery) -> bool {
    let (x, y) = (&a.frame, &b.frame);
    a.tick.checked_add(1) == Some(b.tick)
        && x.game.tick.checked_add(1) == Some(y.game.tick)
        && a.ready
            .zip(b.ready)
            .is_some_and(|(a, b)| b >= a && b - a <= STEP * 2)
        && x.size == y.size
        && x.focused
        && y.focused
        && x.game.players.len() == y.game.players.len()
        && x.game.cars.len() == y.game.cars.len()
        && x.game
            .players
            .iter()
            .zip(&y.game.players)
            .all(|(a, b)| a.car == b.car && a.train == b.train)
        && x.views.len() == y.views.len()
        && x.views.iter().zip(&y.views).all(|(x, y)| {
            x.panel == y.panel
                && x.camera == y.camera
                && x.driving == y.driving
                && x.calm == y.calm
                && x.glyph == y.glyph
                && x.contrast == y.contrast
        })
        // Both seats see one game. Never feed a panel, calm map, still or
        // replay even a single fractional pose from the other viewport.
        && !y.views.is_empty()
        && y.views.iter().all(|v| {
            v.panel == Panel::Street
                && !v.calm
                && !matches!(v.camera, CameraMode::Replay | CameraMode::Photo)
        })
}

// These supports are positioned by discrete service state at game.tick. Don't
// drag their occupants backwards relative to them (including boarding/exits).
fn supported(g: &Game, i: usize) -> bool {
    let c = &g.changes;
    c.contains_key(&format!("service/ferry/{i}"))
        || c.contains_key(&format!("service/street/rider/{i}"))
        || c.contains_key(&format!("places:{i}:jade"))
        || c.contains_key(&format!("service/rec/{i}"))
        || c.contains_key(&format!("flight:{i}:mode"))
        || c.get("service/bus/relief/driver") == Some(&(i as i32 + 1))
        || c.get("service/copperhead/driver") == Some(&(i as i32))
        || c.get("service/lookout/rider") == Some(&(i as i32 + 1))
}

fn blend(out: &mut Snapshot, previous: &Snapshot, endpoint: &Game, t: f32) {
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    let angle = |a: f32, b: f32| a + ((b - a + PI).rem_euclid(TAU) - PI) * t;
    let position = |a: Pos, b: Pos| Pos::new(lerp(a.x, b.x), lerp(a.y, b.y), lerp(a.z, b.z));
    let (old, game) = (&previous.game, &mut out.game);
    // Ownership changes already cut the whole pair. A driver and car must
    // also snap together on a teleport or a change of vehicle identity.
    let mut cut = vec![false; game.cars.len()];
    for (a, b) in old.players.iter().zip(&game.players) {
        if (a.pos.dist(b.pos) > 5. || (a.pos.y - b.pos.y).abs() > 2.)
            && let Some(id) = b.car
            && let Some(flag) = cut.get_mut(id)
        {
            *flag = true;
        }
    }
    for (id, ((a, b), cut)) in old
        .cars
        .iter()
        .zip(&mut game.cars)
        .zip(&mut cut)
        .enumerate()
    {
        *cut |= a.color != b.color
            || a.traffic != b.traffic
            || a.pos.dist(b.pos) > 5.
            || (a.pos.y - b.pos.y).abs() > 2.;
        if *cut {
            continue;
        }
        b.pos = position(a.pos, b.pos);
        b.yaw = angle(a.yaw, b.yaw);
        b.spin = angle(a.spin, b.spin);
        // Four independently wrapping byte offsets relative to mean spin.
        // Read both endpoints, not the previous paint's scratch offsets.
        let key = format!("service/wheels/{id}");
        let from = old.changes.get(&key);
        let to = endpoint.changes.get(&key);
        if from != to {
            let mut bytes = from.copied().unwrap_or_default().to_le_bytes();
            for (byte, end) in bytes
                .iter_mut()
                .zip(to.copied().unwrap_or_default().to_le_bytes())
            {
                let delta = end.wrapping_sub(*byte) as i8;
                *byte = byte.wrapping_add_signed((delta as f32 * t).round() as i8);
            }
            game.changes.insert(key, i32::from_le_bytes(bytes));
        }
        b.pitch = lerp(a.pitch, b.pitch);
        b.roll = lerp(a.roll, b.roll);
        b.steer = lerp(a.steer, b.steer);
        for (x, y) in a.suspension.iter().zip(&mut b.suspension) {
            *y = lerp(*x, *y);
        }
    }
    for (i, a) in old.players.iter().enumerate() {
        let b = &game.players[i];
        if a.train.is_some() {
            continue;
        }
        if let Some(id) = b.car {
            if cut.get(id) == Some(&false) {
                game.players[i].pos = game.cars[id].pos;
                game.players[i].yaw = game.cars[id].yaw;
            }
            continue;
        }
        if a.pos == b.pos && a.yaw == b.yaw && a.stride == b.stride {
            continue;
        }
        if a.perched
            || b.perched
            || a.gait.airborne
            || b.gait.airborne
            || a.pos.dist(b.pos) > 1.
            || (a.pos.y - b.pos.y).abs() > 0.25
            || (a.pos.y != b.pos.y && !a.moving && !b.moving)
            || supported(old, i)
            || supported(game, i)
            || Floor::at(a.pos).map(|f| f.center) != Floor::at(b.pos).map(|f| f.center)
        {
            continue;
        }
        let b = &mut game.players[i];
        b.pos = position(a.pos, b.pos);
        b.yaw = angle(a.yaw, b.yaw);
        let delta = b.stride.wrapping_sub(a.stride) as i16;
        b.stride = a
            .stride
            .wrapping_add_signed((delta as f32 * t).round() as i16);
    }
    for (a, b) in previous.views.iter().zip(&mut out.views) {
        b.subframe = true;
        if b.panel == Panel::Street && !b.calm && !b.cinematic() {
            b.look.yaw = angle(a.look.yaw, b.look.yaw);
            b.look.pitch = lerp(a.look.pitch, b.look.pitch);
            b.look.zoom = lerp(a.look.zoom, b.look.zoom);
        }
    }
}

#[cfg(test)]
mod tests;
