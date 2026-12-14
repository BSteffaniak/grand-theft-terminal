//! Applied finishes, in metres in the occupied plate's frame. These are
//! skins, not fixtures: neither contact nor the walking datum changes.
use super::*;

pub(super) fn emit(h: House, eye: Pos, out: &mut Vec<Block>) {
    let f = h.floor(eye.y);
    let y = h.y(f);
    let top = h.y(f + 1) - 0.18; // underside of modern::Building's slab
    let (u, v) = h.metric(eye);
    let Rect(x, z, w, d) = h.plate(f);
    let (u, v) = (u - x, v - z);
    if eye.y < y - 3. || eye.y >= top || !Rect(0., 0., w, d).encloses(u, v, -14.) {
        return;
    }
    let plan = h.layout();
    let s = h.style();
    let holes = [plan.court, plan.stair, plan.lift];
    let mut add = |Rect(a, b, width, depth): Rect, base: f32, height: f32, color: u32| {
        let mut block = Block::new(
            h.point(x + a, base + height * 0.5, z + b),
            width,
            height,
            depth,
            color,
        );
        block.yaw = h.yaw;
        out.push(block);
    };
    let domestic = matches!(plan.family, Family::Home | Family::Flats | Family::Hotel);
    let panel = if domestic { s.wood } else { s.trim };
    // Stay against the 22 cm shell, below its sills and above its heads.
    // Stop all three courses at the entrance rather than spanning the door.
    let sill = if domestic {
        0.8
    } else if f == 0 {
        0.29
    } else {
        0.65
    };
    for side in [false, true] {
        let (span, edge, eye) = if side { (d, w / 2., u) } else { (w, d / 2., v) };
        for sign in [-1., 1.] {
            if (eye - sign * edge).abs() > 17. {
                continue;
            }
            let mut course = |a: f32, b: f32| {
                let strip = |depth: f32| {
                    let p = sign * (edge - 0.21 - depth / 2.);
                    let mid = (a + b) / 2.;
                    if side {
                        Rect(p, mid, depth, b - a)
                    } else {
                        Rect(mid, p, b - a, depth)
                    }
                };
                add(strip(0.045), y + 0.01, sill - 0.08, panel);
                add(strip(0.07), y + sill - 0.07, 0.07, s.accent);
                add(strip(0.08), top - 0.16, 0.17, s.trim);
            };
            let end = span / 2. - if side { 0.29 } else { 0.23 };
            if !side && sign < 0. && f == 0 {
                course(-end, plan.entry - x - 1.21);
                course(plan.entry - x + 1.21, end);
            } else {
                course(-end, end);
            }
        }
    }

    // Cross rails sit between the rows of lights. Deeper stringers run
    // between columns, so the lights stay visible even in low apartments.
    use Idiom::*;
    let (beam, drop, cross) = match s.idiom {
        Lantern => (0.20, 0.17, s.accent),
        Heritage | Alpine => (0.31, 0.23, s.wood),
        Terracotta => (0.23, 0.18, s.trim),
        Marble | Academic => (0.28, 0.14, s.trim),
        Garden => (0.14, 0.13, s.wood),
        Steel => (0.26, 0.22, s.accent),
        Glass => (0.13, 0.12, s.accent),
    };
    for along_z in [false, true] {
        let (span, len, eye, n) = if along_z {
            (w, d, u, (w / 6.).ceil() as i32)
        } else {
            (d, w, v, 2 * (d / 12.).ceil() as i32)
        };
        let (width, height, color) = if along_z {
            (beam, drop, panel)
        } else {
            (beam * 0.7, drop * 0.6, cross)
        };
        for i in 1..n {
            let at = span * (i as f32 / n as f32 - 0.5);
            if (eye - at).abs() > 20. {
                continue;
            }
            // Project every opening crossing this beam onto its long axis.
            let mut gaps = holes.map(|r| {
                let Rect(a, b, rw, rd) = r?;
                let (p, q, size, run) = if along_z {
                    (a - x, b - z, rw, rd)
                } else {
                    (b - z, a - x, rd, rw)
                };
                ((p - at).abs() < (size + width) / 2. + 0.1)
                    .then_some((q - run / 2. - 0.1, q + run / 2. + 0.1))
            });
            gaps.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap());
            let end = len / 2. - 0.3;
            let mut start = -end;
            for (a, b) in gaps.into_iter().flatten().chain([(end, end)]) {
                let stop = a.min(end);
                if stop - start > 0.1 {
                    let mid = (start + stop) / 2.;
                    let r = if along_z {
                        Rect(at, mid, width, stop - start)
                    } else {
                        Rect(mid, at, stop - start, width)
                    };
                    add(r, top - height, height + 0.01, color);
                }
                start = start.max(b);
            }
        }
    }

    // Repeat complete inlays, not individual strokes at the distance cutoff.
    // Set out from the building, never the camera. Larger public spaces get
    // a broader repeat; small rooms get several motifs across a single room.
    let pitch = match plan.family {
        Family::Home | Family::Flats => 3.0,
        Family::Hotel if f > 0 => 3.4,
        Family::Hall | Family::Industrial => 5.2,
        Family::Office | Family::Campus => 4.5,
        Family::Clinic | Family::Hotel | Family::Shop => 3.9,
    };
    let field = |size: f32, eye: f32| {
        let count = ((size - 0.8) / pitch).round().max(1.);
        let step = (size - 0.8) / count;
        let first = (1. - count) * step / 2.;
        let lo = ((eye - 12. - first) / step).ceil().max(0.) as i32;
        let hi = ((eye + 12. - first) / step).floor().min(count - 1.) as i32;
        (lo..=hi).map(move |i| (i, first + i as f32 * step, step))
    };
    for (i, a, dx) in field(w, u) {
        for (j, b, dz) in field(d, v) {
            if (a - u).hypot(b - v) > 12.
                || holes.iter().flatten().any(|&Rect(cx, cz, cw, cd)| {
                    (x + a - cx).abs() < (cw + dx) / 2. + 0.08
                        && (z + b - cz).abs() < (cd + dz) / 2. + 0.08
                })
            {
                continue;
            }
            let mut tile = |px: f32, pz: f32, sx: f32, sz: f32, color| {
                // Sink the underside into the slab; expose only 6 mm of inlay.
                add(
                    Rect(a + px * dx, b + pz * dz, sx * dx, sz * dz),
                    y + if f == 0 { 0.013 } else { -0.002 },
                    0.008,
                    color,
                );
            };
            motif(s, (i + j) % 2 == 0, &mut tile);
        }
    }
}

// Fractions of a bay, with the origin at its centre. The slab itself is
// the grout; no two strokes share the same patch of floor.
fn motif(s: Style, even: bool, tile: &mut impl FnMut(f32, f32, f32, f32, u32)) {
    use Idiom::*;
    match s.idiom {
        Lantern => {
            for sign in [-1., 1.] {
                tile(0., sign * 0.35, 0.8, 0.10, s.trim);
                tile(sign * 0.35, 0., 0.10, 0.58, s.trim);
            }
            tile(0., 0., 0.36, 0.36, s.accent);
        }
        Heritage => {
            for k in [-1., 0., 1.] {
                let color = if k == 0. { s.wood } else { s.ceiling };
                if even {
                    tile(k * 0.27, 0., 0.15, 0.76, color);
                } else {
                    tile(0., k * 0.27, 0.76, 0.15, color);
                }
            }
        }
        Marble => {
            // A continuous blue meander with alternating returns.
            let sign = if even { 1. } else { -1. };
            tile(0., sign * 0.29, 0.96, 0.09, s.trim);
            tile(-sign * 0.43, -sign * 0.05, 0.10, 0.57, s.trim);
            tile(-sign * 0.10, -sign * 0.29, 0.55, 0.09, s.trim);
            tile(0., 0., 0.25, 0.19, s.ceiling);
        }
        Terracotta => {
            for sign in [-1., 1.] {
                tile(
                    sign * 0.25,
                    if even { sign * 0.25 } else { -sign * 0.25 },
                    0.43,
                    0.43,
                    s.ceiling,
                );
            }
            tile(0., 0., 0.065, 0.065, s.trim);
        }
        Steel => {
            tile(-0.4, 0., 0.045, 0.98, s.accent);
            tile(-0.26, -0.38, 0.2, 0.065, s.trim);
        }
        Glass => {
            tile(0., -0.44, 0.96, 0.045, s.ceiling);
            tile(-0.44, 0.04, 0.045, 0.87, s.trim);
            if even {
                tile(-0.27, -0.26, 0.18, 0.18, s.accent);
            }
        }
        Garden => {
            tile(0., 0., 0.19, 0.68, s.accent);
            for sign in [-1., 1.] {
                tile(0.23 * sign, 0., 0.24, 0.19, s.trim);
            }
        }
        Alpine => {
            tile(0., 0., 0.67, 0.24, s.wood);
            for sign in [-1., 1.] {
                tile(0., sign * 0.25, 0.24, 0.22, s.accent);
            }
        }
        Academic => {
            tile(0., 0., 0.6, 0.34, if even { s.accent } else { s.wood });
            for sign in [-1., 1.] {
                tile(sign * 0.38, 0., 0.07, 0.6, s.ceiling);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinct_inlays_without_coplanar_strokes() {
        use Idiom::*;
        let mut patterns = Vec::new();
        let mut s = sites()[0].style();
        for idiom in [
            Lantern, Heritage, Marble, Terracotta, Steel, Glass, Garden, Alpine, Academic,
        ] {
            s.idiom = idiom;
            for even in [true, false] {
                let mut strokes: Vec<Rect> = Vec::new();
                motif(s, even, &mut |x, z, w, d, _| {
                    assert!(w > 0. && d > 0. && x.abs() + w / 2. < 0.5 && z.abs() + d / 2. < 0.5);
                    for &Rect(a, b, r, t) in &strokes {
                        assert!(
                            (a - x).abs() > (w + r) / 2. || (b - z).abs() > (d + t) / 2.,
                            "{idiom:?}"
                        );
                    }
                    strokes.push(Rect(x, z, w, d));
                });
                if even {
                    assert!(!patterns.contains(&strokes));
                    patterns.push(strokes);
                }
            }
        }
    }

    #[test]
    fn plate_clearance_and_range() {
        for &h in sites() {
            let plan = h.layout();
            let mut blocks = Vec::new();
            for f in [0, h.floors - 1] {
                let y = h.y(f);
                let Rect(cx, cz, w, d) = h.plate(f);
                for (u, v) in [
                    (plan.entry, cz - d / 2. + 2.),
                    (cx + w / 2. - 3., cz),
                    (cx - w / 2. + 3., cz),
                ] {
                    blocks.clear();
                    emit(h, h.point(u, y, v), &mut blocks);
                    assert!(!blocks.is_empty() && blocks.len() < 240);
                    for b in &blocks {
                        let (x, z) = h.metric(b.pos);
                        let (a, c) = (b.size.x / 2., b.size.z / 2.);
                        let bottom = b.pos.y - b.size.y / 2. - y;
                        let top = bottom + b.size.y;
                        assert_eq!(b.yaw, h.yaw);
                        assert!((x - cx).abs() + a < w / 2. && (z - cz).abs() + c < d / 2.);
                        for Rect(p, q, r, t) in
                            [plan.court, plan.stair, plan.lift].into_iter().flatten()
                        {
                            assert!((x - p).abs() > a + r / 2. || (z - q).abs() > c + t / 2.);
                        }
                        if bottom > 2.4 {
                            continue;
                        }
                        if top < 0.025 {
                            let datum = if f == 0 { 0.015 } else { 0. };
                            assert!(top > datum && top < datum + 0.01);
                        } else {
                            assert!(
                                top < 0.83
                                    && ((x - cx).abs() + a > w / 2. - 0.3
                                        || (z - cz).abs() + c > d / 2. - 0.3)
                            );
                            if f == 0 && z - c < cz - d / 2. + 0.3 {
                                assert!((x - plan.entry).abs() > a + 1.2);
                            }
                        }
                    }
                }
            }
            blocks.clear();
            emit(h, h.point(0., h.y(0), -h.d() / 2. - 24.), &mut blocks);
            assert!(blocks.is_empty());
        }
    }
}
