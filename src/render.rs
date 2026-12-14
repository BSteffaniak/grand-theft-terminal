//! Seat-local perspective raster. Only presentation state survives between paints.
use crate::{
    env,
    model::{Block, Game, Player, Pos},
    scene, world,
};
use bmux_tui::{
    geometry::Rect,
    paint::PaintCx,
    style::{Color, Style},
};
use bmux_tui_components::{
    raster3d::{
        DirectionalLight, Environment, Fog, FrameBuffer, Instance, Material, Mesh, Rasterizer,
        Transform, View,
    },
    world::{Camera, Vec3},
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

// Sweep the camera boom against expanded oriented boxes, including thin roofs.
fn shorten(start: Pos, delta: Pos, b: &Block) -> f32 {
    let mut end = 1f32;
    let (s, c) = b.yaw.sin_cos();
    let local = |x: f32, z: f32| (x * c - z * s, x * s + z * c);
    let (x, z) = local(start.x - b.pos.x, start.z - b.pos.z);
    let (dx, dz) = local(delta.x, delta.z);
    let mut enter = 0f32;
    for (o, d, size) in [
        (x, dx, b.size.x),
        (z, dz, b.size.z),
        (start.y - b.pos.y, delta.y, b.size.y),
    ] {
        let r = size * 0.5 + 0.19;
        if d.abs() < 1e-6 {
            if o.abs() > r {
                return 1.;
            }
            continue;
        }
        let a = (-r - o) / d;
        let h = (r - o) / d;
        enter = enter.max(a.min(h));
        end = end.min(a.max(h));
        if enter > end {
            return 1.;
        }
    }
    enter
}

fn camera(p: &Player, blocks: &[Block], first: bool, inside: bool) -> Camera {
    let (s, c) = p.yaw.sin_cos();
    let car = p.car.is_some();
    let mut eye = p.pos;
    eye.y += if car { 1.86 } else { 1.63 };
    let (length, rise) = if car {
        (8.3, 2.55)
    } else if inside || p.train.is_some() {
        (2.6, 0.42)
    } else {
        (4.4, 1.14)
    };
    let delta = Pos::new(-s * length, rise, -c * length);
    let mut t: f32 = if first { 0. } else { 1. };
    if !first {
        for b in blocks {
            // The boom starts inside the avatar's head (or the driver's vehicle).
            if b.pos.dist(p.pos) < if car { 1.15 } else { 0.22 }
                && b.size.y < 2.
                && b.size.x < if car { 2.6 } else { 0.75 }
            {
                continue;
            }
            t = t.min(shorten(eye, delta, b));
        }
        for i in 1..=24 {
            let f = i as f32 / 24.;
            if f >= t {
                break;
            }
            if world::height(eye.x + delta.x * f, eye.z + delta.z * f) + 0.25 > eye.y + delta.y * f
            {
                t = f - 1. / 24.;
                break;
            }
        }
    }
    if t * length < 0.85 {
        t = 0.;
    }
    eye.x += t * delta.x;
    eye.y += t * delta.y;
    eye.z += t * delta.z;
    let pitch = if t == 0. {
        0.105
    } else if car {
        0.235
    } else {
        0.26
    };
    let target = Pos::new(eye.x + s, eye.y - pitch, eye.z + c);
    Camera::new(point(eye), point(target))
        .fov(59f64.to_radians())
        .clip(if t == 0. { 0.23 } else { 0.08 }, 155.)
}

fn street(x: f32) -> f32 {
    (x - (x / 80.).round() * 80.).abs()
}
fn ground(x: i32, z: i32) -> Mesh {
    let mut mesh = Mesh::new();
    let marks = |tile: i32| {
        let mut v = Vec::new();
        for i in 0..=10 {
            v.push((tile * 40 + i * 4) as f32);
        }
        let axis = (tile + tile.rem_euclid(2)) * 40;
        for d in [0.15, 5.65, 6., 9., 10.] {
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
            let dx = street(a);
            let dz = street(b);
            let d = dx.min(dz);
            let along = if dx < dz { b } else { a };
            let color = if d < 6. {
                if dx.max(dz) > 9. && d < 0.15 && along.rem_euclid(8.) < 4. {
                    0xffcb69
                } else if dx.max(dz) > 9. && d > 5.65 {
                    0xd8d4bd
                } else {
                    0x424758
                }
            } else if d < 9. {
                0xada59d
            } else {
                0x608867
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
    glow: Mesh,
    tiles: BTreeMap<(i32, i32), Mesh>,
    bands: Vec<u8>,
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
            tiles: BTreeMap::new(),
            bands: Vec::new(),
        }
    }
}
thread_local! {static PASSES:RefCell<Vec<Pass>>=const {RefCell::new(Vec::new())};}

pub fn draw(
    cx: &mut PaintCx<'_, '_>,
    area: Rect,
    game: &Game,
    seat: usize,
    glyph: bool,
    first: bool,
) {
    let Some(p) = game.players.get(seat) else {
        return;
    };
    if area.width == 0 || area.height == 0 {
        return;
    }
    let blocks = scene::blocks(game, seat);
    let indoor = world::inside(p.pos) || p.train.is_some();
    let camera = camera(p, &blocks, first, indoor);
    let Some(view) = View::new(&camera, area.size(), 2.) else {
        return;
    };
    let day = env::light(game.tick);
    let rain = env::rain(game.tick);
    let horizon = if rain {
        mix(0x1e283e, 0xa8bbc5, day)
    } else if day < 0.5 {
        mix(0x101832, 0xffb28a, day * 2.)
    } else {
        mix(0xffb28a, 0xc2eafa, day * 2. - 1.)
    };
    let sky = if rain {
        mix(0x0f1528, 0x53687d, day)
    } else {
        mix(0x030822, 0x408ad3, day)
    };
    let environment = Environment {
        sky: rgb(horizon).rgb().unwrap(),
        ambient: if indoor {
            0.67
        } else {
            0.32 + f64::from(day) * 0.29
        },
        light: DirectionalLight {
            direction: Vec3::new(-0.65, -0.42 - f64::from(day), -0.45),
            color: rgb(mix(0x5272af, if rain { 0xb9c7d0 } else { 0xffeac1 }, day))
                .rgb()
                .unwrap(),
        },
        fog: Fog::Linear {
            start: if rain { 5. } else { 16. },
            end: if rain { 75. } else { 144. },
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
        for b in blocks {
            let pos = point(b.pos);
            let scale = Vec3::new(b.size.x.into(), b.size.y.into(), b.size.z.into());
            if !view.sphere_visible(pos, scale.length() * 0.5) {
                continue;
            }
            let transform = Transform::at(pos)
                .yawed(-f64::from(b.yaw))
                .scaled(scale)
                .affine();
            let tint = rgb(b.color).rgb().unwrap();
            let luminous = tint.r.max(tint.g).max(tint.b) > 235 && b.size.y < 1.5;
            pass.raster.draw(
                &mut pass.frame,
                &view,
                &environment,
                if luminous { &pass.glow } else { &pass.cube },
                &Instance::new(transform).tinted(tint),
            );
        }
        pass.raster.finish(&mut pass.frame, &environment);
        let weather = Weather {
            sky,
            horizon,
            rain: rain && !indoor,
            tick: game.tick,
        };
        pass.paint(cx, area, &view, glyph, weather);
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
                        return skies[usize::from(py - y)];
                    }
                    let c = self.frame.pixel(x, py).unwrap();
                    (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b)
                };
                let mut a = pixel(y);
                let mut b = pixel(y + 1);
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
    fn boom_stops_before_rotated_wall() {
        let p = Player::default();
        let mut wall = Block::new(Pos::new(0., 2., -2.), 0.05, 4., 6., 0);
        wall.yaw = std::f32::consts::FRAC_PI_2;
        let clipped = camera(&p, &[wall], false, false);
        assert!((1.7..1.9).contains(&clipped.eye.z));
        assert_eq!(camera(&p, &[wall], true, false).eye.z, 0.);
        assert!(camera(&p, &[], false, false).eye.z > 4.);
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
