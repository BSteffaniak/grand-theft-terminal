use crate::model::*;
use crate::{city, env, jobs, transit, world};

mod surfaces;

pub fn blocks(g: &Game, seat: usize) -> Vec<Block> {
    with_avatar(g, seat).0
}
pub fn with_avatar(g: &Game, seat: usize) -> (Vec<Block>, usize) {
    with_avatar_reusing(g, seat, Vec::new())
}

// Reuse storage only. The previous frame may include camera edits and skyline
// blocks; start empty before any emitter observes the output or its length.
pub(crate) fn with_avatar_reusing(
    g: &Game,
    seat: usize,
    mut out: Vec<Block>,
) -> (Vec<Block>, usize) {
    out.clear();
    out.reserve(2048);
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
        reflections(&mut out, eye, g.tick);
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

// Survey only the fixed road samples. Wetness, close detail and cover
// remain live. Key the exact rounded grid origins, not the player's cell.
fn reflections(out: &mut Vec<Block>, eye: Pos, tick: u64) {
    type Grid = ((u32, u32), Box<[Pos]>);
    thread_local! {
        static GRIDS: std::cell::RefCell<std::collections::VecDeque<Grid>> = const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
    }
    let (cx, cz) = ((eye.x / 10.).round(), (eye.z / 10.).round());
    let key = (cx.to_bits(), cz.to_bits());
    GRIDS.with_borrow_mut(|grids| {
        let samples = if let Some((_, samples)) = grids.iter().find(|(k, _)| *k == key) {
            samples
        } else {
            let mut samples = Vec::new();
            for j in -3..=3 {
                for k in -3..=3 {
                    let x = (cx + j as f32) * 10.;
                    let z = (cz + k as f32) * 10.;
                    if world::road_distance(x, z) > 4. || transit::trench(x, z) {
                        continue;
                    }
                    samples.push(Pos::new(x, world::height(x, z) + 0.035, z));
                }
            }
            if grids.len() == 8 {
                grids.pop_front();
            }
            grids.push_back((key, samples.into_boxed_slice()));
            &grids.back().unwrap().1
        };
        for &p in samples.iter() {
            let wet = env::wet(tick, p.x, p.z);
            if wet > 0.05 {
                surfaces::puddle(out, p, wet, eye);
            }
        }
    });
}

#[test]
fn reused_scene_preserves_order_and_avatar_boundary() {
    let mut game = crate::fresh(2);
    game.players[1].pos = game.players[0].pos;
    let mut scratch = Vec::new();
    for (seat, tick, car) in [(0, 0, None), (1, 2400, Some(0)), (1, 2401, None)] {
        game.tick = tick;
        game.players[seat].car = car;
        let (expected, start) = with_avatar(&game, seat);
        scratch.push(expected[0]);
        let (mut actual, boundary) = with_avatar_reusing(&game, seat, scratch);
        assert_eq!(boundary, start);
        assert_same_blocks(&actual, &expected);

        // Simulate a first-person cut followed by extra render-only geometry.
        actual.truncate(boundary);
        actual.push(expected[0]);
        let allocation = (actual.as_ptr(), actual.capacity());
        let (again, boundary) = with_avatar_reusing(&game, seat, actual);
        assert_eq!((again.as_ptr(), again.capacity()), allocation);
        assert_eq!(boundary, start);
        assert_same_blocks(&again, &expected);
        scratch = again;
    }
}

#[cfg(test)]
pub(crate) fn assert_same_blocks(actual: &[Block], expected: &[Block]) {
    let bits = |b: &Block| {
        (
            b.shape,
            b.wheel,
            b.color,
            [
                b.pos.x, b.pos.y, b.pos.z, b.size.x, b.size.y, b.size.z, b.pitch, b.roll, b.yaw,
            ]
            .map(f32::to_bits),
        )
    };
    assert_eq!(actual.len(), expected.len());
    for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(bits(a), bits(b), "block {i}: {a:?} vs {b:?}");
    }
}

#[test]
fn cached_reflections_match_live_road_samples() {
    for x in [-5., -4.99, 0., 4.99, 5., 4750., -480.] {
        for (z, tick) in [(0., 0), (1., 2400), (-1., 5400), (0., 18000)] {
            let eye = Pos::new(x, 0., z);
            let mut out = Vec::new();
            for j in -3..=3 {
                for k in -3..=3 {
                    let x = ((eye.x / 10.).round() + j as f32) * 10.;
                    let z = ((eye.z / 10.).round() + k as f32) * 10.;
                    if crate::world::road_distance(x, z) > 4. || crate::transit::trench(x, z) {
                        continue;
                    }
                    let wet = env::wet(tick, x, z);
                    if wet > 0.05 {
                        let p = Pos::new(x, world::height(x, z) + 0.035, z);
                        surfaces::puddle(&mut out, p, wet, eye);
                    }
                }
            }
            let mut actual = Vec::new();
            reflections(&mut actual, eye, tick);
            assert_same_blocks(&actual, &out);
        }
    }
}
