//! cargo test --locked --release --no-default-features city::drive::racer::compare_city_racer -- --ignored --nocapture
//! Set RACER_CSV=1 for three-way 30 Hz samples. RACER_GAME_DIR can point to
//! bmux/packages/tui-components/examples/city_racer/game. Uses std f64 instead of libm
//! (last-bit differences possible). No example source is needed for ordinary tests.
use super::*;
use std::io::Write;
use std::process::{Command, Stdio};

// Compile the actual example modules, not a second implementation of the tyres.
// Racer's heading zero is east; rotate east to +z and north to -x (right positive).
const DRIVER: &str = r#"
extern crate self as libm;
fn sqrt(x:f64)->f64 { x.sqrt() }
fn sin(x:f64)->f64 { x.sin() }
fn cos(x:f64)->f64 { x.cos() }
fn ceil(x:f64)->f64 { x.ceil() }
fn floor(x:f64)->f64 { x.floor() }
fn atan2(y:f64,x:f64)->f64 { y.atan2(x) }
fn remainder(x:f64,y:f64)->f64 { x - (x/y).round_ties_even()*y }
use car::{Car, CarId, CarSpec, Role, Controls};
use city::{Surface, Obstacle, ObstacleKind};
use collision::{Ground, Obb, Scratch};
use math::{Vec2, Aabb};
struct Flat(Option<Obstacle>);
impl Ground for Flat {
    fn surface_at(&self, _: Vec2) -> Surface { Surface::Road }
    fn obstacles_near(&self, _: Aabb, out: &mut Vec<u32>) {
        out.clear();
        if self.0.is_some() { out.push(0); }
    }
    fn obstacle(&self, _: u32) -> &Obstacle { self.0.as_ref().unwrap() }
}
fn main() {
    let mut args = std::env::args().skip(1);
    let speed: f64 = args.next().unwrap().parse().unwrap();
    let yaw: f64 = args.next().unwrap().parse().unwrap();
    let matched = args.next().unwrap() == "matched";
    let flat = Flat((yaw != 0.).then(|| Obstacle {
        shape: Obb::new(Vec2::new(0., -4.), Vec2::new(100., 1.), 0.),
        kind: ObstacleKind::Barrier, height: 4.,
    }));
    let mut c = Car::new(CarId(0), Role::Player, CarSpec::compact(), Vec2::ZERO, -yaw);
    c.vel = c.forward() * speed;
    let mut scratch = Scratch::default();
    let mut hits = vec![];
    for arg in args {
        if matched { c.vel = c.vel * (speed / c.speed()); }
        let mut fields = arg.split(',').map(|s| s.parse::<f64>().unwrap());
        let gas = fields.next().unwrap();
        c.controls = Controls { throttle: gas.max(0.), brake: (-gas).max(0.),
            steer: -fields.next().unwrap(), handbrake: fields.next().unwrap() != 0., reverse: false };
        for _ in 0..2 {
            physics::simulate(std::slice::from_mut(&mut c), &flat, 1./60., &mut scratch, &mut hits);
        }
        println!("{} {} {} {} {} {}", c.speed(), -c.steer, -c.ang_vel, -c.drift_angle(), -c.pos.z, c.pos.x);
    }
    assert_eq!(!hits.is_empty(), flat.0.is_some());
}
"#;

fn build_driver() -> std::path::PathBuf {
    let game = std::env::var_os("RACER_GAME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../bmux/packages/tui-components/examples/city_racer/game")
        });
    let game = game
        .canonicalize()
        .unwrap_or_else(|e| panic!("City Racer game directory {}: {e}", game.display()));
    let deps = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    let exe = deps.join(format!(
        "city-racer-{}{}",
        std::process::id(),
        std::env::consts::EXE_SUFFIX
    ));
    let mut rustc = Command::new("rustc")
        .args(["--edition=2024", "-O", "-Adead_code"])
        .arg("-o")
        .arg(&exe)
        .arg("-")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut src = rustc.stdin.take().unwrap();
    for name in ["car", "city", "collision", "math", "physics", "rng"] {
        let path = game.join(format!("{name}.rs"));
        writeln!(src, "#[path={path:?}] mod {name};").unwrap();
    }
    src.write_all(DRIVER.as_bytes()).unwrap();
    drop(src);
    assert!(rustc.wait().unwrap().success());
    exe
}

// Speed, steer, yaw rate, sideslip (zero below 1 m/s like Racer), right, forward.
type Sample = [f32; 6];

fn gtt(s: Spec, speed: f32, yaw: f32, matched: bool, trace: &[Input]) -> Vec<Sample> {
    // Match Racer's synthetic barrier without assuming a particular map edge.
    let scrape = yaw != 0.;
    let start = Pos::default();
    let mut c = Car {
        pos: start,
        speed,
        yaw,
        ..Default::default()
    };
    let mut d = Dynamics::new(&c);
    let road = [Patch {
        y: start.y,
        mu: 1.,
        drag: 0.14,
    }; 4];
    let mut hit = false;
    let mut rows = Vec::new();
    for &input in trace {
        // Matched probes only: restore speed before each 30 Hz command in
        // both engines, preserving sideslip, yaw rate and wheel speed ratios.
        // Record the uncorrected end-of-tick speeds so drift is visible.
        if matched {
            let scale = speed / c.speed.hypot(c.lateral);
            c.speed *= scale;
            c.lateral *= scale;
            for tread in &mut d.tread {
                *tread *= scale;
            }
        }
        let n = substeps(&c);
        for _ in 0..n {
            // Negative pedal means service brake here, never select reverse.
            if input.forward < 0. && c.speed == 0. {
                break;
            }
            let old = c.clone();
            advance(&mut c, &mut d, s, input, road, DT / n as f32);
            if scrape {
                let before = c.yaw_rate;
                wall(&mut c, &old, s, &[], |p| p.x >= 3.);
                hit |= c.yaw_rate != before;
            }
        }
        let v = c.speed.hypot(c.lateral);
        let slip = if v < 1. { 0. } else { c.lateral.atan2(c.speed) };
        rows.push([v, c.steer, c.yaw_rate, slip, c.pos.x - start.x, c.pos.z]);
    }
    assert_eq!(hit, scrape);
    rows
}

// One second right, then one second left. Measure sign changes from the
// command edge, not from the beginning of the run (30 Hz resolution).
fn report_turn(case: &str, model: &str, speed: f32, rows: &[Sample], racer: &[Sample]) {
    let (right, left) = rows.split_at(30);
    let reverse = |column: usize| {
        if right[29][column] <= 0.01 {
            return "no right response".to_owned();
        }
        left.iter().position(|r| r[column] < -0.01).map_or_else(
            || "not reversed".to_owned(),
            |t| format!("{:.1}ms", (t + 1) as f32 * DT * 1000.),
        )
    };
    let mae = |column: usize| {
        rows.iter()
            .zip(racer)
            .map(|(r, reference)| (r[column] - reference[column]).abs())
            .sum::<f32>()
            / rows.len() as f32
    };
    let drift = rows
        .iter()
        .map(|r| (r[0] - speed).abs())
        .fold(0_f32, f32::max);
    eprintln!(
        "{case} {model}: target={speed}m/s max_tick_delta={drift:.3}m/s yaw@200ms={:.3}rad/s yaw@1s={:.3}rad/s right@1s={:.2}m slip@1s={:.3}rad reverse_steer={} reverse_yaw={} Racer_MAE(yaw,slip)={:.3}rad/s,{:.3}rad",
        right[5][2],
        right[29][2],
        right[29][4],
        right[29][3],
        reverse(1),
        reverse(2),
        mae(2),
        mae(3)
    );
}

#[test]
#[ignore = "requires City Racer sources and rustc"]
fn compare_city_racer() {
    assert_eq!(DT, 1. / 30.);
    let exe = build_driver();
    let csv = std::env::var_os("RACER_CSV").is_some();
    if csv {
        println!("case,model,tick,pedal,right,handbrake,mps,steer_rad,yaw_rad_s,slip_rad,x_m,z_m");
    }
    let street = spec(0);
    let mut s = street;
    s.mode = handling::Mode::Simulation;
    for (case, speed, ticks) in [
        ("matched_5", 5., 60),
        ("matched_15", 15., 60),
        ("matched_25", 25., 60),
        ("launch_coast_brake", 0., 360),
        ("stop", 18., 120),
        ("circle", 5., 300),
        ("slalom", 15., 180),
        ("corner", 13., 150),
        ("lane_change", 18., 105),
        ("handbrake", 15., 150),
        ("wall", 15., 90),
    ] {
        let matched = case.starts_with("matched_");
        let yaw = if case == "wall" { 0.18 } else { 0. };
        let mut trace = Vec::new();
        for t in 0..ticks {
            let (forward, turn) = match case {
                _ if matched => (0., if t < 30 { 0.65 } else { -0.65 }),
                "launch_coast_brake" if t < 150 => (1., 0.),
                "launch_coast_brake" if t < 210 => (0., 0.),
                "launch_coast_brake" | "stop" => (-1., 0.),
                "circle" => (0.18, 1.),
                "slalom" => (0.25, if t / 30 % 2 == 0 { 0.65 } else { -0.65 }),
                "corner" => (0.25, 0.35),
                "lane_change" if t < 15 => (0., 0.65),
                "lane_change" if t < 30 => (0., -0.65),
                "handbrake" if t < 24 => (0., 0.8),
                _ => (0., 0.),
            };
            trace.push(Input {
                forward,
                turn,
                handbrake: case == "handbrake" && (9..24).contains(&t),
                ..Default::default()
            });
        }
        let out = Command::new(&exe)
            .args([speed.to_string(), yaw.to_string()])
            .arg(if matched { "matched" } else { "free" })
            .args(
                trace
                    .iter()
                    .map(|i| format!("{},{},{}", i.forward, i.turn, u8::from(i.handbrake))),
            )
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let racer: Vec<Sample> = std::str::from_utf8(&out.stdout)
            .unwrap()
            .lines()
            .map(|line| {
                line.split_whitespace()
                    .map(|x| x.parse::<f32>().unwrap())
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap()
            })
            .collect();
        let old = gtt(s, speed, yaw, matched, &trace);
        let new = gtt(street, speed, yaw, matched, &trace);
        assert_eq!(racer.len(), trace.len());
        for (model, rows) in [("GTT", &old), ("Street", &new), ("Racer", &racer)] {
            assert_eq!(rows.len(), trace.len());
            let mut peak = [0_f32; 4];
            for (t, (&[v, steer, rate, slip, x, z], i)) in rows.iter().zip(&trace).enumerate() {
                assert!(rows[t].iter().all(|x| x.is_finite()));
                for (p, value) in peak.iter_mut().zip([v, steer, rate, slip]) {
                    *p = p.max(value.abs());
                }
                if csv {
                    println!(
                        "{case},{model},{},{},{},{},{v},{steer},{rate},{slip},{x},{z}",
                        t + 1,
                        i.forward,
                        i.turn,
                        i.handbrake
                    );
                }
            }
            // Simulation response, not keyboard/display latency. First sample
            // above 0.01 rad/s yaw or 0.05 m/s speed delta from command onset.
            let latency = if case == "wall" {
                "n/a".to_owned()
            } else {
                let ticks = rows
                    .iter()
                    .position(|r| {
                        if trace[0].turn != 0. {
                            r[2].abs() > 0.01
                        } else {
                            (r[0] - speed).abs() > 0.05
                        }
                    })
                    .unwrap()
                    + 1;
                format!("{:.1}ms", ticks as f32 * DT * 1000.)
            };
            let end = rows.last().unwrap();
            eprintln!(
                "{case} {model}: peak |v,steer,yaw/s,slip|={peak:.3?} end v={:.2} x,z={:.2},{:.2} response={latency}",
                end[0], end[4], end[5]
            );
            if matched {
                report_turn(case, model, speed, rows, &racer);
            }
            if let Some(b) = trace.iter().position(|i| i.forward < 0.) {
                let origin = if b == 0 { 0. } else { rows[b - 1][5] };
                let stop = rows[b..]
                    .iter()
                    .find(|r| r[0] < 0.15)
                    .expect("failed to stop");
                eprintln!("{case} {model}: brake distance {:.2}m", stop[5] - origin);
            }
        }
    }
    std::fs::remove_file(exe).unwrap();
}
