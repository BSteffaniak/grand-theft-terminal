//! A view drawn by `bmux_raster3d`: the same draws as the classic renderer's, with GTT's night,
//! puddles, haze, sky and rain as an effect over the pixels, and GTT's own cells made of them.
use super::*;
use crate::stage::Renderer;
use bmux_raster3d::{Backend, CellEncoding, DisplayCapabilities, Effect, Output, Raster3d};
use bmux_tui::capabilities::TerminalGraphics;

/// A seat's renderer, for one pixel scale.
pub(super) struct Library {
    raster: Raster3d,
    scale: u16,
    /// The size of the last view, whose glyph bands are kept.
    pub(super) cells: bmux_tui::geometry::Size,
}

/// What a view shows, and how.
pub(super) struct Shot<'s> {
    pub area: Rect,
    pub view: &'s View,
    pub environment: &'s Environment,
    pub glyph: bool,
    pub weather: Weather,
    pub night_sun: Option<f32>,
    /// Between two ticks: it leaves no trace.
    pub preview: bool,
}

fn raw(c: bmux_raster3d::Rgb) -> u32 {
    (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b)
}

impl Library {
    #[cfg(feature = "native")]
    pub(super) fn report(&self) -> Option<bmux_raster3d::Report> {
        self.raster.report()
    }

    fn new(renderer: Renderer, scale: u16, seat: usize, shown: bool) -> Self {
        let mut builder = Raster3d::builder()
            .key(format!("port-meridian/view/{seat}"))
            .cell_aspect(2.)
            .keep_pixels(true);
        if renderer == Renderer::Cpu {
            builder = builder.backend(Backend::CPU);
        }
        let builder = if scale > 1 {
            let builder = builder
                .output(Output::Presenter)
                .density([scale, 2 * scale])
                .cells_from_image(true)
                // Only GTT's own window samples textures; nobody sees the cells below.
                .cells_under_textures(false);
            if renderer == Renderer::Auto && shown {
                // What the window says of itself, its GPU included.
                builder
            } else {
                // GTT has already decided for pixels, and how many.
                let graphics = TerminalGraphics {
                    presenter: true,
                    ..DisplayCapabilities::TRUE_COLOR.graphics
                };
                builder.display(DisplayCapabilities::TRUE_COLOR.graphics(graphics))
            }
        } else {
            builder.output(Output::Cells(CellEncoding::HalfBlocks))
        };
        Self {
            raster: builder.build().expect("one sample, and a density in range"),
            scale,
            cells: bmux_tui::geometry::Size::default(),
        }
    }
}

impl Pass {
    pub(super) fn paint_library(&mut self, cx: &mut PaintCx<'_, '_>, shot: &Shot<'_>, seat: usize) {
        let &Shot {
            area,
            view,
            environment,
            glyph,
            weather,
            night_sun,
            preview,
        } = shot;
        let w = usize::from(area.width);
        if glyph {
            self.bands.resize(w * usize::from(area.height), 0);
        }
        let scale = view.pixels().width / area.width;
        let renderer = self.raster.renderer;
        let mut library = self
            .library
            .take()
            .filter(|library| library.scale == scale)
            .unwrap_or_else(|| Library::new(renderer, scale, seat, cx.display().is_some()));
        library.cells = area.size();

        let [east, south] = weather.front.wind;
        let across = Vec3::new(east.into(), 0., -f64::from(south));
        let rain = Rain {
            density: (weather.front.rain * 6.).ceil() as u32,
            wind: view.lens().basis.right.dot(across) as f32,
            night: night_sun.map_or(0., |sun| smooth(1. - 2. * sun)),
            tick: (weather.tick / 2) as u32,
            drops: weather.drops,
        };
        let effect = self.shading(shot, rain);
        let raster = &mut library.raster;
        if preview {
            raster.preview();
        }
        let camera = &view.lens().camera;
        let shown = raster.draw(cx, area, camera, environment, |scene, _| {
            for part in &self.raster.parts {
                scene.part(part);
            }
            for (mesh, instance) in &self.raster.draws {
                scene.draw(mesh, instance);
            }
            scene.light(&self.lights);
            scene.effect(&effect);
        });
        let shown = shown.expect("the CPU draws what nothing else does");

        let bands = &mut self.bands;
        shown.paint_with(cx, Some(&mut self.hold), |cell| {
            let [x, row] = cell.cell();
            let drop = rain.falls(x, row, cell.depth(0, 0));
            let [mut a, mut b] = [0, 1].map(|y| raw(cell.color(0, y).unwrap()));
            if glyph {
                let line = outline(x == 0, |x, y| cell.depth(x, y));
                if drop {
                    return (
                        if rain.wind > 0. { "\\" } else { "/" },
                        Style::new()
                            .fg(rgb(mix(0xaccde8, 0x708ca8, rain.night)))
                            .bg(rgb(0x202e42)),
                    );
                }
                if cell.depth(0, 0).is_none() && cell.depth(0, 1).is_none() && line.is_none() {
                    let sky = mix(0x050b1c, mix(a, b, 0.5), 0.64);
                    return (" ", Style::new().bg(banded(sky, 0xf8f8f8)));
                }
                let band = &mut bands[usize::from(row) * w + usize::from(x)];
                return ascii(mix(a, b, 0.5), band, line);
            }
            if drop {
                a = rain_streak(a, false, rain.night);
                b = rain_streak(b, true, rain.night);
            }
            let [upper, lower] = [a, b].map(|c| banded(c, 0xfcfcfc));
            if upper == lower {
                (" ", Style::new().bg(lower))
            } else {
                ("▀", Style::new().fg(upper).bg(lower))
            }
        });
        self.library = Some(library);
    }

    /// Everything between the lit scene and the picture, for the CPU and, where a GPU may draw,
    /// as a shader.
    fn shading(&mut self, shot: &Shot<'_>, rain: Rain) -> Effect {
        let (weather, night_sun) = (shot.weather, shot.night_sun);
        let on_cpu = self.raster.renderer == Renderer::Cpu;
        let data = (!on_cpu).then(|| twin::data(shot, &self.surfaces, &self.lights, &rain));
        let surfaces = Arc::new(std::mem::take(&mut self.surfaces));
        let reflective = surfaces.active();
        let lights: Arc<[PointLight]> = self.lights.as_slice().into();
        let width = shot.area.width;
        let scale = shot.view.pixels().width / width;
        // A picture has its rain in it; cells get theirs when they are made.
        let rains = scale > 1 && rain.drops;
        // Even a corner ray inside this forward depth travels at most 12 m: no haze.
        let lens = shot.view.lens();
        let pixels = shot.view.pixels();
        let dx = lens.cx.max(f64::from(pixels.width) - lens.cx) / lens.fx;
        let dy = lens.cy.max(f64::from(pixels.height) - lens.cy) / lens.fy;
        let clear_depth = 12. / (1. + dx * dx + dy * dy).sqrt();
        let clear = night_sun.is_none() && !reflective;
        let flat_horizon = weather.twilight * (1. - weather.overcast) == 0.;
        // `Pixel::ray` in the same order of operations, half of it worked out once a column.
        let right = |x: u16| (f64::from(x) + 0.5 - lens.cx) / lens.fx;
        let ahead = |x| lens.basis.forward.add_scaled(lens.basis.right, right(x));
        let columns: Vec<Vec3> = (0..pixels.width).map(ahead).collect();
        let (up, cy, fy) = (lens.basis.up, lens.cy, lens.fy);
        let ray = move |pixel: &bmux_raster3d::Pixel<'_>| {
            let factor = (cy - f64::from(pixel.y) - 0.5) / fy;
            columns[usize::from(pixel.x)].add_scaled(up, factor)
        };
        let shade = move |pixel: &bmux_raster3d::Pixel<'_>, scene: Option<&FrameBuffer>| {
            let lens = pixel.view().lens();
            let color = if let Some(depth) = pixel.depth {
                if depth <= clear_depth && clear && !rains {
                    return pixel.color;
                }
                let ray = ray(pixel);
                let mut color = raw(pixel.color);
                if let Some(sun) = night_sun {
                    color = lighting::night_shadows(color, sun, depth, ray.y);
                }
                if reflective && let Some(frame) = scene {
                    let view = reflections::ReflectionView {
                        lens,
                        frame,
                        ground: Some(pixel.tag == tag::GROUND),
                        lights: &lights,
                        weather: &weather,
                    };
                    color = surfaces.shade(&view, [pixel.x, pixel.y], ray, depth, color);
                }
                if depth > clear_depth {
                    color = weather.haze(color, depth, ray, lens.camera.eye.y);
                }
                color
            } else {
                let ray = ray(pixel);
                // Normalization cannot turn a downward ray upward.
                if flat_horizon && ray.y <= 0. {
                    weather.horizon
                } else {
                    weather.sky(ray)
                }
            };
            if rains && let Some(scene) = scene {
                let step = pixel.y % (2 * scale);
                let left = (scale / 2 + 1 - step / 4).min(scale - 1);
                let offset = if rain.wind > 0. {
                    scale - 1 - left
                } else {
                    left
                };
                let (x, row) = (pixel.x / scale, pixel.y / (2 * scale));
                let depth = || scene.depth(x * scale + scale / 2, 2 * row * scale + scale / 2);
                if pixel.x % scale == offset && rain.falls(x, row, depth()) {
                    return rgb(rain_streak(color, step >= scale, rain.night))
                        .rgb()
                        .unwrap();
                }
            }
            rgb(color).rgb().unwrap()
        };
        if on_cpu && !reflective && !rains {
            // Nothing is read but the pixel, which saves a pass over the frame.
            return Effect::pixel(move |pixel| shade(pixel, None));
        }
        let effect = Effect::view(move |pixel, scene| shade(pixel, Some(scene)));
        match data {
            Some(data) => effect.wgsl(twin::source(), data),
            None => effect,
        }
    }
}

/// A frame's rain.
#[derive(Clone, Copy)]
pub(super) struct Rain {
    /// How many of 256 cells have a drop.
    pub density: u32,
    /// The wind to the right.
    pub wind: f32,
    pub night: f32,
    pub tick: u32,
    pub drops: bool,
}

impl Rain {
    /// How far it has drifted at `row`.
    pub(super) fn drift(&self, row: u16) -> i32 {
        (self.wind * f32::from(row) / 14.).round() as i32
    }

    /// Whether a drop is seen in a cell that shows something `depth` away, or the sky.
    fn falls(&self, x: u16, row: u16, depth: Option<f64>) -> bool {
        self.drops
            && rain_sample(
                u32::from(x).wrapping_sub_signed(self.drift(row)),
                u32::from(row).wrapping_sub(self.tick),
            ) < self.density
            && depth.unwrap_or(160.) > 1.
    }
}

// `edge`, asking for depths around the cell.
fn outline(first: bool, depth: impl Fn(i16, i16) -> Option<f64>) -> Option<&'static str> {
    let at = |x, y| depth(x, y).unwrap_or(horizon::FAR * 2.);
    let (a, b) = (at(0, 0), at(0, 1));
    let jump = |u: f64, v: f64| (u - v) / u.max(v);
    let dy = jump(a, b);
    let dx = if first {
        0.
    } else {
        jump(at(-1, 0).min(at(-1, 1)), a.min(b))
    };
    match (dx.abs() > 0.23, dy.abs() > 0.23) {
        (true, true) => Some(if dx * dy > 0. { "/" } else { "\\" }),
        (true, false) => Some("|"),
        (false, true) => Some("-"),
        _ => None,
    }
}
