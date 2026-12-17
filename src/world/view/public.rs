//! Details fastened to existing structures. Leave the flag, occupancy lamp,
//! fishing line and all other moving service parts to their respective owners.
use super::*;

const ENAMEL: u32 = 0x164851;
const IVORY: u32 = 0xffedbf;
const CORAL: u32 = 0xec583c;

// A compass clock above the boarding point. The plinth fits inside the
// shelter roof in every orientation; it needs no second survey of bus yaw.
#[cfg(feature = "client")]
pub(super) fn shelters(eye: Pos, tick: u64, out: &mut Vec<Block>) {
    // A flag's position is fixed even when its timetable changes. Never
    // scan the fleet or evaluate door schedules in the frame loop.
    static FLAGS: std::sync::LazyLock<Vec<Pos>> = std::sync::LazyLock::new(|| {
        let mut flags = Vec::<Pos>::new();
        for (_, p) in crate::buses::planner::stops() {
            if !flags.iter().any(|q| q.dist(p) < 2.) {
                flags.push(p);
            }
        }
        flags
    });
    for &p in FLAGS.iter() {
        let range = eye.dist(p);
        if range >= 68. {
            continue;
        }
        let mut piece = |y, w, h, tint, shape| {
            out.push(Block::new(Pos::new(p.x, p.y + y, p.z), w, h, w, tint).shaped(shape));
        };
        piece(2.83, 1.56, 0.18, ENAMEL, Shape::Bevel);
        piece(3.5, 1.16, 1.16, IVORY, Shape::Box);
        piece(4.23, 1.62, 0.32, ENAMEL, Shape::Hip);
        piece(4.53, 0.23, 0.34, BRASS, Shape::Spire);
        if range >= 36. {
            continue;
        }
        let m = crate::env::minutes(tick) as f32;
        for quadrant in 0..4 {
            let yaw = quadrant as f32 * std::f32::consts::FRAC_PI_2;
            let part = |x, y, z, w, h, color, roll| {
                Block::part(
                    Pos::new(p.x, p.y + 3.5, p.z),
                    Pos::new(x, y, z),
                    Pos::new(w, h, 0.036),
                    color,
                    yaw,
                    0.,
                    roll,
                )
            };
            out.push(part(0.54, 0., 0.58, 0.09, 1.16, ENAMEL, 0.));
            // Viewed from +Z, twelve is up and three is +X.
            for (period, len, width, color, z) in [
                (720., 0.31, 0.09, ENAMEL, 0.60),
                (60., 0.46, 0.055, CORAL, 0.64),
            ] {
                out.push(part(
                    0.,
                    len / 2.,
                    z,
                    width,
                    len,
                    color,
                    -std::f32::consts::TAU * (m % period) / period,
                ));
            }
        }
    }
}

pub(super) fn waterfront(eye: Pos, tick: u64, out: &mut Vec<Block>) {
    if eye.dist(Pos::new(4750., 0., 280.)) >= 106. {
        return;
    }
    // The fishmonger's copper mullet faces the steps. Its belly rests on
    // the Pier Kitchen awning; nothing hangs into the serving queue.
    let range = eye.dist(Pos::new(4768., 0., 285.));
    if range < 84. {
        let mut add = |x: f32, y, z: f32, w, h, d, tint, shape| {
            out.push(Block::new(Pos::new(4768. + x, y, 285. + z), w, h, d, tint).shaped(shape));
        };
        add(0., 3.29, 0., 4.6, 0.2, 0.6, ENAMEL, Shape::Box);
        add(-0.36, 3.94, 0., 2.94, 1.12, 0.46, 0x29a99d, Shape::Bevel);
        for side in [-1., 1.] {
            add(
                1.36,
                3.94 + side * 0.25,
                0.,
                0.88,
                0.64,
                0.35,
                CORAL,
                Shape::Bevel,
            );
        }
        if range < 40. {
            for side in [-1., 1.] {
                add(
                    -1.24,
                    4.05,
                    side * 0.23,
                    0.28,
                    0.28,
                    0.06,
                    IVORY,
                    Shape::Bevel,
                );
                add(
                    -1.28,
                    4.05,
                    side * 0.27,
                    0.14,
                    0.14,
                    0.04,
                    ENAMEL,
                    Shape::Bevel,
                );
                for j in -1..=1 {
                    add(
                        j as f32 * 0.38,
                        3.94,
                        side * 0.23,
                        0.14,
                        0.68,
                        0.04,
                        BRASS,
                        Shape::Bevel,
                    );
                }
            }
            for i in -5..=5 {
                add(
                    i as f32 * 0.54,
                    2.89,
                    -1.96,
                    0.54,
                    0.26,
                    0.1,
                    if i % 2 == 0 { IVORY } else { CORAL },
                    Shape::Bevel,
                );
            }
            // Sea-glass tiles and brass trim on the existing counter face.
            add(0., 0.84, -0.01, 4.98, 0.12, 0.04, BRASS, Shape::Box);
            for i in -4..=4 {
                add(
                    i as f32 * 0.54,
                    0.42,
                    -0.01,
                    0.51,
                    0.56,
                    0.04,
                    if i % 2 == 0 { ENAMEL } else { 0x2b9697 },
                    Shape::Box,
                );
            }
        }
    }
    // Signal flags and cork fenders on the two skiffs west of the fishing
    // pier. Use the same tide datum as the harbour, not terrain height.
    if eye.dist(Pos::new(4731., 0., 270.5)) < 60. {
        let sea = crate::ferry::fleet(tick).next().expect("port fleet").y - 0.4;
        for (z, signal) in [(268., CORAL), (273., BRASS)] {
            let mut add = |x, y, dz: f32, w, h, d, c| {
                out.push(Block::new(Pos::new(x, sea + y, z + dz), w, h, d, c))
            };
            add(4731.52, 3.58, 0., 1., 0.64, 0.05, signal);
            add(4731.52, 3.58, 0., 0.22, 0.64, 0.06, IVORY);
            add(4731., 2.72, 0., 2.2, 0.08, 0.09, ENAMEL);
            for side in [-1., 1.] {
                for x in [4730.3, 4732.7] {
                    add(x, 0.15, side * 0.84, 0.26, 0.54, 0.2, IVORY);
                }
            }
        }
    }
}

#[cfg(feature = "client")]
#[test]
fn lantern_clock_sits_on_the_real_roof_and_keeps_bus_time() {
    let p = crate::buses::lantern();
    let mut g = Game::default();
    g.players.push(crate::model::Player {
        pos: p,
        ..Default::default()
    });
    let mut scene = Vec::new();
    crate::buses::blocks(&g, 0, &mut scene);
    let roof = scene
        .iter()
        .find(|b| b.size == Pos::new(2.6, 0.18, 5.4) && b.pos.dist(p) < 1.)
        .unwrap();
    let level = roof.pos.y + roof.size.y / 2.;
    for (minute, angle) in [(720, 0.), (735, -std::f32::consts::FRAC_PI_2)] {
        let mut trim = Vec::new();
        shelters(p, (minute - 350) * 450, &mut trim);
        trim.retain(|b| b.pos.dist(p) < 1.);
        assert_eq!(trim.len(), 16);
        assert!((trim[0].pos.y - trim[0].size.y / 2. - level).abs() < 0.001);
        let hands: Vec<_> = trim.iter().filter(|b| b.color == CORAL).collect();
        assert_eq!(hands.len(), 4);
        assert!(hands.iter().all(|b| (b.roll - angle).abs() < 0.001));
    }
}

#[test]
fn waterfront_details_follow_the_tide_and_spare_the_queue() {
    for tick in [0, 1800] {
        let mut parts = Vec::new();
        waterfront(Pos::new(4768., 0., 283.), tick, &mut parts);
        assert!((40..=50).contains(&parts.len()));
        let flag = parts
            .iter()
            .find(|b| b.pos.z == 268. && b.color == CORAL)
            .unwrap();
        assert!((flag.pos.y - crate::ferry::fleet(tick).next().unwrap().y - 3.18).abs() < 0.001);
        for b in parts.iter().filter(|b| b.pos.x > 4760.) {
            assert!(b.pos.y - b.size.y / 2. > 2.5 || b.pos.z - b.size.z / 2. >= 284.96);
        }
    }
    let mut distant = Vec::new();
    waterfront(Pos::new(4840., 0., 285.), 0, &mut distant);
    assert_eq!(distant.len(), 4);
    distant.clear();
    waterfront(Pos::new(4855., 0., 285.), 0, &mut distant);
    assert!(distant.is_empty());
}
