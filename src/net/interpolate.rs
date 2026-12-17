//! Presentation only: start with a fresh clone of the newest decoded frame.
use crate::model::{Game, Pos};
use std::f32::consts::{PI, TAU};

fn hidden(p: Pos) -> bool {
    p == super::HIDDEN
}

fn supported(game: &Game, i: usize) -> bool {
    let changes = &game.changes;
    changes.contains_key(&format!("service/ferry/{i}"))
        || changes.contains_key(&format!("service/street/rider/{i}"))
        || changes.contains_key(&format!("places:{i}:jade"))
        || changes.contains_key(&format!("service/rec/{i}"))
        || changes.contains_key(&format!("flight:{i}:mode"))
        || changes.get("service/bus/relief/driver") == Some(&(i as i32 + 1))
        || changes.get("service/copperhead/driver") == Some(&(i as i32))
        || changes.get("service/lookout/rider") == Some(&(i as i32 + 1))
}

pub(super) fn blend(view: &mut Game, previous: &Game, seats: &[usize], alpha: f32) {
    // At 30 Hz allow two publication intervals even at the 10 Hz tier.
    if !(1..=6).contains(&view.tick.saturating_sub(previous.tick))
        || !alpha.is_finite()
        || alpha >= 1.
    {
        return;
    }
    let t = alpha.max(0.);
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    let angle = |a: f32, b: f32| (a + ((b - a + PI).rem_euclid(TAU) - PI) * t).rem_euclid(TAU);
    let position = |a: Pos, b: Pos| Pos::new(lerp(a.x, b.x), lerp(a.y, b.y), lerp(a.z, b.z));

    // Freeze both ends of an ownership change, including a local exit or a
    // driver coming into interest. Car and driver must share one decision.
    let mut snap = vec![false; view.cars.len()];
    for i in 0..previous.players.len().max(view.players.len()) {
        let old = previous.players.get(i);
        let new = view.players.get(i);
        let from = old.and_then(|p| p.car);
        let to = new.and_then(|p| p.car);
        if seats.contains(&i) || from != to || old.into_iter().chain(new).any(|p| hidden(p.pos)) {
            for id in [from, to].into_iter().flatten() {
                if let Some(flag) = snap.get_mut(id) {
                    *flag = true;
                }
            }
        }
    }
    for (id, ((car, old), frozen)) in view
        .cars
        .iter_mut()
        .zip(&previous.cars)
        .zip(&mut snap)
        .enumerate()
    {
        if *frozen
            || hidden(old.pos)
            || hidden(car.pos)
            || old.traffic != car.traffic
            || old.color != car.color
            || old.pos.dist(car.pos) > 12.
            || (old.pos.y - car.pos.y).abs() > 2.
        {
            *frozen = true;
            continue;
        }
        car.pos = position(old.pos, car.pos);
        car.yaw = angle(old.yaw, car.yaw);
        car.spin = angle(old.spin, car.spin);
        // The four relative phases wrap independently at one byte per turn.
        // Missing offsets on a newly moving car mean zero, as in drive_state.
        let key = format!("service/wheels/{id}");
        if let Some(bits) = view.changes.get_mut(&key) {
            let prior = previous
                .changes
                .get(&key)
                .copied()
                .unwrap_or(0)
                .to_le_bytes();
            let mut offsets = bits.to_le_bytes();
            for (byte, from) in offsets.iter_mut().zip(prior) {
                let delta = byte.wrapping_sub(from) as i8;
                *byte = from.wrapping_add_signed((delta as f32 * t).round() as i8);
            }
            *bits = i32::from_le_bytes(offsets);
        }
        car.pitch = lerp(old.pitch, car.pitch);
        car.roll = lerp(old.roll, car.roll);
        car.steer = lerp(old.steer, car.steer);
        for (wheel, prior) in car.suspension.iter_mut().zip(old.suspension) {
            *wheel = lerp(prior, *wheel);
        }
    }

    // Scheduled bus tickets are private. Riding suppresses step_gait travel;
    // conservatively keep non-stepping actors at the latest occupied bus tick.
    let occupied = [previous, &*view].into_iter().any(|g| {
        g.changes
            .iter()
            .any(|(k, n)| *n > 0 && k.starts_with("service/bus/") && k.ends_with("/load"))
    });
    for (i, old) in previous.players.iter().take(view.players.len()).enumerate() {
        let p = &view.players[i];
        if seats.contains(&i)
            || hidden(old.pos)
            || hidden(p.pos)
            || old.car != p.car
            || old.train.is_some()
            || p.train.is_some()
        {
            continue;
        }
        if let Some(id) = p.car {
            if id < previous.cars.len() && snap.get(id) == Some(&false) {
                view.players[i].pos = view.cars[id].pos;
                view.players[i].yaw = view.cars[id].yaw;
            }
            continue;
        }
        if old.gait.airborne
            || p.gait.airborne
            || old.perched
            || p.perched
            || old.pos.dist(p.pos) > 2.
            // A moving lift can carry a stationary actor by less than a step.
            || (old.pos.y != p.pos.y && !old.moving && !p.moving)
            || (old.pos.y - p.pos.y).abs() > 0.25
            || (occupied && (!old.moving || !p.moving))
            || supported(previous, i)
            || supported(view, i)
        {
            continue;
        }
        let p = &mut view.players[i];
        p.pos = position(old.pos, p.pos);
        p.yaw = angle(old.yaw, p.yaw);
        let phase = p.stride.wrapping_sub(old.stride) as i16;
        p.stride = old
            .stride
            .wrapping_add_signed((phase as f32 * t).round() as i16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Car, Player};

    fn frame() -> Game {
        Game {
            tick: 10,
            players: vec![Player::default(); 4],
            cars: vec![Car::default(); 2],
            ..Game::default()
        }
    }

    #[test]
    fn split_seats_stay_live_while_remote_pose_wraps() {
        let mut old = frame();
        old.players[1].yaw = TAU - 0.2;
        old.players[1].stride = 65530;
        let mut view = old.clone();
        view.tick += 3;
        for p in &mut view.players {
            p.pos.x = 1.;
            p.yaw = 0.2;
            p.stride = 6;
            p.moving = true;
        }
        blend(&mut view, &old, &[0, 2], 0.5);
        assert_eq!(view.players[0].pos.x, 1.);
        assert_eq!(view.players[2].stride, 6);
        let p = &view.players[1];
        assert_eq!((p.pos.x, p.stride), (0.5, 0));
        assert!(p.yaw.cos() > 0.9999);
        assert!(p.moving);
        assert_eq!(view.tick, 13);
    }

    #[test]
    fn cars_and_drivers_share_pose_except_local_or_changing_seats() {
        let mut old = frame();
        for i in 0..2 {
            old.players[i].car = Some(i);
        }
        old.changes.insert(
            "service/wheels/1".into(),
            i32::from_le_bytes([252, 4, 20, 60]),
        );
        let mut latest = old.clone();
        latest.tick += 3;
        for i in 0..2 {
            latest.changes.insert(
                format!("service/wheels/{i}"),
                i32::from_le_bytes([4, 252, 40, 50]),
            );
            latest.cars[i].pos.z = 4.;
            latest.cars[i].yaw = 1.;
            latest.players[i].pos.z = 4.;
            latest.players[i].yaw = 1.;
        }
        let mut view = latest.clone();
        blend(&mut view, &old, &[0], 0.5);
        assert_eq!(view.cars[0].pos.z, 4.);
        assert_eq!(view.cars[1].pos.z, 2.);
        assert_eq!(view.players[1].pos, view.cars[1].pos);
        assert_eq!(view.players[1].yaw, view.cars[1].yaw);
        assert_eq!(
            view.changes["service/wheels/0"],
            latest.changes["service/wheels/0"]
        );
        assert_eq!(
            view.changes["service/wheels/1"].to_le_bytes(),
            [0, 0, 30, 55]
        );
        latest.players[1].car = None;
        blend(&mut latest, &old, &[0], 0.5);
        assert_eq!(
            latest.changes["service/wheels/1"].to_le_bytes(),
            [4, 252, 40, 50]
        );
        assert_eq!(latest.cars[1].pos.z, 4.);
        assert_eq!(latest.players[1].pos.z, 4.);
    }

    #[test]
    fn aircraft_and_branch_driver_snap_on_boarding_and_exit() {
        let mut old = frame();
        old.changes.insert("flight:0:mode".into(), 2);
        let mut latest = frame();
        latest.tick += 1;
        latest.changes.insert("service/copperhead/driver".into(), 1);
        for p in &mut latest.players {
            p.pos.x = 1.;
        }
        blend(&mut latest, &old, &[], 0.5);
        assert_eq!(latest.players[0].pos.x, 1.);
        assert_eq!(latest.players[1].pos.x, 1.);
        assert_eq!(latest.players[2].pos.x, 0.5);
    }

    #[test]
    fn riders_support_changes_visibility_and_discontinuities_snap() {
        let mut old = frame();
        old.players[0].train = Some(1);
        old.changes.insert("service/ferry/1".into(), 1);
        old.players[2].gait.airborne = true;
        let mut latest = frame();
        latest.tick += 1;
        latest.changes.insert("service/bus/0/load".into(), 1);
        for (i, p) in latest.players.iter_mut().enumerate() {
            p.pos.x = 0.1;
            p.moving = i != 3;
            old.players[i].moving = true;
        }
        blend(&mut latest, &old, &[], 0.5);
        assert!(latest.players.iter().all(|p| p.pos.x == 0.1));
        let hidden = Pos::new(1_000_000., 0., 1_000_000.);
        for (tick, origin, x) in [
            (10, Pos::default(), 1.),
            (17, Pos::default(), 1.),
            (11, hidden, 1.),
            (11, Pos::default(), 40.),
        ] {
            let mut a = frame();
            a.players[0].pos = origin;
            a.cars[0].pos = origin;
            let mut b = frame();
            b.tick = tick;
            b.players[0].pos.x = x;
            b.cars[0].pos.x = x;
            blend(&mut b, &a, &[], 0.5);
            assert_eq!((b.players[0].pos.x, b.cars[0].pos.x), (x, x));
        }
    }
}
