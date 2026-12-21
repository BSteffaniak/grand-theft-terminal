//! K06. Measure the real host and BMUX pipeline, not the capture encoder.
//! Run alone; /usr/bin/time -l on the test binary supplies process peak RSS.
use super::*;
use bmux_tui::terminal::Terminal;
use std::{
    hint::black_box,
    io::{self, IsTerminal, Write as _},
    time::{Duration, Instant},
};

// Archive target/citylife outside target between runs. GTT_CITYLIFE_BASELINES
// is a path list of those roots. The operator supplies the host identity and
// build recipe (toolchain, profile, flags, lock and BMUX revision); neither
// Cargo's feature cfgs nor the machine architecture identify these uniquely.
pub(super) fn contract() -> String {
    format!(
        "v2 {} {} native={} debug={} host={:?} build={:?} fresh first-person no HUD",
        std::env::consts::OS,
        std::env::consts::ARCH,
        cfg!(feature = "native"),
        cfg!(debug_assertions),
        std::env::var("GTT_CITYLIFE_HOST").unwrap_or_default(),
        std::env::var("GTT_CITYLIFE_BUILD").unwrap_or_default(),
    )
}

fn matched(before: (&str, &str), after: (&str, &str)) -> bool {
    before == after && !before.0.is_empty() && !before.1.is_empty()
}

#[test]
fn refuses_pose_or_build_drift() {
    let pin = ("host A release", "72550 x=40.08");
    assert!(matched(pin, pin));
    assert!(!matched(pin, (pin.0, "72550 x=40.09")));
    assert!(!matched(pin, ("host A debug", pin.1)));
    assert!(!matched(pin, ("host B release", pin.1)));
    let header = "mode\tmetric\tp95\tp99\n";
    let row = |values: &str| format!("{header}split\tdraw\t{values}\n");
    assert_eq!(deltas(&row("8\t12"), &row("6\t15")), row("-2\t+3"));
}

// Both tables start with two identity fields followed only by counts or us.
fn deltas(before: &str, after: &str) -> String {
    let mut old = before.lines();
    let mut new = after.lines();
    let header = new.next().unwrap();
    assert_eq!(old.next(), Some(header));
    let mut out = format!("{header}\n");
    let columns = header.split('\t').count();
    for row in new {
        let mut a = old.next().unwrap().split('\t');
        let mut b = row.split('\t');
        for i in 0..columns {
            let (x, y) = (a.next().unwrap(), b.next().unwrap());
            if i != 0 {
                out.push('\t');
            }
            if i < 2 {
                assert_eq!(x, y);
                out.push_str(y);
            } else {
                let delta = y.parse::<i128>().unwrap() - x.parse::<i128>().unwrap();
                write!(out, "{delta:+}").unwrap();
            }
        }
        assert!(a.next().is_none() && b.next().is_none());
        out.push('\n');
    }
    assert!(old.next().is_none());
    out
}

pub(super) fn archive(name: &str, key: &str, costs: &str) {
    let root = std::path::Path::new("target/citylife").join(name);
    fs::create_dir_all(&root).unwrap();
    let build = contract();
    let revision = std::env::var("GTT_CITYLIFE_REVISION").unwrap_or_default();
    let tagged = ["HOST", "BUILD", "REVISION"].iter().all(|field| {
        std::env::var(format!("GTT_CITYLIFE_{field}")).is_ok_and(|v| !v.trim().is_empty())
    });
    let paths = std::env::var_os("GTT_CITYLIFE_BASELINES").unwrap_or_default();
    println!("{name} revision={revision:?} {build}; absent baselines unverified");
    for path in std::env::split_paths(&paths).filter(|p| !p.as_os_str().is_empty()) {
        let dir = path.join(name);
        let read = |file: &str| fs::read_to_string(dir.join(file));
        let (Ok(id), Ok(settings), Ok(poses), Ok(table)) = (
            read("revision"),
            read("contract"),
            read("key.tsv"),
            read("costs.tsv"),
        ) else {
            println!("{dir:?}: incomplete baseline, unverified");
            continue;
        };
        assert!(tagged && !id.trim().is_empty(), "missing run provenance");
        assert_ne!(dir.canonicalize().unwrap(), root.canonicalize().unwrap());
        assert!(
            matched((&settings, &poses), (&build, key)),
            "mismatch: {dir:?}"
        );
        println!(
            "{name} {revision} minus {id} ({dir:?}):\n{}",
            deltas(&table, costs)
        );
    }
    fs::write(root.join("contract"), build).unwrap();
    fs::write(root.join("revision"), revision).unwrap();
    fs::write(root.join("key.tsv"), key).unwrap();
    fs::write(root.join("costs.tsv"), costs).unwrap();
}

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    sorted[(sorted.len() * percent).div_ceil(100) - 1]
}

#[test]
fn nearest_rank_keeps_hitches() {
    let mut samples = vec![Duration::from_millis(10); 100];
    samples[95..99].fill(Duration::from_millis(34));
    samples[99] = Duration::from_secs(1);
    assert_eq!(percentile(&samples, 95).as_millis(), 10);
    assert_eq!(percentile(&samples, 99).as_millis(), 34);
    assert_eq!(percentile(&samples, 100).as_secs(), 1);
}

fn report(table: &mut String, mode: &str, label: &str, mut samples: Vec<Duration>) {
    samples.sort_unstable();
    let us = [50, 95, 99, 100].map(|p| percentile(&samples, p).as_micros());
    println!("{label} n={} p50/p95/p99/max us {us:?}", samples.len());
    let [median, p95, p99, max] = us;
    writeln!(table, "{mode}\t{label}\t{median}\t{p95}\t{p99}\t{max}").unwrap();
}

#[test]
#[ignore = "serial release benchmark; GTT_CITYLIFE_TTY=1 writes real frames to an interactive stdout"]
fn crossing_cost() {
    if cfg!(debug_assertions) {
        panic!("use --release");
    }
    let live = std::env::var_os("GTT_CITYLIFE_TTY").is_some_and(|v| v == "1");
    assert!(
        !live || io::stdout().is_terminal(),
        "TTY output requires an interactive terminal and --nocapture"
    );
    let mut key = format!("120x40 tty={live} tick=72400 advance([],3 ticks/frame) pitch=0\n");
    let mut table = String::from("mode\tmetric\tp50_us\tp95_us\tp99_us\tmax_us\n");
    for seats in [1, 2] {
        for glyph in [false, true] {
            // Each case on a fresh thread gets a new thread-local terrain cache.
            let (poses, metrics) = std::thread::spawn(move || measure(seats, glyph, live))
                .join()
                .unwrap();
            key.push_str(&poses);
            table.push_str(&metrics);
        }
    }
    archive("crossing", &key, &table);
}

pub(super) fn crossing_game(seats: usize) -> Game {
    let start = 72_400;
    fixture(start, shots(start)[11], seats)
}

fn measure(seats: usize, glyph: bool, live: bool) -> (String, String) {
    let mode = format!("{seats}p glyph={glyph}");
    let mut poses = String::with_capacity(32_768);
    let mut table = String::new();
    let mut hitch = None;
    let mut crossing_draw = Vec::new();
    let area = Rect::new(0, 0, 120, 40);
    let mut g = crossing_game(seats);
    let mut terminal = Terminal::new(Vec::<u8>::new(), area);
    let mut sim = vec![];
    let mut scene = vec![];
    let mut draw = vec![];
    let mut diff = vec![];
    let mut delivery = vec![];
    let mut mesh = vec![];
    let mut survey = vec![];
    let mut bytes = 0;
    let mut worst = (Duration::ZERO, g.tick, 0.);
    let mut tile = (g.players[0].pos.x / 40.).floor();
    let mut peak_reserved = 0;
    let mut cold = Duration::ZERO;
    let mut streams = Vec::with_capacity(201);
    crate::render::take_stream_counts();
    crate::render::take_near_counts();
    for frame in 0..=200 {
        for _ in 0..3 {
            let now = Instant::now();
            crate::advance(&mut g, &[]);
            sim.push(now.elapsed());
        }
        let x = g.players[0].pos.x;
        let current = (x / 40.).floor();
        terminal.writer_mut().clear();
        let mut elapsed = Duration::ZERO;
        let now = Instant::now();
        terminal
            .draw(|cx| {
                let draw_start = Instant::now();
                paint(cx, area, &g, 0., glyph);
                elapsed = draw_start.elapsed();
            })
            .unwrap();
        let backend = now.elapsed() - elapsed;
        mesh.push(crate::render::take_mesh_time());
        survey.push(crate::render::take_survey_time());
        streams.push((
            g.tick,
            tile != current,
            elapsed,
            crate::render::take_stream_counts(),
            crate::render::take_near_counts(),
        ));
        let data = terminal.writer_mut();
        if live {
            let mut stdout = io::stdout().lock();
            let before = Instant::now();
            stdout.write_all(data).unwrap();
            stdout.flush().unwrap();
            delivery.push(before.elapsed());
        }
        if frame == 0 {
            cold = elapsed;
        } else {
            bytes += data.len();
            draw.push(elapsed);
            diff.push(backend);
            if tile != current {
                crossing_draw.push(elapsed);
                if g.tick == 72_550 {
                    // Pin the crossing on the curved Ridge alignment, not the retired straight line.
                    assert!((x - 40.155445).abs() < 0.01, "hitch pose drift: {x}");
                    hitch = Some(elapsed);
                }
                if elapsed > worst.0 {
                    worst = (elapsed, g.tick, x);
                }
            }
        }
        tile = current;
        // Independent probe; included within draw too, never added to it.
        let before = Instant::now();
        let mut reserved = 0;
        for i in 0..seats {
            let blocks = black_box(crate::scene::blocks(&g, i));
            reserved += blocks.capacity() * size_of::<Block>();
        }
        scene.push(before.elapsed());
        peak_reserved = peak_reserved.max(reserved);
        write!(poses, "{mode}\t{}", g.tick).unwrap();
        for p in &g.players {
            let Pos { x, y, z } = p.pos;
            write!(poses, "\t{x},{y},{z},{},{:?}", p.yaw, p.train).unwrap();
        }
        poses.push('\n');
    }
    let crossings = crossing_draw.len();
    assert!(crossings > 0 && bytes > 0);
    let hitch = hitch.expect("missing tile transition at tick 72550");
    // Report after the drive so stdout cannot give workers extra lead time.
    for (frame, (tick, crossing, elapsed, counts, near)) in streams.into_iter().enumerate() {
        let cold = frame == 0;
        // A missing ticket and a ticket not consumable at draw both call ground().
        let sync = near.not_requested + near.pending;
        if cold
            || crossing
            || counts != [0; 4]
            || near != Default::default()
            || elapsed.as_nanos() * 30 > 1_000_000_000
        {
            println!(
                "stream {mode} tick={tick} crossing={crossing} draw_us={} queued/ready/fallback/inflight={counts:?} cold={cold} near_sync={sync} near={near:?}",
                elapsed.as_micros()
            );
        }
    }
    println!("72550 draw={hitch:?} peak summed scene Vec capacity={peak_reserved} bytes");
    println!(
        "120x40 seats={seats} glyph={glyph} cold draw={cold:?} tile crossings={crossings} worst(draw,tick,x)={worst:?} ANSI bytes/steady frame={}",
        bytes / draw.len()
    );
    let mut record = |label: &str, samples| report(&mut table, &mode, label, samples);
    record("authority", sim);
    record("near terrain mesh cold", vec![mesh.remove(0)]);
    record("near terrain mesh steady", mesh);
    // Cumulative side build time; cold workers overlap one another and near terrain.
    record("horizon mesh cold", vec![survey.remove(0)]);
    record("horizon mesh steady", survey);
    record("scene blocks", scene);
    record("draw including scene and terrain", draw);
    record("BMUX diff/encode to memory", diff);
    record("first draw", vec![cold]);
    record("tile crossings", crossing_draw);
    record("72550 draw", vec![hitch]);
    if live {
        record("stdout write+flush (not terminal FPS)", delivery);
    }
    (poses, table)
}
