use crate::model::*;
use crate::{city, env, jobs, transit, world};

pub fn blocks(g: &Game, seat: usize) -> Vec<Block> {
    with_avatar(g, seat).0
}
pub fn with_avatar(g: &Game, seat: usize) -> (Vec<Block>, usize) {
    let mut out = Vec::with_capacity(2048);
    world::blocks(g, seat, &mut out);
    transit::blocks(g, seat, &mut out);
    city::blocks(g, seat, &mut out);
    jobs::blocks(g, seat, &mut out);
    crate::places::blocks(g, seat, &mut out);
    let eye = g.players[seat].pos;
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
    let draw = |out: &mut Vec<Block>, id: usize| {
        let p = &g.players[id];
        let d = eye.dist(p.pos);
        if p.car.is_none() && d <= 140. {
            let phase = f32::from(p.stride) * std::f32::consts::TAU / 65536.;
            crate::people::person(
                out,
                p.pos,
                p.yaw,
                1_000_000 + id as u32,
                phase,
                p.moving,
                d < 24.,
            );
        }
    };
    for id in 0..g.players.len() {
        if id != seat {
            draw(&mut out, id);
        }
    }
    let start = out.len();
    draw(&mut out, seat);
    (out, start)
}
