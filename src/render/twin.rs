//! What `shade.wgsl` is told of a frame. Places are offsets from the eye, subtracted in f64: a
//! GPU's f32 is good to half a millimetre only, eight kilometres from the world's middle.
use super::*;

/// The shader, of which there is one: only the data changes.
pub(super) fn source() -> Arc<str> {
    static SOURCE: std::sync::OnceLock<Arc<str>> = std::sync::OnceLock::new();
    SOURCE
        .get_or_init(|| include_str!("shade.wgsl").into())
        .clone()
}

// 24 bits, which an f32 holds exactly.
fn ink(color: u32) -> f32 {
    color as f32
}

pub(super) fn data(
    shot: &library::Shot<'_>,
    surfaces: &reflections::Surfaces,
    lights: &[PointLight],
    rain: &library::Rain,
) -> Vec<[f32; 4]> {
    const FIXED: usize = 10;
    let library::Shot {
        area,
        view,
        weather: w,
        night_sun,
        ..
    } = shot;
    let lens = view.lens();
    let eye = lens.camera.eye;
    let (waters, pools) = surfaces.offsets(view);
    // Only wet streets have streaks; the same lights, in the same order, as `streaks` takes.
    let lights: Vec<_> = lights
        .iter()
        .filter(|light| !pools.is_empty() && light.spot.is_none_or(|s| s.direction.y <= -0.95))
        .collect();
    let at_pools = FIXED + 2 * waters.len();
    let at_lights = at_pools + pools.len();
    let at_rows = at_lights + 2 * lights.len();
    let count = |count: usize| count as f32;

    // The angles of the ripples at the eye, brought near zero. Model z is -z.
    let near = |angle: f64| {
        let turn = std::f64::consts::TAU;
        (angle - turn * (angle / turn).round()) as f32
    };
    let phase = f64::from((w.tick % 360) as f32 * std::f32::consts::TAU / 360.);
    let [a, b, c, d] = [3.1_f32, 0.67, 2.7, 1.4].map(f64::from);
    let outer = |phase: f64| near(-eye.z * a + eye.x * b + phase);
    let inner = |phase: f64| near(eye.x * c + eye.z * d - phase);

    let sun = [w.sun.x, w.sun.y, w.sun.z].map(|v| v as f32);
    let direct = (1. - w.overcast) * smooth((sun[1] + 0.12) * 8.);
    let ticks = rain.tick;
    let mut data = vec![
        [w.zenith, w.horizon, w.cloud, w.cloud_base].map(ink),
        [ink(w.air), ink(w.dusk), w.twilight, w.overcast],
        [sun[0], sun[1], sun[2], direct],
        [w.drift.0, w.drift.1, w.front.cloud, w.front.fog],
        [
            w.front.rain,
            w.front.visibility,
            w.twilight * (1. - w.overcast),
            night_sun.map_or(-1., |sun| smooth(1. - 2. * sun)),
        ],
        [
            f32::from(area.width),
            lens.camera.near as f32,
            rain.density as f32,
            f32::from(u8::from(w.drops)),
        ],
        [outer(phase), inner(phase), outer(0.), inner(0.)],
        [
            (ticks & 0xffff) as f32,
            (ticks >> 16) as f32,
            count(FIXED),
            count(at_pools),
        ],
        [
            count(waters.len()),
            count(pools.len()),
            count(lights.len()),
            f32::from(area.height),
        ],
        [rain.wind, rain.night, count(at_lights), count(at_rows)],
    ];
    data.extend(waters.into_iter().flatten());
    data.extend(pools);
    for light in lights {
        let to = light.position - eye;
        let c = light.color;
        let tint = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
        data.push([to.x, to.y, to.z, light.radius].map(|v| v as f32));
        data.push([ink(tint), light.intensity as f32, 0., 0.]);
    }
    if w.drops {
        data.extend(
            (0..area.height.div_ceil(4))
                .map(|four| std::array::from_fn(|i| rain.drift(4 * four + i as u16) as f32)),
        );
    }
    data
}
