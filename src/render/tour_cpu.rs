//! Only the opt-in postcard replay thread is measured, never survey workers.
use std::cell::Cell;

#[cfg(target_os = "macos")]
pub(crate) mod near;

#[cfg(target_os = "macos")]
fn now() -> u64 {
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock_id: std::ffi::c_uint) -> u64;
    }
    // SAFETY: Darwin <_time.h> declares this scalar-only libSystem function
    // and defines CLOCK_THREAD_CPUTIME_ID = 16 (available since macOS 10.12).
    unsafe { clock_gettime_nsec_np(16) }
}

#[cfg(not(target_os = "macos"))]
fn now() -> u64 {
    panic!("GTT_TOUR_CPU=1 requires macOS")
}

#[derive(Default, Clone, Copy, Debug)]
pub(crate) struct Times {
    pub sim: u64,
    pub backend: u64,
    pub paint: u64,
    pub scene: u64,
    pub terrain: u64,
    pub near: u64,
    pub far: u64,
    pub objects: u64,
    pub lighting: u64,
    pub conversion: u64,
}

impl Times {
    pub fn total(self) -> u64 {
        self.sim + self.backend + self.paint
    }
}

#[derive(Clone, Copy)]
struct Probe {
    times: Times,
    last: u64,
}

thread_local! {
    static PROBE: Cell<Option<Probe>> = const { Cell::new(None) };
}

pub(crate) fn begin() {
    PROBE.set(Some(Probe {
        times: Times::default(),
        last: now(),
    }));
}

// Charge each interval exactly once. Renderer stages are nested inside paint;
// unclassified time there includes camera setup, HUD and frame bookkeeping.
#[inline]
pub(crate) fn lap(charge: impl FnOnce(&mut Times, u64)) {
    if let Some(mut probe) = PROBE.get() {
        let end = now();
        charge(
            &mut probe.times,
            end.checked_sub(probe.last)
                .expect("thread CPU clock regressed"),
        );
        probe.last = end;
        PROBE.set(Some(probe));
    }
}

pub(crate) fn finish() -> Option<Times> {
    let mut times = PROBE.take()?.times;
    times.terrain += times.near + times.far;
    times.paint += times.scene + times.terrain + times.objects + times.lighting + times.conversion;
    assert!(times.total() > 0, "thread CPU clock unavailable");
    Some(times)
}
