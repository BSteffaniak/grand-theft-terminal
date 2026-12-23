use super::{Duration, Instant, STEP, skip_snapshot, wait_for_poll};
use std::cell::Cell;

// Advance a virtual clock by each requested sleep plus injected timer slack.
fn waits(remaining: Duration, slack: Duration) -> Vec<Duration> {
    let start = Instant::now();
    let now = Cell::new(start);
    let mut delays = Vec::new();
    wait_for_poll(
        start,
        start + remaining,
        |delay| {
            assert!(!delay.is_zero());
            delays.push(delay);
            now.set(now.get() + delay + slack);
        },
        || now.get(),
    );
    delays
}

#[test]
fn preserves_input_poll_boundaries_without_spinning() {
    let ms = Duration::from_millis;
    for micros in 0..=7_001 {
        let remaining = Duration::from_micros(micros);
        let delays = waits(remaining, Duration::ZERO);
        assert!(delays.len() <= 2);
        assert_eq!(delays.iter().sum::<Duration>(), remaining.min(ms(6)));
    }
    assert_eq!(waits(STEP, Duration::ZERO), [ms(6)]);
    assert!(waits(Duration::ZERO, Duration::ZERO).is_empty());
    assert_eq!(waits(ms(1), Duration::ZERO), [ms(1)]);
}

#[test]
fn final_sleep_uses_only_remaining_time_even_on_a_late_wake() {
    let us = Duration::from_micros;
    assert_eq!(waits(us(6_000), us(400)), [us(5_000), us(600)]);
    assert_eq!(waits(us(6_500), us(400)), [us(5_500), us(100)]);
    assert_eq!(waits(us(4_000), us(1_200)), [us(3_000)]);
}

#[test]
fn catch_up_publishes_at_step_intervals() {
    let start = Instant::now();
    let mut last = None;
    // A sustained one-step deficit used to suppress every publication.
    for tick in 0..100 {
        let next = start + STEP * tick;
        let now = next + STEP;
        assert!(!skip_snapshot(next, now, last));
        last = Some(now);
    }
}

#[test]
fn catch_up_publishes_just_below_step_and_at_half_step() {
    let start = Instant::now();
    let last = Some(start);
    let now = start + STEP - Duration::from_nanos(1);
    assert!(!skip_snapshot(now - STEP / 2, now, last));
    let boundary = start + STEP / 2;
    assert!(!skip_snapshot(boundary, boundary, last));
    let now = boundary - Duration::from_nanos(1);
    assert!(skip_snapshot(now, now, last));
    assert!(skip_snapshot(now - STEP, now, last));
    assert!(!skip_snapshot(now + Duration::from_nanos(1), now, last));
}
