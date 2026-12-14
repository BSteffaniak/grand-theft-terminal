//! Palette contracts with the scene builders. Only fixtures cast pools; windows,
//! signal lenses and vehicle markers are visible without lighting a whole wall.
use super::{Block, PointLight, Pos, district_light, mix, point, rgb, smooth};
use crate::model::Car;

const BUDGET: usize = 24;

pub(super) fn daylight(day: f32) -> f32 {
    // The clock never reaches zero; its 0.09 floor is astronomical night.
    smooth((day - 0.09) / 0.91)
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
    let range = |light: &PointLight| (light.position - origin).length();
    for b in blocks {
        if !fixture(b.color) || (b.pos.y - eye.y).abs() > 6. || b.pos.dist(eye) >= 36. {
            continue;
        }
        let pos = point(b.pos);
        let (color, radius, power) = if indoor {
            (0xffdfaa, 4.8, 0.31)
        } else {
            match b.color {
                0xffcb6a => (0xff993f, 4.2, 0.24 * dark),
                0xffedbb => (0xffedcc, 8., 0.49 * dark),
                _ => (mix(0xffd689, district_light(b.pos), 0.35), 9.5, 0.54 * dark),
            }
        };
        let light = PointLight::new(pos, rgb(color).rgb().unwrap(), radius)
            .intensity(power)
            .bands(16);
        // Keep neighbouring fixtures outside the frustum; their pools can still
        // enter it. A distant station canopy must not crowd out the nearest lamp.
        if lights.len() < BUDGET {
            lights.push(light);
        } else if let Some(last) = lights[reserved..]
            .iter_mut()
            .max_by(|a, b| range(a).total_cmp(&range(b)))
            && range(&light) < range(last)
        {
            *last = light;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
