//! Upper street windows. Work within the opaque spandrels, independently of
//! the tenant's projecting bay. Depth is measured out from the wall face.
use super::*;

impl Street<'_> {
    pub(super) fn joinery(&mut self, x: f32, clear: f32, sill: f32, head: f32) {
        let wall = -self.h.d() * 0.5;
        let Style {
            idiom,
            wood,
            trim,
            ceiling,
            accent,
            ..
        } = self.style;
        match idiom {
            Marble => {
                // Blue drip course beneath a shallow marble pediment.
                self.slab([x, head, wall - 0.38], [clear, 0.12, 0.78], trim);
                self.piece(
                    [x, head + 0.11, wall - 0.35],
                    [clear, 0.32, 0.72],
                    ceiling,
                    Hip,
                );
            }
            Terracotta => {
                // Clay herb pots seated on a projecting stone shelf.
                self.slab(
                    [x, sill - 0.51, wall - 0.33],
                    [clear * 0.8, 0.13, 0.68],
                    ceiling,
                );
                for s in SIDES {
                    self.piece(
                        [x + s * clear * 0.22, sill - 0.39, wall - 0.44],
                        [0.39, 0.36, 0.39],
                        accent,
                        Shape::Drum,
                    );
                }
            }
            Lantern => {
                // Stepped timber outriggers carry the ends of a lacquered eave.
                for s in SIDES {
                    self.slab(
                        [x + s * clear * 0.36, head, wall - 0.47],
                        [0.18, 0.23, 0.96],
                        wood,
                    );
                }
                self.slab([x, head + 0.22, wall - 0.48], [clear, 0.13, 1.], accent);
            }
            Heritage => {
                // Paired half-timber braces meet under the continuous sill rail.
                for s in SIDES {
                    self.slab_slope(
                        [x + s * clear * 0.46, sill - 0.54],
                        [x, sill - 0.15],
                        wall - 0.12,
                        0.26,
                        wood,
                    );
                }
            }
            Academic => {
                // Segmental relieving arch with a proud central key.
                self.piece([x, head, wall - 0.3], [clear, 0.36, 0.62], ceiling, Vault);
                self.piece([x, head, wall - 0.37], [0.32, 0.43, 0.76], trim, Bevel);
            }
            Alpine => {
                // Projecting rafter tails and an outboard snow stop.
                for s in SIDES {
                    self.slab(
                        [x + s * clear * 0.31, head, wall - 0.57],
                        [0.23, 0.18, 1.16],
                        wood,
                    );
                }
                self.slab([x, head + 0.17, wall - 1.02], [clear, 0.24, 0.13], trim);
            }
            Steel => {
                // Exposed web and bottom flange beneath the metal hood.
                self.slab([x, head + 0.09, wall - 0.66], [0.14, 0.31, 1.34], trim);
                self.slab([x, head, wall - 0.66], [0.46, 0.1, 1.35], accent);
            }
            Glass => {
                // Split sun shelf above the continuous lower blade.
                for s in SIDES {
                    self.slab(
                        [x + s * clear * 0.26, head + 0.31, wall - 0.61],
                        [clear * 0.46, 0.07, 1.24],
                        ceiling,
                    );
                }
            }
            Garden if self.farmstead() => {
                // Boarded drying rack with a raised retaining lip.
                self.slab([x, sill - 0.39, wall - 0.46], [clear, 0.11, 0.94], wood);
                self.slab([x, sill - 0.3, wall - 0.89], [clear, 0.26, 0.09], trim);
            }
            Garden => {
                // Window trough and clipped planting below the sightline.
                self.piece(
                    [x, sill - 0.59, wall - 0.35],
                    [clear * 0.89, 0.28, 0.74],
                    trim,
                    Bevel,
                );
                self.piece(
                    [x, sill - 0.34, wall - 0.36],
                    [clear * 0.8, 0.31, 0.61],
                    accent,
                    Bevel,
                );
            }
        }
    }
}

#[test]
fn ten_street_sections_are_distinct_supported_and_clear_of_glazing() {
    let mut profiles = std::collections::HashSet::new();
    for (name, x, y, z, idiom) in [
        ("Greektown", 585., 0., -245., Marble),
        ("Little Italy", 105., 0., 362., Terracotta),
        ("Chinatown", -260., 0., 100., Lantern),
        ("Old Town", 200., 0., -130., Heritage),
        ("Exchange", 410., 0., 95., Glass),
        ("University", 730., 0., 320., Academic),
        ("Docklands", -720., 0., -130., Steel),
        ("Garden Belt", -925., 0., 515., Garden),
        ("Hill Country", 2500., 140., 700., Alpine),
        ("Countryside", 3600., 0., 2200., Garden),
    ] {
        let h = House {
            c: Pos::new(x, y, z),
            sx: 1.2,
            sz: 1.06,
            yaw: 0.91,
            seed: 22,
            floors: 3,
        };
        assert_eq!(h.style().idiom, idiom, "{name}");
        let mut out = Vec::new();
        let mut street = Street {
            h,
            family: Family::Office,
            style: h.style(),
            key: 0,
            range: 3.,
            out: &mut out,
        };
        let (_, pitch, pier) = street.grid(h.w());
        let sill = h.y(1) + 0.68;
        let head = h.y(2) - 0.48;
        street.joinery(0., pitch - pier, sill, head);
        assert!((2..=3).contains(&out.len()));
        let mut profile = Vec::new();
        for (i, b) in out.iter().enumerate() {
            let (u, z) = h.metric(b.pos);
            let depth = -z - h.d() * 0.5;
            let half = (b.size.y + b.size.x * b.roll.sin().abs()) * 0.5;
            assert!(b.pos.y - half >= h.y(1) && b.pos.y + half <= h.y(2));
            assert!(
                b.pos.y + half <= sill + 0.001 || b.pos.y - half >= head - 0.001,
                "{name}: {b:?}"
            );
            // Each piece intersects the wall or a previously anchored member.
            assert!(depth > 0. && depth + b.size.z * 0.5 < 1.5);
            assert!(
                depth <= b.size.z * 0.5
                    || out[..i].iter().any(|a| {
                        let (ax, az) = h.metric(a.pos);
                        (ax - u).abs() * 2. < a.size.x + b.size.x
                            && (az - z).abs() * 2. < a.size.z + b.size.z
                            && (a.pos.y - b.pos.y).abs() * 2. < a.size.y + b.size.y
                    }),
                "{name}: {b:?}"
            );
            profile.push((
                b.shape as u32,
                [b.size.x, b.size.y, b.size.z, b.roll].map(f32::to_bits),
            ));
        }
        profile.sort_unstable();
        assert!(profiles.insert(profile), "{name}");
    }
}
