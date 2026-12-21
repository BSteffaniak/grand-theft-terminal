use super::*;
use crate::client::{Size, View};
use crate::model::{Car, Player};
use std::{cell::Cell, time::Duration};

fn frame(tick: u64, ready: Instant) -> Delivery {
    Delivery {
        tick,
        ready: Some(ready),
        sampled: Some(ready),
        frame: Snapshot {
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
    let mut next = source(rx, None);
    let now = Instant::now();
    assert_eq!(tx.publish(frame(10, now)), Some(false));
    let first = next(None).unwrap();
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
        let mut next = source_with_clock(rx, Some(count), || clock.get());
        let mut a = frame(0, t);
        a.frame.game.players[0].car = Some(0);
        a.frame.game.cars[0].yaw = TAU - 0.2;
        a.frame.game.players[1].stride = 65532;
        let mut b = frame(1, t + STEP);
        b.frame.game.players[0].car = Some(0);
        b.frame.game.players[0].pos.x = 2.;
        b.frame.game.players[0].yaw = 0.2;
        b.frame.game.cars[0].pos.x = 2.;
        b.frame.game.cars[0].yaw = 0.2;
        b.frame.game.players[1].stride = 4;
        b.frame.game.players[1].yaw = 1.;
        b.frame.game.players[1].cash = 42;
        b.frame.views[0].look.pitch = 0.5;
        assert_eq!(tx.publish(a), Some(false));
        let mut done = next(None);
        assert_eq!(tx.publish(b), Some(false));
        for slot in 1..=count {
            clock.set(t + STEP + (STEP / count) * (slot - 1));
            let d = next(done).unwrap();
            let g = &d.frame.game;
            let alpha = slot as f32 / count as f32;
            assert_eq!((d.tick, g.tick), (1, 101));
            assert_eq!(d.sampled, Some(t + STEP));
            assert_eq!(g.cars[0].pos.x, 2. * alpha);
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
fn late_slots_skip_and_new_publications_supersede_scratch() {
    let t = Instant::now() - Duration::from_secs(10);
    let clock = Cell::new(t);
    let (mut tx, rx) = mailbox::latest();
    let mut next = source_with_clock(rx, Some(4), || clock.get());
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
    assert_eq!(partial.frame.game.cars[0].pos.z, 0.75);
    assert_eq!(tx.publish(publish(2)), Some(false));
    clock.set(t + STEP * 2);
    let newer = next(Some(partial)).unwrap();
    assert_eq!(newer.frame.game.cars[0].pos.z, 1.25);
    clock.set(t + Duration::from_secs(5));
    let final_frame = next(Some(newer)).unwrap();
    assert_eq!(final_frame.frame.game.cars[0].pos.z, 2.);
    assert_eq!(tx.publish(publish(3)), Some(false));
    assert_eq!(tx.publish(publish(4)), Some(true));
    let latest = next(Some(final_frame)).unwrap();
    assert_eq!(latest.frame.game.cars[0].pos.z, 4.);
    drop(tx);
    assert!(next(Some(latest)).is_none());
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
    blend(&mut out, &a.frame, 0.5);
    assert_eq!(out.game.players[0].pos.x, 50.);
    assert_eq!(out.game.players[1].pos.y, 3.);
    assert_eq!(out.game.cars[0].pos.z, 100.);
}
