//! One bounded queue for every view. A request owns neither the survey nor
//! the output: replacing a prediction cancels its queued work by dropping it.
use super::{Mesh, side_mesh};
use crate::render::{
    NearOutput, NearTicket,
    service::{
        Output, WORKERS,
        far::{Life, Origin, Request},
    },
};
use crate::stage;
use bmux_tui_components::raster3d::Part;
use std::cell::Cell;
use std::{
    cell::{OnceCell, RefCell},
    sync::{
        Arc, LazyLock, Mutex, OnceLock,
        mpsc::{SyncSender, sync_channel},
    },
};

type Prediction = OnceLock<Arc<Built>>;

#[derive(Default)]
struct Side {
    pending: RefCell<Option<Arc<Prediction>>>,
    life: Cell<Option<Arc<Life>>>,
    resolved: OnceCell<Arc<Built>>,
}

#[derive(Default)]
pub(super) struct Survey {
    pub(super) center: (i32, i32),
    sides: [Side; 4],
    #[cfg(test)]
    counted: [Cell<bool>; 4],
}

struct Built {
    mesh: Mesh,
    /// The mesh for `bmux_raster3d`, shared by all seats as this is.
    part: OnceLock<Part>,
    #[cfg(test)]
    elapsed: std::time::Duration,
}

impl Built {
    fn new((x, z): (i32, i32), side: usize) -> Self {
        #[cfg(test)]
        let start = std::time::Instant::now();
        Self {
            mesh: side_mesh(x, z, side),
            part: OnceLock::new(),
            #[cfg(test)]
            elapsed: start.elapsed(),
        }
    }
}

enum Job {
    Side {
        center: (i32, i32),
        side: usize,
        output: Output<Prediction>,
    },
    Near {
        key: (i32, i32),
        output: Output<NearTicket>,
    },
}

impl Job {
    fn submit_near(queue: &SyncSender<Job>, key: (i32, i32), slot: &NearOutput) -> bool {
        Output::submit(slot, None, |output| {
            queue.try_send(Job::Near { key, output }).is_ok()
        })
    }

    fn run(self) {
        match self {
            Self::Side {
                center,
                side,
                output,
            } => {
                if let Some(slot) = output.upgrade() {
                    let mut built = false;
                    slot.get_or_init(|| {
                        built = true;
                        Arc::new(output.build(|| Built::new(center, side)))
                    });
                    if built {
                        output.published();
                    }
                } else {
                    output.cancel();
                }
            }
            Self::Near {
                key: (x, z),
                output,
            } => {
                // Keep no owner during generation. A miss can take the slot
                // immediately, even if this worker has just started.
                if output.strong_count() != 0 {
                    let mesh = output.build(|| super::super::ground(x, z));
                    if let Some(slot) = output.upgrade()
                        && slot.set(Arc::new(mesh)).is_ok()
                    {
                        output.published();
                    }
                } else {
                    output.cancel();
                }
            }
        }
    }
}

#[cfg(test)]
mod crossing;

fn with_queue<T>(use_queue: impl FnOnce(Option<&SyncSender<Job>>) -> T) -> T {
    #[cfg(test)]
    if let Some(queue) = crossing::QUEUE.with_borrow(Clone::clone) {
        return use_queue(Some(&queue));
    }
    use_queue(QUEUE.as_ref())
}

impl super::Horizon {
    /// Gate prediction before allocating a future survey or near-tile slot.
    pub(in crate::render) fn workers_enabled() -> bool {
        with_queue(|queue| queue.is_some())
    }

    pub(in crate::render) fn queue_near(key: (i32, i32), slot: &NearOutput) -> bool {
        with_queue(|queue| queue.is_some_and(|queue| Job::submit_near(queue, key, slot)))
    }
}

const MAX_WORKERS: usize = 4;

// Always reserve a CPU for presentation. The setting can only lower the cap.
fn worker_count(cpus: usize, setting: Option<&str>) -> usize {
    setting
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(MAX_WORKERS)
        .min(MAX_WORKERS)
        .min(cpus.saturating_sub(1))
}

// One process-wide budget, read once on first use. No channel, receiver or
// prediction tickets on synchronous-only hosts.
static QUEUE: LazyLock<Option<SyncSender<Job>>> = LazyLock::new(|| {
    let cpus = std::thread::available_parallelism().map_or(1, usize::from);
    let setting = std::env::var("GTT_TERRAIN_WORKERS").ok();
    start_workers(worker_count(cpus, setting.as_deref()))
});

fn start_workers(workers: usize) -> Option<SyncSender<Job>> {
    if workers == 0 {
        return None;
    }
    let (tx, rx) = sync_channel::<Job>(MAX_WORKERS);
    let rx = Arc::new(Mutex::new(rx));
    let mut started = 0;
    for i in 0..workers {
        let rx = rx.clone();
        let result = std::thread::Builder::new()
            .name(format!("horizon-{i}"))
            .spawn(move || {
                #[cfg(target_os = "macos")]
                crate::render::scheduling::worker();
                loop {
                    // Release the receiver before doing any mesh work.
                    let job = rx.lock().unwrap().recv();
                    let Ok(job) = job else { break };
                    job.run();
                }
            });
        started += usize::from(result.is_ok());
    }
    WORKERS.store(started, std::sync::atomic::Ordering::Relaxed);
    (started != 0).then_some(tx)
}

impl Survey {
    pub(super) fn new(center: (i32, i32)) -> Self {
        Self {
            center,
            ..Self::default()
        }
    }

    pub(super) fn schedule(&self, origin: Origin) -> bool {
        with_queue(|queue| self.submit(queue, origin))
    }

    fn submit(&self, queue: Option<&SyncSender<Job>>, origin: Origin) -> bool {
        let Some(queue) = queue else { return false };
        let mut sent = false;
        // Draw needs side zero first. Leave it to the caller if there's
        // little lead time or not enough capacity for all four sides.
        for side in (0..4).rev() {
            let slot = &self.sides[side];
            if slot.resolved.get().is_some() || slot.pending.borrow().is_some() {
                continue;
            }
            let pending = Arc::new(Prediction::new());
            let mut life = None;
            if !Output::submit(
                &pending,
                Some(Request {
                    center: self.center,
                    side,
                    origin,
                }),
                |output| {
                    life = output.life.clone();
                    queue
                        .try_send(Job::Side {
                            center: self.center,
                            side,
                            output,
                        })
                        .is_ok()
                },
            ) {
                break;
            }
            slot.life.set(life);
            slot.pending.replace(Some(pending));
            #[cfg(test)]
            super::STREAM_COUNTS.with(|cell| {
                let mut counts = cell.get();
                counts[0] += 1;
                cell.set(counts);
            });
            sent = true;
        }
        sent
    }

    pub(super) fn ready(&self, side: usize) -> bool {
        let slot = &self.sides[side];
        slot.resolved.get().is_some()
            || slot
                .pending
                .borrow()
                .as_ref()
                .is_some_and(|p| p.get().is_some())
    }

    pub(super) fn side(&self, side: usize) -> &Mesh {
        &self.built(side).mesh
    }

    /// [`Self::side`] for `bmux_raster3d`.
    pub(super) fn part(&self, side: usize) -> &Part {
        let built = self.built(side);
        built.part.get_or_init(|| stage::ground(&built.mesh))
    }

    fn built(&self, side: usize) -> &Built {
        // Only the presenter writes resolved. Poll the worker once and drop
        // the ticket before building locally: queued work then expires and
        // an already-running worker can neither block nor replace our mesh.
        let slot = &self.sides[side];
        let built = slot.resolved.get_or_init(|| {
            let pending = slot.pending.take();
            let ready = pending.as_ref().and_then(|p| p.get().cloned());
            #[cfg(test)]
            super::STREAM_COUNTS.with(|cell| {
                let mut counts = cell.get();
                if ready.is_some() {
                    counts[1] += 1;
                } else {
                    counts[2] += 1;
                    // Queued jobs hold only Weak; only a claimed job has a second owner.
                    if pending.as_ref().is_some_and(|p| Arc::strong_count(p) > 1) {
                        counts[3] += 1;
                    }
                }
                cell.set(counts);
            });
            let life = slot.life.take();
            if ready.is_some()
                && let Some(row) = &life
            {
                let _ = row.consumed.set(std::time::Instant::now());
            }
            ready.unwrap_or_else(|| {
                super::super::terrain_miss(
                    |m| &mut m.far,
                    pending.is_some(),
                    pending,
                    life.as_deref(),
                    || Arc::new(Built::new(self.center, side)),
                )
            })
        });
        // Charge cumulative build time once on consumption, not as draw latency.
        #[cfg(test)]
        if !self.counted[side].replace(true) {
            super::SURVEY_TIME.set(super::SURVEY_TIME.get() + built.elapsed);
        }
        built
    }
}

#[cfg(test)]
mod tests {
    use super::super::take_stream_counts;
    use super::*;

    #[test]
    fn terrain_budget_reserves_foreground_and_bounds_overrides() {
        assert_eq!(
            [1, 2, 3, 4, 8].map(|n| worker_count(n, None)),
            [0, 1, 2, 3, 4]
        );
        assert_eq!(worker_count(1, Some("4")), 0);
        assert_eq!(worker_count(2, Some("4")), 1);
        assert_eq!(worker_count(16, Some("99")), 4);
        assert_eq!(worker_count(16, Some(" 1 ")), 1);
        for invalid in ["", "-1", "auto"] {
            assert_eq!(worker_count(4, Some(invalid)), worker_count(4, None));
        }
    }

    #[test]
    fn zero_workers_skip_predictions_and_resolve_exact_sides_once() {
        let queue = start_workers(worker_count(16, Some("0")));
        assert!(queue.is_none());
        take_stream_counts();
        let survey = Survey::new((-2, 1));
        for side in 0..4 {
            assert!(!survey.submit(queue.as_ref(), Origin::Current));
            assert!(survey.sides[side].pending.borrow().is_none());
            assert!(!survey.ready(side));
            let mesh = survey.side(side);
            assert!(*mesh == side_mesh(-2, 1, side));
            assert!(std::ptr::eq(mesh, survey.side(side)));
        }
        assert_eq!(take_stream_counts(), [0, 0, 4, 0]);
    }

    #[test]
    fn zero_near_budget_skips_prediction_and_fringe() {
        use crate::render::{NearTiles, ground};
        let mut tiles = NearTiles(std::array::from_fn(|_| None));
        let peer = |_, _| panic!("unexpected speculative lookup");
        let submit = |_, _: &NearOutput| -> bool { panic!("unexpected submission") };
        let mut remaining = 0;
        tiles.predict((-10, 9), (-9, 9), peer, submit, &mut remaining);
        tiles.fringe((-10, 9), [1; 9], peer, submit, &mut remaining);
        assert!(tiles.0.iter().all(Option::is_none));
        let mesh = tiles.entry(-5, 9).resolve(|| None);
        assert_eq!(mesh.source(), &ground(-5, 9));
    }

    #[test]
    fn stalled_prediction_never_blocks_preparation_or_draw() {
        take_stream_counts();
        let survey = Survey::new((-2, 1));
        let (tx, rx) = sync_channel(4);
        let service = crate::render::service::Service::with_far(std::time::Instant::now());
        service.collect(|| assert!(survey.submit(Some(&tx), Origin::Predicted)));
        let Job::Side {
            side,
            output,
            center,
        } = rx.recv().unwrap()
        else {
            panic!()
        };
        let (started, entered) = sync_channel(0);
        let (release, resume) = sync_channel(1);
        let worker = std::thread::spawn(move || {
            let slot = output.upgrade().unwrap();
            slot.get_or_init(|| {
                output.build(|| {
                    started.send(()).unwrap();
                    // Watchdog only: the handshake, not a sleep, orders the race.
                    resume
                        .recv_timeout(std::time::Duration::from_secs(10))
                        .unwrap();
                    Arc::new(Built::new(center, side))
                })
            });
            output.published();
        });
        entered.recv().unwrap();
        assert!(!survey.ready(side));
        assert!(!survey.submit(Some(&tx), Origin::Current));
        let misses = crate::render::trace_terrain(|| {
            survey.side(side);
        });
        assert_eq!(misses.far.pending, 1);
        let mesh = survey.side(side);
        assert!(survey.ready(side));
        assert!(!survey.submit(Some(&tx), Origin::Current));
        assert!(std::ptr::eq(mesh, survey.side(side)));
        assert_eq!(take_stream_counts(), [4, 0, 1, 1]);
        let snapshot = || {
            let mut text = Vec::new();
            service.report(&mut text).unwrap();
            String::from_utf8(text)
                .unwrap()
                .lines()
                .next()
                .unwrap()
                .to_owned()
        };
        let before = snapshot();
        assert!(
            before.contains("ticket=1 x=-2 z=1 side=3 predicted=true admitted=true submit_us=")
        );
        assert!(before.contains(" start_us=") && before.contains(" fallback_us="));
        assert!(before.ends_with(" ready_unconsumed=false"));
        assert!(!before.contains("published_us="));
        release.send(()).unwrap();
        worker.join().unwrap();
        let after = snapshot();
        assert!(after.contains(" published_us=") && after.contains(" fallback_us="));
        assert!(!after.contains(" canceled_us=") && !after.contains(" consumed_us="));
        assert!(std::ptr::eq(mesh, survey.side(side)));
        assert!(*mesh == side_mesh(center.0, center.1, side));
        assert_eq!(take_stream_counts(), [0; 4]);
    }

    #[test]
    fn consumed_before_publication_stamp_still_counts_as_built() {
        let service = crate::render::service::Service::with_far(std::time::Instant::now());
        let (tx, rx) = sync_channel(1);
        let survey = Survey::new((-2, 6));
        service.collect(|| assert!(survey.submit(Some(&tx), Origin::Predicted)));
        let Job::Side {
            center,
            side,
            output,
        } = rx.try_recv().unwrap()
        else {
            panic!()
        };
        let slot = output.upgrade().unwrap();
        slot.get_or_init(|| Arc::new(output.build(|| Built::new(center, side))));
        survey.side(side);
        // Simulate a worker preempted immediately after filling the mesh slot.
        let mut snapshot = Vec::new();
        service.report(&mut snapshot).unwrap();
        let text = String::from_utf8(snapshot).unwrap();
        let row = text.lines().next().unwrap();
        assert!(row.contains(" start_us=") && row.contains(" consumed_us="));
        assert!(!row.contains(" published_us="));
        assert!(text.contains(" far_started=1 ") && text.contains(" far_built=1 "));
        assert!(text.ends_with(" far_published=0\n"));
        output.published();
    }

    #[test]
    fn promoted_tickets_keep_origin_through_rejection_retry_and_expiry() {
        let service = crate::render::service::Service::with_far(std::time::Instant::now());
        let (tx, rx) = sync_channel(1);
        crossing::QUEUE.set(Some(tx));
        let mut horizon = super::super::Horizon::default();
        service.collect(|| {
            horizon.predict([Some((0, 6)), None], std::iter::empty());
            let queued = rx.try_recv().unwrap();
            horizon.select((0, 6), std::iter::empty());
            horizon.start_current();
            rx.try_recv().unwrap().run();
            let survey = horizon.current.as_ref().unwrap();
            let misses = crate::render::trace_terrain(|| {
                survey.side(2);
                survey.side(3);
            });
            assert_eq!(misses.far.pending, 1);
            queued.run();
        });
        crossing::QUEUE.take();
        let mut text = Vec::new();
        service.report(&mut text).unwrap();
        let text = String::from_utf8(text).unwrap();
        let rows: Vec<_> = text.lines().collect();
        assert!(rows[0].contains("ticket=1 x=0 z=6 side=3 predicted=true admitted=true"));
        assert!(rows[0].contains(" canceled_us=") && rows[0].contains(" fallback_us="));
        assert!(!rows[0].contains(" start_us="));
        assert!(rows[1].contains("side=2 predicted=true admitted=false"));
        assert!(rows[2].contains("side=2 predicted=false admitted=true"));
        assert!(rows[2].contains(" published_us=") && rows[2].contains(" consumed_us="));
        assert!(rows[3].contains("side=1 predicted=false admitted=false"));
        assert_eq!(rows[4], "GTT_TRACE far_summary omitted=0");
    }

    #[test]
    fn saturated_queue_and_late_completion_match_serial_meshes() {
        take_stream_counts();
        let (tx, rx) = sync_channel(2);
        let survey = Survey::new((-2, 1));
        assert!(survey.submit(Some(&tx), Origin::Current));
        assert!(!survey.submit(Some(&tx), Origin::Current));
        let last = rx.recv().unwrap();
        let prepared = rx.recv().unwrap();
        let Job::Side { output, .. } = &prepared else {
            panic!()
        };
        let ticket = output.upgrade().unwrap();
        prepared.run();
        assert!(std::ptr::eq(&ticket.get().unwrap().mesh, survey.side(2)));
        // One prepared, one queued, two rejected. Draw before the late job.
        let misses = crate::render::trace_terrain(|| {
            for side in 0..4 {
                assert!(*survey.side(side) == side_mesh(-2, 1, side));
            }
        });
        assert_eq!(misses.far.total(), 3);
        assert_eq!(misses.far.not_requested, 2);
        assert_eq!(misses.far.pending, 1);
        let mesh = survey.side(3);
        last.run();
        assert!(std::ptr::eq(mesh, survey.side(3)));
        assert!(!survey.submit(Some(&tx), Origin::Current));
        assert!(rx.try_recv().is_err());
        assert_eq!(take_stream_counts(), [2, 1, 3, 0]);
    }

    #[test]
    fn near_queue_retries_and_only_consumes_ready_exact_meshes() {
        use crate::render::{NearTiles, ground, take_mesh_time};
        let mut tiles = NearTiles(std::array::from_fn(|_| None));
        let (tx, rx) = sync_channel(1);
        let predict = |tiles: &mut NearTiles| {
            tiles.predict(
                (-10, 9),
                (-9, 9),
                |_, _| None,
                |key, slot| Job::submit_near(&tx, key, slot),
                &mut 2,
            );
        };
        take_mesh_time();
        predict(&mut tiles);
        assert!(take_mesh_time().is_zero());
        assert!(tiles.entry(-5, 8).pending.is_none());
        rx.try_recv().unwrap().run();
        predict(&mut tiles);
        let late = rx.try_recv().unwrap();
        tiles.retain_predictions((-9, 9), [None; 2]);
        let ready = tiles.entry(-5, 9);
        let vertices = ready
            .pending
            .as_ref()
            .unwrap()
            .get()
            .unwrap()
            .vertices()
            .as_ptr();
        let mesh = ready.resolve(|| None);
        assert_eq!(mesh.source().vertices().as_ptr(), vertices);
        assert_eq!(mesh.source(), &ground(-5, 9));
        let missed = tiles.entry(-5, 8).resolve(|| None);
        assert_eq!(missed.source(), &ground(-5, 8));
        take_mesh_time();
        late.run();
        assert!(take_mesh_time().is_zero());
    }

    #[test]
    fn service_tracks_admission_expiry_build_and_publication_without_consumption() {
        let service = crate::render::service::Service::default();
        let (tx, rx) = sync_channel(2);
        let near = NearOutput::default();
        let survey = Survey::new((-2, 1));
        service.collect(|| {
            assert!(Job::submit_near(&tx, (0, 0), &near));
            assert!(Job::submit_near(&tx, (1, 0), &NearOutput::default()));
            assert!(!Job::submit_near(&tx, (2, 0), &near));
        });
        for job in rx.try_iter() {
            job.run();
        }
        assert!(near.get().is_some());
        service.collect(|| assert!(survey.submit(Some(&tx), Origin::Current)));
        rx.try_recv().unwrap().run();
        assert!(survey.ready(3));
        drop(survey);
        rx.try_recv().unwrap().run();
        // A completed build that loses publication is not a pre-start cancellation.
        service.collect(|| assert!(Job::submit_near(&tx, (0, 0), &near)));
        rx.try_recv().unwrap().run();
        assert!(Job::submit_near(&tx, (0, 0), &near)); // untraced
        rx.try_recv().unwrap().run();
        let mut report = Vec::new();
        service.report(&mut report).unwrap();
        let text = String::from_utf8(report).unwrap();
        assert!(text.contains(
            " near_submitted=3 near_rejected=1 near_canceled=1 near_started=2 near_start_delay_us="
        ));
        assert!(text.contains(" near_built=2 near_build_us="));
        assert!(text.contains(" near_published=1 far_submitted=2 far_rejected=1 far_canceled=1 far_started=1 far_start_delay_us="));
        assert!(text.contains(" far_built=1 far_build_us="));
        assert!(text.ends_with(" far_published=1\n"));
    }

    #[test]
    fn abandoned_jobs_cannot_keep_a_survey_alive() {
        let (tx, rx) = sync_channel(4);
        assert!(Survey::new((120, -8)).submit(Some(&tx), Origin::Current));
        drop(tx);
        for job in rx {
            let Job::Side { output, .. } = job else {
                panic!()
            };
            assert!(output.upgrade().is_none());
        }
    }
}
