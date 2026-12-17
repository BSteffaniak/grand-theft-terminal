//! A single street-scale composition across several upper lights. Keep the
//! silhouette through the solid-shell transition; the parent culls at 185 m.
use super::*;

impl Street<'_> {
    // These runs follow the survey bends of Silk Exchange, Old Town High
    // Street, East Basin and Library Hill. Face the run from either bank;
    // a building backing onto it shouldn't participate in the procession.
    fn parade(&self) -> Option<f32> {
        let (x, z, dx, dz) = match self.style.idiom {
            Lantern => (-328., 132., 328., 38.),
            Heritage => (0., -80., 306., -14.),
            Marble => (621., -128., -43., -182.),
            Terracotta => (74., 248., 49., 108.),
            _ => return None,
        };
        let h = self.h;
        let curb = h.point(0., h.c.y, -h.d() * 0.5 - 13.);
        let (u, v) = (curb.x - x, curb.z - z);
        let length = f32::hypot(dx, dz);
        let along = (u * dx + v * dz) / length;
        let (s, c) = h.yaw.sin_cos();
        ((u * dz - v * dx).abs() < length * 33.
            && (c * dx - s * dz).abs() > length * 0.70
            && (-20. ..=length + 20.).contains(&along))
        .then_some(along / length)
    }

    pub(super) fn signature(&mut self) -> Option<(i32, i32)> {
        let Style {
            idiom,
            trim,
            wood,
            accent,
            ceiling,
            ..
        } = self.style;
        let h = self.h;
        if h.floors < 2 || !matches!(idiom, Lantern | Heritage | Marble | Terracotta) {
            return None;
        }
        // Anchor the full run with three-bay end houses. On side streets
        // let quieter fronts interrupt the ornate rhythm.
        let parade = self.parade();
        if parade.is_none() && self.key >> 30 == 3 {
            return None;
        }
        let (n, bay, pier) = self.grid(h.w());
        let broad = parade.map_or(self.key & (1 << 24) != 0, |t| !(0.22..=0.78).contains(&t));
        let count = (2 + i32::from(broad)).min(n);
        let first = (self.key >> 16 & 255) as i32 % (n - count + 1);
        let span = count as f32 * bay;
        let left = (pier - h.w()) * 0.5 + first as f32 * bay;
        let x = left + span * 0.5;
        let z = -h.d() * 0.5;
        // Project beyond the tenant hoods. Only pier-width members can
        // cross a light. At the top storey we have a head but no sill above.
        let floor = if h.floors >= 4 && self.key & (1 << 25) != 0 {
            3
        } else {
            2
        };
        let foot = h.y(1) + 0.24;
        let head = h.y(floor) - 0.44;
        let band = if floor == h.floors { 0.39 } else { 1.06 };
        let tall = head - foot;
        match idiom {
            Lantern => {
                // A merchant's gate suspended over the shop. Gold seals on
                // the two faces of a projecting vermilion blade read along
                // the lane; swept jade horns read from across it.
                self.slab([x, head, z - 0.91], [span, 0.32, 1.82], wood);
                // Red shop tablet with a gilded lozenge on the street face.
                self.slab([x, head + 0.02, z - 1.01], [bay, band - 0.02, 2.02], accent);
                let seal = band * 0.66;
                self.piece(
                    [x, head + (band - seal) * 0.5, z - 2.04],
                    [seal, seal, 0.12],
                    0xf2b545,
                    Shape::Box,
                )
                .roll = std::f32::consts::FRAC_PI_4;
                for s in SIDES {
                    let u = x + s * span * 0.5;
                    self.slab_slope(
                        [u - s * 1.42, head + 0.12],
                        [u + s * 0.94, head + band - 0.11],
                        z - 0.99,
                        1.96,
                        trim,
                    );
                    self.slab([u, foot, z - 1.12], [pier * 0.72, tall, 1.38], accent);
                    self.slab(
                        [u, foot - 0.02, z - 0.96],
                        [pier * 0.92, 0.21, 1.92],
                        0xf2b545,
                    );
                    self.piece(
                        [u, foot + tall * 0.56 - pier * 0.45, z - 1.24],
                        [0.87, pier * 0.9, 0.87],
                        0xf2b545,
                        Shape::Drum,
                    )
                    .roll = std::f32::consts::FRAC_PI_2;
                }
            }
            Heritage => {
                // Jettied guild front. The deep plaster frieze carries one
                // continuous sawtooth, not a brace under each window.
                self.slab([x, head, z - 0.78], [span, band, 1.56], ceiling);
                self.slab([x, foot, z - 0.82], [span + pier, 0.34, 1.64], wood);
                for i in 0..=count {
                    let u = left + i as f32 * bay;
                    self.slab(
                        [u, foot + 0.08, z - 1.38],
                        [pier * 0.9, tall + band - 0.1, 0.54],
                        wood,
                    );
                    if i < count {
                        for s in SIDES {
                            self.slab_slope(
                                [u + (0.5 + s * 0.49) * bay, head + 0.11],
                                [u + bay * 0.5, head + band - 0.11],
                                z - 1.58,
                                0.16,
                                wood,
                            );
                        }
                    }
                }
            }
            Marble => {
                // Giant order: one cobalt entablature, white capitals
                // directly over tapered shafts and a blue stylobate.
                self.slab([x, foot, z - 0.91], [span + 0.94, 0.26, 1.82], trim);
                self.slab([x, head, z - 0.9], [span + 1.12, band - 0.14, 1.8], trim);
                self.slab(
                    [x, head + band - 0.14, z - 1.03],
                    [span + 1.35, 0.14, 2.06],
                    ceiling,
                );
                for i in 0..=count {
                    let u = left + i as f32 * bay;
                    self.piece(
                        [u, foot + 0.26, z - 1.34],
                        [pier * 0.96, tall - 0.26, 0.89],
                        ceiling,
                        Shape::Column,
                    );
                    self.slab(
                        [u, head - 0.02, z - 1.65],
                        [0.84, band - 0.12, 0.54],
                        ceiling,
                    );
                }
            }
            Terracotta => {
                // Paired clay and cream lunettes over a green loggia.
                // Each lower sill carries the whole row of uprights.
                self.slab([x, foot, z - 0.78], [span + pier, 0.29, 1.56], trim);
                for i in 0..=count {
                    let u = left + i as f32 * bay;
                    self.slab(
                        [u, foot + 0.04, z - 0.85],
                        [pier * 0.94, tall + 0.1, 1.7],
                        trim,
                    );
                    if i < count {
                        let mid = u + bay * 0.5;
                        self.piece([mid, head, z - 0.88], [bay, band, 1.76], accent, Vault);
                        self.piece(
                            [mid, head + 0.04, z - 1.74],
                            [bay * 0.79, band * 0.68, 0.18],
                            ceiling,
                            Vault,
                        );
                    }
                }
            }
            _ => unreachable!(),
        }
        Some((first, count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surveyed_street_ends_widen_and_backing_lots_stay_quiet() {
        for (idiom, x, z, dx, dz) in [
            (Lantern, -328., 132., 328., 38.),
            (Heritage, 0., -80., 306., -14.),
            (Marble, 621., -128., -43., -182.),
            (Terracotta, 74., 248., 49., 108.),
        ] {
            let yaw = f32::atan2(-dz, dx);
            let (s, c) = yaw.sin_cos();
            for (t, expected) in [(0., 3), (0.5, 2), (1., 3)] {
                let mut h = House {
                    c: Pos::new(x + t * dx + 22. * s, 0., z + t * dz + 22. * c),
                    sx: 1.1,
                    sz: 1.,
                    yaw,
                    floors: 4,
                    seed: 0,
                };
                for facing in [true, false] {
                    let mut out = Vec::new();
                    let group = Street {
                        h,
                        family: Family::Shop,
                        style: Style { idiom, ..h.style() },
                        key: 3 << 30,
                        range: 150.,
                        out: &mut out,
                    }
                    .signature();
                    assert_eq!(group.map(|(_, count)| count), facing.then_some(expected));
                    h.yaw += std::f32::consts::PI;
                }
            }
        }
    }

    #[test]
    fn real_rows_keep_the_whole_light_and_the_approach_clear() {
        for (idiom, cx, cz) in [
            (Lantern, -260., 100.),
            (Heritage, 200., -130.),
            (Marble, 585., -245.),
            (Terracotta, 105., 362.),
        ] {
            let mut lots = 0;
            for i in cell(cx - 320.)..=cell(cx + 320.) {
                for j in cell(cz - 200.)..=cell(cz + 200.) {
                    houses(i, j, |h| {
                        if !h.modern()
                            || h.landmark().is_some()
                            || h.floors < 2
                            || h.style().idiom != idiom
                        {
                            return;
                        }
                        lots += 1;
                        let mut out = Vec::new();
                        // Exercise both span and height choices on each real grid.
                        for key in [0, 0x03ff_0000] {
                            out.clear();
                            let mut street = Street {
                                h,
                                family: h.layout().family,
                                style: h.style(),
                                key,
                                range: 185.,
                                out: &mut out,
                            };
                            let (_, bay, pier) = street.grid(h.w());
                            assert!(street.signature().is_some());
                            assert!((1..=12).contains(&out.len()));
                            for b in &out {
                                let (x, z) = h.metric(b.pos);
                                let (sin, cos) = b.roll.sin_cos();
                                let width = cos.abs() * b.size.x + sin.abs() * b.size.y;
                                let height = sin.abs() * b.size.x + cos.abs() * b.size.y;
                                let low = b.pos.y - height * 0.5;
                                let high = b.pos.y + height * 0.5;
                                assert!(low > h.y(1) && high < h.y(h.floors));
                                assert!(z + b.size.z * 0.5 <= -h.d() * 0.5 + 0.025);
                                // Use the largest possible window even for domestic lots.
                                for f in 1..h.floors {
                                    if high > h.y(f) + 0.68 && low < h.y(f + 1) - 0.48 {
                                        let offset = x + (h.w() - pier) * 0.5;
                                        let error = (offset - (offset / bay).round() * bay).abs();
                                        assert!(
                                            error + width * 0.5 <= pier * 0.5 + 0.001,
                                            "{idiom:?} {b:?}"
                                        );
                                    }
                                }
                            }
                        }
                    });
                }
            }
            assert!(lots > 0, "{idiom:?}");
        }
    }

    #[test]
    fn silhouettes_vary_by_tradition_and_address_not_distance() {
        let h = House {
            c: Pos::default(),
            sx: 1.1,
            sz: 1.,
            yaw: 0.6,
            floors: 4,
            seed: 0,
        };
        let profile = |idiom, key, range| {
            let mut out = Vec::new();
            let _ = Street {
                h,
                family: Family::Shop,
                style: Style { idiom, ..h.style() },
                key,
                range,
                out: &mut out,
            }
            .signature();
            out.into_iter()
                .map(|b| {
                    (
                        b.shape as u32,
                        b.pos.x.to_bits(),
                        b.size.x.to_bits(),
                        b.size.y.to_bits(),
                        b.roll.to_bits(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let mut profiles = std::collections::HashSet::new();
        for idiom in [Lantern, Heritage, Marble, Terracotta] {
            for key in [0, 1 << 24, 1 << 25] {
                let near = profile(idiom, key, 2.);
                assert_eq!(near, profile(idiom, key, 185.));
                assert!(profiles.insert(near));
            }
            assert!(profile(idiom, 3 << 30, 2.).is_empty());
        }
        assert!(profile(Garden, 0, 2.).is_empty());
    }
}
