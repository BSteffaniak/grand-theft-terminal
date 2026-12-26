//! Wire with `mod perf_tour;` in postcards.rs in both checkouts. Run alone:
//! cargo test --offline --locked --release -j2 --bin gtt postcards::perf_tour -- --include-ignored --nocapture --test-threads=1
//! GTT_TOUR_{REPS,FRAMES,SIZE,MODE,OUT} default to 2,60,120x40,both,target/perf-tour.
//! GTT_TOUR_CASE=idle_chase or idle_spawn runs just that view from tick zero
//! with default inputs (300 frames unless GTT_TOUR_FRAMES overrides it).
//! MODE = solid | glyph | both (unchanged cell digests) | picture | all.
//! GTT_TOUR_BYTES=1 adds bytes.tsv for solid/glyph, keyed like frames.tsv.
//! Counts cover BMUX's exact in-memory delta after each draw (before PTY delivery),
//! outside timing. Compare like ticks with matching parity.tsv across revisions;
//! for solid vs glyph match state, not visual. Filter frame > 0 for warm means.
//! Picture measures BMUX frame production, not native presentation or ANSI
//! encoding. It requires supersampling (at most 80,000 cells per view).
//! Compare parity.tsv byte for byte with the same
//! toolchain, dependencies, size, frames and modes. Reps must agree internally.
//! One authority tick and one terminal frame at 30 Hz, unpaced. Cold = first
//! frame on a fresh thread/terminal (not process startup or global caches).
//! Cell times include BMUX diff/encode to memory, not TTY delivery, fixture creation,
//! input scripting, parity probes or report I/O. No changes to Game after setup
//! except through advance. Multiplayer measures local authority, not sockets.
//! GTT_TOUR_CPU=1 on macOS also writes cpu.tsv (join frames.tsv on the first
//! six fields for wall times). CPU is the replay thread only, excluding worker
//! compute and waits. Renderer stages are subsets of paint, summed over seats;
//! near/far are subsets of terrain (tile loop and horizon draw respectively,
//! including synchronous cache misses); picture frames have no terminal backend. Probes stop before hashing.
use super::*;
use bmux_tui::{
    image::{ImageContribution, ImagePayload},
    native_picture::PictureCapabilities,
    paint::LocalRect,
    terminal::Terminal,
};
use render::tour_cpu;
use std::{
    env,
    fmt::Write,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    time::Instant,
};

mod wire;

const TOUR: [&str; 24] = [
    "idle_spawn",
    "camera",
    "downtown_walk",
    "downtown_drive",
    "highway_speed",
    "sunhaven",
    "canyon",
    "mountains",
    "helicopter",
    "high_flight",
    "climb",
    "roof",
    "interior",
    "lift",
    "rail",
    "sea",
    "storm",
    "encounter",
    "collision",
    "atlas",
    "split_near",
    "split_far",
    "vehicle_transitions",
    "multiplayer",
];

// Hash the actual wire-shaped JSON bytes, not rounded poses or selected fields.
fn state(g: &Game) -> u64 {
    let mut hash = DefaultHasher::new();
    hash.write(&serde_json::to_vec(g).unwrap());
    hash.finish()
}

// Logical cells, not intern keys or the last ANSI delta. Include glyph boundaries,
// wide continuations and all style channels even on apparently blank cells.
fn visual(buf: &Buffer) -> u64 {
    let mut hash = DefaultHasher::new();
    (buf.area().width, buf.area().height).hash(&mut hash);
    for cell in buf.cells() {
        cell.symbol.as_str().hash(&mut hash);
        cell.width().hash(&mut hash);
        cell.style.hash(&mut hash);
    }
    hash.finish()
}

// Pre-composition parity: hash fallback cells and ordered image operations,
// not pointer identities, upload deltas or a sample of the supersampled RGB.
fn picture_visual(frame: &Frame<'_>) -> u64 {
    let mut hash = DefaultHasher::new();
    let rect = |r: Rect| (r.x, r.y, r.width, r.height);
    visual(frame.buffer()).hash(&mut hash);
    frame.images_declared().hash(&mut hash);
    frame.images().len().hash(&mut hash);
    for op in frame.images() {
        std::mem::discriminant(op).hash(&mut hash);
        match op {
            ImageContribution::Remove(key) => key.as_str().hash(&mut hash),
            ImageContribution::Present(p) => {
                p.key.as_str().hash(&mut hash);
                rect(p.destination).hash(&mut hash);
                rect(p.clip).hash(&mut hash);
                p.allocation
                    .map(|a| (a.x, a.y, a.width, a.height))
                    .hash(&mut hash);
                (p.fit as u8, p.lifecycle as u8, p.z).hash(&mut hash);
                std::mem::discriminant(&p.payload).hash(&mut hash);
                let (bytes, width, height) = match &p.payload {
                    ImagePayload::Pixels {
                        bytes,
                        width,
                        height,
                        format,
                    } => {
                        (*format as u8).hash(&mut hash);
                        (bytes, width, height)
                    }
                    ImagePayload::Png {
                        bytes,
                        width,
                        height,
                    } => (bytes, width, height),
                };
                (width, height, bytes.as_ref()).hash(&mut hash);
            }
        }
    }
    frame.occlusions().len().hash(&mut hash);
    for &(before, area) in frame.occlusions() {
        (before, rect(area)).hash(&mut hash);
    }
    hash.finish()
}

fn picture_frame<'a>(buffer: &'a mut Buffer, g: &Game, case: &str, i: usize) -> Frame<'a> {
    let area = buffer.area();
    buffer.reset(area);
    let mut frame = Frame::new(buffer);
    frame.set_picture_capabilities(PictureCapabilities::CELLS_ONLY.with_pixel_fallback(true));
    let mut cx = PaintCx::new(&mut frame);
    cx.declare_images();
    // Exercise a partial clip without changing the camera's allocation.
    if case == "camera" {
        cx.with_child(
            0,
            0,
            LocalRect::new(1, 1, area.width - 2, area.height - 2),
            |cx| paint_frame(cx, area, g, case, i, false),
        );
    } else {
        paint_frame(&mut cx, area, g, case, i, false);
    }
    frame
}

#[derive(Clone, Copy, Debug)]
struct Sample {
    tick: u64,
    state: u64,
    visual: u64,
    sim: u128,
    paint: u128,
    total: u128,
    cpu: Option<tour_cpu::Times>,
    bytes: Option<wire::Bytes>,
}

impl Sample {
    fn parity(self) -> (u64, u64, u64) {
        (self.tick, self.state, self.visual)
    }
}

fn replay(
    case: &str,
    area: Rect,
    mode: &str,
    frames: usize,
    profile: bool,
    classify: bool,
) -> Vec<Sample> {
    replay_observed(case, area, mode, frames, profile, classify, |_| {})
}

fn replay_observed(
    case: &str,
    area: Rect,
    mode: &str,
    frames: usize,
    profile: bool,
    classify: bool,
    mut observe: impl FnMut(&[u8]),
) -> Vec<Sample> {
    let mut g = fixture(case);
    let mut terminal = Terminal::new(Vec::<u8>::new(), area);
    let mut pictures = (mode == "picture").then(|| Buffer::empty(area));
    let mut samples = Vec::with_capacity(frames);
    for frame in 0..frames {
        let inputs = controls(case, frame, g.players.len());
        terminal.writer_mut().clear();
        if profile {
            tour_cpu::begin();
        }
        let start = Instant::now();
        crate::advance(&mut g, &inputs);
        let sim = start.elapsed().as_nanos();
        tour_cpu::lap(|t, ns| t.sim += ns);
        let (paint, total, cpu, digest) = if let Some(buf) = &mut pictures {
            let draw = Instant::now();
            let picture = picture_frame(buf, &g, case, frame);
            let paint = draw.elapsed().as_nanos();
            let total = start.elapsed().as_nanos();
            tour_cpu::lap(|t, ns| t.paint += ns);
            let cpu = tour_cpu::finish();
            let seats = if case.starts_with("split_") { 2 } else { 1 };
            assert_eq!(
                picture.images().len(),
                seats,
                "{case}: missing picture; check pixel budget"
            );
            for op in picture.images() {
                let ImageContribution::Present(p) = op else {
                    panic!("{case}: unexpected image removal")
                };
                assert!(!p.clip.is_empty());
                assert!(
                    matches!(&p.payload, ImagePayload::Pixels { bytes, .. } if !bytes.is_empty())
                );
            }
            (paint, total, cpu, picture_visual(&picture))
        } else {
            let mut paint = 0;
            terminal
                .draw(|cx| {
                    tour_cpu::lap(|t, ns| t.backend += ns);
                    let draw = Instant::now();
                    paint_frame(cx, area, &g, case, frame, mode == "glyph");
                    paint = draw.elapsed().as_nanos();
                    tour_cpu::lap(|t, ns| t.paint += ns);
                })
                .unwrap();
            let total = start.elapsed().as_nanos();
            tour_cpu::lap(|t, ns| t.backend += ns);
            (
                paint,
                total,
                tour_cpu::finish(),
                visual(terminal.retained_buffer().unwrap()),
            )
        };
        observe(terminal.writer());
        samples.push(Sample {
            tick: g.tick,
            state: state(&g),
            visual: digest,
            bytes: (classify && pictures.is_none()).then(|| wire::classify(terminal.writer_mut())),
            cpu,
            sim,
            paint,
            total,
        });
    }
    samples
}

fn distribution(mut times: Vec<u128>) -> ([u128; 4], usize, usize) {
    times.sort_unstable();
    let ranks = [50, 95, 99, 100].map(|p| times[(times.len() * p).div_ceil(100) - 1]);
    let misses = |hz: u128| {
        times
            .iter()
            .filter(|&&ns| ns * hz > 1_000_000_000u128)
            .count()
    };
    (ranks, misses(30), misses(60))
}

#[test]
#[ignore = "world tour timing and parity; run in isolation"]
fn world_tour() {
    let setting = |key, fallback: &str| {
        env::var(format!("GTT_TOUR_{key}")).unwrap_or_else(|_| fallback.into())
    };
    let reps: usize = setting("REPS", "2").parse().unwrap();
    let cases: &[&str] = match setting("CASE", "").as_str() {
        "" => &TOUR,
        "idle_chase" => &["idle_chase"],
        "idle_spawn" => &["idle_spawn"],
        _ => panic!("GTT_TOUR_CASE must be idle_chase or idle_spawn"),
    };
    let default_frames = if cases.len() == 1 { "300" } else { "60" };
    let frames: usize = setting("FRAMES", default_frames).parse().unwrap();
    let size = setting("SIZE", "120x40");
    let (w, h) = size.split_once('x').unwrap();
    let area = Rect::new(0, 0, w.parse().unwrap(), h.parse().unwrap());
    assert!(reps > 0 && frames >= 2 && area.width >= 48 && area.height >= 8);
    let modes: &[&str] = match setting("MODE", "both").as_str() {
        "solid" => &["solid"],
        "glyph" => &["glyph"],
        "both" => &["solid", "glyph"],
        "picture" => &["picture"],
        "all" => &["solid", "glyph", "picture"],
        _ => panic!("GTT_TOUR_MODE must be solid, glyph, both, picture or all"),
    };
    let out = PathBuf::from(setting("OUT", "target/perf-tour"));
    let mut parity = String::from("size\tmode\tcase\tframe\ttick\tstate\tvisual\n");
    let profile = match setting("CPU", "0").as_str() {
        "0" => false,
        "1" if cfg!(target_os = "macos") => true,
        _ => panic!("GTT_TOUR_CPU must be 0 or 1 (macOS only)"),
    };
    let classify = match setting("BYTES", "0").as_str() {
        "0" => false,
        "1" => true,
        _ => panic!("GTT_TOUR_BYTES must be 0 or 1"),
    };
    let mut warm = std::collections::BTreeMap::<&str, (usize, wire::Bytes)>::new();
    let mut byte_rows = String::from(concat!(
        "size\tmode\tcase\trep\tframe\ttick",
        "\tsgr_bytes\tcursor_bytes\ttext_bytes\tother_bytes\ttotal_bytes\n"
    ));
    let mut cpu_rows = String::from(concat!(
        "size\tmode\tcase\trep\tframe\ttick\tsim_ns\tpaint_ns\tbackend_ns\ttotal_ns",
        "\tscene_ns\tterrain_ns\tobjects_ns\tlighting_ns\tconversion_ns\tnear_ns\tfar_ns\n"
    ));
    let mut raw = String::from(
        "size\tmode\tcase\trep\tframe\ttick\tsim_ns\tpaint_ns\tbackend_ns\ttotal_ns\n",
    );
    let mut summary = String::from(
        "size\tmode\tcase\tphase\tn\tp50_ns\tp95_ns\tp99_ns\tmax_ns\tmiss30\tmiss60\n",
    );
    for &case in cases {
        let mut authority = Vec::new();
        for &mode in modes {
            let key = format!("{size}\t{mode}\t{case}");
            let mut reference = Vec::new();
            let mut phases = [Vec::new(), Vec::new()];
            for rep in 0..reps {
                let samples =
                    std::thread::spawn(move || replay(case, area, mode, frames, profile, classify))
                        .join()
                        .unwrap();
                for (i, s) in samples.into_iter().enumerate() {
                    if rep == 0 {
                        if authority.len() == i {
                            authority.push(s.state);
                        }
                        assert_eq!(authority[i], s.state, "mode drift {key} frame {i}");
                        reference.push((s.parity(), s.bytes));
                        writeln!(
                            parity,
                            "{key}\t{i}\t{}\t{:016x}\t{:016x}",
                            s.tick, s.state, s.visual
                        )
                        .unwrap();
                    } else {
                        assert_eq!(
                            reference[i],
                            (s.parity(), s.bytes),
                            "{key} rep {rep} frame {i}"
                        );
                    }
                    if let Some(b) = s.bytes {
                        if i != 0 {
                            let (n, sum) = warm.entry(mode).or_default();
                            *n += 1;
                            sum.sgr += b.sgr;
                            sum.cursor += b.cursor;
                            sum.text += b.text;
                            sum.other += b.other;
                        }
                        writeln!(
                            byte_rows,
                            "{key}\t{rep}\t{i}\t{}\t{}\t{}\t{}\t{}\t{}",
                            s.tick,
                            b.sgr,
                            b.cursor,
                            b.text,
                            b.other,
                            b.total()
                        )
                        .unwrap();
                    }
                    if let Some(c) = s.cpu {
                        writeln!(
                            cpu_rows,
                            "{key}\t{rep}\t{i}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                            s.tick,
                            c.sim,
                            c.paint,
                            c.backend,
                            c.total(),
                            c.scene,
                            c.terrain,
                            c.objects,
                            c.lighting,
                            c.conversion,
                            c.near,
                            c.far
                        )
                        .unwrap();
                    }
                    phases[usize::from(i != 0)].push(s.total);
                    writeln!(
                        raw,
                        "{key}\t{rep}\t{i}\t{}\t{}\t{}\t{}\t{}",
                        s.tick,
                        s.sim,
                        s.paint,
                        s.total - s.sim - s.paint,
                        s.total
                    )
                    .unwrap();
                }
            }
            for (phase, times) in ["cold", "warm"].into_iter().zip(phases) {
                let n = times.len();
                let ([p50, p95, p99, max], a, b) = distribution(times);
                writeln!(
                    summary,
                    "{key}\t{phase}\t{n}\t{p50}\t{p95}\t{p99}\t{max}\t{a}\t{b}"
                )
                .unwrap();
            }
        }
    }
    fs::create_dir_all(&out).unwrap();
    if classify {
        fs::write(out.join("bytes.tsv"), byte_rows).unwrap();
        for (mode, (n, sum)) in warm {
            let mean = |bytes: usize| bytes as f64 / n as f64;
            println!(
                "{mode} warm bytes/frame n={n} sgr={:.2} cursor={:.2} text={:.2} other={:.2} total={:.2}",
                mean(sum.sgr),
                mean(sum.cursor),
                mean(sum.text),
                mean(sum.other),
                mean(sum.total())
            );
        }
    }
    if profile {
        fs::write(out.join("cpu.tsv"), cpu_rows).unwrap();
    }
    fs::write(out.join("frames.tsv"), raw).unwrap();
    fs::write(out.join("summary.tsv"), &summary).unwrap();
    fs::write(out.join("parity.tsv"), parity).unwrap();
    println!("{out:?}\n{summary}");
}

#[test]
#[ignore = "world tour opt-in parity check; run in isolation"]
fn byte_probe_parity() {
    for mode in ["solid", "glyph", "picture"] {
        let run = |enabled| {
            std::thread::spawn(move || {
                replay(
                    "idle_spawn",
                    Rect::new(0, 0, 120, 40),
                    mode,
                    3,
                    false,
                    enabled,
                )
            })
            .join()
            .unwrap()
        };
        for (plain, measured) in run(false).into_iter().zip(run(true)) {
            assert_eq!(plain.parity(), measured.parity(), "{mode}");
            assert!(plain.bytes.is_none());
            assert_eq!(measured.bytes.is_some(), mode != "picture");
        }
    }
}

#[test]
fn picture_parity_controls() {
    use bmux_tui::image::{ImageFit, ImageKey, ImageLifecycle, ImagePixelFormat, ImagePlacement};
    let area = Rect::new(0, 0, 3, 2);
    let digest = |last: u8, clip: Rect, mask: bool| {
        let mut buffer = Buffer::empty(area);
        let mut frame = Frame::new(&mut buffer);
        let mut cx = PaintCx::new(&mut frame);
        cx.declare_images();
        cx.push_image(ImageContribution::Present(ImagePlacement {
            key: ImageKey::new("view"),
            destination: area,
            clip,
            allocation: Some(area.into()),
            fit: ImageFit::Stretch,
            lifecycle: ImageLifecycle::Frame,
            z: 0,
            payload: ImagePayload::Pixels {
                bytes: vec![1, 2, 3, 4, 5, last].into(),
                width: 2,
                height: 1,
                format: ImagePixelFormat::Rgb8,
            },
        }));
        if mask {
            cx.occlude_images(LocalRect::new(0, 0, 1, 1));
        }
        picture_visual(&frame)
    };
    let original = digest(6, area, false);
    assert_eq!(original, digest(6, area, false));
    assert_ne!(original, digest(7, area, false));
    assert_ne!(original, digest(6, Rect::new(1, 0, 2, 2), false));
    assert_ne!(original, digest(6, area, true));
}

/// The library draws on the CPU what the classic renderer does, bit for bit: cells, glyphs and
/// pictures, by day and night, indoors, in the storm and on a split screen. (`world_tour` shows
/// it for every place: run it with both and compare parity.tsv.)
#[test]
fn the_library_draws_the_classic_picture() {
    use crate::stage::{CHOSEN, Renderer};
    let drawn = |renderer, case: &'static str, mode: &'static str| {
        std::thread::spawn(move || {
            CHOSEN.set(Some(renderer));
            let area = Rect::new(0, 0, 96, 32);
            let mut game = fixture(case);
            let mut buffer = Buffer::empty(area);
            let mut frames = Vec::new();
            for frame in 0..4 {
                let inputs = controls(case, frame, game.players.len());
                crate::advance(&mut game, &inputs);
                if mode == "picture" {
                    let picture = picture_frame(&mut buffer, &game, case, frame);
                    frames.extend(picture.images().iter().map(|image| {
                        let ImageContribution::Present(p) = image else {
                            panic!("{case}: no picture")
                        };
                        let ImagePayload::Pixels { bytes, format, .. } = &p.payload else {
                            panic!("{case}: no pixels")
                        };
                        let pixels = bytes.chunks_exact(format.bytes_per_pixel());
                        pixels.flat_map(|p| [p[0], p[1], p[2]]).collect::<Vec<_>>()
                    }));
                } else {
                    buffer.reset(area);
                    let mut target = Frame::new(&mut buffer);
                    let mut cx = PaintCx::new(&mut target);
                    paint_frame(&mut cx, area, &game, case, frame, mode == "glyph");
                    drop(target);
                    frames.push(visual(&buffer).to_le_bytes().to_vec());
                }
            }
            frames
        })
        .join()
        .unwrap()
    };
    for case in ["downtown_drive", "interior", "sea", "storm", "split_near"] {
        for mode in ["solid", "glyph", "picture"] {
            let [classic, library] =
                [Renderer::Classic, Renderer::Cpu].map(|r| drawn(r, case, mode));
            assert!(!classic.is_empty());
            assert!(classic == library, "{case}, {mode}");
        }
    }
}

#[test]
fn picture_camera_keeps_unclipped_destination() {
    let area = Rect::new(0, 0, 81, 24);
    let mut buffer = Buffer::empty(area);
    let frame = picture_frame(&mut buffer, &fixture("camera"), "camera", 0);
    let [ImageContribution::Present(p)] = frame.images() else {
        panic!("missing camera picture")
    };
    assert_eq!(p.destination, area);
    assert_eq!(p.clip, Rect::new(1, 1, 79, 22));
}

#[test]
fn parity_controls() {
    let mut g = crate::fresh(2);
    let before = state(&g);
    g.players[1].yaw = f32::from_bits(g.players[1].yaw.to_bits() + 1);
    assert_ne!(before, state(&g));
    let mut b = Buffer::empty(Rect::new(0, 0, 2, 1));
    let p = Point::new(1, 0);
    let blank = visual(&b);
    b.set_cell(p, "X", Default::default());
    let x = visual(&b);
    assert_ne!(blank, x);
    b.set_cell(
        p,
        "X",
        bmux_tui::style::Style {
            bg: Some(bmux_tui::style::Color::Rgb(0, 0, 1)),
            ..Default::default()
        },
    );
    assert_ne!(x, visual(&b));
    let s = Sample {
        tick: 1,
        state: before,
        visual: x,
        sim: 1,
        paint: 2,
        total: 4,
        cpu: None,
        bytes: None,
    };
    assert_eq!(
        s.parity(),
        Sample {
            sim: 9,
            paint: 13,
            total: 30,
            cpu: Some(tour_cpu::Times {
                paint: 7,
                ..Default::default()
            }),
            ..s
        }
        .parity()
    );
    assert_eq!(
        distribution(vec![33_333_334, 16_666_666, 33_333_333]),
        ([33_333_333, 33_333_334, 33_333_334, 33_333_334], 1, 2)
    );
}

fn ground(x: f32, z: f32) -> Pos {
    Pos::new(x, world::height(x, z), z)
}

// Same street-facing masonry selection as journey::city_surveys. Search only
// at fixture time, never correct the trajectory after the player jumps.
fn climb_wall() -> (Pos, f32) {
    let near = ground(3200., -6500.);
    for (_, door) in world::urban::door_inventory().filter(|(_, p)| p.dist(near) < 350.) {
        let Some(path) = world::urban::street_exit(door) else {
            continue;
        };
        let Some(q) = path.iter().find(|p| p.dist(door) > 1.) else {
            continue;
        };
        let yaw = (door.x - q.x).atan2(door.z - q.z);
        let (s, c) = yaw.sin_cos();
        let at = |d: f32| Pos::new(door.x + 4. * c + d * s, door.y, door.z - 4. * s + d * c);
        if let Some(y) = world::roof(at(0.2))
            && (9. ..30.).contains(&(y - door.y))
            && world::roof(at(-0.2)).is_none()
            && world::roof(at(3.)) == Some(y)
        {
            let p = at(-1.4);
            return (ground(p.x, p.z), yaw);
        }
    }
    panic!("no Sunhaven climbing frontage")
}

fn paint_frame(
    cx: &mut PaintCx<'_, '_>,
    area: Rect,
    g: &Game,
    case: &str,
    frame: usize,
    glyph: bool,
) {
    let seats = if case.starts_with("split_") { 2 } else { 1 };
    for seat in 0..seats {
        let x = area.width * seat / seats;
        let end = if seat + 1 == seats {
            area.width
        } else {
            area.width / 2
        };
        let view = Rect::new(x, 0, end - x, area.height);
        let mut look = Look::default();
        if case == "camera" {
            let a = frame as f32 * 0.095;
            look.yaw = 2.8 * a.sin();
            look.pitch = 0.45 * a.cos();
            look.zoom = 1.2 + 0.2 * a.sin();
        } else if case == "high_flight" {
            look.pitch = -0.65;
        }
        render::draw_look(
            cx,
            view,
            g,
            seat as usize,
            glyph,
            !matches!(
                case,
                "idle_chase" | "downtown_drive" | "collision" | "helicopter" | "climb"
            ),
            look,
        );
    }
    // client::atlas is private. Exercise the real live route and floor survey
    // over the street view, not the private client panel or a baked map.
    if case == "atlas" {
        let p = g.players[0].pos;
        let floor = world::AtlasFloor::at(p).unwrap();
        let (w, d) = floor.size();
        let xy = |x: f32, z: f32| {
            (
                ((0.5 + x / w) * (area.width - 1) as f32).round() as i32,
                ((0.5 - z / d) * (area.height - 1) as f32).round() as i32,
            )
        };
        let style = bmux_tui::style::Style {
            fg: Some(bmux_tui::style::Color::Rgb(255, 223, 135)),
            ..Default::default()
        };
        floor.survey(|x, z, w, d, kind| {
            let (left, bottom) = xy(x - w / 2., z - d / 2.);
            let (right, top) = xy(x + w / 2., z + d / 2.);
            for y in top..=bottom {
                for x in left..=right {
                    cx.replace_cell(
                        x,
                        i64::from(y),
                        if kind == world::Feature::Wall {
                            "#"
                        } else {
                            "+"
                        },
                        style,
                    );
                }
            }
        });
        let next = floor
            .navigate_live(p, g, false, None, false)
            .and_then(|(_, q)| q);
        for (q, ch) in [(next, "*"), (Some(p), "@")] {
            if let Some(q) = q {
                let q = floor.local(q);
                let (x, y) = xy(q.x, q.z);
                cx.replace_cell(x, i64::from(y), ch, style);
            }
        }
    }
}

fn fixture(case: &str) -> Game {
    use std::f32::consts::{FRAC_PI_2, PI};
    let seats = match case {
        "split_near" | "split_far" => 2,
        "multiplayer" => 8,
        _ => 1,
    };
    let mut g = crate::fresh(seats);
    g.tick = DAY;
    let p = &mut g.players[0];
    (p.pos, p.yaw) = match case {
        "idle_spawn" | "idle_chase" => {
            g.tick = 0;
            return g;
        }
        "atlas" | "interior" => return g,
        "camera" | "downtown_walk" => (ground(2., 67.), 0.),
        "sunhaven" => (ground(3200., -6500.), 0.),
        "canyon" => (ground(-6710., 2630.), 380f32.atan2(160.)),
        "mountains" => (ground(-3730., 2660.), 1.8),
        "downtown_drive" | "highway_speed" | "collision" | "vehicle_transitions" => {
            let (pos, yaw, speed) = match case {
                "highway_speed" => (ground(-4830., -16.), -FRAC_PI_2, 42.),
                "collision" => (ground(12., 17.8), 0., 10.),
                _ => (
                    ground(2., 132.),
                    0.,
                    if case == "downtown_drive" { 14. } else { 0. },
                ),
            };
            g.cars[2] = Car {
                pos,
                yaw,
                speed,
                color: g.cars[2].color,
                ..Default::default()
            };
            if case == "vehicle_transitions" {
                (ground(3.6, 132.), yaw)
            } else {
                p.car = Some(2);
                (pos, yaw)
            }
        }
        "helicopter" => (Pos::new(24., world::roof(world::spawn()).unwrap(), 27.), 0.),
        "high_flight" => {
            // Airborne Petrel save, already at cruise (speed in tenths of m/s).
            for (key, n) in [("mode", 2), ("origin", 1), ("speed", 1000), ("nav", 0)] {
                g.changes.insert(format!("flight:0:{key}"), n);
            }
            (Pos::new(0., 650., -500.), 0.)
        }
        "climb" => climb_wall(),
        "roof" => {
            let mut q = ground(504., 26.);
            q.y = world::roof(q).unwrap();
            (q, 2.8)
        }
        "lift" => {
            g.tick = 82;
            (Pos::new(33., 0., 23.), 0.)
        }
        "rail" => {
            g.tick = 72_400;
            p.train = Some(0);
            (crate::transit::passenger(g.tick, 0, 3., 0.), 0.)
        }
        "sea" => (Pos::new(4040., 0., -6044.), 0.),
        "storm" => {
            g.tick = 793_000;
            assert!(crate::env::rain_at(g.tick, 0., 13.));
            (ground(0., 13.), PI)
        }
        "encounter" => {
            g.tick = 0;
            (ground(-7., 45.), 0.)
        }
        "split_near" | "split_far" | "multiplayer" => {
            for (i, p) in g.players.iter_mut().enumerate() {
                p.pos = if case == "split_far" && i == 1 {
                    ground(3200., -6500.)
                } else {
                    ground(2., 67. + i as f32 * 1.5)
                };
                p.yaw = i as f32 * 0.6;
            }
            return g;
        }
        _ => unreachable!(),
    };
    g
}

fn controls(case: &str, i: usize, seats: usize) -> Vec<Input> {
    (0..seats)
        .map(|seat| {
            let mut cmd = Input::default();
            match case {
                "idle_spawn" | "idle_chase" | "camera" | "rail" => (),
                "lift" | "encounter" => {
                    if i == 0 {
                        cmd.action = 'e'
                    }
                }
                "vehicle_transitions" => {
                    if matches!(i, 0 | 10 | 20 | 30) {
                        cmd.action = 'e'
                    }
                }
                "helicopter" => {
                    if i == 0 {
                        cmd.action = 'e'
                    } else {
                        cmd.strafe = 1.;
                        if i > 30 {
                            cmd.forward = 1.;
                        }
                    }
                }
                "climb" | "sea" => {
                    cmd.forward = 1.;
                    cmd.handbrake = true;
                }
                "split_near" | "split_far" | "multiplayer" => {
                    cmd.forward = 1.;
                    cmd.turn = if seat % 2 == 0 { 0.15 } else { -0.25 };
                    cmd.run = seat % 3 == 1;
                }
                "atlas" => cmd.forward = if i % 100 < 50 { 1. } else { -1. },
                "interior" => {
                    if i < 56 {
                        cmd.forward = 1.
                    } else {
                        cmd.strafe = 1.
                    }
                }
                _ => cmd.forward = 1.,
            }
            cmd
        })
        .collect()
}

#[test]
fn fixtures_reach_their_targets() {
    for case in [
        "climb",
        "helicopter",
        "high_flight",
        "lift",
        "rail",
        "sea",
        "encounter",
        "vehicle_transitions",
        "collision",
    ] {
        let mut g = fixture(case);
        let origin = g.players[0].pos;
        for i in 0..40 {
            crate::advance(&mut g, &controls(case, i, 1));
            if case == "vehicle_transitions" && i % 10 == 0 {
                assert_eq!(
                    g.players[0].car.is_some(),
                    i % 20 == 0,
                    "transition frame {i}: {:?}",
                    g.players[0]
                );
            }
        }
        let p = &g.players[0];
        let ok = match case {
            "climb" => p.perched && p.pos.y > origin.y,
            "helicopter" => crate::flight::mounted(&g, 0) && p.pos.y > origin.y + 10.,
            "high_flight" => crate::flight::mounted(&g, 0) && p.pos.dist(origin) > 100.,
            "lift" => p.pos.y > 1. && p.pos.z == 26.,
            "rail" => p.train == Some(0) && p.pos.dist(origin) > 1.,
            "sea" => crate::marine::mounted(&g, 0) && p.pos.y < -1.,
            "encounter" => p.cash == 385,
            "collision" => !g.changes.is_empty(),
            _ => true,
        };
        assert!(ok, "{case}: {p:?}");
    }
}

/// Run alone in release mode. Alternate which arm goes first; each starts
/// on a fresh replay thread, with identical inputs and empty seat caches.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "moving near terrain paired CPU and exact parity"]
fn moving_prepared() {
    let area = Rect::new(0, 0, 120, 40);
    use tour_cpu::near;
    let mut report = String::from(concat!(
        "arm,case,rep,frame,near_ns,terrain_ns,total_ns,retained_bytes,",
        "build_ns,prepare_ns,prepared_draw_ns,direct_draw_ns,builds,prepared_draws,",
        "direct_draws,hits,admissions,refusals,releases,empty_span_ns\n"
    ));
    for (index, case) in [
        "downtown_drive",
        "highway_speed",
        "downtown_walk",
        "mountains",
        "split_near",
        "split_far",
    ]
    .into_iter()
    .enumerate()
    {
        let mut reference = None;
        for rep in 0..4 {
            for arm in 0..2 {
                let bypass = (rep + arm + index) % 2 == 0;
                let (samples, wire, detail, overhead) = std::thread::spawn(move || {
                    render::prepared::BYPASS.set(bypass);
                    let mut wire = Vec::new();
                    let mut detail = Vec::with_capacity(60);
                    near::enable();
                    let samples = replay_observed(case, area, "solid", 60, true, false, |bytes| {
                        detail.push((near::take_frame(), render::prepared::retained_bytes()));
                        wire.push(bytes.to_vec())
                    });
                    let bytes = render::prepared::retained_bytes();
                    assert_eq!(bytes == 0, bypass);
                    (samples, wire, detail, near::empty_span_ns())
                })
                .join()
                .unwrap();
                assert_eq!(detail.len(), samples.len());
                let output = samples
                    .iter()
                    .map(|s| s.parity())
                    .zip(wire)
                    .collect::<Vec<_>>();
                if let Some(expected) = &reference {
                    assert!(
                        expected == &output,
                        "state, visual or ANSI drift: {case} {rep}"
                    );
                } else {
                    reference = Some(output);
                }
                let label = if bypass { "direct" } else { "prepared" };
                let mut live = 0usize;
                for (frame, (s, (d, bytes))) in samples.iter().zip(detail).enumerate() {
                    let cpu = s.cpu.unwrap();
                    assert!(
                        d.build_ns + d.prepare_ns + d.prepared_draw_ns + d.direct_draw_ns
                            <= cpu.near
                    );
                    assert_eq!(d.prepared_draws, d.hits + d.admissions);
                    if bypass {
                        assert_eq!(d.prepared_draws + d.refusals, 0);
                    } else {
                        assert_eq!(d.direct_draws, d.refusals);
                    }
                    live = (live + d.admissions).checked_sub(d.releases).unwrap();
                    assert_eq!(live == 0, bytes == 0);
                    writeln!(
                        report,
                        "{label},{case},{rep},{frame},{},{},{},{bytes},{},{},{},{},{},{},{},{},{},{},{},{overhead:.2}",
                        cpu.near, cpu.terrain, cpu.total(),
                        d.build_ns, d.prepare_ns, d.prepared_draw_ns, d.direct_draw_ns,
                        d.builds, d.prepared_draws, d.direct_draws,
                        d.hits, d.admissions, d.refusals, d.releases,
                    ).unwrap();
                }
            }
        }
    }
    print!("{report}");
}
