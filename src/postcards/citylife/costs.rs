//! K06. Measure the real host and BMUX pipeline, not the capture encoder.
//! Run alone; /usr/bin/time -l on the test binary supplies process peak RSS.
use super::*;
use bmux_tui::terminal::Terminal;
use std::{
    hint::black_box,
    io::{self, IsTerminal, Write as _},
    time::{Duration, Instant},
};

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

fn report(label: &str, mut samples: Vec<Duration>) {
    samples.sort_unstable();
    let us = [50, 95, 99, 100].map(|p| percentile(&samples, p).as_micros());
    println!("{label} n={} p50/p95/p99/max us {us:?}", samples.len());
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
    for seats in [1, 2] {
        for glyph in [false, true] {
            // Each case on a fresh thread gets a new thread-local terrain cache.
            std::thread::spawn(move || measure(seats, glyph, live))
                .join()
                .unwrap();
        }
    }
}

fn measure(seats: usize, glyph: bool, live: bool) {
    let area = Rect::new(0, 0, 120, 40);
    let start = 72_000 + 400;
    let mut g = fixture(start, shots(start)[11], seats);
    let mut terminal = Terminal::new(Vec::<u8>::new(), area);
    let mut sim = vec![];
    let mut scene = vec![];
    let mut draw = vec![];
    let mut diff = vec![];
    let mut delivery = vec![];
    let mut bytes = 0;
    let mut worst = (Duration::ZERO, start, 0.);
    let mut tile = (g.players[0].pos.x / 40.).floor();
    let mut crossings = 0;
    let mut cold = Duration::ZERO;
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
                crossings += 1;
                if elapsed > worst.0 {
                    worst = (elapsed, g.tick, x);
                }
            }
        }
        tile = current;
        // Independent probe; included within draw too, never added to it.
        let before = Instant::now();
        for i in 0..seats {
            black_box(crate::scene::blocks(&g, i));
        }
        scene.push(before.elapsed());
    }
    assert!(crossings > 0 && bytes > 0);
    println!(
        "120x40 seats={seats} glyph={glyph} cold draw={cold:?} tile crossings={crossings} worst(draw,tick,x)={worst:?} ANSI bytes/steady frame={}",
        bytes / draw.len()
    );
    report("authority", sim);
    report("scene blocks", scene);
    report("draw including scene and terrain", draw);
    report("BMUX diff/encode to memory", diff);
    if live {
        report("stdout write+flush (not terminal FPS)", delivery);
    }
}
