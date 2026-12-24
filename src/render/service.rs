//! Whole-run terrain service. Only the tracing presenter (or prepared producer)
//! installs a collector. Jobs carry its counters, never an owner of the mesh slot.
use std::{
    cell::{Cell, RefCell},
    io::{self, Write},
    sync::{
        Arc, Weak,
        atomic::{
            AtomicU64, AtomicUsize,
            Ordering::{Acquire, Relaxed, Release},
        },
    },
    time::Instant,
};

pub(super) mod far;

// Set once during process-wide pool initialization. Reporting must not start it.
pub(super) static WORKERS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Default)]
pub(crate) struct Service {
    pub(super) near: Arc<Counts>,
    pub(super) far: Arc<Counts>,
    lifecycle: Option<Arc<far::Log>>,
}

thread_local! {
    // Avoid even registering ACTIVE's TLS destructor when tracing is off.
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static ACTIVE: RefCell<Option<Service>> = const { RefCell::new(None) };
}

impl Service {
    pub(crate) fn with_far(epoch: Instant) -> Self {
        Self {
            lifecycle: Some(Arc::new(far::Log::new(epoch))),
            ..Self::default()
        }
    }

    pub(crate) fn collect<T>(&self, run: impl FnOnce() -> T) -> T {
        let previous = ACTIVE.replace(Some(self.clone()));
        ENABLED.set(true);
        let result = run();
        ENABLED.set(previous.is_some());
        ACTIVE.set(previous);
        result
    }

    pub(crate) fn report(&self, out: &mut impl Write) -> io::Result<()> {
        // Read ticket stamps before the aggregates. Workers update the matching
        // count before setting each OnceLock, so seeing a stamp also orders the
        // count before our later load. The reverse skew is valid at shutdown.
        if let Some(log) = &self.lifecycle {
            log.report(out)?;
        }
        write!(out, "GTT_TRACE terrain workers={}", WORKERS.load(Relaxed))?;
        self.near.report(out, "near")?;
        self.far.report(out, "far")?;
        writeln!(out)
    }
}

#[derive(Default)]
pub(super) struct Counts {
    submitted: AtomicU64,
    rejected: AtomicU64,
    canceled: AtomicU64,
    started: AtomicU64,
    delay_ns: AtomicU64,
    built: AtomicU64,
    build_ns: AtomicU64,
    published: AtomicU64,
}

impl Counts {
    fn report(&self, out: &mut impl Write, kind: &str) -> io::Result<()> {
        // No drain or join. Read downstream first so concurrent progress cannot
        // make published > built > started. The submitter has already exited.
        let published = self.published.load(Acquire);
        let build = self.build_ns.load(Acquire) / 1000;
        let built = self.built.load(Acquire);
        let delay = self.delay_ns.load(Acquire) / 1000;
        let started = self.started.load(Acquire);
        write!(
            out,
            " {kind}_submitted={} {kind}_rejected={} {kind}_canceled={} {kind}_started={started} {kind}_start_delay_us={delay} {kind}_built={built} {kind}_build_us={build} {kind}_published={published}",
            self.submitted.load(Relaxed),
            self.rejected.load(Relaxed),
            self.canceled.load(Relaxed)
        )
    }
}

#[cfg_attr(test, derive(Clone))]
pub(super) struct Output<T> {
    slot: Weak<T>,
    trace: Option<(Arc<Counts>, Instant)>,
    pub life: Option<Arc<far::Life>>,
}

impl<T> Output<T> {
    pub fn submit(
        slot: &Arc<T>,
        request: Option<far::Request>,
        send: impl FnOnce(Self) -> bool,
    ) -> bool {
        if !ENABLED.get() {
            return send(Self {
                slot: Arc::downgrade(slot),
                trace: None,
                life: None,
            });
        }
        let queued = Instant::now();
        let (counts, life) = ACTIVE.with_borrow(|s| {
            let service = s.as_ref().unwrap();
            match request {
                Some(request) => (
                    service.far.clone(),
                    service
                        .lifecycle
                        .as_ref()
                        .and_then(|log| log.record(request, queued)),
                ),
                None => (service.near.clone(), None),
            }
        });
        let sent = send(Self {
            slot: Arc::downgrade(slot),
            trace: Some((counts.clone(), queued)),
            life: life.clone(),
        });
        if sent {
            counts.submitted.fetch_add(1, Relaxed);
            if let Some(row) = life {
                row.admitted.store(true, Relaxed);
            }
        } else {
            counts.rejected.fetch_add(1, Relaxed);
        }
        sent
    }

    pub fn cancel(&self) {
        if let Some((c, _)) = &self.trace {
            c.canceled.fetch_add(1, Relaxed);
            if let Some(row) = &self.life {
                let _ = row.canceled.set(Instant::now());
            }
        }
    }

    pub fn build<V>(&self, build: impl FnOnce() -> V) -> V {
        let Some((c, queued)) = &self.trace else {
            return build();
        };
        let start = Instant::now();
        c.started.fetch_add(1, Release);
        c.delay_ns
            .fetch_add(start.duration_since(*queued).as_nanos() as u64, Release);
        if let Some(row) = &self.life {
            let _ = row.start.set(start);
        }
        let result = build();
        let elapsed = start.elapsed();
        c.built.fetch_add(1, Release);
        c.build_ns.fetch_add(elapsed.as_nanos() as u64, Release);
        result
    }

    pub fn published(&self) {
        if let Some((c, _)) = &self.trace {
            c.published.fetch_add(1, Release);
            if let Some(row) = &self.life {
                let _ = row.published.set(Instant::now());
            }
        }
    }
}

// Queue inspection retains only the original weak ticket.
impl<T> std::ops::Deref for Output<T> {
    type Target = Weak<T>;
    fn deref(&self) -> &Self::Target {
        &self.slot
    }
}
