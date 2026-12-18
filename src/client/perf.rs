//! GTT_PERF=1: fixed-size counters, emitted to stderr only on host exit.
//! Histograms report upper bounds. Pacing is between successful host presents;
//! snapshot age is completion (native: redraw request) through successful present.
//! No per-event allocations, event payloads, or diagnostic I/O in live play.
use std::{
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
    fn add(&mut self, elapsed: Duration) {
        self.count += 1;
        self.total += elapsed;
        self.max = self.max.max(elapsed);
    }

    pub(crate) fn finish(&mut self, start: Option<Instant>) {
        if let Some(start) = start {
            self.add(start.elapsed());
        }
    }

    fn report(&self, out: &mut impl Write, name: &str) -> io::Result<()> {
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

pub(super) struct Meter<'a, W>(pub &'a mut W, pub &'a mut Output);

impl<W: Write> Write for Meter<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let start = Instant::now();
        let result = self.0.write(bytes);
        self.1.write.add(start.elapsed());
        if let Ok(n) = &result {
            self.1.bytes += *n as u64;
        }
        result
    }

    fn flush(&mut self) -> io::Result<()> {
        let start = Instant::now();
        let result = self.0.flush();
        self.1.flush.add(start.elapsed());
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let mut writer = Meter(&mut sink, &mut stats.output);
        assert_eq!(
            writer.write_all(b"secret").unwrap_err().kind(),
            io::ErrorKind::WriteZero
        );
        writer.flush().unwrap();
        assert_eq!(buffer, *b"sec");
        let mut summary = Vec::new();
        stats.summary(&mut summary, "test").unwrap();
        let line = String::from_utf8(summary).unwrap();
        assert!(line.contains("bytes=3 ") && line.contains("flush_us=1/"));
        assert!(!line.contains("sec"));
    }
}
