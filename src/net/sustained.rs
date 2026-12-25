//! Opt-in wall-clock test: no virtual ticks or simulated clients bypassing TLS.
use super::*;

pub(crate) mod workers;

pub(super) struct Timer {
    pub started: Instant,
    cpu: Option<u64>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Timing {
    wall: Duration,
    cpu: Option<Duration>,
}

fn thread_cpu_ns() -> Option<u64> {
    #[cfg(target_os = "macos")]
    return Some(publication_cpu::thread_cpu_ns());
    #[cfg(not(target_os = "macos"))]
    None
}

impl Timer {
    pub fn start(record: bool) -> Self {
        Self {
            started: Instant::now(),
            cpu: if record { thread_cpu_ns() } else { None },
        }
    }

    pub fn elapsed(&self) -> Timing {
        let wall = self.started.elapsed();
        let cpu = self
            .cpu
            .and_then(|start| thread_cpu_ns()?.checked_sub(start));
        Timing {
            wall,
            cpu: cpu.map(Duration::from_nanos),
        }
    }
}

pub(super) struct Sample {
    pub started: Instant,
    pub work: Timing,
    pub simulation: Timing,
    pub drivers: Option<workers::Summary>,
    pub checkpoint: Option<(Duration, crate::store::SavePhases)>,
    pub late: Duration,
}

#[test]
fn load_fixtures() {
    for n in [4, 16, 32, 64, 100] {
        for dispersed in [false, true] {
            population::population(n, dispersed);
        }
    }
}

fn percentiles(mut values: Vec<Duration>) -> [Duration; 3] {
    values.sort_unstable();
    [95usize, 99, 100].map(|p| values[(p * values.len()).div_ceil(100) - 1])
}

// Pair before ranking: a slow wall tick need not be a CPU outlier. The gap
// includes blocking as well as descheduling, not just scheduler latency.
fn report(label: &str, timings: impl Iterator<Item = Timing> + Clone) -> [Duration; 3] {
    let wall = percentiles(timings.clone().map(|t| t.wall).collect());
    let (cpu, gap): (Vec<_>, Vec<_>) = timings
        .filter_map(|t| {
            let cpu = t.cpu?;
            Some((cpu, t.wall.saturating_sub(cpu)))
        })
        .unzip();
    if !cpu.is_empty() {
        let count = cpu.len();
        eprintln!(
            "{label} p95/99/max wall={wall:.3?} thread_cpu={:.3?} wall_minus_cpu={:.3?} cpu_samples={count}",
            percentiles(cpu),
            percentiles(gap)
        );
    }
    wall
}

fn work_tail(samples: &[Sample]) -> impl Iterator<Item = (usize, &Sample)> {
    let mut ranked: Vec<_> = samples.iter().enumerate().collect();
    ranked.sort_by_key(|(_, s)| std::cmp::Reverse(s.work.wall));
    ranked.into_iter().take(5)
}

#[derive(Default)]
struct MissCounts {
    work: usize,
    late: usize,
    work_checkpoint: usize,
    work_fits_without_checkpoint: usize,
    work_deadline_fits_without_checkpoint: usize,
    late_checkpoint: usize,
    late_deadline_fits_without_checkpoint: usize,
    work_driver_over_tick: usize,
}

fn miss_counts(samples: &[Sample]) -> MissCounts {
    let mut counts = MissCounts::default();
    for s in samples {
        let work = s.work.wall;
        // A tick over budget even with an on-time start counts only as a work miss.
        if work > TICK {
            counts.work += 1;
            if s.drivers.is_some_and(|d| d.wall > TICK) {
                counts.work_driver_over_tick += 1;
            }
            if let Some((wall, _)) = s.checkpoint {
                counts.work_checkpoint += 1;
                let remaining = work - wall;
                counts.work_fits_without_checkpoint += usize::from(remaining <= TICK);
                counts.work_deadline_fits_without_checkpoint +=
                    usize::from(s.late + remaining <= TICK);
            }
        } else if s.late + work > TICK {
            counts.late += 1;
            if let Some((wall, _)) = s.checkpoint {
                counts.late_checkpoint += 1;
                counts.late_deadline_fits_without_checkpoint +=
                    usize::from(s.late + work - wall <= TICK);
            }
        }
    }
    counts
}

fn measure(n: usize, dispersed: bool, impaired: bool, seconds: u64) -> io::Result<bool> {
    let stage_error = |stage: &str, error: &io::Error| {
        eprintln!("n={n} dispersed={dispersed} impaired={impaired} stage={stage}: {error:?}");
    };
    let game = population::population(n, dispersed);
    let root = env::temp_dir().join(format!(
        "gtt-sustain-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root)?;
    let startup = Instant::now();
    let listener = HostListener::bind("127.0.0.1:0", &root)?;
    eprintln!("n={n} host setup through bind={:.3?}", startup.elapsed());
    let cert = fs::read(root.join("server.der"))?;
    let addr = listener.socket.local_addr()?.to_string();
    let dir = root.clone();
    let host = thread::spawn(move || {
        let mut log = Vec::new();
        host_loop(
            listener,
            &dir,
            game,
            "test".into(),
            n,
            HostOptions::default(),
            Some(&mut log),
        )?;
        Ok::<_, io::Error>(log)
    });
    let result = std::panic::catch_unwind(|| -> io::Result<_> {
        let mut clients = Vec::new();
        let join = if impaired {
            client::Remote::join_impaired
        } else {
            client::Remote::join
        };
        for i in 0..n {
            let joining = Instant::now();
            let (remote, view, seats) = join(&addr, 1, "test".into(), cert.clone(), [i as u8; 32])
                .inspect_err(|e| {
                    stage_error(
                        &format!(
                            "join seat={i} elapsed={:.3?} socket_timeout={TIMEOUT:?}",
                            joining.elapsed()
                        ),
                        e,
                    );
                })?;
            assert_eq!(seats, [i]);
            clients.push((remote, view.tick, 0));
        }
        let before: Vec<_> = clients.iter().map(|(r, _, _)| r.bytes.totals()).collect();
        let start = Instant::now();
        let mut turned = false;
        while start.elapsed() < Duration::from_secs(seconds) {
            for (i, (remote, last, count)) in clients.iter_mut().enumerate() {
                let cmd = Input {
                    turn: 0.5,
                    forward: if dispersed && i == 1 { 1. } else { 0. },
                    ..Default::default()
                };
                if let Some(view) = remote.step(vec![cmd]).inspect_err(|e| {
                    stage_error(
                        &format!(
                            "step seat={i} elapsed={:.3?} last_tick={last} frames={count}",
                            start.elapsed()
                        ),
                        e,
                    );
                })? && view.tick != *last
                {
                    assert!(view.tick > *last);
                    assert_eq!(view.players.len(), n);
                    assert!(view.players[i].cash > 0);
                    assert_eq!(view.players[(i + 1) % n].cash, 0);
                    // Dispersed drivers are outside the witness's subscription.
                    let witness = usize::from(!dispersed);
                    if i == witness
                        && view.players[0].pos != HIDDEN
                        && (view.players[0].yaw - std::f32::consts::PI).abs() > 0.01
                    {
                        turned = true;
                    }
                    *last = view.tick;
                    *count += 1;
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        let end = Instant::now();
        assert!(turned);
        let mut up = 0;
        let mut down = 0;
        let mut min_frames = usize::MAX;
        for ((remote, _, count), (u, d)) in clients.iter().zip(before) {
            let (sent, recv) = remote.bytes.totals();
            up += sent - u;
            down += recv - d;
            min_frames = min_frames.min(*count);
        }
        assert!(min_frames >= seconds as usize);
        Ok((start, end, min_frames, up / n as u64, down / n as u64))
    });
    fs::write(root.join("STOP"), []).inspect_err(|e| stage_error("stop", e))?;
    let mut samples = host
        .join()
        .unwrap()
        .inspect_err(|e| stage_error("host_loop", e))?;
    let saved = crate::store::load(&root)?.unwrap();
    fs::remove_dir_all(root)?;
    let (start, end, frames, up, down) = result.unwrap_or_else(|e| std::panic::resume_unwind(e))?;
    assert_eq!(saved.players.len(), n);
    samples.retain(|s| (start..end).contains(&s.started));
    let hz = samples.len() as f64 / (end - start).as_secs_f64();
    let [p95, p99, max] = report("work", samples.iter().map(|s| s.work));
    let [_, sim99, _] = report("simulation", samples.iter().map(|s| s.simulation));
    workers::report(samples.iter().filter_map(|s| s.drivers));
    let late = samples.iter().map(|s| s.late).max().unwrap();
    let counts = miss_counts(&samples);
    let (work_misses, late_misses) = (counts.work, counts.late);
    let missed = work_misses + late_misses;
    let saves: Vec<_> = samples.iter().filter_map(|s| s.checkpoint).collect();
    // Rank whole saves, not independent phase maxima. Total also includes close.
    let (slowest, phases) = saves.iter().max_by_key(|(wall, _)| *wall).unwrap();
    eprintln!(
        "n={n} dispersed={dispersed} impaired={impaired} ticks={} hz={hz:.3} work95/99/max={p95:.3?}/{p99:.3?}/{max:.3?} sim99={sim99:.3?} late_max={late:.3?} misses={missed} saves={} save_max={slowest:.3?} {phases:.3?} min_frames={frames} bytes/player={up}/{down}",
        samples.len(),
        saves.len(),
    );
    eprintln!(
        "n={n} dispersed={dispersed} impaired={impaired} work_alone_misses={work_misses} lateness_only_misses={late_misses}"
    );
    eprintln!(
        "n={n} dispersed={dispersed} impaired={impaired} miss_overlap work_alone_checkpoint={} work_alone_work_fits_without_checkpoint={} work_alone_deadline_fits_without_checkpoint={} lateness_only_checkpoint={} lateness_only_deadline_fits_without_checkpoint={} work_alone_driver_over_tick={}",
        counts.work_checkpoint,
        counts.work_fits_without_checkpoint,
        counts.work_deadline_fits_without_checkpoint,
        counts.late_checkpoint,
        counts.late_deadline_fits_without_checkpoint,
        counts.work_driver_over_tick,
    );
    for (index, s) in work_tail(&samples) {
        eprintln!(
            "  work_tail sample_index={index} work={:.3?} simulation={:.3?} drivers={:.3?} checkpoint={:.3?} late={:.3?}",
            s.work, s.simulation, s.drivers, s.checkpoint, s.late
        );
    }
    Ok(hz >= 29.9 && p95 < Duration::from_millis(22) && p99 < Duration::from_millis(33))
}

fn synthetic_sample(work: Duration, late: Duration) -> Sample {
    Sample {
        started: Instant::now(),
        work: Timing {
            wall: work,
            cpu: None,
        },
        simulation: Timing {
            wall: Duration::ZERO,
            cpu: None,
        },
        drivers: None,
        checkpoint: None,
        late,
    }
}

#[test]
fn joined_tail_ranks_whole_samples_by_work() {
    let ms = Duration::from_millis;
    let mut samples = [1, 7, 3, 7, 5, 6].map(|w| synthetic_sample(ms(w), ms(10 - w)));
    samples[3].simulation.wall = ms(4);
    samples[3].checkpoint = Some((ms(2), Default::default()));
    let tail: Vec<_> = work_tail(&samples).collect();
    assert_eq!(
        tail.iter().map(|t| t.0).collect::<Vec<_>>(),
        [1, 3, 5, 4, 2]
    );
    assert!(tail[0].1.checkpoint.is_none());
    assert_eq!(tail[1].1.simulation.wall, ms(4));
    assert_eq!(tail[1].1.checkpoint.unwrap().0, ms(2));
    assert_eq!(tail[2].1.late, ms(4));
}

#[test]
fn joined_tail_splits_strict_deadline_misses() {
    let ns = Duration::from_nanos(1);
    let samples = [
        synthetic_sample(TICK, Duration::ZERO),
        synthetic_sample(TICK - ns, ns),
        synthetic_sample(TICK, ns),
        synthetic_sample(TICK + ns, ns),
        synthetic_sample(TICK + ns, Duration::ZERO),
    ];
    let counts = miss_counts(&samples);
    assert_eq!((counts.work, counts.late), (2, 1));
}

#[test]
fn checkpoint_overlap_includes_misses_outside_the_work_tail() {
    let ns = Duration::from_nanos(1);
    let saved = |work, late| {
        let mut sample = synthetic_sample(work, late);
        sample.checkpoint = Some((ns, Default::default()));
        sample
    };
    let samples = [
        synthetic_sample(TICK + ns, Duration::ZERO),
        saved(TICK + ns, Duration::ZERO), // work and deadline fit exactly
        saved(TICK + ns, ns),             // only work fits
        saved(TICK + ns + ns, Duration::ZERO), // neither fits
        saved(TICK, Duration::ZERO),      // not a miss
        saved(TICK - ns, ns + ns),        // deadline fits exactly
        saved(TICK - ns, ns + ns + ns),   // still one ns late
        synthetic_sample(TICK - ns, ns + ns),
    ];
    let counts = miss_counts(&samples);
    assert_eq!((counts.work, counts.late), (4, 3));
    assert_eq!(counts.work_checkpoint, 3);
    assert_eq!(counts.work_fits_without_checkpoint, 2);
    assert_eq!(counts.work_deadline_fits_without_checkpoint, 1);
    assert_eq!(counts.late_checkpoint, 2);
    assert_eq!(counts.late_deadline_fits_without_checkpoint, 1);
}

#[test]
#[ignore = "wall-clock release capacity check; run serially"]
fn sustained_tls() -> io::Result<()> {
    let n = env::var("GTT_TEST_SEATS").map_or(4, |s| s.parse().unwrap());
    assert!([4, 16, 32, 64, 100].contains(&n));
    let mut passed = true;
    for impaired in [true, false] {
        for dispersed in [false, true] {
            passed &= measure(n, dispersed, impaired, 60)?;
        }
    }
    assert!(
        passed,
        "missed sustained rate or authority work budget; see per-case measurements"
    );
    Ok(())
}

#[test]
#[ignore = "release simulation timing, no sockets or checkpoints"]
fn dispersed_simulation() {
    let mut game = population::population(100, true);
    let mut inputs = vec![
        Input {
            turn: 0.5,
            ..Default::default()
        };
        100
    ];
    inputs[1].forward = 1.;
    let mut samples = Vec::new();
    let mut drivers = Vec::new();
    for _ in 0..300 {
        let capture = workers::Capture::start();
        let start = Timer::start(true);
        crate::advance(&mut game, &inputs);
        samples.push(start.elapsed());
        drivers.extend(capture.finish());
    }
    workers::report(drivers.into_iter());
    let [p95, p99, _] = report("advance", samples.iter().copied());
    eprintln!(
        "100 dispersed: total {:?}, p95 {:?}, p99 {:?}, hash {:016x}",
        samples.iter().map(|t| t.wall).sum::<Duration>(),
        p95,
        p99,
        crate::hash(&game)
    );
}

#[test]
#[ignore = "one minute dispersed capacity gate with 100 impaired TLS clients"]
fn dispersed_tls_100() -> io::Result<()> {
    assert!(measure(100, true, true, 60)?);
    Ok(())
}
