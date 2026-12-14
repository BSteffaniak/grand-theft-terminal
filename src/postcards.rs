//! Repeatable visual checks of actual terminal cells, not an offline renderer.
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
    let area = Rect::new(0, 0, 200, 64);
    let mut image = b"P6\n400 512\n255\n".to_vec();
    image.resize(image.len() + 400 * 512 * 3, 0);
    let base = image.len() - 400 * 512 * 3;
    for (i, (x, z, yaw, height, pitch)) in [
        (2., 67., 0.63, 0., 0.16),
        (0., 80., 0.3, 23., -0.08),
        (2., 132., 0., 0., 0.04),
        (123., 356., 0.8, 0., 0.03),
        (-4466., 3344., -0.653, 0., 0.12),
        (2301., 3325., -2.224, 16., -0.24),
        (-44., -3510., -0.668, 1., -0.15),
        (24., 21., 0.55, 0., -0.12),
    ]
    .into_iter()
    .enumerate()
    {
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
        let mut buf = Buffer::empty(area);
        render::draw_look(
            &mut PaintCx::new(&mut Frame::new(&mut buf)),
            area,
            &g,
            0,
            false,
            !(2..4).contains(&i),
            Look {
                pitch,
                ..Default::default()
            },
        );
        for y in 0..64 {
            for x in 0..200 {
                let cell = buf.get(Point::new(x, y)).unwrap();
                let style = cell.style;
                for dy in 0..2 {
                    let rgb = if dy == 0 && cell.symbol.as_str() == "▀" {
                        style.fg
                    } else {
                        style.bg
                    }
                    .unwrap()
                    .rgb()
                    .unwrap();
                    let index = base
                        + 3 * ((i / 2 * 128 + usize::from(y) * 2 + dy) * 400
                            + i % 2 * 200
                            + usize::from(x));
                    image[index..index + 3].copy_from_slice(&[rgb.r, rgb.g, rgb.b]);
                }
            }
        }
    }
    std::fs::create_dir_all("target").unwrap();
    std::fs::write("target/postcards.ppm", image).unwrap();
}
