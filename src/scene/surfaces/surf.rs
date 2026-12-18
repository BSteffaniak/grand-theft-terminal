//! View-local surf, in metres. Local X points offshore, Z along the beach.
use super::*;

const FOAM: u32 = 0xe2fff8;
const SEA: u32 = 0x125069;

// Stagger the collapse along the lip. The next set is already standing up
// behind it when the leading one runs flat across the shelf.
fn breakers(
    out: &mut Vec<Block>,
    shore: Pos,
    yaw: f32,
    along: f32,
    tick: u64,
    wind: f32,
    distance: f32,
) {
    let time = (tick % 720) as f32 / 180.;
    let bend = (along * 0.074 + time * TAU / 4.).sin();
    let u = (time + bend * 0.075 + along * 0.004).rem_euclid(1.);
    let noise = seed(shore);
    let fade = ((155. - distance) / 60.).clamp(0., 1.);
    let mut part = |x, y, z, w, h, l, color, shape| {
        out.push(
            Block::part(
                shore,
                Pos::new(x, y, z),
                Pos::new(w, h, l),
                color,
                yaw,
                0.,
                0.,
            )
            .shaped(shape),
        );
    };
    for row in 0..4 {
        let x = (1. - u + row as f32) * 19.;
        let shoal = (1. - (x - 16.).abs() / 23.).max(0.);
        let run = (x / 13.).min(1.);
        let rise = (0.48 + 2.25 * shoal * shoal + wind * 0.055) * run * fade * (0.88 + 0.12 * bend);
        if rise < 0.03 || (distance > 90. && row > 1) {
            continue;
        }
        let width = (4. + x * 0.064).min(x * 1.7);
        let color = if x > 37. {
            0x17647a
        } else if x > 20. {
            0x158693
        } else {
            0x32b9b2
        };
        part(
            x,
            rise * 0.46,
            0.,
            width,
            rise * 1.08,
            8.6,
            color,
            Shape::Vault,
        );
        let spill = ((26. + 4. * noise - x) / 12.).clamp(0., 1.);
        if spill > 0.03 {
            let lip = x - spill * width * 0.15;
            part(
                lip,
                rise * 0.94,
                0.,
                (0.45 + 1.3 * spill).min(x),
                rise * 0.32,
                8.4 * spill,
                FOAM,
                Shape::Vault,
            );
            if distance < 68. {
                // Aerated wash stays behind the advancing face.
                part(
                    x + 2.7,
                    0.04,
                    1. - 2. * noise,
                    3.6 * spill,
                    0.09,
                    3. + 4. * noise,
                    0x89d8d4,
                    Shape::Bevel,
                );
                let burst = ((1. - (x - 12. - 4. * noise).abs() / 6.).max(0.) * fade).powi(2);
                if burst > 0.05 {
                    for side in [-1., 1.] {
                        part(
                            lip - burst * (1. + side * noise),
                            rise + burst * (0.55 + noise),
                            side * (1. + noise),
                            0.69 * burst,
                            1.5 * burst,
                            1.8 * burst,
                            FOAM,
                            Shape::Crown,
                        );
                    }
                }
            }
        }
    }
}

// Sheltered reaches use a thin skin over the surveyed bed. Run adjacent
// wet samples together; the banks hide the outer edges of the rectangles.
// Cache the static survey, not the current, for each nearby split view.
fn channels(out: &mut Vec<Block>, eye: Pos, tick: u64) {
    // Broad view cull only. The water query owns every bank and island.
    let river = (-7500. ..-5300.).contains(&eye.x) && (-2200. ..3100.).contains(&eye.z);
    let bay = (-800. ..5600.).contains(&eye.x) && (-8700. ..-3500.).contains(&eye.z);
    if !river && !bay {
        return;
    }
    type Survey = ((i32, i32), Vec<Block>);
    thread_local! {
        static REACHES: std::cell::RefCell<Vec<Survey>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let key = ((eye.x / 80.).round() as i32, (eye.z / 80.).round() as i32);
    REACHES.with_borrow_mut(|cache| {
        if let Some(i) = cache.iter().position(|(k, _)| *k == key) {
            let reach = cache.remove(i);
            cache.push(reach);
        } else {
            if cache.len() == 4 {
                cache.remove(0);
            }
            let mut skin = Vec::new();
            let color = if river { 0x277e81 } else { 0x287784 };
            for j in -32..=32 {
                let z = (key.1 * 80 + j * 10) as f32;
                let mut run = None;
                for i in -32..=33 {
                    let x = (key.0 * 80 + i * 10) as f32;
                    let water = if i == 33 || x > 5140. || z < -8240. {
                        None // flush against the open sea mesh
                    } else {
                        world::water_level(x, z)
                    };
                    if let Some((start, y)) = run
                        && water != Some(y)
                    {
                        let p = Pos::new((start + x - 10.) * 0.5, y - 0.05, z);
                        skin.push(Block::new(p, x - start + 10., 0.1, 16., color));
                        run = None;
                    }
                    if run.is_none() {
                        run = water.map(|y| (x, y));
                    }
                }
            }
            cache.push((key, skin));
        }
        for &tile in &cache.last().unwrap().1 {
            out.push(tile);
            if (tile.pos.z - eye.z).abs() > 94. {
                continue;
            }
            let phase = (tick % 180) as f32 / 180.;
            for k in -5..=5 {
                let x = ((eye.x / 19.).round() + k as f32) * 19.;
                if (tile.pos.x - x).abs() + 4. > tile.size.x * 0.5 {
                    continue;
                }
                let t = (phase + seed(Pos::new(x, 0., tile.pos.z))).fract();
                let p = Pos::new(x, tile.pos.y + 0.055, tile.pos.z + 4. - 8. * t);
                let rise = (t * TAU * 0.5).sin();
                if rise > 0.1 && world::water_level(p.x, p.z).is_some() {
                    out.push(
                        Block::new(
                            p,
                            5. * rise,
                            0.09 * rise,
                            0.42,
                            if river { 0x79c9bc } else { 0x55b1ba },
                        )
                        .shaped(Shape::Vault),
                    );
                }
            }
        }
    });
}

// Intersect fixed, world-aligned transects with the actual beach, not the
// deep-water contour. Both directions are needed for offshore islands.
pub(super) fn draw(out: &mut Vec<Block>, eye: Pos, tick: u64, wind: f32) {
    channels(out, eye, tick);
    if eye.x < 4980. && eye.z > -8080. {
        return;
    }
    let south = -eye.z - 8100. > eye.x - 5000.;
    let (across, along, yaw) = if south {
        (-eye.z, eye.x, TAU / 4.)
    } else {
        (eye.x, eye.z, 0.)
    };
    let at = |x: f32, z: f32| {
        if south {
            Pos::new(z, 0., -x)
        } else {
            Pos::new(x, 0., z)
        }
    };
    let base = (across / 32.).floor() * 32.;
    for j in -18..=18 {
        let z = ((along / 8.).round() + j as f32) * 8.;
        let wet = |x| {
            let p = at(x, z);
            world::water_level(p.x, p.z) == Some(0.)
        };
        let mut previous = wet(base - 160.);
        for i in -4..=6 {
            let end = base + i as f32 * 32.;
            let water = wet(end);
            if previous != water {
                let mut lo = end - 32.;
                let mut hi = end;
                for _ in 0..7 {
                    let mid = (lo + hi) * 0.5;
                    if wet(mid) == water {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                let shore = at(hi, z);
                let distance = shore.dist(eye);
                if distance < 155. && (shore.x >= 5140. || shore.z <= -8240.) {
                    breakers(
                        out,
                        shore,
                        if water { yaw } else { yaw + TAU / 2. },
                        z,
                        tick,
                        wind,
                        distance,
                    );
                }
            }
            previous = water;
        }
    }
    // Long low offshore ridges move shoreward; stagger their caps so the
    // horizon stays quiet and a nearby hull still reads as a solid silhouette.
    let phase = (tick % 240) as f32 / 240.;
    for j in -6..=6 {
        let z = ((along / 20.).round() + j as f32) * 20.;
        for i in -5..=6 {
            let x = ((across / 23.).floor() + i as f32 - phase) * 23. + 4. * (z * 0.041).sin();
            let p = at(x, z);
            let d = p.dist(eye);
            if d > 113. || !world::ocean(p.x, p.z) || world::water_level(p.x, p.z).is_none() {
                continue;
            }
            let h =
                (0.36 + wind * 0.035) * (1. - d / 120.) * (1. + 0.32 * (x * 0.12 + z * 0.09).cos());
            out.push(
                Block::part(
                    p,
                    Pos::new(0., 0., 0.),
                    Pos::new(11., 2. * h, 21.),
                    SEA,
                    yaw,
                    0.,
                    0.,
                )
                .shaped(Shape::Vault),
            );
            if h > 0.3 {
                out.push(Block::part(
                    p,
                    Pos::new(-0.7, h, 1.),
                    Pos::new(0.8, 0.075, 9.),
                    0x65bbbf,
                    yaw,
                    0.,
                    0.,
                ));
            }
        }
    }
}

#[test]
fn surf_moves_without_entering_the_old_port() {
    let mut out = Vec::new();
    draw(&mut out, Pos::new(4802., 0., 191.), 0, 4.);
    assert!(out.is_empty());
    let eye = Pos::new(5240., 1., 0.);
    draw(&mut out, eye, 0, 4.);
    assert!(out.iter().any(|b| b.color == FOAM));
    let mut later = Vec::new();
    draw(&mut later, eye, 60, 4.);
    assert_ne!(out[0].pos, later[0].pos);
    assert!(later.len() < 700);
}

#[test]
fn sheltered_water_covers_fairway_lock_millrace_and_canyon_not_island() {
    for (x, z, y) in [
        (3200., -6800., 0.),
        (3212., -7004., 0.),
        (3056., -7268., 0.),
        (-6636., 80., 40.),
    ] {
        let mut out = Vec::new();
        draw(&mut out, Pos::new(x, y, z), 31, 3.);
        let covered = |a: f32, b: f32| {
            out.iter().any(|tile| {
                (tile.pos.y + tile.size.y * 0.5 - y).abs() < 0.001
                    && (tile.pos.x - a).abs() <= tile.size.x * 0.5
                    && (tile.pos.z - b).abs() <= tile.size.z * 0.5
            })
        };
        assert!(covered(x, z), "{x}, {z}");
        assert!(!covered(2960., -7052.));
        assert!(out.iter().any(|b| b.shape == Shape::Vault && b.pos.y > y));
    }
}
