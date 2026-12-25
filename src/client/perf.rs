//! GTT_PERF=1: fixed-size counters, emitted to stderr only on host exit.
//! Histograms report upper bounds. Pacing is between successful host presents;
//! snapshot age is completion (native: redraw request) through successful present.
//! No per-event allocations, event payloads, or diagnostic I/O in live play.
//! GTT_TRACE=1: last 2048 terminal ticks plus whole-run prepared and terrain work after restore.
use crate::render::TerrainMisses;
use std::{
    cell::Cell,
    collections::VecDeque,
    io::{self, Write},
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Timing {
    count: u64,
    total: Duration,
    max: Duration,
}

impl Timing {
    pub(crate) fn add(&mut self, elapsed: Duration) {
        self.count += 1;
        self.total += elapsed;
        self.max = self.max.max(elapsed);
    }

    pub(crate) fn finish(&mut self, start: Option<Instant>) {
        if let Some(start) = start {
            self.add(start.elapsed());
        }
    }

    pub(crate) fn report(&self, out: &mut impl Write, name: &str) -> io::Result<()> {
        if self.count != 0 {
            write!(
                out,
                " {name}_us={}/{}/{}",
                self.count,
                self.total.as_micros() / u128::from(self.count),
                self.max.as_micros()
            )?;
        }
        Ok(())
    }
}

// Nearest-rank upper bounds in 1 ms bins; use the observed maximum for
// overflow. Compare raw durations (not rounded bins) at both thresholds.
struct Histogram {
    bins: [u64; 251],
    missed: u64,
    stalls: u64,
}

impl Histogram {
    fn record(&mut self, elapsed: Duration) {
        let ms = elapsed.as_nanos().div_ceil(1_000_000);
        if ms < self.bins.len() as u128 {
            self.bins[ms as usize] += 1;
        }
        self.missed += u64::from(elapsed > super::STEP);
        self.stalls += u64::from(elapsed >= Duration::from_millis(100));
    }

    fn upper_us(&self, timing: &Timing, percentile: u64) -> u128 {
        let mut rank = (u128::from(timing.count) * u128::from(percentile)).div_ceil(100);
        for (ms, &count) in self.bins.iter().enumerate() {
            if rank <= u128::from(count) {
                return ms as u128 * 1000;
            }
            rank -= u128::from(count);
        }
        timing.max.as_nanos().div_ceil(1000)
    }
}

#[derive(Default)]
struct Distribution {
    timing: Timing,
    histogram: Option<Box<Histogram>>,
}

impl Distribution {
    fn add(&mut self, elapsed: Duration) {
        self.timing.add(elapsed);
        self.histogram
            .get_or_insert_with(|| {
                Box::new(Histogram {
                    bins: [0; 251],
                    missed: 0,
                    stalls: 0,
                })
            })
            .record(elapsed);
    }

    fn report(&self, out: &mut impl Write, name: &str) -> io::Result<()> {
        self.timing.report(out, name)?;
        if let Some(hist) = &self.histogram {
            write!(
                out,
                " {name}_p95_upper_us={} {name}_p99_upper_us={} {name}_miss_30hz={} {name}_ge_100ms={}",
                hist.upper_us(&self.timing, 95),
                hist.upper_us(&self.timing, 99),
                hist.missed,
                hist.stalls
            )?;
        }
        Ok(())
    }
}

// Native passes the redraw request time here; terminal passes the instant
// the snapshot was complete. Keep it through presentation, not just dequeue.
#[derive(Default)]
pub(crate) struct Queue {
    ready: Option<Instant>,
    wait: Timing,
}

impl Queue {
    pub(super) fn begin(&mut self, ready: Option<Instant>, start: Option<Instant>) {
        self.ready = ready;
        if let (Some(ready), Some(start)) = (ready, start) {
            self.wait.add(start.saturating_duration_since(ready));
        }
    }

    #[cfg(any(feature = "native", test))]
    pub(crate) fn finish(&mut self, ready: Option<Instant>) {
        self.begin(ready, ready.map(|_| Instant::now()));
    }
}

#[derive(Default)]
pub(crate) struct Perf {
    pub(crate) enabled: bool,
    pub(crate) input: Timing,
    pub(crate) sample: Timing,
    pub(crate) tick: Timing,
    pub(crate) snapshot: Timing,
    pub(crate) queue: Queue,
    pub(crate) frame: Timing,
    pub(crate) delivery: Timing,
    pub(crate) late: Timing,
    pub(crate) dropped: u64,
    pub(crate) skipped: u64,
    previous: Option<Instant>,
    pacing: Distribution,
    age: Distribution,
    pub(super) output: Output,
}

impl Perf {
    pub(crate) fn new() -> Self {
        Self {
            enabled: std::env::var_os("GTT_PERF").is_some_and(|v| v == "1"),
            ..Self::default()
        }
    }

    pub(crate) fn start(&self) -> Option<Instant> {
        self.enabled.then(Instant::now)
    }

    pub(crate) fn sampled(&mut self, now: Instant, deadline: Instant) -> Option<Instant> {
        if self.enabled {
            self.late.add(now.saturating_duration_since(deadline));
            Some(now)
        } else {
            None
        }
    }

    // From input sampling to successful host presentation, not photon latency.
    pub(crate) fn delivered(&mut self, start: Option<Instant>, sampled: Option<Instant>) {
        if let Some(now) = self.start() {
            self.delivered_at(now, start, sampled);
        }
    }

    // Dispatch already charged the next paint's wait. Present the outgoing
    // request without consuming the next paint's age origin.
    #[cfg(any(feature = "native", test))]
    pub(crate) fn native_delivered_at(
        &mut self,
        now: Instant,
        start: Option<Instant>,
        request: Option<(Instant, Instant)>,
    ) {
        let (sampled, ready) = request.unzip();
        let next = std::mem::replace(&mut self.queue.ready, ready);
        self.delivered_at(now, start, sampled);
        self.queue.ready = next;
    }

    fn delivered_at(&mut self, now: Instant, start: Option<Instant>, sampled: Option<Instant>) {
        if let Some(previous) = self.previous.replace(now) {
            self.pacing.add(now - previous);
        }
        if let Some(start) = start {
            self.frame.add(now - start);
        }
        // A native redraw without a new sample (e.g. expose after a
        // failed present) must not inherit a stale request timestamp.
        let ready = self.queue.ready.take();
        if let Some(sampled) = sampled {
            self.delivery.add(now - sampled);
            if let Some(ready) = ready.filter(|&t| t >= sampled) {
                self.age.add(now - ready);
            }
        }
    }

    pub(crate) fn report(&self, host: &str) {
        if self.enabled {
            let _ = self.summary(&mut io::stderr().lock(), host);
        }
    }

    fn summary(&self, out: &mut impl Write, host: &str) -> io::Result<()> {
        write!(out, "GTT_PERF {host} count/mean/max")?;
        for (name, timing) in [
            ("input", &self.input),
            ("sample", &self.sample),
            ("tick", &self.tick),
            ("late", &self.late),
            ("snapshot", &self.snapshot),
            ("queue", &self.queue.wait),
            ("frame", &self.frame),
            ("delivery", &self.delivery),
            ("write", &self.output.write),
            ("flush", &self.output.flush),
        ] {
            timing.report(out, name)?;
        }
        self.pacing.report(out, "pacing")?;
        self.age.report(out, "snapshot_age")?;
        writeln!(
            out,
            " bytes={} dropped={} skipped={}",
            self.output.bytes, self.dropped, self.skipped
        )
    }
}

#[derive(Default)]
pub(super) struct Output {
    write: Timing,
    flush: Timing,
    bytes: u64,
}

const TRACE_LIMIT: usize = 2048;

// Independent preallocated tails: neither thread waits for the other to log.
// The local input tick (not game time, which can jump) crosses the mailbox.
pub(super) struct Tail<T> {
    rows: VecDeque<T>,
    discarded: VecDeque<u64>,
    pub(super) service: Option<crate::render::service::Service>,
    pub(super) produced: Option<Work>,
    pub(super) attempted: Work,
}

impl Tail<Display> {
    pub(super) fn was_discarded(&self, tick: u64) -> bool {
        self.discarded.binary_search(&tick).is_ok()
    }
    pub(super) fn discarded(&mut self, tick: u64) {
        if self.discarded.back() == Some(&tick) {
            return;
        }
        if self.discarded.len() == TRACE_LIMIT {
            self.discarded.pop_front();
        }
        self.discarded.push_back(tick);
    }
}

impl<T> Tail<T> {
    pub(super) fn new(limit: usize) -> Self {
        Self {
            rows: VecDeque::with_capacity(limit),
            discarded: VecDeque::new(),
            service: None,
            produced: None,
            attempted: Work::default(),
        }
    }

    pub(super) fn push(&mut self, row: T) -> &mut T {
        if self.rows.len() == self.rows.capacity() {
            self.rows.pop_front();
        }
        self.rows.push_back(row);
        self.rows.back_mut().unwrap()
    }
}

pub(super) struct Simulation {
    pub tick: u64,
    pub sample: Instant,
    pub step: Instant,
    pub stepped: Instant,
    pub publish: Option<Instant>,
    pub replaced: bool,
}

#[derive(Default, Clone, Copy)]
pub(super) struct OutputTrace {
    first: Option<Instant>,
    last: Option<Instant>,
    write: Duration,
    flush: Duration,
    bytes: u64,
}

pub(super) struct Motion {
    pub car: usize,
    pub pos: crate::model::Pos,
    pub chase: bool,
}

#[cfg(target_os = "macos")]
fn thread_cpu_ns() -> u64 {
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock_id: std::ffi::c_uint) -> u64;
    }
    // SAFETY: Darwin's scalar-only CLOCK_THREAD_CPUTIME_ID, as in tour_cpu.
    unsafe { clock_gettime_nsec_np(16) }
}

pub(super) struct Paint {
    wall: Duration,
    #[cfg(target_os = "macos")]
    cpu_ns: u64,
    terrain: TerrainMisses,
}

// Measure inside the callback: exclude terminal preparation, diff and I/O.
// In prepared mode both samples must come from the producer, not the writer.
pub(super) fn paint(enabled: bool, draw: impl FnOnce()) -> Option<Paint> {
    if !enabled {
        draw();
        return None;
    }
    let start = Instant::now();
    #[cfg(target_os = "macos")]
    let cpu = thread_cpu_ns();
    let terrain = crate::render::trace_terrain(draw);
    Some(Paint {
        #[cfg(target_os = "macos")]
        cpu_ns: thread_cpu_ns().saturating_sub(cpu),
        wall: start.elapsed(),
        terrain,
    })
}

// Whole-run totals, independent of tick retention. Count attempts even on
// output failure; only grids that never reached output are discarded work.
#[derive(Default)]
pub(super) struct Work {
    pub(super) grids: u64,
    prepare: Duration,
    paint: Duration,
    #[cfg(target_os = "macos")]
    cpu_ns: u64,
    terrain: TerrainMisses,
}

fn report_terrain(
    out: &mut impl Write,
    prefix: &str,
    terrain: TerrainMisses,
    less: TerrainMisses,
) -> io::Result<()> {
    write!(
        out,
        " {prefix}near_misses={} {prefix}far_misses={} {prefix}terrain_miss_us={}",
        terrain.near.total() - less.near.total(),
        terrain.far.total() - less.far.total(),
        (terrain.wall - less.wall).as_micros()
    )?;
    for (name, all, sub) in [
        ("near", terrain.near, less.near),
        ("far", terrain.far, less.far),
    ] {
        write!(
            out,
            " {prefix}{name}_not_requested={} {prefix}{name}_pending={} {prefix}{name}_ready_unconsumed={}",
            all.not_requested - sub.not_requested,
            all.pending - sub.pending,
            all.ready_unconsumed - sub.ready_unconsumed
        )?;
    }
    Ok(())
}

impl Work {
    pub(super) fn add(&mut self, prepare: Duration, paint: &Paint) {
        self.grids += 1;
        self.prepare += prepare;
        self.paint += paint.wall;
        #[cfg(target_os = "macos")]
        {
            self.cpu_ns += paint.cpu_ns;
        }
        for (total, sample) in [
            (&mut self.terrain.near, paint.terrain.near),
            (&mut self.terrain.far, paint.terrain.far),
        ] {
            total.not_requested += sample.not_requested;
            total.pending += sample.pending;
            total.ready_unconsumed += sample.ready_unconsumed;
        }
        self.terrain.wall += paint.terrain.wall;
    }

    // Subtract before rounding so sub-microsecond samples accumulate.
    fn report(&self, out: &mut impl Write, prefix: &str, less: &Self) -> io::Result<()> {
        write!(
            out,
            " {prefix}grids={} {prefix}prepare_wall_us={} {prefix}paint_wall_us={}",
            self.grids - less.grids,
            (self.prepare - less.prepare).as_micros(),
            (self.paint - less.paint).as_micros()
        )?;
        report_terrain(out, prefix, self.terrain, less.terrain)?;
        #[cfg(target_os = "macos")]
        write!(
            out,
            " {prefix}paint_cpu_us={}",
            (self.cpu_ns - less.cpu_ns) / 1000
        )?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(super) struct Slot {
    pub deadline: Instant,
    pub wake: Instant,
    pub rebased: bool,
}

pub(super) struct Display {
    pub slot: Option<Slot>,
    pub paint: Option<Paint>,
    pub motion: Option<Motion>,
    pub presentation: u64,
    pub lag_quarters: u8,
    pub tick: u64,
    pub prepared: Option<Instant>,
    pub render: Instant,
    pub done: Instant,
    pub output: OutputTrace,
    pub success: bool,
}

pub(super) struct Trace {
    origin: Instant,
    pub simulation: Tail<Simulation>,
    pub display: Tail<Display>,
}

impl Trace {
    pub(super) fn new() -> Option<Self> {
        std::env::var_os("GTT_TRACE")
            .is_some_and(|v| v == "1")
            .then(|| {
                let mut trace = Self::at(Instant::now());
                trace.display.service = Some(
                    if std::env::var_os("GTT_TRACE_FAR").is_some_and(|v| v == "1") {
                        crate::render::service::Service::with_far(trace.origin)
                    } else {
                        Default::default()
                    },
                );
                trace
            })
    }

    fn at(origin: Instant) -> Self {
        Self {
            origin,
            simulation: Tail::new(TRACE_LIMIT),
            // Up to four draws for each retained local tick at 120 Hz.
            display: Tail::new(4 * TRACE_LIMIT),
        }
    }

    pub(super) fn report(&self) {
        let _ = self.dump(&mut io::BufWriter::new(io::stderr().lock()));
    }

    fn dump(&self, out: &mut impl Write) -> io::Result<()> {
        let us = |t: Instant| t.duration_since(self.origin).as_micros();
        let mut displays = self.display.rows.iter().peekable();
        for sim in &self.simulation.rows {
            // A slow presenter may retain older rows than the simulation.
            while displays.next_if(|d| d.tick < sim.tick).is_some() {}
            loop {
                write!(
                    out,
                    "GTT_TRACE terminal tick={} sample_us={} tick_start_us={} tick_end_us={}",
                    sim.tick,
                    us(sim.sample),
                    us(sim.step),
                    us(sim.stepped)
                )?;
                if let Some(publish) = sim.publish {
                    write!(
                        out,
                        " publish_us={} replaced_pending={}",
                        us(publish),
                        sim.replaced
                    )?;
                }
                let Some(d) = displays.next_if(|d| d.tick == sim.tick) else {
                    if self.display.was_discarded(sim.tick) {
                        write!(out, " discarded=true")?;
                    }
                    writeln!(out)?;
                    break;
                };
                let io = d.output;
                write!(out, " render_us={}", us(d.render))?;
                if let Some(slot) = d.slot {
                    write!(
                        out,
                        " slot_deadline_us={} slot_wake_us={} slot_rebased={}",
                        us(slot.deadline),
                        us(slot.wake),
                        u8::from(slot.rebased)
                    )?;
                }
                if let Some(prepared) = d.prepared {
                    write!(out, " prepared_us={}", us(prepared))?;
                }
                if let (Some(first), Some(last)) = (io.first, io.last) {
                    write!(
                        out,
                        " output_start_us={} output_end_us={} write_total_us={} flush_total_us={} bytes={}",
                        us(first),
                        us(last),
                        io.write.as_micros(),
                        io.flush.as_micros(),
                        io.bytes
                    )?;
                }
                if let Some(p) = &d.paint {
                    write!(out, " paint_wall_us={}", p.wall.as_micros())?;
                    report_terrain(out, "", p.terrain, TerrainMisses::default())?;
                    #[cfg(target_os = "macos")]
                    write!(out, " paint_cpu_us={}", p.cpu_ns / 1000)?;
                }
                if let Some(m) = &d.motion {
                    write!(
                        out,
                        " car={} x_mm={} z_mm={} chase={}",
                        m.car,
                        (m.pos.x * 1000.).round() as i32,
                        (m.pos.z * 1000.).round() as i32,
                        m.chase
                    )?;
                }
                // Pose time relative to the target, not queue or output latency.
                let delay_us = u32::from(d.lag_quarters) * 1_000_000 / 120;
                writeln!(
                    out,
                    " presentation={} interpolation_delay_us={} done_ns={} done_us={} success={}",
                    d.presentation,
                    delay_us,
                    d.done.duration_since(self.origin).as_nanos(),
                    us(d.done),
                    d.success
                )?;
                if displays.peek().is_none_or(|next| next.tick != sim.tick) {
                    break;
                }
            }
        }
        if let Some(service) = &self.display.service {
            service.report(out)?;
        }
        if let Some(work) = &self.display.produced {
            write!(out, "GTT_TRACE producer")?;
            work.report(out, "", &Work::default())?;
            work.report(out, "discarded_", &self.display.attempted)?;
            writeln!(out)?;
        }
        Ok(())
    }
}

pub(super) struct Meter<'a, W>(
    pub &'a mut W,
    pub &'a mut Output,
    pub Option<&'a Cell<OutputTrace>>,
);

impl<W: Write> Write for Meter<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let start = Instant::now();
        let result = self.0.write(bytes);
        let end = Instant::now();
        self.1.write.add(end - start);
        if let Some(cell) = self.2 {
            let mut row = cell.get();
            row.first.get_or_insert(start);
            row.last = Some(end);
            row.write += end - start;
            row.bytes += result.as_ref().copied().unwrap_or_default() as u64;
            cell.set(row);
        }
        if let Ok(n) = &result {
            self.1.bytes += *n as u64;
        }
        result
    }

    fn flush(&mut self) -> io::Result<()> {
        let start = Instant::now();
        let result = self.0.flush();
        let end = Instant::now();
        self.1.flush.add(end - start);
        if let Some(cell) = self.2 {
            let mut row = cell.get();
            row.first.get_or_insert(start);
            row.last = Some(end);
            row.flush += end - start;
            cell.set(row);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::PredictionMisses;

    #[test]
    fn producer_totals_include_discarded_work_without_display_rows() {
        let origin = Instant::now();
        let mut trace = Trace::at(origin);
        let paint = Paint {
            wall: Duration::from_nanos(1750),
            #[cfg(target_os = "macos")]
            cpu_ns: 1250,
            terrain: TerrainMisses {
                near: PredictionMisses {
                    not_requested: 1,
                    ready_unconsumed: 1,
                    ..Default::default()
                },
                far: PredictionMisses {
                    pending: 1,
                    ..Default::default()
                },
                wall: Duration::from_nanos(750),
            },
        };
        let mut produced = Work::default();
        for _ in 0..3 {
            produced.add(Duration::from_micros(3), &paint);
        }
        trace
            .display
            .attempted
            .add(Duration::from_micros(3), &paint);
        trace.display.produced = Some(produced);
        let mut buf = Vec::new();
        trace.dump(&mut buf).unwrap();
        let text = String::from_utf8(buf).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert!(text.starts_with("GTT_TRACE producer grids=3 prepare_wall_us=9 paint_wall_us=5 near_misses=6 far_misses=3 terrain_miss_us=2"));
        assert!(text.contains(" discarded_grids=2 discarded_prepare_wall_us=6 discarded_paint_wall_us=3 discarded_near_misses=4 discarded_far_misses=2 discarded_terrain_miss_us=1"));
        assert!(text.contains(" near_not_requested=3 near_pending=0 near_ready_unconsumed=3"));
        assert!(text.contains(" discarded_near_ready_unconsumed=2"));
        assert!(text.contains(" discarded_far_pending=2"));
        assert_eq!(
            text.contains(" discarded_paint_cpu_us=2"),
            cfg!(target_os = "macos")
        );
        assert!(!text.contains("presentation="));
    }

    #[test]
    fn trace_joins_only_matching_ticks_in_the_last_2048() {
        let origin = Instant::now();
        let mut trace = Trace::at(origin);
        for tick in 0..2050 {
            let sample = origin + Duration::from_micros(tick * 10);
            trace.simulation.push(Simulation {
                tick,
                sample,
                step: sample + Duration::from_micros(1),
                stepped: sample + Duration::from_micros(2),
                publish: Some(sample + Duration::from_micros(3)),
                replaced: tick == 3,
            });
            if tick == 1 || tick == 3 {
                trace.display.push(Display {
                    paint: paint(true, || {}),
                    prepared: None,
                    motion: None,
                    presentation: tick / 2,
                    slot: None,
                    lag_quarters: 0,
                    tick,
                    render: sample + Duration::from_micros(4),
                    done: sample + Duration::from_micros(7),
                    output: OutputTrace {
                        first: Some(sample + Duration::from_micros(5)),
                        last: Some(sample + Duration::from_micros(6)),
                        ..Default::default()
                    },
                    success: true,
                });
            }
        }
        let mut buf = Vec::new();
        trace.dump(&mut buf).unwrap();
        let text = String::from_utf8(buf).unwrap();
        assert_eq!(text.lines().count(), 2048);
        trace.display.service = Some(Default::default());
        let mut with_service = Vec::new();
        trace.dump(&mut with_service).unwrap();
        let with_service = String::from_utf8(with_service).unwrap();
        let trailer = with_service.strip_prefix(&text).unwrap();
        assert!(trailer.starts_with("GTT_TRACE terrain workers="));
        assert_eq!(trailer.lines().count(), 1);
        assert!(!trailer.contains("presentation="));
        assert!(!text.contains(" slot_"));
        assert_eq!(text.matches("render_us=").count(), 1);
        assert!(text.lines().next().unwrap().contains("tick=2 sample_us=20"));
        let row = text.lines().nth(1).unwrap();
        assert!(row.contains("tick=3 sample_us=30 tick_start_us=31 tick_end_us=32 publish_us=33 replaced_pending=true render_us=34 output_start_us=35 output_end_us=36"));
        assert!(row.contains(" paint_wall_us="));
        assert!(row.contains(" near_misses=0 far_misses=0 terrain_miss_us=0"));
        assert_eq!(row.contains(" paint_cpu_us="), cfg!(target_os = "macos"));
        assert!(row.ends_with("done_us=37 success=true"));
        assert!(text.lines().last().unwrap().contains("tick=2049 "));
    }

    #[test]
    fn repeated_draws_keep_their_own_bytes_delay_and_failure() {
        let origin = Instant::now();
        let mut trace = Trace::at(origin);
        trace.simulation.push(Simulation {
            tick: 1,
            sample: origin,
            step: origin,
            stepped: origin,
            publish: Some(origin),
            replaced: false,
        });
        for (presentation, lag_quarters) in [(0, 3), (1, 1), (2, 0)] {
            let render = origin + Duration::from_micros(presentation);
            trace.display.push(Display {
                slot: Some(Slot {
                    deadline: origin,
                    wake: render - Duration::from_nanos(100 * presentation),
                    rebased: presentation == 2,
                }),
                paint: None,
                prepared: None,
                motion: Some(Motion {
                    car: 2,
                    pos: crate::model::Pos::new(-1.25, 0., 132.),
                    chase: true,
                }),
                presentation,
                lag_quarters,
                tick: 1,
                render,
                done: render + Duration::from_nanos(700),
                output: OutputTrace {
                    first: Some(render),
                    last: Some(render),
                    bytes: 10 + presentation,
                    ..Default::default()
                },
                success: presentation != 2,
            });
        }
        let mut buf = Vec::new();
        trace.dump(&mut buf).unwrap();
        let text = String::from_utf8(buf).unwrap();
        assert_eq!(text.lines().count(), 3);
        assert_eq!(
            text.matches("car=2 x_mm=-1250 z_mm=132000 chase=true")
                .count(),
            3
        );
        assert_eq!(text.matches(" slot_deadline_us=").count(), 3);
        assert!(text.contains("render_us=1 slot_deadline_us=0 slot_wake_us=0 slot_rebased=0"));
        assert!(text.contains("render_us=2 slot_deadline_us=0 slot_wake_us=1 slot_rebased=1"));
        assert!(text.contains("bytes=10 car=2 x_mm=-1250 z_mm=132000 chase=true presentation=0 interpolation_delay_us=25000 done_ns=700"));
        assert!(text.contains("bytes=11 car=2 x_mm=-1250 z_mm=132000 chase=true presentation=1 interpolation_delay_us=8333 done_ns=1700"));
        assert!(text.contains("bytes=12 car=2 x_mm=-1250 z_mm=132000 chase=true presentation=2 interpolation_delay_us=0 done_ns=2700"));
        assert!(text.ends_with("done_us=2 success=false\n"));
    }

    #[test]
    fn deadlines_are_exact_even_inside_the_same_bucket() {
        let mut d = Distribution::default();
        let ns = Duration::from_nanos(1);
        let stall = Duration::from_millis(100);
        for elapsed in [
            super::super::STEP,
            super::super::STEP + ns,
            stall - ns,
            stall,
        ] {
            d.add(elapsed);
        }
        let hist = d.histogram.as_ref().unwrap();
        assert_eq!((hist.missed, hist.stalls), (3, 1));
        assert_eq!((hist.bins[34], hist.bins[100]), (2, 2));
    }

    #[test]
    fn nearest_rank_and_overflow_bound() {
        let mut d = Distribution::default();
        for ms in 1..=99 {
            d.add(Duration::from_millis(ms));
        }
        d.add(Duration::from_millis(601));
        let hist = d.histogram.as_ref().unwrap();
        assert_eq!(hist.upper_us(&d.timing, 95), 95_000);
        assert_eq!(hist.upper_us(&d.timing, 99), 99_000);
        assert_eq!(hist.upper_us(&d.timing, 100), 601_000);
    }

    #[test]
    fn overlapping_native_delivery_counts_both_ages_and_each_wait_once() {
        let mut stats = Perf::default();
        let t = Instant::now();
        let ms = Duration::from_millis;
        stats.queue.begin(Some(t + ms(1)), Some(t + ms(3)));
        stats.queue.begin(Some(t + ms(10)), Some(t + ms(14)));
        stats.native_delivered_at(t + ms(21), Some(t + ms(3)), Some((t, t + ms(1))));
        assert_eq!(stats.age.timing.total, ms(20));
        assert_eq!(stats.queue.ready, Some(t + ms(10)));
        stats.delivered_at(t + ms(40), Some(t + ms(14)), Some(t + ms(9)));
        assert_eq!(stats.queue.ready, None);
        assert_eq!(stats.age.timing.count, 2);
        assert_eq!(stats.age.timing.total, ms(50));
        assert_eq!(stats.queue.wait.count, 2);
        assert_eq!(stats.queue.wait.total, ms(6));
        assert_eq!(stats.delivery.total, ms(52));
    }

    #[test]
    fn age_includes_render_and_only_counts_delivered_samples() {
        let mut stats = Perf::default();
        let t = Instant::now();
        let ms = Duration::from_millis;
        stats.queue.finish(Some(t)); // unsuccessful attempt
        stats.queue.finish(Some(t + ms(5)));
        stats.delivered_at(t + ms(105), Some(t + ms(10)), Some(t + ms(1)));
        assert!(stats.pacing.histogram.is_none());
        stats.delivered_at(t + ms(130), Some(t + ms(120)), None); // native expose
        assert_eq!(stats.pacing.timing.total, ms(25));
        assert_eq!(stats.delivery.total, ms(104));
        assert_eq!(stats.age.timing.count, 1);
        assert_eq!(stats.age.timing.total, ms(100));
        let mut summary = Vec::new();
        stats.summary(&mut summary, "native").unwrap();
        let text = String::from_utf8(summary).unwrap();
        assert!(text.contains("snapshot_age_ge_100ms=1"));
        assert!(text.contains("pacing_p99_upper_us=25000"));
    }

    #[test]
    fn delivery_tracks_sampling_and_intervals_without_storing_frames() {
        let mut stats = Perf {
            enabled: true,
            ..Default::default()
        };
        let now = Instant::now();
        let sampled = stats.sampled(now, now - Duration::from_millis(2));
        stats.delivered(sampled, sampled);
        stats.delivered(stats.start(), None);
        assert_eq!(stats.frame.count, 2);
        assert_eq!(stats.pacing.timing.count, 1);
        assert_eq!(stats.delivery.count, 1);
        assert_eq!(stats.late.max, Duration::from_millis(2));
    }

    #[test]
    fn metering_counts_partial_writes_and_propagates_failure_without_logging_payloads() {
        let mut stats = Perf::default();
        assert!(stats.start().is_none());
        let mut buffer = [0; 3];
        let mut sink = &mut buffer[..];
        let trace = Cell::default();
        let mut writer = Meter(&mut sink, &mut stats.output, Some(&trace));
        assert_eq!(
            writer.write_all(b"secret").unwrap_err().kind(),
            io::ErrorKind::WriteZero
        );
        writer.flush().unwrap();
        assert_eq!(buffer, *b"sec");
        let row = trace.take();
        assert_eq!(row.bytes, 3);
        assert!(row.last.unwrap() >= row.first.unwrap());
        assert_eq!(trace.get().bytes, 0);
        let mut summary = Vec::new();
        stats.summary(&mut summary, "test").unwrap();
        let line = String::from_utf8(summary).unwrap();
        assert!(line.contains("bytes=3 ") && line.contains("flush_us=1/"));
        assert!(!line.contains("sec"));
    }
}
