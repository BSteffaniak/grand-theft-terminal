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

enum Job {
    Side {
        center: (i32, i32),
        side: usize,
        output: Weak<OnceLock<Built>>,
    },
    Near {
        key: (i32, i32),
        output: Weak<OnceLock<Mesh>>,
    },
}

impl Job {
    fn run(self) {
        match self {
            Self::Side {
                center,
                side,
                output,
            } => {
                if let Some(slot) = output.upgrade() {
                    slot.get_or_init(|| Built::new(center, side));
                }
            }
            Self::Near {
                key: (x, z),
                output,
            } => {
                // Keep no owner during generation. A miss can take the slot
                // immediately, even if this worker has just started.
                if output.strong_count() != 0 {
                    let mesh = super::super::ground(x, z);
                    if let Some(slot) = output.upgrade() {
                        let _ = slot.set(mesh);
                    }
                }
            }
        }
    }
}

impl super::Horizon {
    pub(in crate::render) fn queue_near(key: (i32, i32), slot: &Arc<OnceLock<Mesh>>) -> bool {
        QUEUE
            .try_send(Job::Near {
                key,
                output: Arc::downgrade(slot),
            })
            .is_ok()
    }
}

// Leave a CPU for the foreground. At most four active and four queued
// jobs, even across independent render threads. With no workers the last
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
            let job = Job::Side {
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

    pub(super) fn ready(&self, side: usize) -> bool {
        self.sides[side].get().is_some()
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
    fn near_queue_retries_and_only_consumes_ready_exact_meshes() {
        use crate::render::{NearTiles, ground, take_mesh_time};
        let mut tiles = NearTiles(std::array::from_fn(|_| None));
        let (tx, rx) = sync_channel(1);
        let predict = |tiles: &mut NearTiles| {
            tiles.predict(
                (-10, 9),
                (-9, 9),
                |_, _| None,
                |key, slot| {
                    tx.try_send(Job::Near {
                        key,
                        output: Arc::downgrade(slot),
                    })
                    .is_ok()
                },
            );
        };
        take_mesh_time();
        predict(&mut tiles);
        assert!(take_mesh_time().is_zero());
        assert!(tiles.entry(-5, 6).pending.is_none());
        rx.try_recv().unwrap().run();
        predict(&mut tiles);
        let late = rx.try_recv().unwrap();
        tiles.retain_predictions((-9, 9), None);
        let ready = tiles.entry(-5, 5);
        let vertices = ready
            .pending
            .as_ref()
            .unwrap()
            .get()
            .unwrap()
            .vertices()
            .as_ptr();
        let mesh = ready.resolve(|| None);
        assert_eq!(mesh.vertices().as_ptr(), vertices);
        assert_eq!(mesh.as_ref(), &ground(-5, 5));
        let missed = tiles.entry(-5, 6).resolve(|| None);
        assert_eq!(missed.as_ref(), &ground(-5, 6));
        take_mesh_time();
        late.run();
        assert!(take_mesh_time().is_zero());
    }

    #[test]
    fn abandoned_jobs_cannot_keep_a_survey_alive() {
        let (tx, rx) = sync_channel(4);
        assert!(Survey::new((120, -8)).submit(&tx));
        drop(tx);
        for job in rx {
            let Job::Side { output, .. } = job else {
                panic!()
            };
            assert!(output.upgrade().is_none());
        }
    }
}
