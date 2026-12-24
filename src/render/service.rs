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

// Set once during process-wide pool initialization. Reporting must not start it.
pub(super) static WORKERS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Default)]
pub(crate) struct Service {
    pub(super) near: Arc<Counts>,
    pub(super) far: Arc<Counts>,
}

thread_local! {
    // Avoid even registering ACTIVE's TLS destructor when tracing is off.
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static ACTIVE: RefCell<Option<Service>> = const { RefCell::new(None) };
}

impl Service {
    pub(crate) fn collect<T>(&self, run: impl FnOnce() -> T) -> T {
        let previous = ACTIVE.replace(Some(self.clone()));
        ENABLED.set(true);
        let result = run();
        ENABLED.set(previous.is_some());
        ACTIVE.set(previous);
        result
    }

    pub(crate) fn report(&self, out: &mut impl Write) -> io::Result<()> {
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
}

impl<T> Output<T> {
    pub fn submit(
        slot: &Arc<T>,
        select: fn(&Service) -> &Arc<Counts>,
        send: impl FnOnce(Self) -> bool,
    ) -> bool {
        if !ENABLED.get() {
            return send(Self {
                slot: Arc::downgrade(slot),
                trace: None,
            });
        }
        let counts = ACTIVE.with_borrow(|s| select(s.as_ref().unwrap()).clone());
        let sent = send(Self {
            slot: Arc::downgrade(slot),
            trace: Some((counts.clone(), Instant::now())),
        });
        let counter = if sent {
            &counts.submitted
        } else {
            &counts.rejected
        };
        counter.fetch_add(1, Relaxed);
        sent
    }

    pub fn cancel(&self) {
        if let Some((c, _)) = &self.trace {
            c.canceled.fetch_add(1, Relaxed);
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
        let result = build();
        let elapsed = start.elapsed();
        c.built.fetch_add(1, Release);
        c.build_ns.fetch_add(elapsed.as_nanos() as u64, Release);
        result
    }

    pub fn published(&self) {
        if let Some((c, _)) = &self.trace {
            c.published.fetch_add(1, Release);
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
