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

// Intersect fixed, world-aligned transects with the actual beach, not the
// deep-water contour. Both directions are needed for offshore islands.
pub(super) fn draw(out: &mut Vec<Block>, eye: Pos, tick: u64, wind: f32) {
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
            (p.x >= 5140. || p.z <= -8240.) && world::height(p.x, p.z) < 0.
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
                if distance < 155. {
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
            if d > 113. || !world::ocean(p.x, p.z) {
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
