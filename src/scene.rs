use crate::model::*;
use crate::{city, env, jobs, transit, world};

pub fn blocks(g: &Game, seat: usize) -> Vec<Block> {
    let mut out = Vec::with_capacity(2048);
    world::blocks(g, seat, &mut out);
    transit::blocks(g, seat, &mut out);
    city::blocks(g, seat, &mut out);
    jobs::blocks(g, seat, &mut out);
    crate::places::blocks(g, seat, &mut out);
    let eye = g.players[seat].pos;
    for (id, p) in g.players.iter().enumerate() {
        if p.car.is_some() || eye.dist(p.pos) > 140. {
            continue;
        }
        let Pos { x, y, z } = p.pos;
        let shirt = if id == seat { 0xf4a848 } else { 0x4fdad2 };
        let mut body = Block::new(Pos::new(x, y + 1.04, z), 0.57, 0.78, 0.38, shirt);
        body.yaw = p.yaw;
        out.push(body.shaped(Shape::Bevel));
        out.push(
            Block::new(Pos::new(x, y + 1.59, z), 0.34, 0.35, 0.34, 0xc18766).shaped(Shape::Drum),
        );
        out.push(
            Block::new(Pos::new(x, y + 1.78, z), 0.39, 0.13, 0.39, 0x261f33).shaped(Shape::Dome),
        );
        for sign in [-1., 1.] {
            out.push(
                Block::new(
                    Pos::new(
                        x + 0.15 * sign * p.yaw.cos(),
                        y + 0.34,
                        z - 0.15 * sign * p.yaw.sin(),
                    ),
                    0.21,
                    0.68,
                    0.22,
                    0x232e46,
                )
                .shaped(Shape::Bevel),
            );
        }
    }
    // Wet street reflections persist after a passing shower.
    if !world::inside(eye) {
        for j in -3..=3 {
            for k in -3..=3 {
                let x = ((eye.x / 10.).round() + j as f32) * 10.;
                let z = ((eye.z / 10.).round() + k as f32) * 10.;
                if crate::world::road_distance(x, z) > 4. || crate::transit::trench(x, z) {
                    continue;
                }
                let wet = env::wet(g.tick, x, z);
                if wet > 0.05 {
                    out.push(Block::new(
                        Pos::new(x, world::height(x, z) + 0.035, z),
                        1.6 * wet,
                        0.016,
                        2.8 * wet,
                        0x68859a,
                    ));
                }
            }
        }
    }
    out
}
