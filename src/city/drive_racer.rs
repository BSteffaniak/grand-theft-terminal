//! cargo test --locked --release --no-default-features city::drive::racer::compare_city_racer -- --ignored --nocapture
//! Set RACER_CSV=1 for paired 30 Hz samples. Uses std f64 instead of libm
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
    let flat = Flat((yaw != 0.).then(|| Obstacle {
        shape: Obb::new(Vec2::new(0., -4.), Vec2::new(100., 1.), 0.),
        kind: ObstacleKind::Barrier, height: 4.,
    }));
    let mut c = Car::new(CarId(0), Role::Player, CarSpec::compact(), Vec2::ZERO, -yaw);
    c.vel = c.forward() * speed;
    let mut scratch = Scratch::default();
    let mut hits = vec![];
    for arg in args {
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
    let game = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../bmux/packages/tui-components/examples/city_racer/game");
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

fn gtt(speed: f32, yaw: f32, trace: &[Input]) -> Vec<Sample> {
    // Translate the synthetic plane above scenery so only the production
    // x=4960 world boundary can collide, 3 m to the right of the start.
    let scrape = yaw != 0.;
    let start = if scrape {
        Pos::new(4957., 1000., 0.)
    } else {
        Pos::default()
    };
    let mut c = Car {
        pos: start,
        speed,
        yaw,
        ..Default::default()
    };
    let mut d = Dynamics::new(&c);
    let s = spec(0);
    let road = [Patch {
        y: start.y,
        mu: 1.,
        drag: 0.14,
    }; 4];
    let mut hit = false;
    let mut rows = Vec::new();
    for &input in trace {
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
                wall(&mut c, &old, s, &[]);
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

#[test]
#[ignore = "requires sibling bmux City Racer sources and rustc"]
fn compare_city_racer() {
    assert_eq!(DT, 1. / 30.);
    let exe = build_driver();
    let csv = std::env::var_os("RACER_CSV").is_some();
    if csv {
        println!("case,model,tick,pedal,right,handbrake,mps,steer_rad,yaw_rad_s,slip_rad,x_m,z_m");
    }
    for (case, speed, ticks) in [
        ("launch_coast_brake", 0., 360),
        ("stop", 18., 120),
        ("circle", 5., 300),
        ("slalom", 15., 180),
        ("corner", 13., 150),
        ("lane_change", 18., 105),
        ("handbrake", 15., 150),
        ("wall", 15., 90),
    ] {
        let yaw = if case == "wall" { 0.18 } else { 0. };
        let mut trace = Vec::new();
        for t in 0..ticks {
            let (forward, turn) = match case {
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
        for (model, rows) in [("GTT", gtt(speed, yaw, &trace)), ("Racer", racer)] {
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
