//! Only the authority consults TLS. Workers receive one exclusive slot apiece.
use super::{Duration, Instant, Timer, Timing, percentiles};
use std::cell::Cell;

#[derive(Clone, Copy)]
enum State {
    Disabled,
    Armed,
    Recorded(Summary),
}

thread_local! {
    static STATE: Cell<State> = const { Cell::new(State::Disabled) };
}

pub(in crate::net) struct Capture {
    previous: State,
    // Restore on the same thread, including when advance unwinds.
    _local: std::marker::PhantomData<*const ()>,
}

impl Capture {
    pub(in crate::net) fn start() -> Self {
        Self {
            previous: STATE.replace(State::Armed),
            _local: std::marker::PhantomData,
        }
    }

    pub(in crate::net) fn finish(self) -> Option<Summary> {
        match STATE.get() {
            State::Recorded(summary) => Some(summary),
            _ => None,
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        STATE.set(self.previous);
    }
}

pub(crate) struct Scope<const N: usize> {
    start: Instant,
    attempted: usize,
    slots: [Option<Worker>; N],
}

impl<const N: usize> Scope<N> {
    pub(crate) fn start() -> Option<Self> {
        matches!(STATE.get(), State::Armed).then(|| Self {
            start: Instant::now(),
            attempted: 0,
            slots: [None; N],
        })
    }

    pub(crate) fn slots(&mut self) -> impl Iterator<Item = Slot<'_>> {
        self.slots.iter_mut().map(|out| {
            // Count before spawn: a failed attempt leaves its own empty slot.
            self.attempted += 1;
            Slot {
                origin: self.start,
                out,
            }
        })
    }

    pub(crate) fn finish(self) {
        let wall = self.start.elapsed();
        STATE.set(State::Recorded(summarize(
            wall,
            &self.slots[..self.attempted],
        )));
    }
}

pub(crate) struct Slot<'a> {
    origin: Instant,
    out: &'a mut Option<Worker>,
}

pub(crate) struct Running<'a>(Slot<'a>, Timer);

impl<'a> Slot<'a> {
    pub(crate) fn start(self) -> Running<'a> {
        Running(self, Timer::start(true))
    }
}

impl Running<'_> {
    pub(crate) fn finish(self) {
        let Self(slot, timer) = self;
        *slot.out = Some(Worker {
            timing: timer.elapsed(),
            dispatch: timer.started - slot.origin,
        });
    }
}

#[derive(Clone, Copy, Debug)]
struct Worker {
    dispatch: Duration,
    timing: Timing,
}

impl Worker {
    fn end(self) -> Duration {
        self.dispatch + self.timing.wall
    }

    fn off_cpu(self) -> Option<Duration> {
        Some(self.timing.wall.saturating_sub(self.timing.cpu?))
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::net) struct Summary {
    pub(super) wall: Duration,
    attempted: usize,
    completed: usize,
    total_cpu: Option<Duration>,
    last: Option<Worker>,
}

fn summarize(wall: Duration, slots: &[Option<Worker>]) -> Summary {
    let workers = slots.iter().flatten().copied();
    Summary {
        wall,
        attempted: slots.len(),
        completed: workers.clone().count(),
        // Parallel work can exceed scope wall. Only the last finisher's
        // own CPU pairs with its wall time on the critical path.
        total_cpu: slots.iter().map(|s| s.as_ref()?.timing.cpu).sum(),
        last: workers.max_by_key(|w| w.end()),
    }
}

pub(super) fn report(ticks: impl Iterator<Item = Summary>) {
    let ticks: Vec<_> = ticks.collect();
    if ticks.is_empty() {
        return;
    }
    eprintln!(
        "driver_paths scopes={} attempted={} completed={} p95/99/max",
        ticks.len(),
        ticks.iter().map(|s| s.attempted).sum::<usize>(),
        ticks.iter().map(|s| s.completed).sum::<usize>()
    );
    let metric = |name: &str, get: fn(&Summary) -> Option<Duration>| {
        let values: Vec<_> = ticks.iter().filter_map(get).collect();
        if values.is_empty() {
            eprintln!("  {name}=unknown samples=0");
        } else {
            let count = values.len();
            eprintln!("  {name}={:.3?} samples={count}", percentiles(values));
        }
    };
    metric("worker_cpu_sum", |s| s.total_cpu);
    metric("scope_wall", |s| Some(s.wall));
    metric("last_dispatch", |s| Some(s.last?.dispatch));
    metric("last_wall", |s| Some(s.last?.timing.wall));
    metric("last_cpu", |s| s.last?.timing.cpu);
    metric("last_off_cpu", |s| s.last?.off_cpu());
    metric("scope_return_tail", |s| s.tail());
}

impl Summary {
    fn tail(self) -> Option<Duration> {
        Some(self.wall - self.last?.end())
    }
}

fn worker(dispatch: u64, wall: u64, cpu: Option<u64>) -> Worker {
    Worker {
        dispatch: Duration::from_nanos(dispatch),
        timing: Timing {
            wall: Duration::from_nanos(wall),
            cpu: cpu.map(Duration::from_nanos),
        },
    }
}

#[test]
fn driver_overlap_requires_scope_wall_strictly_over_tick() {
    use super::{TICK, miss_counts, synthetic_sample};

    let over = TICK + Duration::from_nanos(1);
    let mut samples = [TICK, over].map(|wall| {
        let mut sample = synthetic_sample(over, Duration::ZERO);
        sample.drivers = Some(summarize(wall, &[]));
        sample
    });
    assert_eq!(miss_counts(&samples).work_driver_over_tick, 1);
    samples[1].drivers = None;
    assert_eq!(miss_counts(&samples).work_driver_over_tick, 0);
}

#[test]
fn last_finish_not_longest_worker_determines_path() {
    let ns = Duration::from_nanos;
    let s = summarize(
        ns(12),
        &[Some(worker(4, 7, Some(5))), Some(worker(1, 9, Some(8)))],
    );
    assert_eq!(s.total_cpu, Some(ns(13)));
    let last = s.last.unwrap();
    assert_eq!(last.dispatch, ns(4));
    assert_eq!(last.timing.cpu, Some(ns(5)));
    assert_eq!(last.off_cpu(), Some(ns(2)));
    assert_eq!(s.tail(), Some(ns(1)));
}

#[test]
fn incomplete_cpu_is_unknown_even_when_another_worker_finished() {
    let wall = Duration::from_nanos(12);
    let known = Some(worker(1, 9, Some(8)));
    let s = summarize(wall, &[known, Some(worker(4, 7, None))]);
    assert!(s.total_cpu.is_none());
    assert!(s.last.unwrap().off_cpu().is_none());
    assert_eq!(s.tail(), Some(Duration::from_nanos(1)));
    let s = summarize(wall, &[Some(worker(1, 5, None)), known]);
    assert!(s.total_cpu.is_none());
    assert_eq!(s.last.unwrap().off_cpu(), Some(Duration::from_nanos(1)));
    let s = summarize(wall, &[None]);
    assert!(s.total_cpu.is_none() && s.tail().is_none());
}

#[test]
fn failed_spawn_keeps_its_slot_and_capture_is_thread_local() {
    let capture = Capture::start();
    let mut scope = Scope::<3>::start().unwrap();
    std::thread::scope(|threads| {
        let mut slots = scope.slots();
        let _failed = slots.next().unwrap();
        let slot = slots.next().unwrap();
        threads.spawn(move || {
            assert!(Scope::<1>::start().is_none());
            slot.start().finish();
        });
    });
    assert!(scope.slots[0].is_none() && scope.slots[1].is_some());
    scope.finish();
    let s = capture.finish().unwrap();
    assert_eq!((s.attempted, s.completed), (2, 1));
    assert!(s.total_cpu.is_none());
    assert!(Scope::<1>::start().is_none());
    drop(Capture::start());
    assert!(Scope::<1>::start().is_none());
}

#[test]
fn capturing_driver_paths_preserves_authority_state() {
    use crate::net::{Input, advance_host, population};
    let mut game = population::population(16, true);
    let mut baseline = game.clone();
    let inputs = [Input {
        turn: 0.5,
        ..Default::default()
    }; 16];
    for _ in 0..3 {
        let expected = advance_host(&mut baseline, &inputs);
        let capture = Capture::start();
        assert_eq!(advance_host(&mut game, &inputs), expected);
        let summary = capture.finish();
        if std::thread::available_parallelism().is_ok_and(|n| n.get() > 1) {
            assert!(summary.unwrap().attempted > 0);
        }
        assert_eq!(crate::hash(&game), crate::hash(&baseline));
    }
}
