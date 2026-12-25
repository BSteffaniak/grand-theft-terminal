//! Opt-in subintervals of the moving replay. Never advance the outer lap
//! cursor: near, terrain and total still include the work and probe overhead.
use super::now;
use std::cell::Cell;

#[derive(Clone, Copy, Default)]
pub(crate) struct Frame {
    pub build_ns: u64,
    pub prepare_ns: u64,
    pub prepared_draw_ns: u64,
    pub direct_draw_ns: u64,
    pub builds: usize,
    pub prepared_draws: usize,
    pub direct_draws: usize,
    pub hits: usize,
    pub admissions: usize,
    pub refusals: usize,
    pub releases: usize,
}

thread_local! {
    static FRAME: Cell<Option<Frame>> = const { Cell::new(None) };
}

pub(crate) fn enable() {
    FRAME.set(Some(Frame::default()));
}

pub(crate) fn take_frame() -> Frame {
    FRAME.replace(Some(Frame::default())).unwrap()
}

pub(crate) fn count(update: impl FnOnce(&mut Frame)) {
    if let Some(mut frame) = FRAME.get() {
        update(&mut frame);
        FRAME.set(Some(frame));
    }
}

// A scope includes early returns (both budget checks in Ground::prepared).
pub(crate) struct Span<F: Fn(&mut Frame, u64)> {
    start: u64,
    charge: F,
}

pub(crate) fn span<F: Fn(&mut Frame, u64)>(charge: F) -> Option<Span<F>> {
    FRAME.get().map(|_| Span {
        start: now(),
        charge,
    })
}

impl<F: Fn(&mut Frame, u64)> Drop for Span<F> {
    fn drop(&mut self) {
        let ns = now()
            .checked_sub(self.start)
            .expect("thread CPU clock regressed");
        count(|frame| (self.charge)(frame, ns));
    }
}

// Approximate inclusive cost per empty span, not a correction to subtract.
pub(crate) fn empty_span_ns() -> f64 {
    const N: usize = 10_000;
    let start = now();
    for _ in 0..N {
        drop(span(|f, ns| {
            f.direct_draw_ns += ns;
            f.direct_draws += 1;
        }));
    }
    let elapsed = now() - start;
    assert_eq!(take_frame().direct_draws, N);
    elapsed as f64 / N as f64
}
