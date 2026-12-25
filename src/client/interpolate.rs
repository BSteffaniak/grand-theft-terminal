//! Terminal-only resampling. The two endpoints are completed publications, never
//! predictions. The presenter exclusively owns the delivery during a preview.
use super::{CameraMode, Delivery, Floor, Game, Panel, Pos, STEP, Snapshot, mailbox, perf};
use crate::model::{Car, Look};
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
    tracing: bool,
) -> impl FnMut(Option<Delivery>) -> Option<Delivery> {
    source_with_clock(rx, slots, tracing, Instant::now)
}

fn source_with_clock(
    mut rx: mailbox::Receiver<Delivery>,
    slots: Option<u32>,
    tracing: bool,
    now: impl Fn() -> Instant,
) -> impl FnMut(Option<Delivery>) -> Option<Delivery> {
    let mut deadline = now();
    let mut prior: Option<Delivery> = None;
    let mut scratch = Preview::default();
    let mut phase = 0;
    let mut rolled_over = false;
    move |mut finished: Option<Delivery>| {
        let Some(count) = slots else {
            return rx.next(finished);
        };
        let period = STEP / count;
        // Once the endpoint was shown, sleep until the next real publication.
        // A newer publication always supersedes unfinished intermediate work.
        let mut incoming = rx.slot(deadline, prior.is_none())?;
        let now = now();
        // Keep the clock anchored through small timer errors. Rebase on
        // starvation or a slow write rather than bunching draws together.
        let rebased = now.saturating_duration_since(deadline) >= period / 2;
        if tracing && let Some(selected) = incoming.as_mut().or(finished.as_mut()) {
            // Stamp the selected delivery before any early return (including
            // cuts), replacing the previous stamp on a repeated preview.
            selected.slot = Some(perf::Slot {
                deadline,
                wake: now,
                rebased,
            });
        }
        deadline = if rebased {
            now + period
        } else {
            deadline + period
        };
        // The paint loop returns exactly the delivery it borrowed. Undo its
        // preview before any cut, recycling, resampling or endpoint display.
        if prior.is_some() {
            let last = finished.as_mut()?;
            scratch.restore(&mut last.frame);
            last.lag_quarters = 0;
        }
        let mut out = if let Some(new) = incoming {
            let interrupted = prior.is_some();
            phase = 0;
            rx.recycle(prior.take());
            let Some(old) = finished else {
                return Some(new);
            };
            // An early publication can beat the last display slot. Use the
            // restored endpoint as the next baseline instead of snapping to
            // the new one and going idle for a tick. On a second consecutive
            // interruption, draw the latest endpoint for camera and replay.
            if (interrupted && rolled_over) || !continuous(&old, &new) {
                rx.recycle(Some(old));
                return Some(new);
            }
            rolled_over = interrupted;
            prior = Some(old);
            new
        } else {
            finished?
        };
        phase = advance(phase, count, now, out.ready?);
        if phase == count {
            rx.recycle(prior.take());
        } else {
            out.lag_quarters = ((count - phase) * 4 / count) as u8;
            scratch.blend(
                &mut out.frame,
                &prior.as_ref()?.frame,
                phase as f32 / count as f32,
            );
        }
        Some(out)
    }
}

// Save only what blend can change. The car records are flat; player strings,
// inventories, visited places and the world map stay in the owned delivery.
#[derive(Default)]
struct Preview {
    photo: Option<(Look, f32)>,
    players: Vec<(Pos, f32, u16)>,
    cars: Vec<Car>,
    looks: Vec<Look>,
    cut: Vec<bool>,
    keys: Vec<String>,
    wheels: Vec<(usize, Option<i32>)>,
}

impl Preview {
    fn restore(&mut self, frame: &mut Snapshot) {
        if let Some((look, orbit)) = self.photo.take() {
            let v = &mut frame.views[0];
            v.look = look;
            v.orbit = orbit;
            v.subframe = false;
            return;
        }
        for (player, &(pos, yaw, stride)) in frame.game.players.iter_mut().zip(&self.players) {
            (player.pos, player.yaw, player.stride) = (pos, yaw, stride);
        }
        frame.game.cars.clone_from_slice(&self.cars);
        for (view, &look) in frame.views.iter_mut().zip(&self.looks) {
            view.look = look;
            view.subframe = false;
        }
        for (id, bits) in self.wheels.drain(..) {
            let key = &self.keys[id];
            if let Some(bits) = bits {
                *frame
                    .game
                    .changes
                    .get_mut(key)
                    .expect("preview wheel offset") = bits;
            } else {
                frame.game.changes.remove(key);
            }
        }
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
        && x.resize_epoch == y.resize_epoch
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
        && (y.views.iter().all(|v| {
            v.panel == Panel::Street
                && !v.calm
                && !matches!(v.camera, CameraMode::Replay | CameraMode::Photo)
        }) || matches!((&x.views[..], &y.views[..]), ([a], [b])
            if b.camera == CameraMode::Photo && b.cinematic()
                && (a.look != b.look || a.orbit != b.orbit)))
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

impl Preview {
    fn blend(&mut self, out: &mut Snapshot, previous: &Snapshot, t: f32) {
        let lerp = |a: f32, b: f32| a + (b - a) * t;
        let angle = |a: f32, b: f32| a + ((b - a + PI).rem_euclid(TAU) - PI) * t;
        // Solo photo has a frozen scene and a live camera. Only sample the
        // controls; never mix live world poses into the captured still.
        if let ([a], [b]) = (&previous.views[..], &mut out.views[..])
            && b.camera == CameraMode::Photo
        {
            self.photo = Some((b.look, b.orbit));
            b.subframe = true;
            b.orbit = angle(a.orbit, b.orbit);
            b.look.yaw = angle(a.look.yaw, b.look.yaw);
            b.look.pitch = lerp(a.look.pitch, b.look.pitch);
            b.look.zoom = lerp(a.look.zoom, b.look.zoom);
            return;
        }
        self.players.clear();
        self.players
            .extend(out.game.players.iter().map(|p| (p.pos, p.yaw, p.stride)));
        self.cars.clone_from(&out.game.cars);
        self.looks.clear();
        self.looks.extend(out.views.iter().map(|v| v.look));
        debug_assert!(self.wheels.is_empty());
        while self.keys.len() < self.cars.len() {
            self.keys
                .push(format!("service/wheels/{}", self.keys.len()));
        }
        let position = |a: Pos, b: Pos| Pos::new(lerp(a.x, b.x), lerp(a.y, b.y), lerp(a.z, b.z));
        let (old, game) = (&previous.game, &mut out.game);
        // Ownership changes already cut the whole pair. A driver and car must
        // also snap together on a teleport or a change of vehicle identity.
        self.cut.clear();
        self.cut.resize(game.cars.len(), false);
        let cut = &mut self.cut;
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
            .zip(cut.iter_mut())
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
            let key = &self.keys[id];
            let from = old.changes.get(key).copied();
            let to = game.changes.get(key).copied();
            if from != to {
                self.wheels.push((id, to));
                let mut bytes = from.unwrap_or_default().to_le_bytes();
                for (byte, end) in bytes.iter_mut().zip(to.unwrap_or_default().to_le_bytes()) {
                    let delta = end.wrapping_sub(*byte) as i8;
                    *byte = byte.wrapping_add_signed((delta as f32 * t).round() as i8);
                }
                let bits = i32::from_le_bytes(bytes);
                if let Some(slot) = game.changes.get_mut(key) {
                    *slot = bits;
                } else {
                    game.changes.insert(key.clone(), bits);
                }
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
}

#[cfg(test)]
mod tests;
