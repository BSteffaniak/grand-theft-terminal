//! Shared unit meshes. Profiles run bottom to top; azimuth starts at BMUX +Z
//! (the rear of a vehicle). Instance scale, suspension and pitch stay in pose.
use crate::{
    model::{Block, Shape},
    stage::Stage,
};
use bmux_tui::style::Color;
use bmux_tui_components::{
    raster3d::{Environment, FrameBuffer, Instance, Material, Mesh, MeshRef, View},
    world::Vec3,
};
use std::{f64::consts::TAU, sync::OnceLock};

pub fn emit(
    b: &Block,
    raster: &mut Stage,
    frame: &mut FrameBuffer,
    view: &View,
    environment: &Environment,
) -> bool {
    if b.shape == Shape::Box {
        return false;
    }
    let mesh = cached(b.shape);
    let tint = Color::Rgb((b.color >> 16) as u8, (b.color >> 8) as u8, b.color as u8)
        .rgb()
        .unwrap();
    raster.draw(
        frame,
        view,
        environment,
        mesh,
        &Instance::new(crate::render::pose::transform(b)).tinted(tint),
    );
    true
}
fn cached(shape: Shape) -> &'static MeshRef {
    static CACHE: [OnceLock<MeshRef>; Shape::DistantLimb as usize + 1] =
        [const { OnceLock::new() }; Shape::DistantLimb as usize + 1];
    CACHE[shape as usize].get_or_init(|| build(shape).into())
}
fn face(m: &mut Mesh, p: [Vec3; 3], light: u8) {
    let c = Color::Rgb(light, light, light).rgb().unwrap();
    let ids = p.map(|v| m.push_vertex(v, c));
    assert!(m.push_triangle(ids, None));
}
// Connect corresponding stations of a closed section, including both caps.
fn loft(rings: Vec<Vec<Vec3>>) -> Mesh {
    let mut m = Mesh::new();
    let n = rings[0].len();
    // Share all stations. A face override darkens the base before tint and
    // lighting without transforming a second copy of the bottom ring.
    let white = Color::Rgb(255, 255, 255).rgb().unwrap();
    let shadow = Color::Rgb(185, 185, 185).rgb().unwrap();
    let ids: Vec<_> = rings
        .iter()
        .flatten()
        .map(|&v| m.push_vertex(v, white))
        .collect();
    for k in 0..rings.len() - 1 {
        let lower = &ids[k * n..];
        let upper = &lower[n..];
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b, c, d) = (lower[i], lower[j], upper[j], upper[i]);
            assert!(m.push_triangle([a, b, c], None));
            assert!(m.push_triangle([a, c, d], None));
        }
    }
    let top = &ids[ids.len() - n..];
    let base = &ids[..n];
    for i in 1..n - 1 {
        assert!(m.push_triangle([base[0], base[i + 1], base[i]], Some(shadow)));
        assert!(m.push_triangle([top[0], top[i], top[i + 1]], None));
    }
    m
}
// Horizontal chamfered sections: height, half width, rear, front, corner inset.
fn cut(profile: &[(f64, f64, f64, f64, f64)]) -> Mesh {
    loft(
        profile
            .iter()
            .map(|&(y, x, r, f, c)| {
                [
                    (x - c, r),
                    (x, r - c),
                    (x, f + c),
                    (x - c, f),
                    (c - x, f),
                    (-x, f + c),
                    (-x, r - c),
                    (c - x, r),
                ]
                .map(|(x, z)| Vec3::new(x, y, z))
                .to_vec()
            })
            .collect(),
    )
}
// Elliptical cross sections in model space: elevation, half width, back and
// front coordinates. BMUX faces -Z. Offsetting sections shapes the instep,
// calves and shoulders without moving the part's pivot.
fn contour(profile: &[(f64, f64, f64, f64)]) -> Mesh {
    section_mesh(profile, 8, 1.)
}

// Flatter panels between rounded seams for cloth, rather than cylinders.
// Only the large garment and leg meshes pay for the extra stations.
fn tailored(profile: &[(f64, f64, f64, f64)]) -> Mesh {
    section_mesh(profile, 12, 0.73)
}

fn section_mesh(profile: &[(f64, f64, f64, f64)], sides: usize, exponent: f64) -> Mesh {
    let curve = |x: f64| x.abs().powf(exponent).copysign(x);
    loft(
        profile
            .iter()
            .map(|&(y, x, back, front)| {
                (0..sides)
                    .map(|i| {
                        let (s, c) = (TAU * i as f64 / sides as f64).sin_cos();
                        Vec3::new(
                            x * curve(s),
                            y,
                            (curve(c) * (front - back) - front - back) * 0.5,
                        )
                    })
                    .collect()
            })
            .collect(),
    )
}

// The fringe clears the brow, slopes past the temples, and drops to the nape.
fn hair() -> Mesh {
    loft(
        [(0.46, -0.5), (0.5, 0.16), (0.38, 0.39), (0.19, 0.5)]
            .into_iter()
            .enumerate()
            .map(|(row, (r, h))| {
                (0..12)
                    .map(|i| {
                        let (s, c) = (TAU * i as f64 / 12.).sin_cos();
                        let y = if row == 0 {
                            h + 0.29 * (1. - c) + s * 0.07
                        } else {
                            h
                        };
                        let sweep = if row >= 2 { 0.085 } else { 0. };
                        Vec3::new(s * r + sweep, y, c * r)
                    })
                    .collect()
            })
            .collect(),
    )
}
fn build(shape: Shape) -> Mesh {
    use Shape::*;
    let round = |n: usize, profile: &[(f64, f64)]| {
        loft(
            profile
                .iter()
                .enumerate()
                .map(|(j, &(y, r))| {
                    (0..n)
                        .map(|i| {
                            let a = TAU * i as f64 / n as f64;
                            let r = match shape {
                                Crown => r * (0.86 + 0.14 * (a * 3. + j as f64).sin()),
                                Column if i % 2 == 0 => r * 0.86,
                                _ => r,
                            };
                            Vec3::new(a.sin() * r, y, a.cos() * r)
                        })
                        .collect()
                })
                .collect(),
        )
    };
    match shape {
        Box => unreachable!(),
        Jacket => tailored(&[
            (-0.5, 0.42, -0.43, 0.43),
            (-0.4, 0.46, -0.48, 0.46),
            (-0.18, 0.405, -0.41, 0.44),
            (0.22, 0.48, -0.46, 0.5),
            (0.38, 0.5, -0.43, 0.38),
            (0.435, 0.43, -0.37, 0.31),
            (0.5, 0.24, -0.27, 0.25),
        ]),
        Coat => tailored(&[
            (-0.5, 0.5, -0.5, 0.49),
            (-0.17, 0.44, -0.45, 0.45),
            (0.03, 0.38, -0.4, 0.41),
            (0.31, 0.45, -0.46, 0.5),
            (0.42, 0.48, -0.42, 0.4),
            (0.5, 0.22, -0.21, 0.24),
        ]),
        Trousers => contour(&[
            (-0.5, 0.32, -0.32, 0.29),
            (-0.22, 0.49, -0.5, 0.43),
            (0.18, 0.5, -0.48, 0.5),
            (0.5, 0.44, -0.39, 0.44),
        ]),
        Thigh => tailored(&[
            (-0.5, 0.32, -0.28, 0.34),
            (-0.31, 0.37, -0.31, 0.37),
            (0.18, 0.5, -0.46, 0.5),
            (0.41, 0.49, -0.5, 0.44),
            (0.5, 0.36, -0.36, 0.35),
        ]),
        Shin => tailored(&[
            (-0.5, 0.39, -0.35, 0.38),
            (-0.435, 0.415, -0.37, 0.415),
            (-0.36, 0.35, -0.34, 0.33),
            (0.14, 0.5, -0.5, 0.4),
            (0.39, 0.44, -0.39, 0.48),
            (0.5, 0.36, -0.31, 0.41),
        ]),
        Sleeve => contour(&[
            (-0.5, 0.36, -0.36, 0.33),
            (-0.34, 0.4, -0.41, 0.41),
            (0.14, 0.5, -0.48, 0.5),
            (0.36, 0.48, -0.5, 0.47),
            (0.5, 0.27, -0.27, 0.25),
        ]),
        Forearm => contour(&[
            (-0.5, 0.31, -0.29, 0.33),
            (-0.33, 0.32, -0.31, 0.36),
            (0.19, 0.5, -0.43, 0.5),
            (0.4, 0.48, -0.5, 0.44),
            (0.5, 0.38, -0.39, 0.34),
        ]),
        Knuckle => round(
            8,
            &[
                (-0.5, 0.19),
                (-0.28, 0.43),
                (0., 0.5),
                (0.28, 0.43),
                (0.5, 0.19),
            ],
        ),
        Hand => contour(&[
            (-0.5, 0.24, -0.33, 0.16),
            (-0.29, 0.44, -0.5, 0.33),
            (0.04, 0.5, -0.47, 0.5),
            (0.38, 0.39, -0.33, 0.36),
            (0.5, 0.36, -0.3, 0.29),
        ]),
        Sneaker => contour(&[
            (-0.5, 0.48, -0.49, 0.49),
            (-0.25, 0.5, -0.5, 0.5),
            (-0.08, 0.48, -0.49, 0.41),
            (0.27, 0.44, -0.48, 0.08),
            (0.5, 0.38, -0.46, -0.02),
        ]),
        Sole => contour(&[
            (-0.5, 0.45, -0.48, 0.46),
            (-0.12, 0.5, -0.5, 0.5),
            (0.5, 0.49, -0.49, 0.49),
        ]),
        Face => cut(&[
            (-0.5, 0.23, 0.04, -0.43, 0.103),
            (-0.33, 0.405, 0.32, -0.47, 0.18),
            (-0.02, 0.49, 0.49, -0.5, 0.21),
            (0.24, 0.5, 0.5, -0.47, 0.23),
            (0.46, 0.33, 0.34, -0.29, 0.17),
            (0.5, 0.17, 0.18, -0.14, 0.09),
        ]),
        Hair => hair(),
        Satchel => cut(&[
            (-0.5, 0.39, 0.38, -0.38, 0.18),
            (-0.38, 0.5, 0.5, -0.5, 0.2),
            (0.21, 0.48, 0.43, -0.5, 0.2),
            (0.42, 0.38, 0.27, -0.45, 0.18),
            (0.5, 0.24, 0.13, -0.34, 0.13),
        ]),
        DistantLimb => round(5, &[(-0.5, 0.37), (0.23, 0.5), (0.5, 0.4)]),
        Bevel => cut(&[(-0.5, 0.5, 0.5, -0.5, 0.13), (0.5, 0.5, 0.5, -0.5, 0.13)]),
        Chassis => cut(&[
            (-0.5, 0.45, 0.47, -0.47, 0.06),
            (-0.13, 0.5, 0.5, -0.5, 0.055),
            (0.26, 0.49, 0.497, -0.495, 0.065),
            (0.5, 0.45, 0.46, -0.42, 0.09),
        ]),
        Glass => cut(&[
            (-0.5, 0.5, 0.5, -0.5, 0.06),
            (0.36, 0.416, 0.36, -0.26, 0.055),
            (0.5, 0.39, 0.31, -0.22, 0.06),
        ])
        .with_material(Material::DEFAULT.emissive(0.23)),
        Roof => cut(&[
            (-0.5, 0.5, 0.5, -0.5, 0.11),
            (0.25, 0.455, 0.45, -0.45, 0.1),
            (0.5, 0.32, 0.33, -0.33, 0.08),
        ]),
        Hip => cut(&[
            (-0.5, 0.5, 0.5, -0.5, 0.01),
            (0.5, 0.31, 0.012, -0.012, 0.005),
        ]),
        Drum => round(16, &[(-0.5, 0.5), (0.5, 0.5)]),
        Spire => round(8, &[(-0.5, 0.5), (0.5, 0.012)]),
        Column => round(16, &[(-0.5, 0.5), (0.5, 0.33)]),
        Dome => round(
            16,
            &[
                (-0.5, 0.5),
                (-0.12, 0.462),
                (0.207, 0.354),
                (0.424, 0.191),
                (0.5, 0.025),
            ],
        ),
        Crown => round(9, &[(-0.5, 0.18), (-0.18, 0.5), (0.2, 0.46), (0.47, 0.2)]),
        Vault => loft(
            (0..=7)
                .map(|i| {
                    let a = i as f64 * TAU / 28.;
                    let x = 0.5 * a.cos().max(0.02);
                    let y = a.sin() - 0.5;
                    [(x, 0.5), (x, -0.5), (-x, -0.5), (-x, 0.5)]
                        .map(|(x, z)| Vec3::new(x, y, z))
                        .to_vec()
                })
                .collect(),
        ),
        Palm => {
            let mut m = Mesh::new();
            for i in 0..11 {
                let a = i as f64 * 2.4;
                let (s, c) = a.sin_cos();
                let h = 0.5 - (i % 3) as f64 * 0.19;
                let p = |r: f64, y: f64, w: f64| Vec3::new(r * s + w * c, y, r * c - w * s);
                let root = p(0., -0.5, 0.);
                let mid = p(0.22, h, 0.);
                let end = p(0.5, h - 0.56, 0.);
                for side in [-1., 1.] {
                    let rim = p(0.26, h - 0.2, side * 0.082);
                    face(&mut m, [root, mid, rim], 210);
                    face(&mut m, [mid, rim, end], 255);
                }
            }
            m.with_material(Material::DEFAULT.cull_back_faces(false))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use bmux_tui_components::raster3d::Rasterizer;
    #[test]
    fn shared_stations_keep_ordered_triangle_vertices_and_colors() {
        let n = 8;
        let rings: Vec<Vec<_>> = (0..4)
            .map(|k| {
                (0..n)
                    .map(|i| {
                        let a = TAU * i as f64 / n as f64;
                        Vec3::new(a.sin(), k as f64, a.cos())
                    })
                    .collect()
            })
            .collect();
        let indexed = loft(rings.clone());
        let mut m = Mesh::new();
        for pair in rings.windows(2) {
            for i in 0..n {
                let j = (i + 1) % n;
                let (a, b, c, d) = (pair[0][i], pair[0][j], pair[1][j], pair[1][i]);
                face(&mut m, [a, b, c], 255);
                face(&mut m, [a, c, d], 255);
            }
        }
        let top = rings.last().unwrap();
        let base = &rings[0];
        for i in 1..n - 1 {
            face(&mut m, [base[0], base[i + 1], base[i]], 185);
            face(&mut m, [top[0], top[i], top[i + 1]], 255);
        }
        assert_eq!(indexed.vertices().len(), n * rings.len());
        assert_eq!(indexed.bounds(), m.bounds());
        assert_eq!(indexed.triangles().len(), m.triangles().len());
        for (a, b) in indexed.triangles().iter().zip(m.triangles()) {
            for (i, j) in a.indices.into_iter().zip(b.indices) {
                let actual = &indexed.vertices()[i as usize];
                let expected = &m.vertices()[j as usize];
                assert_eq!(actual.position, expected.position);
                assert_eq!(actual.normal, expected.normal);
                assert_eq!(a.color.unwrap_or(actual.color), expected.color);
            }
        }
    }

    #[test]
    fn clipped_loft_underside_matches_duplicated_base() {
        use bmux_tui::geometry::Rect;
        use bmux_tui_components::{raster3d::DirectionalLight, world::Camera};

        // Looking down -Z from below, the near plane cuts off the front tip.
        let base = [
            Vec3::new(0., 0.4, -1.),
            Vec3::new(0.8, 0.4, -3.),
            Vec3::new(-0.8, 0.4, -3.),
        ];
        let top = base.map(|p| p + Vec3::new(0., 0.2, 0.));
        let shared = loft(vec![base.to_vec(), top.to_vec()]);
        let mut original = Mesh::new();
        let white = Color::Rgb(255, 255, 255).rgb().unwrap();
        let lower = base.map(|p| original.push_vertex(p, white));
        let upper = top.map(|p| original.push_vertex(p, white));
        for i in 0..3 {
            let j = (i + 1) % 3;
            assert!(original.push_triangle([lower[i], lower[j], upper[j]], None));
            assert!(original.push_triangle([lower[i], upper[j], upper[i]], None));
        }
        face(&mut original, [base[0], base[2], base[1]], 185);
        assert!(original.push_triangle(upper, None));

        let camera = Camera::new(Vec3::ZERO, -Vec3::Z).clip(1.5, 10.);
        let view = View::new(&camera, Rect::new(0, 0, 64, 32).size(), 2.).unwrap();
        let env = Environment {
            ambient: 0.25,
            light: DirectionalLight {
                direction: Vec3::Y,
                color: Color::Rgb(255, 170, 85).rgb().unwrap(),
            },
            ..Environment::DEFAULT
        };
        let instance = Instance::IDENTITY.tinted(Color::Rgb(204, 153, 102).rgb().unwrap());
        let render = |mesh| {
            let mut frame = FrameBuffer::new();
            let mut raster = Rasterizer::new();
            raster.begin(&mut frame, &view, &env);
            raster.draw(&mut frame, &view, &env, mesh, &instance);
            assert!(raster.stats().triangles_clipped > 0);
            raster.finish(&mut frame, &env);
            frame
        };
        let expected = render(&original);
        let actual = render(&shared);
        let underside = Color::Rgb(148, 83, 37).rgb();
        let mut visible = false;
        for y in 0..actual.pixels().height {
            for x in 0..actual.pixels().width {
                let depth = actual.depth(x, y);
                visible |= depth.is_some() && actual.pixel(x, y) == underside;
                assert_eq!(
                    depth.map(f64::to_bits),
                    expected.depth(x, y).map(f64::to_bits)
                );
                assert_eq!(actual.pixel(x, y), expected.pixel(x, y));
            }
        }
        assert!(visible);
    }

    #[test]
    fn distant_people_cut_polygon_cost_without_losing_joints() {
        let cost = |near| {
            let mut parts = Vec::new();
            crate::people::person(
                &mut parts,
                crate::model::Pos::default(),
                0.,
                1_000_000,
                1.,
                true,
                near,
            );
            if !near {
                assert!(
                    parts
                        .iter()
                        .filter(|b| b.shape == Shape::DistantLimb)
                        .count()
                        >= 10
                );
            }
            parts
                .iter()
                .map(|b| cached(b.shape).triangles().len())
                .sum::<usize>()
        };
        assert!(cost(false) * 3 < cost(true));
    }

    #[test]
    fn person_bounds_through_stride() {
        use crate::{model::Pos, people::person};
        let mut parts = Vec::new();
        for id in [0, 1, 2, 3, 4, 5, 6, 7, 1_000_000, 1_000_001] {
            for near in [false, true] {
                for frame in 0..=32 {
                    parts.clear();
                    person(
                        &mut parts,
                        Pos::default(),
                        0.8,
                        id,
                        frame as f32 * std::f32::consts::TAU / 32.,
                        frame != 0,
                        near,
                    );
                    let mut bottom = f32::INFINITY;
                    let mut top = 0_f32;
                    for b in &parts {
                        assert_ne!(b.shape, Shape::Box);
                        // Yaw doesn't affect height; negate the mesh's BMUX Z.
                        let (s, c) = b.pitch.sin_cos();
                        for vertex in cached(b.shape).vertices() {
                            let p = vertex.position;
                            let y = b.pos.y + c * b.size.y * p.y as f32 - s * b.size.z * p.z as f32;
                            assert!(y.is_finite());
                            bottom = bottom.min(y);
                            top = top.max(y);
                        }
                    }
                    assert!(bottom.abs() < 0.0001, "{id} {frame} {near}: {bottom}");
                    assert!((1.63..1.92).contains(&top), "{id} {frame}: {top}");
                }
            }
        }
    }
    #[test]
    fn mesh_bounds() {
        use Shape::*;
        for shape in [
            Bevel,
            Drum,
            Spire,
            Dome,
            Hip,
            Vault,
            Crown,
            Palm,
            Column,
            Chassis,
            Glass,
            Roof,
            Jacket,
            Coat,
            Trousers,
            Thigh,
            Shin,
            Sleeve,
            Forearm,
            Knuckle,
            Hand,
            Sneaker,
            Sole,
            Face,
            Hair,
            Satchel,
            DistantLimb,
        ] {
            let m = build(shape);
            assert!(m.triangles().len() > 12);
            for v in m.vertices() {
                let p = v.position;
                assert!(
                    p.x.abs().max(p.y.abs()).max(p.z.abs()) <= 0.501,
                    "{shape:?}"
                );
            }
        }
    }
}
