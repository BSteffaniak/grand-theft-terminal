use crate::model::*;
use crate::{city, env, jobs, transit, world};

mod surfaces;

pub fn blocks(g: &Game, seat: usize) -> Vec<Block> {
    with_avatar(g, seat).0
}
pub fn with_avatar(g: &Game, seat: usize) -> (Vec<Block>, usize) {
    let mut out = Vec::with_capacity(2048);
    world::blocks(g, seat, &mut out);
    surfaces::landscape(&mut out, g.players[seat].pos, g.tick);
    crate::buses::blocks(g, seat, &mut out);
    crate::ferry::blocks(g, seat, &mut out);
    crate::districts::blocks(g, seat, &mut out);
    crate::people::blocks(g, seat, &mut out);
    transit::blocks(g, seat, &mut out);
    city::blocks(g, seat, &mut out);
    crate::flight::blocks(g, seat, &mut out);
    crate::marine::blocks(g, seat, &mut out);
    crate::machines::blocks(g, seat, &mut out);
    crate::recreation::blocks(g, seat, &mut out);
    crate::encounters::blocks(g, seat, &mut out);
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
                    let p = Pos::new(x, world::height(x, z) + 0.035, z);
                    surfaces::puddle(&mut out, p, wet, eye);
                }
            }
        }
    }
    let draw = |out: &mut Vec<Block>, id: usize| {
        let p = &g.players[id];
        let d = eye.dist(p.pos);
        if p.car.is_none()
            && d <= 140.
            && !crate::city::motor_rider(g, id)
            && !crate::flight::mounted(g, id)
            && !crate::marine::mounted(g, id)
            && !crate::machines::mounted(g, id)
            && !crate::recreation::mounted(g, id)
        {
            crate::people::avatar_action(out, p, id, d < 24., 0., g.tick);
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
