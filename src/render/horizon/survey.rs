//! One bounded queue for every view. A request owns neither the survey nor
//! the output: replacing a prediction cancels its queued work by dropping it.
use super::{Mesh, side_mesh};
use std::{
    cell::Cell,
    sync::{
        Arc, LazyLock, Mutex, OnceLock, Weak,
        mpsc::{SyncSender, sync_channel},
    },
};

#[derive(Default)]
pub(super) struct Survey {
    pub(super) center: (i32, i32),
    sides: [Arc<OnceLock<Built>>; 4],
    submitted: [Cell<bool>; 4],
    #[cfg(test)]
    counted: [Cell<bool>; 4],
}

struct Built {
    mesh: Mesh,
    #[cfg(test)]
    elapsed: std::time::Duration,
}

impl Built {
    fn new((x, z): (i32, i32), side: usize) -> Self {
        #[cfg(test)]
        let start = std::time::Instant::now();
        Self {
            mesh: side_mesh(x, z, side),
            #[cfg(test)]
            elapsed: start.elapsed(),
        }
    }
}

struct Job {
    center: (i32, i32),
    side: usize,
    output: Weak<OnceLock<Built>>,
}

impl Job {
    fn run(self) {
        if let Some(slot) = self.output.upgrade() {
            slot.get_or_init(|| Built::new(self.center, self.side));
        }
    }
}

// Leave a CPU for the foreground. At most four active and four queued
// sides, even across independent render threads. With no workers the last
// receiver drops, so submissions fail immediately and draw fills the gaps.
static QUEUE: LazyLock<SyncSender<Job>> = LazyLock::new(|| {
    let (tx, rx) = sync_channel::<Job>(4);
    let rx = Arc::new(Mutex::new(rx));
    let cpus = std::thread::available_parallelism().map_or(1, usize::from);
    for i in 0..cpus.saturating_sub(1).min(4) {
        let rx = rx.clone();
        let _ = std::thread::Builder::new()
            .name(format!("horizon-{i}"))
            .spawn(move || {
                loop {
                    // Release the receiver before doing any mesh work.
                    let job = rx.lock().unwrap().recv();
                    let Ok(job) = job else { break };
                    job.run();
                }
            });
    }
    tx
});

impl Survey {
    pub(super) fn new(center: (i32, i32)) -> Self {
        Self {
            center,
            ..Self::default()
        }
    }

    pub(super) fn schedule(&self) -> bool {
        self.submit(&QUEUE)
    }

    fn submit(&self, queue: &SyncSender<Job>) -> bool {
        let mut sent = false;
        // Draw needs side zero first. Leave it to the caller if there's
        // little lead time or not enough capacity for all four sides.
        for side in (0..4).rev() {
            let slot = &self.sides[side];
            if self.submitted[side].get() || slot.get().is_some() {
                continue;
            }
            let job = Job {
                center: self.center,
                side,
                output: Arc::downgrade(slot),
            };
            if queue.try_send(job).is_err() {
                break;
            }
            self.submitted[side].set(true);
            sent = true;
        }
        sent
    }

    pub(super) fn side(&self, side: usize) -> &Mesh {
        // A queued job holds no lock. Take over immediately unless this
        // exact side is already running; never wait for another prediction.
        let built = self.sides[side].get_or_init(|| Built::new(self.center, side));
        // Charge cumulative build time once on consumption, not as draw latency.
        #[cfg(test)]
        if !self.counted[side].replace(true) {
            super::SURVEY_TIME.set(super::SURVEY_TIME.get() + built.elapsed);
        }
        &built.mesh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saturated_queue_and_late_completion_match_serial_meshes() {
        let (tx, rx) = sync_channel(2);
        let survey = Survey::new((-2, 1));
        assert!(survey.submit(&tx));
        assert!(!survey.submit(&tx));
        let last = rx.recv().unwrap();
        rx.recv().unwrap().run();
        // One prepared, one queued, two rejected. Draw before the late job.
        for side in 0..4 {
            assert!(*survey.side(side) == side_mesh(-2, 1, side));
        }
        let mesh = survey.side(3);
        last.run();
        assert!(std::ptr::eq(mesh, survey.side(3)));
        assert!(!survey.submit(&tx));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn abandoned_jobs_cannot_keep_a_survey_alive() {
        let (tx, rx) = sync_channel(4);
        assert!(Survey::new((120, -8)).submit(&tx));
        drop(tx);
        for job in rx {
            assert!(job.output.upgrade().is_none());
        }
    }
}
