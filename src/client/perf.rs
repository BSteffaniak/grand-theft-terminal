//! GTT_PERF=1: fixed-size counters, emitted to stderr only on host exit.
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

#[derive(Default)]
pub(crate) struct Perf {
    pub(crate) enabled: bool,
    pub(crate) input: Timing,
    pub(crate) sample: Timing,
    pub(crate) tick: Timing,
    pub(crate) snapshot: Timing,
    pub(crate) queue: Timing,
    pub(crate) frame: Timing,
    pub(crate) delivery: Timing,
    pub(crate) late: Timing,
    pub(crate) dropped: u64,
    pub(crate) skipped: u64,
    previous: Option<Instant>,
    pacing: Timing,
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
            if let Some(previous) = self.previous.replace(now) {
                self.pacing.add(now - previous);
            }
            if let Some(start) = start {
                self.frame.add(now - start);
            }
            if let Some(sampled) = sampled {
                self.delivery.add(now - sampled);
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
            ("queue", &self.queue),
            ("frame", &self.frame),
            ("delivery", &self.delivery),
            ("pacing", &self.pacing),
            ("write", &self.output.write),
            ("flush", &self.output.flush),
        ] {
            timing.report(out, name)?;
        }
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
        assert_eq!(stats.pacing.count, 1);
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
