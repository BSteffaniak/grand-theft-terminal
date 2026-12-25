use super::*;
use crate::client::{Size, View};
use crate::model::{Car, Player};
use std::{cell::Cell, time::Duration};

fn frame(tick: u64, ready: Instant) -> Delivery {
    Delivery {
        slot: None,
        lag_quarters: 0,
        tick,
        ready: Some(ready),
        sampled: Some(ready),
        frame: Snapshot {
            resize_epoch: 0,
            size: Size::new(120, 40),
            focused: true,
            views: vec![View::default(); 2],
            game: Game {
                tick: tick + 100,
                players: vec![Player::default(); 2],
                cars: vec![Car::default()],
                ..Game::default()
            },
        },
    }
}

#[test]
fn only_explicit_rates_enable_subframes() {
    for value in [
        None,
        Some("30"),
        Some(""),
        Some("90"),
        Some("0"),
        Some("1200"),
    ] {
        assert_eq!(rate(value), None);
    }
    assert_eq!(rate(Some("60")), Some(2));
    assert_eq!(rate(Some("120")), Some(4));
    let (mut tx, rx) = mailbox::latest();
    let mut next = source(rx, None, true);
    let now = Instant::now();
    assert_eq!(tx.publish(frame(10, now)), Some(false));
    let first = next(None).unwrap();
    assert!(first.slot.is_none());
    assert_eq!(tx.publish(frame(11, now + STEP)), Some(false));
    assert_eq!(next(Some(first)).unwrap().tick, 11);
    assert_eq!(tx.spare().unwrap().tick, 10);
    drop(tx);
    assert!(next(None).is_none());
}

#[test]
fn two_publications_produce_real_subframes_without_advancing_ticks() {
    for count in [2, 4] {
        // All simulated deadlines are in the past for the real condvar.
        let t = Instant::now() - Duration::from_secs(1);
        let clock = Cell::new(t);
        let (mut tx, rx) = mailbox::latest();
        let mut next = source_with_clock(rx, Some(count), true, || clock.get());
        let mut a = frame(0, t);
        a.frame.game.players[0].car = Some(0);
        a.frame.game.cars[0].yaw = TAU - 0.2;
        a.frame.game.players[1].stride = 65532;
        let key = "service/wheels/0";
        a.frame
            .game
            .changes
            .insert(key.into(), i32::from_le_bytes([252, 4, 0, 128]));
        let mut b = frame(1, t + STEP);
        b.frame.game.players[0].car = Some(0);
        b.frame.game.players[0].pos.x = 2.;
        b.frame.game.players[0].yaw = 0.2;
        b.frame.game.cars[0].pos.x = 2.;
        b.frame.game.cars[0].yaw = 0.2;
        b.frame.game.players[1].stride = 4;
        b.frame.game.players[1].yaw = 1.;
        b.frame.game.players[1].cash = 42;
        b.frame.game.players[1].msg = "owned endpoint message".into();
        b.frame.game.players[1].visited.push("station".into());
        b.frame.views[0].look.pitch = 0.5;
        b.frame
            .game
            .changes
            .insert(key.into(), i32::from_le_bytes([4, 252, 16, 128]));
        let storage = |d: &Delivery| {
            let g = &d.frame.game;
            (
                g.players.as_ptr(),
                g.cars.as_ptr(),
                d.frame.views.as_ptr(),
                g.players[1].msg.as_ptr(),
                g.players[1].visited[0].as_ptr(),
                g.changes.get_key_value(key).unwrap().0.as_ptr(),
            )
        };
        let original = storage(&b);
        let endpoint = serde_json::to_vec(&b.frame.game).unwrap();
        assert_eq!(tx.publish(a), Some(false));
        let mut done = next(None);
        assert_eq!(tx.publish(b), Some(false));
        for slot in 1..=count {
            clock.set(t + STEP + (STEP / count) * (slot - 1));
            let d = next(done).unwrap();
            let stamp = d.slot.unwrap();
            assert_eq!(stamp.wake, clock.get());
            assert_eq!(stamp.rebased, slot == 1);
            assert_eq!(
                stamp.deadline,
                if slot == 1 {
                    t + STEP / count
                } else {
                    clock.get()
                }
            );
            assert_eq!(storage(&d), original);
            let g = &d.frame.game;
            if slot == count {
                assert_eq!(serde_json::to_vec(g).unwrap(), endpoint);
            }
            let alpha = slot as f32 / count as f32;
            assert_eq!(d.lag_quarters as u32, (count - slot) * 4 / count);
            assert_eq!((d.tick, g.tick), (1, 101));
            assert_eq!(d.sampled, Some(t + STEP));
            assert_eq!(g.cars[0].pos.x, 2. * alpha);
            assert!(d.frame.views.iter().all(|v| v.subframe == (slot != count)));
            let delta = (8. * alpha) as u8;
            assert_eq!(
                g.changes[key].to_le_bytes(),
                [
                    252u8.wrapping_add(delta),
                    4u8.wrapping_sub(delta),
                    2 * delta,
                    128
                ]
            );
            assert_eq!(g.players[0].pos, g.cars[0].pos);
            assert_eq!(g.players[0].yaw, g.cars[0].yaw);
            assert!(g.cars[0].yaw.cos() > 0.97);
            assert_eq!(g.players[1].cash, 42);
            assert!((g.players[1].yaw - alpha).abs() < 0.00001);
            assert_eq!(
                g.players[1].stride,
                65532_u16.wrapping_add((8. * alpha) as u16)
            );
            assert_eq!(d.frame.views[0].look.pitch, 0.5 * alpha);
            done = Some(d);
        }
        assert_eq!(tx.spare().unwrap().frame.game.cars[0].pos.x, 0.);
        drop(tx);
        assert!(next(done).is_none());
    }
}

#[test]
fn cuts_record_the_waited_deadline_and_only_rebase_at_half_a_period() {
    let t = Instant::now() - Duration::from_secs(1);
    let period = STEP / 4;
    let clock = Cell::new(t);
    let (mut tx, rx) = mailbox::latest();
    let mut next = source_with_clock(rx, Some(4), true, || clock.get());
    let mut done = None;
    for (tick, deadline, late, rebased) in [
        (0, t, period / 2 - Duration::from_nanos(1), false),
        (2, t + period, period / 2, true),
        (4, t + period * 2 + period / 2, Duration::ZERO, false),
    ] {
        clock.set(deadline + late);
        tx.publish(frame(tick, clock.get())).unwrap();
        let cut = next(done).unwrap();
        assert_eq!(cut.lag_quarters, 0);
        let slot = cut.slot.unwrap();
        assert_eq!(
            (slot.deadline, slot.wake, slot.rebased),
            (deadline, clock.get(), rebased)
        );
        done = Some(cut);
    }
}

#[test]
fn late_slots_skip_and_new_publications_supersede_scratch() {
    let t = Instant::now() - Duration::from_secs(10);
    let clock = Cell::new(t);
    let (mut tx, rx) = mailbox::latest();
    let mut next = source_with_clock(rx, Some(4), false, || clock.get());
    let publish = |tick| {
        let mut d = frame(tick, t + STEP * tick as u32);
        d.frame.game.cars[0].pos.z = tick as f32;
        d
    };
    assert_eq!(tx.publish(publish(0)), Some(false));
    let first = next(None);
    assert_eq!(tx.publish(publish(1)), Some(false));
    clock.set(t + STEP + STEP / 2);
    let partial = next(first).unwrap();
    assert!(partial.slot.is_none());
    assert_eq!(partial.frame.game.cars[0].pos.z, 0.75);
    assert_eq!(tx.publish(publish(2)), Some(false));
    clock.set(t + STEP * 2);
    let newer = next(Some(partial)).unwrap();
    // Even a late preview rolls over from the restored pose (1, not .75).
    assert_eq!(newer.frame.game.cars[0].pos.z, 1.25);
    assert_eq!(newer.lag_quarters, 3);
    assert_eq!(tx.publish(publish(3)), Some(false));
    clock.set(t + STEP * 3);
    let endpoint = next(Some(newer)).unwrap();
    assert_eq!(endpoint.frame.game.cars[0].pos.z, 3.);
    assert_eq!(endpoint.lag_quarters, 0);
    assert!(endpoint.frame.views.iter().all(|v| !v.subframe));
    assert_eq!(tx.publish(publish(4)), Some(false));
    clock.set(t + STEP * 4);
    let preview = next(Some(endpoint)).unwrap();
    assert_eq!(preview.frame.game.cars[0].pos.z, 3.25);
    clock.set(t + Duration::from_secs(5));
    let final_frame = next(Some(preview)).unwrap();
    assert_eq!(final_frame.frame.game.cars[0].pos.z, 4.);
    assert_eq!(tx.publish(publish(5)), Some(false));
    assert_eq!(tx.publish(publish(6)), Some(true));
    let latest = next(Some(final_frame)).unwrap();
    assert_eq!(latest.frame.game.cars[0].pos.z, 6.);
    drop(tx);
    assert!(next(Some(latest)).is_none());
}

#[test]
fn publication_at_last_slot_keeps_pacing_until_the_new_endpoint() {
    for count in [2, 4] {
        let t = Instant::now() - Duration::from_secs(10);
        let clock = Cell::new(t);
        let (mut tx, rx) = mailbox::latest();
        let mut next = source_with_clock(rx, Some(count), false, || clock.get());
        let period = STEP / count;
        tx.publish(frame(0, t)).unwrap();
        let mut done = next(None);
        let mut b = frame(1, t + STEP);
        b.frame.game.cars[0].pos.z = 1.;
        tx.publish(b).unwrap();
        // Start nearly a slot late. A small overrun at the endpoint lets
        // the next publication win the mailbox just as in the 120 Hz trace.
        for slot in 1..count {
            clock.set(t + STEP + period * slot - Duration::from_millis(1));
            let d = next(done).unwrap();
            assert_eq!(d.frame.game.cars[0].pos.z, slot as f32 / count as f32);
            done = Some(d);
        }
        let ready = t + STEP * 2;
        let mut c = frame(2, ready);
        c.frame.game.cars[0].pos.z = 2.;
        tx.publish(c).unwrap();
        // No further publication: every remaining slot is usable, without
        // deferring the endpoint or accumulating delay from the previous pair.
        for slot in 1..=count {
            clock.set(ready + period * (slot - 1));
            let d = next(done).unwrap();
            assert_eq!((d.tick, d.ready), (2, Some(ready)));
            assert_eq!(d.lag_quarters as u32, (count - slot) * 4 / count);
            assert_eq!(d.frame.game.cars[0].pos.z, 1. + slot as f32 / count as f32);
            assert!(d.frame.views.iter().all(|v| v.subframe == (slot < count)));
            done = Some(d);
        }
    }
}

#[test]
fn interrupted_preview_cuts_both_seats_on_replay_entry() {
    let t = Instant::now() - Duration::from_secs(10);
    let clock = Cell::new(t);
    let (mut tx, rx) = mailbox::latest();
    let mut next = source_with_clock(rx, Some(4), false, || clock.get());
    tx.publish(frame(0, t)).unwrap();
    let first = next(None);
    clock.set(t + STEP);
    tx.publish(frame(1, clock.get())).unwrap();
    let preview = next(first).unwrap();
    assert_eq!(preview.lag_quarters, 3);
    clock.set(t + STEP * 2);
    let mut replay = frame(2, clock.get());
    replay.frame.views[1].camera = CameraMode::Replay;
    replay.frame.game.cars[0].pos.z = 1.;
    tx.publish(replay).unwrap();
    let cut = next(Some(preview)).unwrap();
    assert_eq!(cut.lag_quarters, 0);
    assert_eq!(cut.frame.game.cars[0].pos.z, 1.);
    assert!(cut.frame.views.iter().all(|v| !v.subframe));
}

#[test]
fn warm_preview_reuses_pose_buffers_and_restores_exact_values() {
    let t = Instant::now();
    let mut a = frame(0, t);
    a.frame.game.players[0].car = Some(0);
    let mut b = frame(1, t + STEP);
    let g = &mut b.frame.game;
    g.players[0].car = Some(0);
    g.players[0].yaw = -0.0;
    g.cars[0].pitch = 0.1;
    g.cars[0].suspension = [0.1, 0.2, 0.3, 0.4];
    g.changes.insert("service/wheels/0".into(), 55);
    b.frame.views[0].look.yaw = -0.0;
    let original = serde_json::to_vec(&b.frame.game).unwrap();
    let mut scratch = Preview::default();
    let mut buffers = None;
    for t in [0.25, 0.5, 0.75, 0.5] {
        scratch.blend(&mut b.frame, &a.frame, t);
        let ptrs = (
            scratch.players.as_ptr(),
            scratch.cars.as_ptr(),
            scratch.looks.as_ptr(),
            scratch.keys[0].as_ptr(),
            scratch.wheels.as_ptr(),
            scratch.cut.as_ptr(),
        );
        assert_eq!(*buffers.get_or_insert(ptrs), ptrs);
        assert_eq!(b.frame.game.cars[0].pitch, 0.1 * t);
        scratch.restore(&mut b.frame);
        assert_eq!(serde_json::to_vec(&b.frame.game).unwrap(), original);
        assert_eq!(b.frame.views[0].look.yaw.to_bits(), (-0.0f32).to_bits());
        assert!(!b.frame.views[0].subframe);
    }
}

#[test]
fn solo_photo_samples_only_moving_controls_and_restores_the_endpoint() {
    let t = Instant::now() - Duration::from_secs(1);
    let clock = Cell::new(t);
    let (mut tx, rx) = mailbox::latest();
    let mut next = source_with_clock(rx, Some(4), false, || clock.get());
    let mut a = frame(0, t);
    let mut b = frame(1, t + STEP);
    for f in [&mut a, &mut b] {
        f.frame.views.truncate(1);
        f.frame.views[0].camera = CameraMode::Photo;
    }
    assert!(!continuous(&a, &b));
    a.frame.views[0].orbit = TAU - 0.2;
    b.frame.views[0].orbit = 0.2;
    b.frame.views[0].look.pitch = 0.4;
    b.frame.views[0].look.zoom = 2.;
    b.frame.game.cars[0].pos.x = 2.;
    b.frame.game.players[0].yaw = 1.;
    let endpoint = serde_json::to_vec(&b.frame.game).unwrap();
    assert!(continuous(&a, &b));
    assert_eq!(tx.publish(a), Some(false));
    let mut done = next(None);
    assert_eq!(tx.publish(b), Some(false));
    for slot in 1..=4 {
        clock.set(t + STEP + (STEP / 4) * (slot - 1));
        let d = next(done).unwrap();
        let view = d.frame.views[0];
        let alpha = slot as f32 / 4.;
        assert_eq!(d.lag_quarters, (4 - slot) as u8);
        assert_eq!(view.subframe, slot != 4);
        assert_eq!(view.look.pitch, 0.4 * alpha);
        assert_eq!(view.look.zoom, 1. + alpha);
        assert!((view.orbit.sin() - (0.4 * alpha - 0.2).sin()).abs() < 1e-5);
        if slot == 4 {
            assert_eq!(view.orbit, 0.2);
        }
        assert_eq!(serde_json::to_vec(&d.frame.game).unwrap(), endpoint);
        done = Some(d);
    }
}

#[test]
fn stable_mixed_views_never_share_fractional_world_state() {
    let t = Instant::now();
    let modes: &[fn(&mut View)] = &[
        |v| v.calm = true,
        |v| v.panel = Panel::Map,
        |v| v.panel = Panel::Phone,
        |v| v.camera = CameraMode::Photo,
        |v| v.camera = CameraMode::Replay,
    ];
    for seat in 0..2 {
        for mode in modes {
            let mut a = frame(0, t);
            let mut b = frame(1, t + STEP);
            mode(&mut a.frame.views[seat]);
            mode(&mut b.frame.views[seat]);
            assert!(!continuous(&a, &b));
        }
    }
}

#[test]
fn wheel_offsets_use_zero_for_missing_keys_and_snap_on_car_cuts() {
    let t = Instant::now();
    let key = "service/wheels/0";
    for appearing in [true, false] {
        let mut a = frame(0, t);
        let mut b = frame(1, t + STEP);
        let active = if appearing { &mut b } else { &mut a };
        active.frame.game.changes.insert(key.into(), 16);
        let mut scratch = b.frame.clone();
        let mut preview = Preview::default();
        preview.blend(&mut scratch, &a.frame, 0.5);
        assert_eq!(scratch.game.changes[key], 8);
        preview.restore(&mut scratch);
        assert_eq!(scratch.game.changes, b.frame.game.changes);
        assert_eq!(b.frame.game.changes.contains_key(key), appearing);
        b.frame.game.cars[0].color = 1;
        let mut cut = b.frame.clone();
        preview.blend(&mut cut, &a.frame, 0.5);
        assert_eq!(cut.game.changes, b.frame.game.changes);
    }
}

#[test]
fn cuts_do_not_blend_time_skips_ownership_or_cameras() {
    let t = Instant::now();
    let a = frame(0, t);
    let b = frame(1, t + STEP);
    assert!(continuous(&a, &b));
    let cuts: &[fn(&mut Delivery)] = &[
        |d| d.tick += 1,
        |d| d.frame.game.tick += 27000,
        |d| d.frame.game.tick -= 1,
        |d| d.ready = d.ready.map(|t| t + STEP * 4),
        |d| d.frame.size.width += 1,
        |d| d.frame.focused = false,
        |d| d.frame.views[1].camera = CameraMode::Replay,
        |d| d.frame.views[0].panel = Panel::Map,
        |d| d.frame.game.players[1].car = Some(0),
        |d| d.frame.game.players[1].train = Some(0),
        |d| d.frame.game.players.clear(),
    ];
    for cut in cuts {
        let mut new = b.clone();
        cut(&mut new);
        assert!(!continuous(&a, &new));
    }
    let mut out = b.frame;
    out.game.players[0].pos.x = 50.;
    out.game.players[1].pos.y = 3.;
    out.game.cars[0].pos.z = 100.;
    Preview::default().blend(&mut out, &a.frame, 0.5);
    assert_eq!(out.game.players[0].pos.x, 50.);
    assert_eq!(out.game.players[1].pos.y, 3.);
    assert_eq!(out.game.cars[0].pos.z, 100.);
}
