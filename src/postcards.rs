//! Repeatable visual checks of actual terminal cells, not an offline renderer.
//! cargo test --release --locked --offline postcards -- --ignored --test-threads=1
//! PNGs are also exported automatically on macOS via /usr/bin/sips.
//! Native 200x64 cells, 2:1 aspect, 59° vertical, 1.63 m eyes, zoom 1.
//! Keep sheets unfiltered (nearest neighbour when enlarging).
mod citylife;
mod geography;
mod perf_tour;
mod showcase;

use crate::{model::*, render, world};
use bmux_tui::{
    buffer::Buffer,
    frame::Frame,
    geometry::{Point, Rect},
    paint::PaintCx,
};
#[test]
#[ignore = "writes daytime PPM contact sheet to target/postcards.ppm"]
fn postcards() {
    let views = [
        (2., 67., 0.63, 0., 0.16),
        (0., 80., 0.3, 23., -0.08),
        (2., 132., 0., 0., 0.04),
        (123., 356., 0.8, 0., 0.03),
        (-4466., 3344., -0.653, 0., 0.12),
        (2301., 3325., -2.224, 16., -0.24),
        (-44., -3510., -0.668, 1., -0.15),
        (24., 21., 0.55, 0., -0.12),
        (-258., 66., 0.41, 0., 0.04),
        (200., -130., -1.4, 40., -0.52),
        (0., 55., 0.35, 0., 0.),
        (-252., 141., -1.6, 0., 0.),
    ];
    sheet("postcards", PLAY, 2, views.len() / 2, |i, cx| {
        let (x, z, yaw, height, pitch) = views[i];
        let mut g = crate::fresh(1);
        g.tick = 350 * 450;
        let p = &mut g.players[0];
        p.pos = Pos::new(x, world::height(x, z) + height, z);
        p.yaw = yaw;
        if (2..4).contains(&i) {
            p.car = Some(2);
            g.cars[2].pos = p.pos;
            g.cars[2].yaw = yaw;
        }
        if i == 11 {
            let mut visitor = p.clone();
            visitor.pos.x -= 2.6;
            visitor.yaw += std::f32::consts::PI;
            visitor.pos.y = world::height(visitor.pos.x, visitor.pos.z);
            g.players.push(visitor);
        }
        draw(cx, &g, !(2..4).contains(&i) && i != 10, pitch);
    });
}

const DAY: u64 = 350 * 450;
const NIGHT: u64 = 970 * 450;
const PLAY: Rect = Rect::new(0, 0, 200, 64);

// Row-major sheet. Glyph output is a verbatim terminal transcript, never
// approximated as upper/lower RGB samples. Solid cells remain native resolution.
fn sheet(
    name: &str,
    area: Rect,
    cols: usize,
    rows: usize,
    mut paint: impl FnMut(usize, &mut PaintCx<'_, '_>),
) {
    let w = usize::from(area.width);
    let h = usize::from(area.height);
    let mut out = format!("P6\n{} {}\n255\n", w * cols, 2 * h * rows).into_bytes();
    let base = out.len();
    out.resize(base + w * h * cols * rows * 6, 0);
    for i in 0..cols * rows {
        let mut buf = Buffer::empty(area);
        paint(i, &mut PaintCx::new(&mut Frame::new(&mut buf)));
        for y in 0..area.height {
            for x in 0..area.width {
                let cell = buf.get(Point::new(x, y)).unwrap();
                let bg = cell.style.bg.unwrap();
                let top = match cell.symbol.as_str() {
                    "▀" => cell.style.fg.unwrap(),
                    " " => bg,
                    ch => panic!("unexpected solid cell {ch:?}"),
                };
                for (dy, color) in [top, bg].into_iter().enumerate() {
                    let rgb = color.rgb().unwrap();
                    let row = (i / cols * h + usize::from(y)) * 2 + dy;
                    let index = base + 3 * (row * w * cols + i % cols * w + usize::from(x));
                    out[index..index + 3].copy_from_slice(&[rgb.r, rgb.g, rgb.b]);
                }
            }
        }
    }
    save_sheet(name, out);
}

fn save_sheet(name: &str, out: Vec<u8>) {
    std::fs::create_dir_all("target").unwrap();
    let path = format!("target/{name}.ppm");
    std::fs::write(&path, out).unwrap();
    // Preserve the portable PPM even when no PNG converter is installed.
    #[cfg(target_os = "macos")]
    assert!(
        std::process::Command::new("/usr/bin/sips")
            .args([
                "-s",
                "format",
                "png",
                &path,
                "--out",
                &format!("target/{name}.png")
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
}

fn draw(cx: &mut PaintCx<'_, '_>, g: &Game, first: bool, pitch: f32) {
    render::draw_look(
        cx,
        PLAY,
        g,
        0,
        false,
        first,
        Look {
            pitch,
            ..Look::default()
        },
    );
}

#[test]
#[ignore = "inspect BMUX picture contributions before presenter composition"]
fn picture_street() {
    use bmux_tui::{
        image::{ImageContribution, ImagePayload, ImagePixelFormat},
        native_picture::PictureCapabilities,
    };
    let area = Rect::new(0, 0, 120, 40);
    let mut game = crate::fresh(2);
    for (name, tick) in [("day", DAY), ("night", 433000), ("rain", 1801000)] {
        game.tick = tick;
        for (i, p) in game.players.iter_mut().enumerate() {
            let z = 108. + 3. * i as f32;
            p.pos = Pos::new(0., world::height(0., z), z);
            p.yaw = i as f32 * std::f32::consts::FRAC_PI_2;
            p.moving = i == 1;
            p.gait.weight = Gait::STEPS;
            p.stride = 8192;
        }
        let mut buf = Buffer::empty(area);
        let mut frame = Frame::new(&mut buf);
        frame.set_picture_capabilities(PictureCapabilities::CELLS_ONLY.with_pixel_fallback(true));
        render::draw_look(
            &mut PaintCx::new(&mut frame),
            area,
            &game,
            0,
            false,
            true,
            Look {
                pitch: -0.15,
                ..Look::default()
            },
        );
        let [ImageContribution::Present(image)] = frame.images() else {
            panic!()
        };
        let ImagePayload::Pixels {
            bytes,
            width,
            height,
            format: ImagePixelFormat::Rgb8,
        } = &image.payload
        else {
            panic!()
        };
        let mut out = format!("P6\n{width} {height}\n255\n").into_bytes();
        out.extend_from_slice(bytes);
        save_sheet(&format!("picture-{name}"), out);
    }
}

#[test]
#[ignore = "compare player walk and run at matched phases from the side"]
fn stride_sheet() {
    sheet("strides", PLAY, 4, 2, |i, cx| {
        let mut g = crate::fresh(2);
        g.tick = 157500;
        let viewer = Pos::new(0., world::height(0., 0.), 0.);
        g.players[0].pos = viewer;
        g.players[0].yaw = 0.;
        let p = &mut g.players[1];
        p.pos = Pos::new(0., world::height(0., 3.), 3.);
        p.yaw = std::f32::consts::FRAC_PI_2;
        p.moving = true;
        p.gait = Gait {
            weight: Gait::STEPS,
            run: if i >= 4 { Gait::STEPS } else { 0 },
            heading: 0,
            airborne: false,
        };
        p.stride = ((i % 4) * 8192) as u16;
        draw(cx, &g, true, -0.23);
    });
}

// For 3ab7bbee5b33, replace src/postcards.rs with everything above the
// `// New city` line, then run the same command. For pose measurements,
// also copy the test-only LAST_POSE declaration and assignment into camera().
#[test]
#[ignore = "fixed addresses, spawn, and real forward input at 30 Hz"]
fn address_walks() {
    for (name, tick) in [("day", DAY), ("night", NIGHT)] {
        // Spawn, bakery, Alley flats, Gallery tenement, Fork Hotel, cold
        // store, market tower and Customs. Rows: curb / inside / looking out.
        let sites = [24., 24., 104., -56., 424., -376., 504., -296.];
        sheet(&format!("addresses-{name}"), PLAY, 4, 6, |i, cx| {
            let mut g = crate::fresh(1);
            g.tick = tick;
            let j = i % sites.len();
            let x = sites[j];
            let p = &mut g.players[0];
            if j == 0 && i >= 8 {
                if i >= 16 {
                    p.yaw = 0.;
                }
            } else {
                p.pos = Pos::new(x, world::height(x, 27.), [4., 20., 26.][i / 8]);
                p.yaw = [0., 0.28, std::f32::consts::PI][i / 8];
            }
            draw(cx, &g, true, if i < 8 { 0.32 } else { 0.045 });
        });
    }
    // Each column advances 15 actual forward inputs (1.55 m unobstructed).
    // No teleport across a closed door: the final pose records any obstruction.
    let mut g = crate::fresh(1);
    let mut trace = String::from("first,tick,x,y,z,inside,horizontal_boom_m,at_eye\n");
    sheet("threshold", PLAY, 4, 4, |i, cx| {
        if i.is_multiple_of(8) {
            g = crate::fresh(1);
            g.tick = DAY;
            g.players[0].pos = Pos::new(24., 0., 13.);
            g.players[0].yaw = 0.;
        } else {
            for _ in 0..15 {
                crate::advance(
                    &mut g,
                    &[Input {
                        forward: 1.,
                        ..Default::default()
                    }],
                );
            }
        }
        draw(cx, &g, i < 8, 0.);
        let (boom, hidden) = render::pose::LAST_POSE.get();
        let p = g.players[0].pos;
        trace.push_str(&format!(
            "{},{},{},{},{},{},{boom},{hidden}\n",
            i < 8,
            g.tick,
            p.x,
            p.y,
            p.z,
            world::inside(p)
        ));
    });
    std::fs::write("target/threshold.csv", trace).unwrap();
}

// To compare newly commissioned sites against the original city, set
// GTT_REPLAY_SITES to the absolute path of the new inspection.csv there.
// Keep absolute camera positions (including altitude), not old roof heights.
#[test]
#[ignore = "replay a supplied target/inspection.csv on another revision"]
fn replay_sites() {
    let Some(path) = std::env::var_os("GTT_REPLAY_SITES") else {
        return;
    };
    let csv = std::fs::read_to_string(path).unwrap();
    let rows: Vec<_> = csv
        .lines()
        .skip(1)
        .map(|line| line.split(',').collect::<Vec<_>>())
        .collect();
    for group in rows.chunk_by(|a, b| a[0] == b[0]) {
        let key = group[0][0];
        assert!(key.chars().all(|c| c.is_ascii_alphabetic() || c == '-'));
        assert_eq!(group.len(), 18);
        sheet(&format!("replay-{key}"), PLAY, 3, 6, |i, cx| {
            let r = &group[i];
            assert_eq!(r[1].parse::<usize>().unwrap(), i);
            let mut g = crate::fresh(1);
            g.tick = r[3].parse().unwrap();
            let num = |k: usize| r[k].parse::<f32>().unwrap();
            g.players[0].pos = Pos::new(num(4), num(5), num(6));
            g.players[0].yaw = num(7);
            if key.starts_with("interior-") && i.is_multiple_of(3) {
                let mut resident = g.players[0].clone();
                resident.pos.x += 4. * resident.yaw.sin();
                resident.pos.z += 4. * resident.yaw.cos();
                resident.yaw += std::f32::consts::PI;
                g.players.push(resident);
            }
            draw(cx, &g, true, num(8));
        });
    }
}

// New city
#[test]
#[ignore = "landmark rows in reserved site order; see target/inspection.csv"]
fn inspections() {
    let sites = world::landmarks();
    assert_eq!(sites.len(), 6);
    let mut log = String::from("sheet,frame,site,tick,x,y,z,yaw,pitch,inside\n");
    for (period, tick) in [("day", DAY), ("night", NIGHT)] {
        for kind in ["street", "exterior", "interior", "skyline"] {
            let name = format!("{kind}-{period}");
            sheet(&name, PLAY, 3, sites.len(), |i, cx| {
                let (site, c, yaw, w, d) = sites[i / 3];
                let floor = world::AtlasFloor::at(c).unwrap();
                let entry = floor.local(floor.entry()).x;
                let top = world::roof(c).unwrap() - c.y;
                let col = i % 3;
                let mut g = crate::fresh(1);
                g.tick = tick;
                let p = &mut g.players[0];
                let (x, z, height, turn, pitch) = match kind {
                    "street" => [
                        (-w * 0.25, -d / 2. - 9., 0., 1.05, 0.24),
                        (entry, -d / 2. - 9., 0., 0., 0.3),
                        (w * 0.25, -d / 2. - 9., 0., -1.05, 0.24),
                    ][col],
                    "interior" => [
                        (entry, -d / 2. + 2., 0., 0., 0.15),
                        (entry, -d / 2. + 2.2, 0., 1.4, 0.16),
                        (entry, -d / 2. + 6., 0., std::f32::consts::PI, 0.08),
                    ][col],
                    "exterior" => {
                        let range = w.max(top * 1.2) + d / 2.;
                        let angle: f32 = [0., 0.68, -0.97][col];
                        // Clear the neighbouring roofs on low-rise commissions.
                        let y = [
                            (top * 0.45).max(range * 0.42),
                            (top * 0.78).max(range * 0.58),
                            top + range * 0.75,
                        ][col];
                        (
                            -range * angle.sin(),
                            -range * angle.cos(),
                            y,
                            angle,
                            0.1 + (top * 0.44 - y).atan2(range),
                        )
                    }
                    _ => {
                        let range = [500., 1000., 3000.][col];
                        let y = top * 0.65 + range * 0.14;
                        (0., -range, y, 0., 0.1 + (top * 0.4 - y).atan2(range))
                    }
                };
                p.pos = floor.point(x, z);
                if kind == "street" {
                    p.pos.y = world::height(p.pos.x, p.pos.z);
                } else if kind != "interior" {
                    p.pos.y += height;
                }
                p.yaw = yaw + turn;
                let pos = p.pos;
                log.push_str(&format!(
                    "{name},{i},{site},{tick},{},{},{},{},{pitch},{}\n",
                    pos.x,
                    pos.y,
                    pos.z,
                    p.yaw,
                    world::inside(pos)
                ));
                if kind == "interior" && col == 0 {
                    let mut resident = p.clone();
                    resident.pos = floor.point(entry, -d / 2. + 6.);
                    resident.yaw += std::f32::consts::PI;
                    g.players.push(resident);
                }
                draw(cx, &g, true, pitch);
            });
        }
    }
    std::fs::write("target/inspection.csv", log).unwrap();
}

// Don't let six large commissions stand in for a normal block. Survey two
// nearest modern addresses of each selected use, ordered by distance to spawn.
#[test]
#[ignore = "ordinary street pairs and six third-person approaches"]
fn approaches() {
    let mut lots = Vec::new();
    world::buildings(-700., -700., 700., 700., |c, _, purpose| {
        if let Some(f) = world::AtlasFloor::at(c)
            && f.modern()
            && f.site().is_none()
        {
            lots.push((purpose, f));
        }
    });
    lots.sort_by(|a, b| {
        a.1.center
            .dist(world::spawn())
            .total_cmp(&b.1.center.dist(world::spawn()))
    });
    let mut pairs = Vec::new();
    for &(purpose, floor) in &lots {
        if pairs.iter().any(|&(label, _)| label == purpose) {
            continue;
        }
        if let Some(&other) = lots
            .iter()
            .filter(|&&(label, f)| label == purpose && f.center != floor.center)
            .min_by(|a, b| {
                a.1.center
                    .dist(floor.center)
                    .total_cmp(&b.1.center.dist(floor.center))
            })
        {
            pairs.extend([(purpose, floor), other]);
        }
        if pairs.len() == 6 {
            break;
        }
    }
    assert_eq!(pairs.len(), 6);
    let mut log = String::from("site,tick,x,y,z,inside,horizontal_boom_m,at_eye\n");
    let mut g = crate::fresh(1);
    let landmarks = world::landmarks()
        .into_iter()
        .map(|(name, c, ..)| (name, world::AtlasFloor::at(c).unwrap()))
        .collect::<Vec<_>>();
    for (name, floors) in [("ordinary", pairs), ("landmark", landmarks)] {
        sheet(&format!("{name}-walk"), PLAY, 5, floors.len(), |i, cx| {
            let (label, floor) = floors[i / 5];
            if i.is_multiple_of(5) {
                g = crate::fresh(1);
                g.tick = DAY;
                let mut pos = floor.entry();
                pos.x -= floor.yaw.sin() * 3.;
                pos.z -= floor.yaw.cos() * 3.;
                pos.y = world::height(pos.x, pos.z);
                g.players[0].pos = pos;
                g.players[0].yaw = floor.yaw;
            } else {
                for _ in 0..22 {
                    crate::advance(
                        &mut g,
                        &[Input {
                            forward: 1.,
                            ..Default::default()
                        }],
                    );
                }
            }
            draw(cx, &g, false, 0.);
            let (boom, hidden) = render::pose::LAST_POSE.get();
            let p = g.players[0].pos;
            log.push_str(&format!(
                "{label},{},{},{},{},{},{boom},{hidden}\n",
                g.tick,
                p.x,
                p.y,
                p.z,
                world::inside(p)
            ));
        });
    }
    std::fs::write("target/approaches.csv", log).unwrap();
}

#[test]
#[ignore = "metre grid, doors and resident in both cameras, still and moving"]
fn calibration() {
    for (w, h) in [(80, 24), (120, 40), (200, 64)] {
        let area = Rect::new(0, 0, w, h);
        let name = format!("calibration-{w}x{h}");
        let mut glyphs = String::new();
        sheet(&name, area, 3, 2, |i, cx| {
            let first = i < 3;
            let step = [0, 8, 16][i % 3];
            let mut buf = Buffer::empty(area);
            let mut frame = Frame::new(&mut buf);
            let mut text = PaintCx::new(&mut frame);
            for part in if i % 3 == 2 {
                vec![Rect::new(0, 0, w / 2, h), Rect::new(w / 2, 0, w / 2, h)]
            } else {
                vec![area]
            } {
                let eye = first ^ (part.x > 0);
                render::pose::calibration(cx, part, false, eye, step);
                render::pose::calibration(&mut text, part, true, eye, step);
            }
            for y in 0..h {
                for x in 0..w {
                    glyphs.push_str(buf.get(Point::new(x, y)).unwrap().symbol.as_str());
                }
                glyphs.push('\n');
            }
        });
        assert!(glyphs.chars().filter(|c| !c.is_whitespace()).count() > usize::from(w * h));
        std::fs::write(format!("target/{name}.txt"), glyphs).unwrap();
    }
}
