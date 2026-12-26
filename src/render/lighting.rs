//! Palette contracts with the scene builders. Only fixtures cast pools; windows,
//! signal lenses and vehicle markers are visible without lighting a whole wall.
use super::{Block, PointLight, Pos, district_light, mix, point, rgb, smooth};
use crate::model::Car;

const BUDGET: usize = 24;

pub(super) fn daylight(day: f32) -> f32 {
    // The clock never reaches zero; its 0.09 floor is astronomical night.
    smooth((day - 0.09) / 0.91)
}

// Below the horizon, trade warm grazing light for cool fill rather than
// reflecting a bright orange sun back up into the night sky. A thick cloud
// deck scatters the key light even when the clock still says noon.
pub(super) fn outdoor_key(day: f32, twilight: f32, elevation: f32, overcast: f32) -> u32 {
    let visible = smooth((elevation + 0.09) / 0.18);
    let clear = mix(mix(0x263762, 0xfff2d7, day), 0xffb16e, twilight * visible);
    let diffuse = mix(0x1a2846, 0x97afc4, day);
    mix(clear, diffuse, overcast)
}

#[test]
fn grazing_key_loses_warmth_below_horizon_and_under_cloud() {
    let key = |y, cover| outdoor_key(0.25, 1., y, cover);
    assert!(key(0.1, 0.) >> 16 > key(-0.1, 0.) >> 16);
    assert_eq!(key(0.1, 1.), key(-0.1, 1.));
    assert_eq!(outdoor_key(0., 0., -1., 0.), 0x263762);
}

fn fixture(color: u32) -> bool {
    matches!(
        color,
        0xffea95 | 0xffde91 | 0xffedbb | 0xffe3a0 | 0xffdf80 | 0xffcb6a | 0xffedce
    )
}

pub(super) fn luminous(color: u32) -> bool {
    fixture(color)
        || matches!(
            color,
            0xffd696
                | 0xffe2a6
                | 0xffce83
                | 0xff7158
                | 0x6ed3a6
                | 0x42ff87
                | 0x43ff95
                | 0x62ffad
                | 0xe64d34
                | 0xffbd27
                | 0xff2924
                | 0xffefb6
                | 0xffb440
                | 0xffedc6
                | 0xfff1b2
                | 0xffeece
                | 0xff3727
                | 0xff372a
                | 0xfff4bd
        )
}

// Compare the same wet scene with the previous pool spread and exposure.
#[cfg(test)]
thread_local! {
    static ORIGINAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PRE_LIFT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn wet_night(sun: f32) -> f64 {
    #[cfg(test)]
    if ORIGINAL.get() {
        return 0.;
    }
    f64::from(smooth(1. - 2. * sun))
}

// Lift unlit surfaces without changing the sky, indoor exposure or day curve.
pub(super) fn rain_ambient(sun: f32) -> f64 {
    0.23 + 0.38 * f64::from(sun) + 0.085 * wet_night(sun)
}

// Outdoor geometry only, before haze. Keep black anchored and taper
// by the brightest channel so saturated lights and paint stay untouched.
pub(super) fn night_shadows(color: u32, sun: f32, depth: f64, ray_y: f64) -> u32 {
    #[cfg(test)]
    if PRE_LIFT.get() {
        return color;
    }
    let peak = (color >> 16).max((color >> 8) & 255).max(color & 255);
    if peak >= 96 || sun >= 0.5 {
        return color;
    }
    // Give low surfaces a foreground gradient before haze takes over at 12 m.
    // Use height below the eye, not screen row: pitching up must not light walls.
    let low = smooth(((-ray_y * depth - 0.5) / 0.8) as f32);
    let near = smooth(((12. - depth) / 10.) as f32);
    let lift =
        (peak as f32 * 0.5).min(12.) * smooth((96 - peak) as f32 / 64.) * (1. + 0.75 * low * near);
    // Equal offsets preserve channel differences; peak + 21 cannot overflow.
    color + 0x010101 * (f64::from(lift) * wet_night(sun)).round() as u32
}

// Dense platform and arcade lamps add up before the raster clamps channels.
// Meter only selected neighbours, never the driver's reserved spots. Radius
// and position stay fixed so the outer reach and nearest-24 ordering survive.
fn meter_pools(pools: &mut [PointLight], amount: f64) {
    if amount == 0. {
        return;
    }
    // Visit each pair once. Each slot still receives its contributions in
    // ascending neighbour order, including when the two radii differ.
    let mut overlap = [0.; BUDGET];
    for (i, pool) in pools.iter().enumerate() {
        for (j, other) in pools.iter().enumerate().skip(i + 1) {
            let distance = (pool.position - other.position).length();
            overlap[i] += (1. - distance / other.radius).max(0.).powi(2);
            overlap[j] += (1. - distance / pool.radius).max(0.).powi(2);
        }
    }
    for (pool, sum) in pools.iter_mut().zip(overlap) {
        pool.intensity /= 1. + amount * (0.12 + 0.65 * sum);
    }
}

pub(super) fn collect(
    lights: &mut Vec<PointLight>,
    blocks: &[Block],
    eye: Pos,
    indoor: bool,
    sun: f32,
    car: Option<&Car>,
) {
    lights.clear();
    let dark = f64::from(1. - sun);
    if !indoor && dark == 0. {
        return;
    }
    // Use the driver's pose, not the presence of a bonnet in the camera pass.
    if !indoor && let Some(c) = car {
        let aim = point(Pos::new(0., -0.09, 1.).rotated(c.yaw, c.pitch, c.roll));
        for side in [-0.59, 0.59] {
            let lens = Pos::new(side, 0.79, 1.9).rotated(c.yaw, c.pitch, c.roll);
            lights.push(
                PointLight::new(
                    point(c.pos) + point(lens),
                    rgb(0xffefd0).rgb().unwrap(),
                    28.,
                )
                .spot(aim, 0.16, 0.47)
                .intensity(0.27 * dark)
                .bands(16),
            );
        }
    }
    let reserved = lights.len();
    let origin = point(eye);
    let mut ranges = None;
    let mut farthest = None;
    // scene::with_avatar scales the wet-road reflection plates by wetness.
    // Spread the existing pools across the dark gaps, with less peak glare.
    // The plates themselves never emit; do not displace a lamp or headlight.
    let wet = if !indoor && sun < 0.5 {
        blocks
            .iter()
            .filter(|b| b.color == 0x68859a && b.size.y == 0.016)
            .map(|b| (b.size.x / 1.6).clamp(0., 1.))
            .fold(0., f32::max)
    } else {
        0.
    };
    let night = smooth(1. - 2. * sun);
    let spread = f64::from(wet * night);
    // Give dry curbs another band of light. At 5 m high and 18 m apart,
    // street lamps still fall short of the midpoint. Rain has its own spread.
    let curb = 0.7 * f64::from((1. - wet) * night);
    for b in blocks {
        if !fixture(b.color) || (b.pos.y - eye.y).abs() > 6. || b.pos.dist(eye) >= 36. {
            continue;
        }
        let pos = point(b.pos);
        // Preserve the last-maximum tie break and the original slot order.
        // Compare actual lengths (not squared values) before building a light.
        let slot = if lights.len() < BUDGET {
            lights.len()
        } else {
            // Scenes within budget need no 3D ranking distances at all.
            let ranges = ranges.get_or_insert_with(|| {
                let mut distances = [0.; BUDGET];
                for i in reserved..BUDGET {
                    distances[i] = (lights[i].position - origin).length();
                }
                distances
            });
            let range = (pos - origin).length();
            let last = *farthest.get_or_insert_with(|| {
                (reserved..BUDGET)
                    .max_by(|&a, &b| ranges[a].total_cmp(&ranges[b]))
                    .unwrap()
            });
            if range < ranges[last] {
                ranges[last] = range;
                farthest = None;
                last
            } else {
                continue;
            }
        };
        let (color, radius, power) = if indoor {
            (0xffdfaa, 4.8, 0.31)
        } else {
            match b.color {
                0xffcb6a => (0xff993f, 4.2, 0.24 * dark),
                0xffedbb => (0xffedcc, 8., 0.49 * dark),
                // Low rail lanterns share the street lamp palette, not its throw.
                0xffde91 if b.size.x < 0.3 && b.size.z < 0.3 => (0xffd689, 4.6, 0.30 * dark),
                color => {
                    let reach = if matches!(color, 0xffde91 | 0xffe3a0) {
                        9.5 + curb
                    } else {
                        9.5
                    };
                    (
                        mix(0xffb557, district_light(b.pos), 0.21),
                        reach,
                        (0.54 + 0.23 * f64::from(night)) * dark,
                    )
                }
            }
        };
        let radius = radius * (1. + 0.30 * spread);
        let mut light = PointLight::new(pos, rgb(color).rgb().unwrap(), radius)
            .intensity(power * (1. - 0.16 * spread))
            .bands(16);
        // The depth-only light pass cannot occlude the recessed lamps with
        // the bridge slab. Keep their broad pools below the deck.
        if !indoor && b.color == 0xffea95 {
            light = light.spot(point(Pos::new(0., -1., 0.)), 0.85, 1.4);
        }
        // Keep neighbouring fixtures outside the frustum; their pools can still
        // enter it. A distant station canopy must not crowd out the nearest lamp.
        if slot == lights.len() {
            lights.push(light);
        } else {
            lights[slot] = light;
        }
    }
    meter_pools(&mut lights[reserved..], f64::from(wet) * wet_night(sun));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_slots_and_metering_match_ordered_scan() {
        let eye = Pos::default();
        let mut blocks = Vec::new();
        let mut expected = Vec::new();
        let range = |l: &PointLight| (l.position - point(eye)).length();
        for i in (0..60).rev() {
            // Equal ranges on opposite sides exercise last-max eviction.
            let x = (i / 2) as f32 * if i % 2 == 0 { 1. } else { -1. };
            let color = if i % 3 == 0 { 0xffcb6a } else { 0xffedbb };
            let b = Block::new(Pos::new(x, 3., 0.), 1., 0.1, 1., color);
            blocks.push(b);
            let mut one = Vec::new();
            collect(&mut one, &[b], eye, false, 0., None);
            let light = one[0];
            if expected.len() < BUDGET {
                expected.push(light);
            } else {
                let last = expected
                    .iter_mut()
                    .max_by(|a, b| range(a).total_cmp(&range(b)))
                    .unwrap();
                if range(&light) < range(last) {
                    *last = light;
                }
            }
        }
        let mut actual = Vec::new();
        collect(&mut actual, &blocks, eye, false, 0., None);
        assert_eq!(actual, expected);
        meter_pools(&mut actual, 0.73);
        for (i, light) in expected.iter().enumerate() {
            let mut overlap = 0.;
            for (j, other) in expected.iter().enumerate() {
                if i != j {
                    let distance = (light.position - other.position).length();
                    overlap += (1. - distance / other.radius).max(0.).powi(2);
                }
            }
            let intensity = light.intensity / (1. + 0.73 * (0.12 + 0.65 * overlap));
            assert_eq!(actual[i].intensity.to_bits(), intensity.to_bits());
        }
    }

    #[test]
    fn wet_night_fill_fades_without_daylight_shift() {
        let mut previous = rain_ambient(0.);
        assert!(previous > 0.30 && previous < 0.33);
        for step in 1..=100 {
            let sun = step as f32 / 100.;
            let fill = rain_ambient(sun);
            assert!(fill >= previous && fill - previous < 0.004);
            if sun >= 0.5 {
                assert_eq!(fill, 0.23 + 0.38 * f64::from(sun));
            }
            previous = fill;
        }
    }

    #[test]
    fn wet_canopy_meters_overlap_not_distant_pools() {
        let lamp = |x| Block::new(Pos::new(x, 4., 0.), 1., 0.15, 0.34, 0xffedbb);
        let eye = Pos::new(0., 0., 0.);
        let plate = Block::new(eye, 1.6, 0.016, 2.8, 0x68859a);
        let blocks = [lamp(0.), lamp(1.), lamp(20.), plate];
        let mut lights = Vec::new();
        collect(&mut lights, &blocks, eye, false, 0., None);
        assert_eq!(lights.len(), 3);
        assert_eq!(lights[0].intensity, lights[1].intensity);
        assert!(lights[0].intensity < 0.75 * lights[2].intensity);
        assert_eq!(lights[0].radius, lights[2].radius);
        collect(&mut lights, &blocks[..3], eye, false, 0., None);
        assert!(lights.iter().all(|l| l.intensity == 0.49));
    }

    #[test]
    fn night_sources_not_paint_and_nearest_pools_win() {
        assert!(luminous(0xffd696) && luminous(0xffe2a6));
        assert!(!luminous(0xffefd2) && !luminous(0xffffff));
        let blocks: Vec<_> = (0..32)
            .rev()
            .map(|i| Block::new(Pos::new(i as f32, 5., 0.), 0.85, 0.15, 0.34, 0xffe3a0))
            .collect();
        let mut lights = Vec::new();
        let eye = Pos::new(0., 0., 0.);
        collect(&mut lights, &blocks, eye, false, daylight(0.09), None);
        assert_eq!(lights.len(), BUDGET);
        assert!(
            lights
                .iter()
                .all(|l| l.position.x < BUDGET as f64 && l.radius > 5. && l.intensity > 0.5)
        );
        collect(&mut lights, &blocks, eye, false, daylight(1.), None);
        assert!(lights.is_empty());
    }

    #[test]
    fn meridian_recesses_light_the_road_not_the_deck() {
        let mut g = crate::fresh(1);
        let eye = Pos::new(-8., 5., 120.);
        g.players[0].pos = eye;
        for tick in [433_000, 1_801_000] {
            g.tick = tick;
            let blocks = crate::scene::blocks(&g, 0);
            let mut lights = Vec::new();
            collect(&mut lights, &blocks, eye, false, 0., None);
            let mut recessed = 0;
            let mut rail = 0;
            for light in lights {
                let b = blocks
                    .iter()
                    .find(|b| fixture(b.color) && point(b.pos) == light.position)
                    .unwrap();
                if b.color == 0xffea95 {
                    let cone = light.spot.unwrap();
                    assert_eq!(cone.direction, point(Pos::new(0., -1., 0.)));
                    assert!(cone.outer > 0. && cone.inner < 0.8);
                    recessed += 1;
                } else if b.color == 0xffde91 && b.pos.y > eye.y && b.size.x == 0.2 {
                    assert!(light.radius < 6. && light.intensity <= 0.30);
                    rail += 1;
                }
            }
            assert_eq!(recessed, 4);
            assert!(rail >= 2);
        }
    }

    #[test]
    fn dry_street_keeps_a_dark_gap_and_walk_signals_cast_no_pool() {
        let eye = Pos::new(0., 0., 9.);
        let lamp = |z| Block::new(Pos::new(0., 5., z), 0.85, 0.15, 0.34, 0xffe3a0);
        let mut blocks = vec![lamp(0.), lamp(18.)];
        for color in [0x62ffad, 0xe64d34] {
            assert!(luminous(color));
            blocks.push(Block::new(eye, 0.28, 0.35, 0.26, color));
        }
        let mut lights = Vec::new();
        collect(&mut lights, &blocks, eye, false, 0., None);
        assert_eq!(lights.len(), 2);
        for light in &lights {
            assert!(light.radius > 9.5);
            assert!(light.radius < (light.position - point(eye)).length());
        }
        collect(&mut lights, &blocks, eye, false, 0.5, None);
        assert!(lights.iter().all(|l| l.radius == 9.5));
    }

    #[test]
    fn wet_approach_spreads_only_existing_pools() {
        let mut g = crate::fresh(1);
        g.tick = 1_801_000;
        let eye = Pos::new(0., 0., 108.);
        g.players[0].pos = eye;
        assert!(crate::env::rain_at(g.tick, eye.x, eye.z));
        let mut blocks = crate::scene::blocks(&g, 0);
        let mut wet = Vec::new();
        let mut dry = Vec::new();
        collect(&mut wet, &blocks, eye, false, 0., None);
        assert!(!wet.is_empty() && wet.len() <= BUDGET);
        blocks.retain(|b| b.color != 0x68859a);
        collect(&mut dry, &blocks, eye, false, 0., None);
        assert_eq!(wet.len(), dry.len());
        for (a, b) in wet.iter().zip(&dry) {
            assert_eq!(a.position, b.position);
            assert!(a.radius > b.radius && a.intensity < b.intensity);
        }
        let paint = [0x68859a, 0xddd8c7, 0xffbf54, 0xdcd6bf, 0xece5cf];
        assert!(paint.iter().all(|&c| !luminous(c)));
        let panels = paint.map(|c| Block::new(eye, 1.6, 0.016, 2.8, c));
        collect(&mut wet, &panels, eye, false, 0., None);
        assert!(wet.is_empty());
    }

    #[test]
    fn station_exit_tracks_nearest_pools_and_daylight_cutoff() {
        let mut g = crate::fresh(1);
        g.tick = 1_801_000;
        let mut lights = Vec::new();
        let mut canopy = 0;
        for i in 0..=12 {
            let eye = Pos::new(0., 0., 7. + i as f32 * 0.5);
            g.players[0].pos = eye;
            let blocks = crate::scene::blocks(&g, 0);
            let mut distances: Vec<_> = blocks
                .iter()
                .filter(|b| {
                    fixture(b.color) && (b.pos.y - eye.y).abs() <= 6. && b.pos.dist(eye) < 36.
                })
                .map(|b| (point(b.pos) - point(eye)).length())
                .collect();
            distances.sort_by(f64::total_cmp);
            distances.truncate(BUDGET);
            collect(&mut lights, &blocks, eye, false, 0., None);
            let mut actual: Vec<_> = lights
                .iter()
                .map(|l| (l.position - point(eye)).length())
                .collect();
            actual.sort_by(f64::total_cmp);
            assert_eq!(actual, distances, "{eye:?}");
            canopy += usize::from(blocks.iter().any(|b| {
                b.color == 0xffedbb
                    && b.size.x == 20.
                    && lights.iter().any(|l| l.position == point(b.pos))
            }));
            collect(&mut lights, &blocks, eye, false, daylight(1.), None);
            assert!(lights.is_empty());
        }
        println!("Salt exit: station canopy selected at {canopy}/13 poses");
        assert!(canopy > 0);
    }

    use crate::render::{Look, PASSES, PaintCx, Rect, draw_look};
    use bmux_tui::{buffer::Buffer, frame::Frame, geometry::Point};
    use std::{fmt::Write, fs};

    fn split(g: &crate::model::Game, pitch: f32, glyph: bool) -> Buffer {
        let mut output = Buffer::empty(Rect::new(0, 0, 80, 24));
        for seat in 0..2 {
            draw_look(
                &mut PaintCx::new(&mut Frame::new(&mut output)),
                Rect::new(40 * seat as u16, 0, 40, 24),
                g,
                seat,
                glyph,
                true,
                Look {
                    pitch,
                    ..Look::default()
                },
            );
        }
        output
    }

    // Count dim and hot lower-field samples, horizontal edges and ink
    // separation after terminal quantization. These are not recognition scores.
    fn inspect(buf: &Buffer, glyph: bool) -> (String, [usize; 5]) {
        let mut ansi = String::new();
        let mut stats = [0; 5];
        let luma = |r: u8, g: u8, b: u8| {
            (54 * u32::from(r) + 183 * u32::from(g) + 19 * u32::from(b)) / 256
        };
        for y in 0..24 {
            let mut prev = 0;
            for x in 0..80 {
                let cell = buf.get(Point::new(x, y)).unwrap();
                let bg = cell.style.bg.unwrap().rgb().unwrap();
                let fg = cell.style.fg.and_then(|c| c.rgb()).unwrap_or(bg);
                let ch = cell.symbol.as_str();
                write!(
                    ansi,
                    "\x1b[38;2;{};{};{};48;2;{};{};{}m{ch}",
                    fg.r, fg.g, fg.b, bg.r, bg.g, bg.b
                )
                .unwrap();
                if y >= 12 && x < 40 {
                    let a = luma(fg.r, fg.g, fg.b);
                    let b = luma(bg.r, bg.g, bg.b);
                    let value = if ch == " " { b } else { (a + b) / 2 };
                    stats[0] += usize::from(value < 24);
                    stats[1] += usize::from(value > 190);
                    stats[2] += usize::from(x > 0 && value.abs_diff(prev) >= 16);
                    if glyph && ch != " " {
                        stats[3] += 1;
                        stats[4] += usize::from(a.abs_diff(b) >= 48);
                    }
                    prev = value;
                }
            }
            ansi.push_str("\x1b[0m\n");
        }
        (ansi, stats)
    }

    #[test]
    fn night_shadows_keep_black_highlights_and_daylight() {
        for color in [0, 0x600000, 0x006000, 0x000060, 0xffedbb, 0xffffff] {
            assert_eq!(night_shadows(color, 0., 2., -0.8), color);
        }
        let level = |sun| night_shadows(0x101820, sun, 3., 0.);
        assert_eq!(level(0.), 0x1c242c);
        assert_eq!(level(0.25), 0x161e26);
        assert_eq!(level(0.5), 0x101820);
    }

    #[test]
    fn low_night_gradient_survives_half_block_quantization() {
        let road = |d, sun| night_shadows(0x101820, sun, d, -1.6 / d) & 0xfcfcfc;
        let [near, mid, far] = [2., 7., 12.].map(|d| road(d, 0.));
        assert!(near > mid && mid > far);
        assert_eq!(far, 0x1c242c);
        assert_eq!(road(2., 1.), 0x101820);
        assert_eq!(night_shadows(0x101820, 0., 2., 0.5), far);
    }

    #[test]
    fn wet_approach_against_metered_pre_lift() {
        crate::stage::classic_only();
        let mut g = crate::fresh(2);
        g.tick = 1_801_000;
        // The already-metered Meridian junction has no dim lower cells;
        // the adjacent Jade street approach still loses the curb in shadow.
        let yaw = -1.9_f32;
        for (i, p) in g.players.iter_mut().enumerate() {
            let offset = i as f32 * 0.85;
            p.pos = Pos::new(25. + offset * yaw.cos(), 0., 87.6 - offset * yaw.sin());
            p.yaw = yaw + i as f32 * std::f32::consts::PI;
        }
        // Keep the current ambient and pool metering for both passes.
        let [before, after] = [true, false].map(|control| {
            PASSES.with_borrow_mut(Vec::clear);
            PRE_LIFT.set(control);
            inspect(&split(&g, 0., false), false).1
        });
        println!("Jade solid pre-lift/new dim, hot, edges, ink, strong: {before:?} {after:?}");
        assert!(after[0] < before[0]);
        assert_eq!(after[1], before[1]);
        assert!(after[2] * 10 >= before[2] * 9);
    }

    #[test]
    #[ignore = "serial 80x24 wet night split; distribute numbered ANSI pairs without key"]
    fn wet_night_blind_pairs_and_exit_trace() {
        use std::f32::consts::PI;
        let root = "target/citylife/night";
        fs::create_dir_all(root).unwrap();
        let mut key = String::from(
            "id\toriginal\tview\ttick\tpos\tyaw\tpitch\tglyph\tpools\tdim/hot/edges/ink/strong\n",
        );
        let mut id = 0_u64;
        let mut changed = 0;
        let mut approach = [[0; 5]; 2];
        let mut exit = [[[0_usize; 5]; 2]; 2];
        let tick = 1_801_000;
        let mut roof = Pos::new(504., 0., 19.);
        roof.y = crate::world::roof(roof).unwrap();
        let views = [
            ("approach", Pos::new(0., 0., 108.), 0., 0.14),
            ("underpass", Pos::new(0., 0., 119.), 0., 0.38),
            ("street", Pos::new(25., 0., 87.6), -1.9, 0.),
            ("roof", roof, PI, -0.12),
            ("train", crate::transit::passenger(tick, 0, 3., 0.), 0., 0.),
            ("station", Pos::new(0., 0., 13.), PI, 0.),
            ("exit", Pos::new(0., 0., 7.), 0., 0.),
        ];
        for (name, start, yaw, pitch) in views {
            let frames = match name {
                "exit" => 13,
                "train" => 4,
                _ => 1,
            };
            for glyph in [false, true] {
                let mut baseline = Vec::new();
                for original in [true, false] {
                    // Clear both seats' temporal history once per trajectory.
                    PASSES.with_borrow_mut(Vec::clear);
                    ORIGINAL.set(original);
                    let mut g = crate::fresh(2);
                    for i in 0..frames {
                        g.tick = tick + i * 3;
                        let mut pos = start;
                        if name == "exit" {
                            pos.z += i as f32 * 0.5;
                        } else if name == "train" {
                            pos = crate::transit::passenger(g.tick, 0, 3., 0.);
                        }
                        for (seat, p) in g.players.iter_mut().enumerate() {
                            p.pos = pos;
                            p.train = (name == "train").then_some(0);
                            p.yaw = yaw + seat as f32 * PI;
                            if seat == 1 {
                                p.pos.x += 0.85 * yaw.cos();
                                p.pos.z -= 0.85 * yaw.sin();
                            }
                        }
                        let (ansi, stats) = inspect(&split(&g, pitch, glyph), glyph);
                        let pools = PASSES.with_borrow(|passes| passes[0].lights.len());
                        assert!(pools <= BUDGET);
                        if name == "approach" && !glyph {
                            approach[usize::from(!original)] = stats;
                        }
                        if name == "exit" {
                            let totals = &mut exit[usize::from(glyph)][usize::from(!original)];
                            for (total, count) in totals.iter_mut().zip(stats) {
                                *total += count;
                            }
                        }
                        let number = id + i;
                        let variant = if original == number.is_multiple_of(3) {
                            'a'
                        } else {
                            'b'
                        };
                        fs::write(format!("{root}/{number:03}{variant}.ansi"), &ansi).unwrap();
                        writeln!(
                            key,
                            "{number:03}{variant}\t{original}\t{name}\t{}\t{pos:?}\t{yaw}\t{pitch}\t{glyph}\t{pools}\t{stats:?}",
                            g.tick
                        )
                        .unwrap();
                        if original {
                            baseline.push(ansi);
                        } else if baseline[i as usize] != ansi {
                            changed += 1;
                        }
                    }
                    ORIGINAL.set(false);
                }
                id += frames;
            }
        }
        fs::write(format!("{root}/key.tsv"), key).unwrap();
        println!("Meridian solid original/new dim, hot, edges, ink, strong: {approach:?}");
        println!("Exit [solid,glyph][original,new] dim, hot, edges, ink, strong: {exit:?}");
        println!("80x24 split: {changed}/{id} pairs differ; inspect both seats");
        assert!(changed > 0);
    }
}
