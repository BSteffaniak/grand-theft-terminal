//! Clip the same cross-section used for ground contact into graded triangles.
use super::{Mesh, horizon, rgb};
use crate::world::urban::{self, Finish, Use, streets::LANE_EDGE};

const ZEBRA: u32 = 0xddd8c7;
const CENTRE: u32 = 0xffbf54;

// At a nearest-road bisector the sign can jump but the distance is continuous.
// Fold only edge panels: never infer a direction for stop or centre paint.
fn fold(values: [f32; 4]) -> bool {
    values.iter().all(|v| v.abs() >= 5.)
        && values.iter().any(|v| *v < 0.)
        && values.iter().any(|v| *v > 0.)
}

fn border(finish: Finish, x: f32, z: f32) -> (f32, u32) {
    // Header courses follow the surveyed footway, not a world-axis grid.
    match finish {
        Finish::Brick => (0.42, 0x763e34),
        Finish::Stone => (0.32, 0x575d64),
        _ => match crate::world::neighborhood(super::Pos::new(x, 0., z)) {
            "Old Town" => (0.38, 0x796956),
            "University" => (0.32, 0x965548),
            "Exchange" => (0.26, 0x627381),
            _ => (0.21, 0x92897c),
        },
    }
}

pub(super) fn panel(mesh: &mut Mesh, offsets: &[f32], ids: [u32; 4], x: f32, z: f32, d: f32) {
    let (face, section) = urban::paving(x, z, d);
    if face.usage == Use::RailCut {
        return;
    }
    let natural = || {
        let [p, q, r, s] = ids.map(|i| mesh.vertices()[i as usize].position);
        let height = ((p.y + q.y + r.y + s.y) * 0.25) as f32;
        let slope = ((q.y - p.y + r.y - s.y) / (2. * (q.x - p.x)))
            .hypot((s.y - p.y + r.y - q.y) / (2. * (s.z - p.z)));
        horizon::material(x, z, height, slope as f32)
    };
    let color = |g: urban::Ground| match g.usage {
        Use::Field | Use::Park => natural(),
        Use::Curb => 0xd1c7b4,
        Use::Cycle => 0x97554a,
        Use::Ditch => 0x675c40,
        _ => g.material.color(x, z),
    };
    let [a, b, c, e] = ids;
    if let Some(section) = section {
        let values = ids.map(|i| offsets[i as usize]);
        let folded = fold(values);
        let values = if folded { values.map(f32::abs) } else { values };
        let lo = values.into_iter().fold(f32::INFINITY, f32::min);
        let hi = values.into_iter().fold(f32::NEG_INFINITY, f32::max);
        // Signed offsets jump at the bisector of unrelated alignments.
        // Do not interpolate a stripe or a phantom road across that jump.
        if hi - lo <= 3. {
            let road = color(section.lanes);
            let bar = if section.lanes.usage == Use::Crossing {
                ZEBRA
            } else {
                road
            };
            let stop = if section.stop { 0xece5cf } else { road };
            let inbound = if section.stop { stop } else { bar };
            let center = if section.center { CENTRE } else { road };
            let line = if section.lanes.material == Finish::Setts {
                road
            } else {
                0xdcd6bf
            };
            let [(g, gutter), (k, curb), (t, touch), (w, walk), (m, margin)] =
                section.strips.map(|(r, g)| (r, color(g)));
            let land = if lo < -m || hi >= m {
                color(urban::hinterland(x, z, d))
            } else {
                margin
            };
            let (width, trim) = if section.strips[3].1.usage == Use::Sidewalk
                && section.strips[2].1.usage != Use::Drop
            {
                border(section.strips[3].1.material, x, z)
            } else {
                (0.25, walk)
            };
            let bands = [
                (-m, land),
                (-w, margin),
                (-t - width, walk),
                (-t, trim),
                (-k, touch),
                (-g, curb),
                (-LANE_EDGE, gutter),
                (-5.42, line),
                (-5., stop),
                (-4., inbound),
                (-3., stop),
                (-2., inbound),
                (-1., stop),
                (-0.16, inbound),
                (0.16, center),
                (1., bar),
                (2., road),
                (3., bar),
                (4., road),
                (5., bar),
                (5.42, road),
                (LANE_EDGE, line),
                (g, gutter),
                (k, curb),
                (t, touch),
                (t + width, trim),
                (w, walk),
                (m, margin),
                (f32::INFINITY, land),
            ];
            let start = bands.partition_point(|&(limit, _)| limit <= lo);
            if hi > bands[start].0 {
                for tri in [[a, b, c], [a, c, e]] {
                    cut(mesh, offsets, folded, tri, &bands[start..]);
                }
                return;
            }
            let paint = rgb(bands[start].1).rgb();
            mesh.push_triangle([a, b, c], paint);
            mesh.push_triangle([a, c, e], paint);
            return;
        }
    }
    let paint = rgb(color(face)).rgb();
    mesh.push_triangle([a, b, c], paint);
    mesh.push_triangle([a, c, e], paint);
}

// Clipping a triangle by parallel bands leaves at most five vertices. Keep
// both sides of a cut on the same plane and reuse the intersection vertices.
fn cut(mesh: &mut Mesh, offsets: &[f32], folded: bool, tri: [u32; 3], bands: &[(f32, u32)]) {
    let mut poly = [(0, 0.); 5];
    poly[..3].copy_from_slice(&tri.map(|id| {
        let v = offsets[id as usize];
        (id, if folded { v.abs() } else { v })
    }));
    let mut n = 3;
    for (index, &(limit, color)) in bands.iter().enumerate() {
        // Country shoulders and unmarked junctions share adjacent colors.
        // Avoid cutting geometry where there is no visible material change.
        if bands.get(index + 1).is_some_and(|next| next.1 == color) {
            continue;
        }
        let paint = rgb(color).rgb();
        let mut inner = [0; 5];
        let mut outer = [(0, 0.); 5];
        let (mut inside, mut outside) = (0, 0);
        let mut prev = poly[n - 1];
        for &cur in &poly[..n] {
            if (cur.1 < limit && prev.1 > limit) || (cur.1 > limit && prev.1 < limit) {
                let p = mesh.vertices()[prev.0 as usize].position;
                let q = mesh.vertices()[cur.0 as usize].position;
                let t =
                    (f64::from(limit) - f64::from(prev.1)) / (f64::from(cur.1) - f64::from(prev.1));
                let id = mesh.push_vertex(p.add_scaled(q - p, t), paint.unwrap());
                inner[inside] = id;
                inside += 1;
                outer[outside] = (id, limit);
                outside += 1;
            }
            if cur.1 <= limit {
                inner[inside] = cur.0;
                inside += 1;
            }
            if cur.1 >= limit {
                outer[outside] = cur;
                outside += 1;
            }
            prev = cur;
        }
        for i in 2..inside {
            mesh.push_triangle([inner[0], inner[i - 1], inner[i]], paint);
        }
        if outside < 3 || outer[..outside].iter().all(|p| p.1 == limit) {
            break;
        }
        poly = outer;
        n = outside;
    }
}

#[test]
fn bisector_preserves_edges_but_not_directional_paint() {
    assert!(fold([-6., 6.5, 7., -7.]));
    assert!(!fold([-1., 1., 1., -1.]));
    assert!(!fold([-6., -7., -7., -6.]));
    assert_ne!(
        border(Finish::Brick, -260., 100.),
        border(Finish::Stone, -720., -130.)
    );
}

#[cfg(test)]
mod seams {
    use super::*;
    use crate::render::{
        DirectionalLight, Environment, Fog, FrameBuffer, Instance, Rect, View, ground,
    };
    use bmux_tui_components::{
        raster3d::Rasterizer,
        world::{Camera, Vec3},
    };

    // Meridian crosses z=40 between two junctions. Check the actual triangle
    // edges, not the presence of unused vertices in the tile's survey grid.
    fn bands(side: f64) -> [(f64, f64, u32); 4] {
        let (width, trim) = border(Finish::Walk, (side * 7.) as f32, 40.);
        [
            (0., 0.16, CENTRE),
            (5.42, 5.62, 0xdcd6bf),
            (5.62, 6., 0x373f48),
            (7., 7. + f64::from(width), trim),
        ]
    }

    fn continuous(mesh: &Mesh, side: f64) -> bool {
        let mut edges = Vec::new();
        for tri in mesh.triangles() {
            let points = tri.indices.map(|i| mesh.vertices()[i as usize].position);
            for i in 0..3 {
                let (a, b) = (points[i], points[(i + 1) % 3]);
                if a.z != -40. || b.z != -40. {
                    continue;
                }
                let (x, y) = (side * a.x, side * b.x);
                if x != y {
                    edges.push((x.min(y), x.max(y), a.y, b.y, tri.color));
                }
            }
        }
        edges.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut cursor = 0.;
        let mut covered = [0.; 4];
        for (lo, hi, h0, h1, color) in edges {
            if lo >= 8. {
                break;
            }
            if (lo - cursor).abs() > 1e-6 || h0.abs() > 1e-6 || h1.abs() > 1e-6 {
                return false;
            }
            cursor = hi;
            for (i, (a, b, paint)) in bands(side).into_iter().enumerate() {
                if color == rgb(paint).rgb() {
                    covered[i] += (hi.min(b) - lo.max(a)).max(0.);
                }
            }
        }
        cursor >= 8.
            && bands(side)
                .into_iter()
                .zip(covered)
                .all(|((a, b, _), length)| (length - (b - a)).abs() < 1e-5)
    }

    // Rebuild an otherwise identical tile with either a single lifted cut
    // or a paved-over header course. Keep all original triangle indices.
    fn damaged(tile: &Mesh, side: f64, lift: bool) -> Mesh {
        let mut copy = Mesh::new();
        let trim = rgb(bands(side)[3].2).rgb();
        for v in tile.vertices() {
            let mut p = v.position;
            if lift && p.z == -40. && (p.x * side - 5.62).abs() < 1e-5 {
                p.y += 0.03;
            }
            copy.push_vertex(p, rgb(0xffffff).rgb().unwrap());
        }
        for tri in tile.triangles() {
            let color = if !lift && tri.color == trim {
                rgb(Finish::Walk.color(7., 40.)).rgb()
            } else {
                tri.color
            };
            copy.push_triangle(tri.indices, color);
        }
        copy
    }

    #[test]
    fn meridian_seam_rejects_lifted_gutter_and_missing_inlay() {
        for (tx, side) in [(-1, -1.), (0, 1.)] {
            for tz in [0, 1] {
                let tile = ground(tx, tz);
                assert!(continuous(&tile, side), "tile {tx},{tz}");
                assert!(!continuous(&damaged(&tile, side, true), side));
                assert!(!continuous(&damaged(&tile, side, false), side));
            }
        }
    }

    // Orthogonal, graded control: compare every referenced cut to the
    // opposite tile's 2 m support segment, allowing different subdivisions.
    #[test]
    fn graded_seam_follows_opposite_survey_in_both_directions() {
        let tiles = [ground(-6, 5), ground(-5, 5)];
        let mut cuts = 0;
        for i in 0..2 {
            let opposite: Vec<_> = tiles[1 - i]
                .vertices()
                .iter()
                .take(21 * 21)
                .map(|v| v.position)
                .filter(|p| p.x == -200.)
                .collect();
            assert_eq!(opposite.len(), 21);
            for tri in tiles[i].triangles() {
                for id in tri.indices {
                    let p = tiles[i].vertices()[id as usize].position;
                    if p.x != -200. {
                        continue;
                    }
                    let segment = opposite
                        .windows(2)
                        .find(|s| s[0].z >= p.z && p.z >= s[1].z)
                        .unwrap();
                    let (a, b) = (segment[0], segment[1]);
                    let t = (p.z - a.z) / (b.z - a.z);
                    let support = a.y + t * (b.y - a.y);
                    assert!((support - p.y).abs() < 1e-7, "{p:?} vs {support}");
                    cuts += usize::from(t > 0. && t < 1.);
                }
            }
        }
        assert!(cuts > 0);
    }

    // Project the rendered pixels back onto the level rail apron. Exclude
    // boundary pixels: at grazing angles the exact edge can round either way.
    // The two halves must agree on each band, not just have similar coverage.
    fn capture(tiles: &[Mesh], eye: Vec3) -> FrameBuffer {
        let area = Rect::new(0, 0, 640, 200);
        let camera = Camera::new(eye, Vec3::new(5.9, 0., -40.))
            .fov(48_f64.to_radians())
            .clip(0.08, 200.);
        let view = View::new(&camera, area.size(), 2.).unwrap();
        let env = Environment {
            sky: rgb(0).rgb().unwrap(),
            ambient: 1.,
            light: DirectionalLight {
                direction: Vec3::new(0., -1., 0.),
                color: rgb(0).rgb().unwrap(),
            },
            fog: Fog::None,
        };
        let mut frame = FrameBuffer::new();
        frame.resize(area.size());
        let mut raster = Rasterizer::new();
        raster.begin(&mut frame, &view, &env);
        for tile in tiles {
            raster.draw(&mut frame, &view, &env, tile, &Instance::IDENTITY);
        }
        raster.finish(&mut frame, &env);
        let lens = view.lens();
        let mut counts = [[0usize; 2]; 3];
        let mut colors = [None; 3];
        let probes = bands(1.);
        for y in 0..400 {
            for x in 0..640 {
                let ray = lens
                    .basis
                    .forward
                    .add_scaled(lens.basis.right, (f64::from(x) + 0.5 - lens.cx) / lens.fx)
                    .add_scaled(lens.basis.up, (lens.cy - f64::from(y) - 0.5) / lens.fy);
                if ray.y >= 0. {
                    continue;
                }
                let p = eye.add_scaled(ray, -eye.y / ray.y);
                if (p.z + 40.).abs() > 1.8 || !(5.45..7.5).contains(&p.x) {
                    continue;
                }
                assert!(frame.depth(x, y).is_some(), "hole at {p:?} from {eye:?}");
                for (i, (lo, hi, _)) in probes.into_iter().skip(1).enumerate() {
                    if p.x > lo + 0.03 && p.x < hi - 0.03 {
                        let pixel = frame.pixel(x, y).unwrap();
                        assert_eq!(*colors[i].get_or_insert(pixel), pixel, "{p:?} {eye:?}");
                        counts[i][usize::from(p.z < -40.)] += 1;
                    }
                }
            }
        }
        assert!(
            counts.iter().flatten().all(|&n| n > 0),
            "{eye:?} {counts:?}"
        );
        assert_ne!(colors[0], colors[1]);
        assert_ne!(colors[1], colors[2]);
        assert_ne!(colors[0], colors[2]);
        println!("{eye:?} edge/gutter/inlay samples either side: {counts:?}");
        frame
    }

    const EYES: [(&str, [f64; 3]); 3] = [
        ("close", [5.9, 2.2, -37.]),
        ("oblique", [-6., 4., -32.]),
        ("far", [-12., 23., 48.]),
    ];

    #[test]
    fn close_oblique_and_far_paving_continuity() {
        let tiles = [ground(0, 0), ground(0, 1)];
        for (_, [x, y, z]) in EYES {
            capture(&tiles, Vec3::new(x, y, z));
        }
    }

    #[test]
    #[ignore = "write isolated BMUX seam views for inspection"]
    fn paving_seam_captures() {
        let tiles = [ground(0, 0), ground(0, 1)];
        std::fs::create_dir_all("target/citylife/paving").unwrap();
        for (name, [x, y, z]) in EYES {
            let frame = capture(&tiles, Vec3::new(x, y, z));
            let mut ppm = b"P6\n640 400\n255\n".to_vec();
            for row in 0..400 {
                for col in 0..640 {
                    let pixel = frame.pixel(col, row).map_or([0; 3], |p| [p.r, p.g, p.b]);
                    ppm.extend_from_slice(&pixel);
                }
            }
            std::fs::write(format!("target/citylife/paving/{name}.ppm"), ppm).unwrap();
        }
    }
}
