//! Seat-local perspective raster. Only presentation state survives between paints.
use crate::{
    env,
    model::{Block, Game, Look, Player, Pos},
    scene, world,
};
use bmux_tui::{
    geometry::Rect,
    paint::PaintCx,
    style::{Color, Style},
};
use bmux_tui_components::{
    raster3d::{
        ColorHold, DirectionalLight, Environment, Fog, FrameBuffer, Instance, Material, Mesh,
        PointLight, Rasterizer, View,
    },
    world::Vec3,
};
use std::{cell::RefCell, collections::BTreeMap};

// The racer convention: reflect world Z into BMUX so screen right is +X.
fn point(p: Pos) -> Vec3 {
    Vec3::new(p.x.into(), p.y.into(), -f64::from(p.z))
}
fn rgb(c: u32) -> Color {
    Color::Rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |s: u32| {
        let x = ((a >> s) & 255) as f32;
        let y = ((b >> s) & 255) as f32;
        ((x + (y - x) * t) as u32) << s
    };
    channel(16) | channel(8) | channel(0)
}

mod pose;
use pose::camera;

fn street(x: f32) -> f32 {
    (x - (x / 80.).round() * 80.).abs()
}
fn ground(x: i32, z: i32) -> Mesh {
    let mut mesh = Mesh::new();
    let marks = |tile: i32| {
        let mut v = Vec::new();
        // Match tile edges exactly while resolving the crown and foundation cuts.
        for i in 0..=20 {
            v.push((tile * 40 + i * 2) as f32);
        }
        let axis = (tile + tile.rem_euclid(2)) * 40;
        for d in [0.15, 4.5, 5.65, 9., 11.5, 13., 17.] {
            v.push(axis as f32 + if tile % 2 == 0 { d } else { -d });
        }
        v.sort_by(f32::total_cmp);
        v
    };
    let xs = marks(x);
    let zs = marks(z);
    // Share vertices across paint boundaries: triangle colors keep the lines sharp.
    let white = rgb(0xffffff).rgb().unwrap();
    for &z in &zs {
        for &x in &xs {
            mesh.push_vertex(point(Pos::new(x, world::height(x, z), z)), white);
        }
    }
    let stride = xs.len() as u32;
    for (i, u) in xs.windows(2).enumerate() {
        for (j, v) in zs.windows(2).enumerate() {
            let a = (u[0] + u[1]) * 0.5;
            let b = (v[0] + v[1]) * 0.5;
            if crate::transit::trench(a, b) {
                continue;
            }
            let dx = street(a);
            let dz = street(b);
            let d = world::road_distance(a, b);
            let (grip, _) = world::surface(a, b);
            let along = if dx < dz { b } else { a };
            let grid = dx.min(dz);
            // Paint is part of the support triangles, never a coplanar overlay.
            let color = if d <= 6. {
                if dx.max(dz) > 9. && grid < 0.15 && along.rem_euclid(8.) < 4. {
                    0xffcb69
                } else if dx.max(dz) > 9. && d > 5.65 {
                    0xd8d4bd
                } else if d < grid && d < 0.55 {
                    0xe7b766
                } else if d > 4.5 {
                    0x535a67
                } else {
                    0x414858
                }
            } else if grip > 0.8 {
                if d < 6.5 { 0xd6cdb6 } else { 0xaca598 }
            } else if grip > 0.62 {
                0x978568
            } else {
                let elevation = world::height(a, b);
                mix(0x497960, 0xa0ad6f, ((elevation + 12.) / 104.).clamp(0., 1.))
            };
            let first = j as u32 * stride + i as u32;
            let next = first + stride;
            let paint = rgb(color).rgb();
            mesh.push_triangle([first, first + 1, next + 1], paint);
            mesh.push_triangle([first, next + 1, next], paint);
        }
    }
    mesh
}

struct Pass {
    frame: FrameBuffer,
    raster: Rasterizer,
    cube: Mesh,
    wheel: Mesh,
    glow: Mesh,
    tiles: BTreeMap<(i32, i32), Mesh>,
    bands: Vec<u8>,
    hold: ColorHold,
    lights: Vec<PointLight>,
    #[cfg(test)]
    conversion: std::time::Duration,
}
impl Default for Pass {
    fn default() -> Self {
        let cube = Mesh::cuboid(
            Vec3::new(-0.5, -0.5, -0.5),
            Vec3::new(0.5, 0.5, 0.5),
            rgb(0xffffff).rgb().unwrap(),
        );
        Self {
            frame: FrameBuffer::new(),
            raster: Rasterizer::new(),
            glow: cube.clone().with_material(Material::DEFAULT.emissive(0.83)),
            cube,
            wheel: pose::wheel(),
            tiles: BTreeMap::new(),
            bands: Vec::new(),
            hold: ColorHold::new(4),
            lights: Vec::new(),
            #[cfg(test)]
            conversion: std::time::Duration::ZERO,
        }
    }
}
thread_local! {static PASSES:RefCell<Vec<Pass>>=const {RefCell::new(Vec::new())};}

// Roof tests use the actual overlapping deck segments and station canopies,
// not a second copy of the rail alignment or a blanket exclusion at z = 0.
fn sheltered(p: &Player, blocks: &[Block]) -> bool {
    p.train.is_some()
        || world::inside(p.pos)
        || blocks.iter().any(|b| {
            b.size.x >= 2.
                && b.size.z >= 2.
                && pose::hit(
                    Pos::new(p.pos.x, p.pos.y + 1.6, p.pos.z),
                    Pos::new(0., 100., 0.),
                    b,
                    0.,
                ) < 1.
        })
}

fn district_light(p: Pos) -> u32 {
    match world::district(p) {
        "Tideworks" | "Breakwater" => 0x65ded9,
        "High Lantern" | "Old Cut" => 0xff9964,
        "West Yards" | "Salt Exchange" => 0xffc669,
        "Reservoir" | "Glass Mile" => 0x79aeff,
        "South Circuit" => 0xf483ba,
        _ => 0xb8a0ff,
    }
}

// Scene extraction emits the local ochre torso followed by head, cap and legs.
// Hide only that group, not other passengers or thin nearby architecture.
fn take_avatar(blocks: &mut Vec<Block>, p: &Player) -> Option<[Block; 5]> {
    if p.car.is_some() {
        return None;
    }
    let i = blocks.windows(5).position(|parts| {
        parts[0].color == 0xf4a848
            && parts[0].pos == Pos::new(p.pos.x, p.pos.y + 1.04, p.pos.z)
            && parts[1].color == 0xc18766
            && parts[2].color == 0x261f33
    })?;
    let parts = blocks[i..i + 5].try_into().ok();
    blocks.drain(i..i + 5);
    parts
}

#[allow(dead_code)]
pub fn draw(
    cx: &mut PaintCx<'_, '_>,
    area: Rect,
    game: &Game,
    seat: usize,
    glyph: bool,
    first: bool,
) {
    draw_look(cx, area, game, seat, glyph, first, Look::default());
}

pub fn draw_look(
    cx: &mut PaintCx<'_, '_>,
    area: Rect,
    game: &Game,
    seat: usize,
    glyph: bool,
    first: bool,
    look: Look,
) {
    let Some(p) = game.players.get(seat) else {
        return;
    };
    if area.width == 0 || area.height == 0 {
        return;
    }
    let mut blocks = scene::blocks(game, seat);
    let indoor = world::inside(p.pos) || p.train.is_some();
    let avatar = take_avatar(&mut blocks, p);
    let (camera, at_eye) = camera(
        p,
        &blocks,
        first,
        indoor,
        look,
        p.car.and_then(|id| game.cars.get(id)),
    );
    let Some(view) = View::new(&camera, area.size(), 2.) else {
        return;
    };
    if !at_eye && let Some(parts) = avatar {
        blocks.extend(parts);
    }
    let day = env::light(game.tick);
    let rain = env::rain_at(game.tick, p.pos.x, p.pos.z);
    let drops = rain && !sheltered(p, &blocks);
    let accent = district_light(p.pos);
    let horizon = if rain {
        mix(0x1e283e, 0xa8bbc5, day)
    } else if day < 0.5 {
        mix(0x101832, 0xffb28a, day * 2.)
    } else {
        mix(0xffb28a, 0xc2eafa, day * 2. - 1.)
    };
    let horizon = mix(horizon, accent, 0.17 * (1. - day));
    let sky = if rain {
        mix(0x0f1528, 0x53687d, day)
    } else {
        mix(0x030822, 0x408ad3, day)
    };
    let environment = Environment {
        sky: rgb(horizon).rgb().unwrap(),
        ambient: if indoor {
            0.62
        } else {
            0.39 + f64::from(day) * 0.19
        },
        light: DirectionalLight {
            direction: Vec3::new(-0.65, -0.42 - f64::from(day), -0.45),
            color: rgb(if indoor {
                0xffe5c6
            } else {
                mix(accent, if rain { 0xb9c7d0 } else { 0xffeac1 }, day)
            })
            .rgb()
            .unwrap(),
        },
        fog: Fog::Linear {
            start: if rain { 12. } else { 34. },
            end: if rain { 103. } else { 155. },
        },
    };
    PASSES.with_borrow_mut(|passes| {
        if passes.len() <= seat {
            passes.resize_with(seat + 1, Pass::default);
        }
        let pass = &mut passes[seat];
        if pass.frame.cells() != area.size() || !glyph {
            pass.bands.clear();
        }
        pass.frame.resize(area.size());
        pass.raster.begin(&mut pass.frame, &view, &environment);
        let tx = (p.pos.x / 40.).floor() as i32;
        let tz = (p.pos.z / 40.).floor() as i32;
        pass.tiles
            .retain(|&(x, z), _| (tx - x).abs() <= 5 && (tz - z).abs() <= 5);
        for x in tx - 4..=tx + 4 {
            for z in tz - 4..=tz + 4 {
                let a = (x * 40 + 20) as f32;
                let b = (z * 40 + 20) as f32;
                let center = point(Pos::new(a, world::height(a, b), b));
                if !view.sphere_visible(center, 36.) {
                    continue;
                }
                let mesh = pass.tiles.entry((x, z)).or_insert_with(|| ground(x, z));
                pass.raster.draw(
                    &mut pass.frame,
                    &view,
                    &environment,
                    mesh,
                    &Instance::IDENTITY,
                );
            }
        }
        pass.lights.clear();
        for b in blocks {
            let pos = point(b.pos);
            // Cast light from ceiling fixtures and street lamps even just outside the frustum.
            if matches!(b.color, 0xffea95 | 0xffde91 | 0xffedbb)
                && b.pos.dist(p.pos) < 36.
                && (b.pos.y - p.pos.y).abs() < 5.
            {
                let lamp = if indoor {
                    0xffdfaa
                } else {
                    mix(0xffd689, accent, 0.48)
                };
                let radius = if indoor { 4.8 } else { 7.5 };
                let intensity = if indoor {
                    0.31
                } else {
                    0.54 * (1. - f64::from(day))
                };
                pass.lights.push(
                    PointLight::new(pos, rgb(lamp).rgb().unwrap(), radius)
                        .intensity(intensity)
                        .bands(12),
                );
            }
            let scale = Vec3::new(b.size.x.into(), b.size.y.into(), b.size.z.into());
            if !view.sphere_visible(pos, scale.length() * 0.5) {
                continue;
            }
            let transform = pose::transform(&b);
            let tint = rgb(b.color).rgb().unwrap();
            let luminous = tint.r.max(tint.g).max(tint.b) > 235 && b.size.y < 1.5;
            pass.raster.draw(
                &mut pass.frame,
                &view,
                &environment,
                if b.wheel {
                    &pass.wheel
                } else if luminous {
                    &pass.glow
                } else {
                    &pass.cube
                },
                &Instance::new(transform).tinted(tint),
            );
        }
        pass.raster
            .light(&mut pass.frame, &view, &environment, &pass.lights);
        pass.raster.finish(&mut pass.frame, &environment);
        let weather = Weather {
            sky,
            horizon,
            rain: drops,
            tick: game.tick,
        };
        #[cfg(test)]
        let start = std::time::Instant::now();
        pass.paint(cx, area, &view, glyph, weather);
        #[cfg(test)]
        {
            pass.conversion = start.elapsed();
        }
    });
}

struct Weather {
    sky: u32,
    horizon: u32,
    rain: bool,
    tick: u64,
}

fn banded(c: u32, mask: u32) -> Color {
    rgb(c & mask)
}

// Compare relative depths, not RGB: a painted stripe isn't a silhouette.
fn edge(frame: &FrameBuffer, x: u16, y: u16) -> Option<&'static str> {
    let depth = |a, b| frame.depth(a, b).unwrap_or(160.);
    let a = depth(x, y);
    let b = depth(x, y + 1);
    let jump = |u: f64, v: f64| (u - v) / u.max(v);
    let dy = jump(a, b);
    let dx = if x == 0 {
        0.
    } else {
        jump(depth(x - 1, y).min(depth(x - 1, y + 1)), a.min(b))
    };
    match (dx.abs() > 0.23, dy.abs() > 0.23) {
        (true, true) => Some(if dx * dy > 0. { "/" } else { "\\" }),
        (true, false) => Some("|"),
        (false, true) => Some("-"),
        _ => None,
    }
}

fn ascii(c: u32, band: &mut u8, outline: Option<&'static str>) -> (&'static str, Style) {
    const RAMP: [&str; 10] = [".", ":", ";", "=", "+", "*", "o", "O", "#", "@"];
    let luma = (((c >> 16) * 3 + ((c >> 8) & 255) * 6 + (c & 255)) / 10) as u8;
    let level = luma / 25;
    if luma.abs_diff(band.saturating_mul(25).saturating_add(12)) > 16 {
        *band = level.min(9);
    }
    let ink = mix(c, 0xfff6dc, if outline.is_some() { 0.47 } else { 0.21 });
    let bg = mix(0x080e1c, c, 0.29);
    (
        outline.unwrap_or(RAMP[*band as usize]),
        Style::new()
            .fg(banded(ink, 0xf0f0f0))
            .bg(banded(bg, 0xf8f8f8)),
    )
}

impl Pass {
    fn paint(
        &mut self,
        cx: &mut PaintCx<'_, '_>,
        area: Rect,
        view: &View,
        glyph: bool,
        weather: Weather,
    ) {
        let w = usize::from(area.width);
        if glyph {
            self.bands.resize(w * usize::from(area.height), 0);
        }
        self.hold.resize(area.size());
        let lens = view.lens();
        let horizon = lens.cy + lens.fy * lens.basis.forward.y / lens.basis.up.y;
        for row in 0..area.height {
            let y = 2 * row;
            let sky = |py: u16| {
                mix(
                    weather.horizon,
                    weather.sky,
                    ((horizon - f64::from(py)) / (lens.fy * 0.45)).clamp(0., 1.) as f32,
                )
            };
            let skies = [sky(y), sky(y + 1)];
            for x in 0..area.width {
                let pixel = |py: u16| {
                    if self.frame.depth(x, py).is_none() {
                        return rgb(skies[usize::from(py - y)]).rgb().unwrap();
                    }
                    self.frame.pixel(x, py).unwrap()
                };
                let [upper, lower] = self.hold.hold(x, row, [pixel(y), pixel(y + 1)]);
                let [mut a, mut b] = [upper, lower]
                    .map(|c| (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b));
                // A sparse field advected diagonally in screen space, independent of refresh rate.
                let t = (weather.tick / 2) as u32;
                let seed = u32::from(x).wrapping_add(t / 3).wrapping_mul(0x9e3779b9)
                    ^ u32::from(row).wrapping_sub(t).wrapping_mul(0x85ebca6b);
                let drop =
                    weather.rain && seed >> 26 == 0 && self.frame.depth(x, y).unwrap_or(160.) > 1.;
                let (ch, style) = if glyph {
                    let band = &mut self.bands[usize::from(row) * w + usize::from(x)];
                    let line = edge(&self.frame, x, y);
                    if drop {
                        ("/", Style::new().fg(rgb(0xaccde8)).bg(rgb(0x202e42)))
                    } else if self.frame.depth(x, y).is_none()
                        && self.frame.depth(x, y + 1).is_none()
                        && line.is_none()
                    {
                        (
                            " ",
                            Style::new().bg(banded(mix(0x050b1c, a, 0.58), 0xf8f8f8)),
                        )
                    } else {
                        ascii(mix(a, b, 0.5), band, line)
                    }
                } else {
                    if drop {
                        a = mix(a, 0xbcd6f2, 0.33);
                        b = mix(b, 0xbcd6f2, 0.56);
                    }
                    let upper = banded(a, 0xfcfcfc);
                    let lower = banded(b, 0xfcfcfc);
                    if upper == lower {
                        (" ", Style::new().bg(lower))
                    } else {
                        ("▀", Style::new().fg(upper).bg(lower))
                    }
                };
                cx.replace_cell(
                    i32::from(area.x) + i32::from(x),
                    i64::from(area.y) + i64::from(row),
                    ch,
                    style,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bmux_tui::{buffer::Buffer, frame::Frame, geometry::Point};

    #[test]
    fn terrain_tiles_share_the_survey_at_their_seam() {
        let left = ground(-6, 5);
        let right = ground(-5, 5);
        let seam = |mesh: &Mesh| {
            mesh.vertices()
                .iter()
                .map(|v| v.position)
                .filter(|v| v.x == -200.)
                .collect::<Vec<_>>()
        };
        let edge = seam(&left);
        assert!(edge.len() > 20);
        assert_eq!(edge, seam(&right));
        for p in edge {
            assert_eq!(p.y, f64::from(world::height(p.x as f32, -p.z as f32)));
        }
    }

    #[test]
    fn banked_van_can_be_orbited_in_both_styles() {
        let mut game = crate::fresh(1);
        let p = &mut game.players[0];
        p.pos = Pos::new(3., 0., 42.);
        p.yaw = 0.2;
        p.car = Some(1);
        let car = &mut game.cars[1];
        car.pos = p.pos;
        car.yaw = p.yaw;
        car.pitch = 0.13;
        car.roll = -0.11;
        let area = Rect::new(0, 0, 80, 24);
        for glyph in [false, true] {
            let mut digests = Vec::new();
            for yaw in [0., std::f32::consts::FRAC_PI_2] {
                let mut buffer = Buffer::empty(area);
                let mut frame = Frame::new(&mut buffer);
                draw_look(
                    &mut PaintCx::new(&mut frame),
                    area,
                    &game,
                    0,
                    glyph,
                    false,
                    Look {
                        yaw,
                        pitch: 0.04,
                        zoom: 0.8,
                    },
                );
                PASSES.with_borrow(|passes| {
                    let image = &passes[0].frame;
                    assert!(
                        image.depth(40, 24).unwrap_or(0.) > 2.,
                        "camera inside vehicle"
                    );
                    digests.push(image.digest());
                });
                assert!((0..area.height).any(|y| {
                    (0..area.width)
                        .any(|x| buffer.get(Point::new(x, y)).unwrap().symbol.as_str() != " ")
                }));
            }
            assert_ne!(digests[0], digests[1]);
        }
    }

    #[test]
    fn shelter_and_first_person() {
        let mut game = crate::fresh(2);
        game.tick = 2000;
        game.players[0].pos = Pos::new(120., 0., 0.);
        let mut blocks = scene::blocks(&game, 0);
        let p = &game.players[0];
        assert!(env::rain_at(game.tick, p.pos.x, p.pos.z));
        assert!(sheltered(p, &blocks));
        let n = blocks.len();
        assert!(take_avatar(&mut blocks, p).is_some());
        assert_eq!(blocks.len(), n - 5);
        assert!(blocks.iter().any(|b| b.color == 0x4fdad2));
        game.players[0].pos = Pos::new(3., 0., 42.);
        assert!(!sheltered(&game.players[0], &scene::blocks(&game, 0)));
        game.players[0].train = Some(0);
        assert!(sheltered(&game.players[0], &[]));
    }

    #[test]
    fn rider_can_see_the_underpass_in_both_styles() {
        let mut game = crate::fresh(1);
        let area = Rect::new(0, 0, 80, 24);
        game.tick = (0..2 * crate::transit::LEG)
            .find(|&t| {
                let pos = crate::transit::train_pos(t, 0);
                pos.y < -5. && !crate::transit::trench(pos.x, pos.z)
            })
            .expect("Ridge must pass beneath a covered street");
        let p = &mut game.players[0];
        p.train = Some(0);
        p.pos = crate::transit::train_pos(game.tick, 0);
        assert!(p.pos.y + 4. < world::height(p.pos.x, p.pos.z));
        for glyph in [false, true] {
            let mut buffer = Buffer::empty(area);
            let mut target = Frame::new(&mut buffer);
            let mut cx = PaintCx::new(&mut target);
            draw(&mut cx, area, &game, 0, glyph, true);
            let mut colors = Vec::new();
            for y in 0..24 {
                let mut row = String::new();
                for x in 0..80 {
                    let cell = buffer.get(Point::new(x, y)).unwrap();
                    if !colors.contains(&cell.style) {
                        colors.push(cell.style);
                    }
                    row.push_str(cell.symbol.as_str());
                }
                if glyph && y % 3 == 0 {
                    println!("{row}");
                }
            }
            assert!(colors.len() > 3);
        }
    }

    #[test]
    fn rendered_first_person_and_local_rain() {
        let area = Rect::new(0, 0, 80, 24);
        let mut game = crate::fresh(1);
        let mut output = Buffer::empty(area);
        for (tick, x, z, wet) in [
            (1400, 3., 42., true),
            (1400, 243., 42., false),
            (2000, 120., 0., false),
        ] {
            game.tick = tick;
            game.players[0].pos = Pos::new(x, 0., z);
            game.players[0].yaw = 0.78;
            output.reset(area);
            draw(
                &mut PaintCx::new(&mut Frame::new(&mut output)),
                area,
                &game,
                0,
                true,
                true,
            );
            let mut drops = 0;
            let mut symbols = std::collections::BTreeSet::new();
            for y in 0..area.height {
                let mut line = String::new();
                for x in 0..area.width {
                    let cell = output.get(Point::new(x, y)).unwrap();
                    drops += usize::from(cell.style.fg == Some(rgb(0xaccde8)));
                    symbols.insert(cell.symbol.as_str());
                    line.push_str(cell.symbol.as_str());
                }
                if wet {
                    println!("{line}");
                }
            }
            assert_eq!(drops > 0, wet);
            assert!(symbols.len() >= 4);
            PASSES.with_borrow(|passes| {
                let frame = &passes[0].frame;
                assert!((0..48).all(|y| (0..80).all(|x| frame.depth(x, y).unwrap_or(160.) > 0.30)));
            });
        }
    }

    // cargo test --offline --release render::tests::frame_cost -- --ignored --nocapture
    #[test]
    #[ignore = "release BMUX frame timings"]
    fn frame_cost() {
        use std::time::{Duration, Instant};
        if cfg!(debug_assertions) {
            panic!("run with --release");
        }
        println!("median us: scene size views solid(draw/cells) ascii(draw/cells)");
        for (name, tick) in [
            ("indoor", 0),
            ("street", 170100),
            ("night", 437400),
            ("rain", 172100),
        ] {
            for (w, h) in [(120, 40), (80, 24)] {
                for seats in [1, 2] {
                    let area = Rect::new(0, 0, w, h);
                    let mut output = Buffer::empty(area);
                    let mut game = crate::fresh(seats);
                    if name != "indoor" {
                        for (i, p) in game.players.iter_mut().enumerate() {
                            p.pos = Pos::new(3. - 6. * i as f32, 0., 42.);
                            p.yaw = 0.12 + i as f32 * 3.;
                            assert_eq!(env::rain_at(tick, p.pos.x, p.pos.z), name == "rain");
                            assert_eq!(env::light(tick) < 0.2, name == "night");
                        }
                    }
                    print!("{name} {w}x{h} {seats}");
                    for glyph in [false, true] {
                        PASSES.with_borrow_mut(Vec::clear);
                        let mut total = Vec::new();
                        let mut cells = Vec::new();
                        for i in 0..35 {
                            game.tick = tick + i;
                            output.reset(area);
                            let mut frame = Frame::new(&mut output);
                            let mut cx = PaintCx::new(&mut frame);
                            let start = Instant::now();
                            for seat in 0..seats {
                                let width = w / seats as u16;
                                draw(
                                    &mut cx,
                                    Rect::new(width * seat as u16, 0, width, h),
                                    &game,
                                    seat,
                                    glyph,
                                    false,
                                );
                            }
                            let elapsed = start.elapsed();
                            std::hint::black_box(&output);
                            if i >= 4 {
                                total.push(elapsed.as_micros());
                                cells.push(PASSES.with_borrow(|v| {
                                    v.iter().map(|p| p.conversion).sum::<Duration>().as_micros()
                                }));
                            }
                        }
                        total.sort_unstable();
                        cells.sort_unstable();
                        print!(" {}/{}", total[15], cells[15]);
                    }
                    println!();
                }
            }
        }
    }

    #[test]
    fn boom_stops_before_rotated_wall() {
        let p = Player::default();
        let mut wall = Block::new(Pos::new(0., 2., -2.), 0.05, 4., 6., 0);
        wall.yaw = std::f32::consts::FRAC_PI_2;
        let clipped = camera(&p, &[wall], false, false, Look::default(), None).0;
        assert!((1.7..1.9).contains(&clipped.eye.z));
        assert_eq!(
            camera(&p, &[wall], true, false, Look::default(), None)
                .0
                .eye
                .z,
            0.
        );
        assert!(camera(&p, &[], false, false, Look::default(), None).0.eye.z > 4.);
    }

    #[test]
    fn split_styles_and_gutter() {
        let game = Game {
            players: vec![
                Player {
                    pos: Pos::new(3., 0., 42.),
                    yaw: 0.15,
                    ..Player::default()
                },
                Player {
                    pos: world::spawn(),
                    ..Player::default()
                },
            ],
            ..Game::default()
        };
        for (w, h) in [(80, 24), (120, 40)] {
            let mut buffer = Buffer::empty(Rect::new(0, 0, w, h));
            let left = Rect::new(0, 1, w / 2 - 1, h - 2);
            let right = Rect::new(w / 2, 1, w / 2, h - 2);
            {
                let mut target = Frame::new(&mut buffer);
                let mut cx = PaintCx::new(&mut target);
                draw(&mut cx, left, &game, 0, false, false);
                draw(&mut cx, right, &game, 1, true, true);
            }
            let mut solid = false;
            let mut glyph = false;
            for y in 0..h {
                for x in 0..w {
                    let pt = Point::new(x, y);
                    let cell = buffer.get(pt).unwrap();
                    if left.contains(pt) {
                        solid |= cell.symbol.as_str() == "▀";
                    } else if right.contains(pt) {
                        assert!(cell.symbol.is_ascii());
                        glyph |= cell.symbol.as_str() != " ";
                    } else {
                        assert_eq!(cell.style, Style::new());
                    }
                }
            }
            assert!(
                solid && glyph,
                "{w}: solid={solid}, glyph={glyph}, center={:?}",
                buffer.get(Point::new(w / 4, h / 2)).unwrap().style
            );
        }
    }
}
