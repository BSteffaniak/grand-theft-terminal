//! One immutable identity per send attempt. Never recycle a row under a late
//! worker, or retain a mesh ticket for reporting. Only the submitter installs
//! rows; all subsequent observations are independent, single-writer stamps.
use std::{
    io::{self, Write},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

const LIMIT: usize = 1024;

#[derive(Clone, Copy)]
pub(in crate::render) enum Origin {
    Predicted,
    Current,
}

pub(in crate::render) struct Request {
    pub center: (i32, i32),
    pub side: usize,
    pub origin: Origin,
}

pub(super) struct Log {
    epoch: Instant,
    attempts: AtomicUsize,
    rows: Box<[Arc<Life>]>,
}

#[derive(Default)]
pub(in crate::render) struct Life {
    submission: OnceLock<(Request, Instant)>,
    pub(super) admitted: AtomicBool,
    pub(super) start: OnceLock<Instant>,
    pub(super) published: OnceLock<Instant>,
    pub(super) canceled: OnceLock<Instant>,
    pub(in crate::render) fallback: OnceLock<(Instant, Duration, bool)>,
    pub(in crate::render) consumed: OnceLock<Instant>,
}

impl Log {
    pub(super) fn new(epoch: Instant) -> Self {
        Self {
            epoch,
            attempts: AtomicUsize::new(0),
            rows: (0..LIMIT).map(|_| Arc::default()).collect(),
        }
    }

    pub(super) fn record(&self, request: Request, queued: Instant) -> Option<Arc<Life>> {
        let row = self.rows.get(self.attempts.fetch_add(1, Relaxed))?;
        row.submission.set((request, queued)).ok()?;
        Some(row.clone())
    }

    pub(super) fn report(&self, out: &mut impl Write) -> io::Result<()> {
        let us = |t: Instant| t.duration_since(self.epoch).as_micros();
        for (id, row) in self.rows.iter().enumerate() {
            let Some((request, queued)) = row.submission.get() else {
                break;
            };
            let Request {
                center: (x, z),
                side,
                origin,
            } = request;
            let predicted = matches!(origin, Origin::Predicted);
            write!(
                out,
                "GTT_TRACE far ticket={} x={x} z={z} side={side} predicted={predicted} admitted={} submit_us={}",
                id + 1,
                row.admitted.load(Relaxed),
                us(*queued)
            )?;
            // Read downstream first; don't wait for in-flight jobs at shutdown.
            let published = row.published.get();
            for (key, stamp) in [
                ("start", row.start.get()),
                ("published", published),
                ("canceled", row.canceled.get()),
                ("consumed", row.consumed.get()),
            ] {
                if let Some(t) = stamp {
                    write!(out, " {key}_us={}", us(*t))?;
                }
            }
            if let Some(&(start, duration, ready)) = row.fallback.get() {
                write!(
                    out,
                    " fallback_us={} fallback_wall_us={} ready_unconsumed={ready}",
                    us(start),
                    duration.as_micros()
                )?;
            }
            writeln!(out)?;
        }
        writeln!(
            out,
            "GTT_TRACE far_summary omitted={}",
            self.attempts.load(Relaxed).saturating_sub(LIMIT)
        )
    }
}

#[test]
fn overflow_does_not_recycle_live_rows() {
    let now = Instant::now();
    let log = Log::new(now);
    let record = || {
        log.record(
            Request {
                center: (0, 6),
                side: 3,
                origin: Origin::Predicted,
            },
            now,
        )
    };
    let first = record().unwrap();
    for _ in 1..LIMIT {
        assert!(record().is_some());
    }
    assert!(record().is_none());
    first.canceled.set(now).unwrap();
    let mut text = Vec::new();
    log.report(&mut text).unwrap();
    let text = String::from_utf8(text).unwrap();
    assert_eq!(text.lines().count(), LIMIT + 1);
    assert!(text.lines().next().unwrap().ends_with(" canceled_us=0"));
    assert!(text.ends_with("GTT_TRACE far_summary omitted=1\n"));
}
