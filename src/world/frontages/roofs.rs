//! The roof is also the last occupied terrace. Only the edge supports
//! descend below head height. Keep the same sections through the skyline LOD.
use super::*;

impl Street<'_> {
    pub(super) fn roofscape(&mut self, plate: Rect, court: Option<Rect>) {
        let Rect(x, z, w, d) = plate;
        let h = self.h;
        let base = h.y(0);
        let height = h.y(h.floors) - base;
        let wall = self.style.wall;
        if let Some(Rect(cx, cz, cw, cd)) = court {
            // The apron grows outwards only. Never project even a coping
            // into the well. Four wall masses + nine front + three rear.
            for s in SIDES {
                let depth = (d - cd) * 0.5 - s * (cz - z);
                let center = z + s * (d - depth) * 0.5;
                let width = (w - cw) * 0.5 - s * (cx - x);
                if self.range >= 110. {
                    self.slab([x, base, center], [w, height, depth], wall);
                    self.slab(
                        [x + s * (w - width) * 0.5, base, cz],
                        [width, height, cd],
                        wall,
                    );
                }
                self.pavilion(Rect(x, center + s * 0.25, w, depth + 0.5), s > 0.);
            }
        } else {
            if self.range >= 110. {
                self.slab([0., base, 0.], [h.w(), height, h.d()], wall);
            }
            self.pavilion(Rect(x, z, w, d + 1.), false);
        }
    }

    fn pavilion(&mut self, Rect(x, z, w, depth): Rect, rear: bool) {
        // Section coordinates are relative to the plate axis, not the parcel.
        let start = self.out.len();
        self.section(z, w, depth, rear);
        if x != 0. {
            let (sin, cos) = self.h.yaw.sin_cos();
            for b in &mut self.out[start..] {
                b.pos.x += x * cos;
                b.pos.z -= x * sin;
            }
        }
    }

    fn section(&mut self, z: f32, w: f32, depth: f32, rear: bool) {
        use Family::*;
        let top = self.h.y(self.h.floors);
        let span = w + 1.4;
        let k = (self.key >> 4) & 7;
        let clearance = match self.family {
            Hall | Campus => 3.65,
            Industrial => 3.25,
            Home | Shop => 2.48,
            _ => 2.85,
        };
        let eaves = top + clearance;
        // The block depth includes any apron. Leave a real strip of open
        // deck, not a change of paving under the same full-depth ceiling.
        let terrace: f32 = match (self.key >> 9) & 3 {
            1 => 0.32,  // street-facing sun terrace
            2 => -0.38, // private rear garden
            _ => 0.,
        };
        let z = z + depth * terrace * 0.5;
        let depth = depth * (1. - terrace.abs());
        let rise = (span.min(depth * 1.35) * 0.19).clamp(1.4, 4.8) * (0.78 + k as f32 * 0.055);
        let Style {
            idiom,
            wall,
            trim,
            wood,
            accent,
            ..
        } = self.style;
        // Short fins expose the deck from the sides. Even a full-depth
        // industrial roof has returns at both ends rather than blind walls.
        let bearing = match idiom {
            Steel | Heritage => 0.82,
            Marble | Terracotta | Glass => 0.46,
            _ => 0.64,
        };
        for side in SIDES {
            self.slab(
                [side * (w * 0.5 + 0.18), top - 0.32, z],
                [0.36, clearance + 0.32, depth * bearing],
                self.style.trim,
            );
        }
        // Only the street wing gets the full profile: at most seven pieces
        // above the two edge beams, even on a courtyard lot.
        if rear {
            let cap = match idiom {
                Garden | Academic | Steel => Vault,
                Glass => Bevel,
                _ => Hip,
            };
            self.piece([0., eaves, z], [span, rise * 0.52, depth], accent, cap);
            return;
        }
        let hand = if k & 1 == 0 { 1. } else { -1. };
        let civic = matches!(self.family, Hall | Campus | Hotel);
        // Independent of pitch and handedness. The shorter street pavilion
        // gets a third section designed to be seen across the open deck.
        if terrace > 0. {
            self.sun_terrace(z, span, depth, eaves, rise, hand);
            return;
        }
        let split = self.key & 0x100 != 0;
        match idiom {
            Lantern if split => {
                // A fire wall separates two narrow merchants' roofs. The
                // raised party wall returns all the way to the rear lane.
                for s in SIDES {
                    let r = rise * (0.72 + s * hand * 0.18);
                    let x = s * span * 0.25;
                    self.piece([x, eaves, z], [span * 0.5, r, depth], accent, Hip);
                    self.slab(
                        [x, eaves + r * 0.96, z],
                        [span * 0.34, 0.32, depth * 0.10],
                        trim,
                    );
                }
                self.slab([0., eaves, z], [0.32, rise + 0.35, depth], wall);
                self.slab([0., eaves + rise + 0.35, z], [0.65, 0.18, depth], trim);
            }
            Lantern => {
                // Stacked eaves, swept tips and a narrower upper lantern.
                self.piece(
                    [0., eaves, z],
                    [span + 0.9, rise * 0.54, depth],
                    accent,
                    Hip,
                );
                for s in SIDES {
                    self.slab_slope(
                        [s * span * 0.42, eaves + 0.12],
                        [s * (span * 0.5 + 0.62), eaves + 0.68],
                        z,
                        depth,
                        trim,
                    );
                }
                let upper = if civic { 0.69 } else { 0.48 };
                self.slab(
                    [0., eaves + rise * 0.28, z],
                    [span * upper, rise * 0.38, depth * 0.48],
                    trim,
                );
                self.piece(
                    [0., eaves + rise * 0.66, z],
                    [span * (upper + 0.18), rise * 0.55, depth * 0.68],
                    accent,
                    Hip,
                );
            }
            Heritage if split => {
                // Stepped end gable on the street, slate pitch behind.
                self.piece([0., eaves, z], [depth, rise, span], trim, Hip)
                    .yaw += std::f32::consts::FRAC_PI_2;
                for i in 0..4 {
                    self.slab(
                        [0., eaves + rise * 0.3 * i as f32, z - depth * 0.5],
                        [span * (1. - 0.24 * i as f32), rise * 0.3, 0.44],
                        wall,
                    );
                }
            }
            Heritage => {
                // Broken ridge line with a capped masonry stack.
                let left = span * (0.35 + 0.04 * k as f32);
                for (x, width, r) in [
                    ((left - span) * 0.5, left, rise * 1.28),
                    (left * 0.5, span - left, rise * 0.87),
                ] {
                    self.piece([x, eaves, z], [depth, r, width], accent, Hip)
                        .yaw += std::f32::consts::FRAC_PI_2;
                }
                let x = (left - span) * 0.5;
                self.slab([x, eaves, z], [0.91, rise * 1.28 + 0.58, 0.78], wall);
                self.slab([x, eaves + rise * 1.28 + 0.58, z], [1.14, 0.18, 1.02], trim);
            }
            Marble => {
                self.slab([0., eaves, z], [span, 0.36, depth], trim);
                self.slab([0., eaves + 0.36, z], [span + 0.54, 0.19, depth], wall);
                let r = rise * if civic { 0.94 } else { 0.61 };
                if split {
                    // A blue rotunda on a stone drum instead of a pediment.
                    let diameter = span.min(depth) * 0.72;
                    self.piece(
                        [0., eaves + 0.55, z],
                        [diameter, r * 0.58, diameter],
                        wall,
                        Shape::Drum,
                    );
                    self.piece(
                        [0., eaves + 0.55 + r * 0.58, z],
                        [diameter, r * 1.24, diameter],
                        accent,
                        Shape::Dome,
                    );
                    return;
                }
                for s in SIDES {
                    self.slab_slope(
                        [s * span * 0.5, eaves + 0.65],
                        [0., eaves + 0.65 + r],
                        z,
                        depth,
                        trim,
                    );
                }
            }
            Terracotta if split => {
                // Two tie beams, not a solid ceiling across the sky slot.
                for end in SIDES {
                    self.slab(
                        [0., eaves, z + end * depth * 0.2],
                        [span, 0.36, depth * 0.09],
                        wood,
                    );
                }
                for s in SIDES {
                    self.piece(
                        [s * span * 0.3, eaves + 0.36, z],
                        [span * 0.4, rise * (0.65 + 0.2 * s * hand), depth],
                        accent,
                        Hip,
                    );
                }
            }
            Terracotta => {
                self.piece([0., eaves, z], [span, rise * 0.68, depth], accent, Hip);
                let x = hand * w * 0.26;
                let tower = if civic { rise * 1.52 } else { rise };
                self.slab([x, eaves, z], [w * 0.23, tower, depth * 0.31], wall);
                self.piece(
                    [x, eaves + tower, z],
                    [w * 0.29, rise * 0.42, depth * 0.39],
                    accent,
                    Hip,
                );
            }
            Steel if split => {
                // Converted cold store: segmental shed with a long ridge vent.
                self.piece([0., eaves, z], [span, rise, depth], trim, Vault);
                self.slab(
                    [0., eaves + rise * 0.9, z],
                    [span * 0.22, rise * 0.42, depth * 0.8],
                    wall,
                );
                self.slab(
                    [0., eaves + rise * 1.32, z],
                    [span * 0.28, 0.28, depth * 0.86],
                    accent,
                );
            }
            Steel => {
                let n = if matches!(self.family, Industrial | Hall) {
                    3
                } else {
                    2
                };
                let bay = span / n as f32;
                // A transverse tie carries the inner sawtooth valleys.
                self.slab([0., eaves, z], [span, 0.17, depth], trim);
                for i in 0..n {
                    let x = -span * 0.5 + bay * i as f32;
                    self.slab([x + bay - 0.09, eaves, z], [0.18, rise, depth], trim);
                    self.slab_slope([x, eaves + 0.11], [x + bay, eaves + rise], z, depth, accent);
                }
            }
            Glass => {
                self.slab([0., eaves, z], [span, 0.38, depth], trim);
                if split {
                    // Twin lift screens recede on opposite diagonals.
                    for s in SIDES {
                        self.piece(
                            [s * w * 0.24, eaves + 0.38, s * depth * 0.15 + z],
                            [w * 0.32, rise * (1.28 + s * hand * 0.43), depth * 0.64],
                            accent,
                            Bevel,
                        );
                    }
                    return;
                }
                let tall = matches!(self.family, Office | Clinic);
                let (a, b) = if tall { (0.32, 0.78) } else { (0.67, 0.43) };
                let height = rise * if tall { 1.6 } else { 0.75 };
                let x = hand * (0.41 - a * 0.5) * w;
                self.piece(
                    [x, eaves + 0.38, z],
                    [w * a, height, depth * b],
                    accent,
                    Bevel,
                );
                self.slab(
                    [x, eaves + 0.38 + height, z],
                    [w * a + 0.6, 0.26, depth * (b + 0.08)],
                    trim,
                );
            }
            Garden if self.farmstead() => {
                // Barn truss. A hay loft has two pitches on each side;
                // the lower lean-to version has a single off-centre ridge.
                self.slab([0., eaves, z], [span, 0.22, depth], wood);
                let peak = [
                    if split { 0. } else { hand * span * 0.21 },
                    eaves + rise * 1.32,
                ];
                for s in SIDES {
                    let foot = [s * span * 0.5, eaves + 0.12];
                    if split {
                        let knee = [s * span * 0.33, eaves + rise];
                        self.slab_slope(foot, knee, z, depth, trim);
                        self.slab_slope(knee, peak, z, depth, trim);
                    } else {
                        self.slab_slope(foot, peak, z, depth, trim);
                    }
                }
            }
            Garden if split => {
                self.slab([0., eaves, z], [span, 0.24, depth], wood);
                self.piece([0., eaves + 0.24, z], [span, rise, depth], accent, Hip);
                self.piece(
                    [hand * span * 0.23, eaves + 0.24, z - depth * 0.26],
                    [span * 0.38, rise * 0.86, depth * 0.48],
                    trim,
                    Vault,
                );
            }
            Garden => {
                self.slab([0., eaves, z], [span, 0.24, depth], wood);
                for s in SIDES {
                    self.piece(
                        [s * span * 0.25, eaves + 0.24, z],
                        [span * 0.5, rise * 0.72, depth],
                        accent,
                        Vault,
                    );
                }
            }
            Alpine => {
                let ridge = if split { hand * span * 0.23 } else { 0. };
                self.slab([0., eaves, z], [span + 1.2, 0.21, depth], wood);
                for s in SIDES {
                    self.slab_slope(
                        [s * (span * 0.5 + 0.6), eaves + 0.11],
                        [ridge, eaves + rise * 1.68],
                        z,
                        depth,
                        accent,
                    );
                }
                self.slab(
                    [ridge, eaves + rise * 1.68 - 0.22, z],
                    [0.38, 0.42, depth],
                    wood,
                );
            }
            Academic => {
                let nave = span * (0.48 + 0.04 * k as f32);
                self.slab([0., eaves, z], [span, 0.36, depth], trim);
                self.piece(
                    [0., eaves + 0.36, z],
                    [nave, rise * 1.26, depth],
                    accent,
                    Vault,
                );
                if split {
                    // A reading-room lantern along the crown of the vault.
                    self.slab(
                        [0., eaves + 0.36 + rise * 1.13, z],
                        [nave * 0.37, rise * 0.43, depth * 0.68],
                        wall,
                    );
                    self.piece(
                        [0., eaves + 0.36 + rise * 1.56, z],
                        [nave * 0.45, rise * 0.31, depth * 0.74],
                        trim,
                        Hip,
                    );
                } else {
                    for s in SIDES {
                        self.piece(
                            [s * (span + nave) * 0.25, eaves + 0.36, z],
                            [(span - nave) * 0.5, rise * 0.48, depth],
                            accent,
                            Hip,
                        );
                    }
                }
            }
        }
    }

    // Shallow shelters viewed across the open street terrace. A single
    // spanning member carries the elevated structures; keep the silhouette
    // in large masses rather than rails or repeated decorative blocks.
    fn sun_terrace(&mut self, z: f32, span: f32, depth: f32, eaves: f32, rise: f32, hand: f32) {
        let Style {
            idiom,
            wall,
            trim,
            accent,
            wood,
            ..
        } = self.style;
        let beam = if matches!(idiom, Lantern | Garden | Alpine | Terracotta) {
            wood
        } else {
            trim
        };
        self.slab([0., eaves, z], [span, 0.32, depth], beam);
        let y = eaves + 0.32;
        let peak = y + rise;
        match idiom {
            Lantern => {
                // A gatehouse saddle between tall, outward-kicked fire walls.
                self.piece([0., y, z], [span, rise * 0.86, depth], accent, Hip);
                for side in SIDES {
                    let x = side * span * 0.43;
                    self.slab([x, y, z], [0.48, rise, depth], wall);
                    self.slab_slope(
                        [side * span * 0.35, peak - rise * 0.46],
                        [side * (span * 0.5 + 0.32), peak + rise * 0.46],
                        z,
                        depth,
                        trim,
                    );
                }
            }
            Heritage => {
                // Slate mansard: steep cheeks, shallow table, paired stacks.
                for side in SIDES {
                    self.slab_slope(
                        [side * span * 0.49, y],
                        [side * span * 0.36, peak],
                        z,
                        depth,
                        trim,
                    );
                    self.slab(
                        [side * span * 0.28, y, z],
                        [1.12, rise + 1.16, depth * 0.16],
                        wall,
                    );
                }
                self.piece(
                    [0., peak - 0.1, z],
                    [span * 0.76, rise * 0.31, depth],
                    trim,
                    Hip,
                );
            }
            Marble => {
                // Twin apses frame a taller central barrel, with daylight
                // visible down to the cornice between all three arches.
                let diameter = depth.min(span * 0.26);
                for side in SIDES {
                    self.piece(
                        [side * span * 0.36, y, z],
                        [diameter, rise * 0.85, diameter],
                        accent,
                        Shape::Dome,
                    );
                }
                self.piece([0., y, z], [span * 0.38, rise * 1.42, depth], wall, Vault);
            }
            Terracotta => {
                // Belvedere: an actual open architrave on two masonry piers.
                let x = hand * span * 0.21;
                for side in SIDES {
                    self.slab(
                        [x + side * span * 0.15, y, z],
                        [span * 0.06, rise, depth * 0.6],
                        wall,
                    );
                }
                self.piece(
                    [x, peak, z],
                    [span * 0.5, rise * 0.63, depth * 0.87],
                    accent,
                    Hip,
                );
                self.piece([-x, y, z], [span * 0.52, rise * 0.51, depth], accent, Hip);
            }
            Steel => {
                // High-bay machine house with low lean-tos on both sides.
                let x = hand * span * 0.1;
                self.slab([x, y, z], [span * 0.31, rise, depth], wall);
                for side in SIDES {
                    self.slab_slope(
                        [side * span * 0.5, y],
                        [x + side * span * 0.15, y + rise * 0.62],
                        z,
                        depth,
                        trim,
                    );
                }
                self.piece(
                    [x, peak, z],
                    [span * 0.36, rise * 0.39, depth],
                    accent,
                    Vault,
                );
            }
            Glass => {
                // Cantilevered shade sails pitch into a central box gutter.
                let x = hand * span * 0.11;
                for side in SIDES {
                    let high = peak + rise * side * hand * 0.35;
                    let edge = side * (span * 0.5 + 0.28);
                    self.slab_slope([x, y], [edge, high], z, depth, accent);
                    self.slab([edge, y, z], [0.24, high - y, depth], trim);
                }
            }
            Garden if self.farmstead() => {
                // Broad threshing shed with a vented hayloft above the ridge.
                self.piece([0., y, z], [span, rise, depth], trim, Hip);
                self.slab(
                    [0., peak - rise * 0.24, z],
                    [span * 0.29, rise * 0.66, depth * 0.33],
                    wood,
                );
                self.piece(
                    [0., peak + rise * 0.42, z],
                    [span * 0.36, rise * 0.44, depth * 0.49],
                    trim,
                    Hip,
                );
            }
            Garden => {
                // Three propagation tunnels, the middle one a taller walk.
                for side in SIDES {
                    self.piece(
                        [side * span * 0.35, y, z],
                        [span * 0.3, rise * 0.64, depth],
                        accent,
                        Vault,
                    );
                }
                self.piece([0., y, z], [span * 0.4, rise * 1.12, depth], trim, Vault);
            }
            Alpine => {
                // Two steep snow sheds share a valley beam, not a flat cap.
                for side in SIDES {
                    let ridge = [side * span * 0.25, y + rise * (1.36 + side * hand * 0.31)];
                    self.slab_slope([side * (span * 0.5 + 0.47), y], ridge, z, depth, accent);
                    self.slab_slope([0., y], ridge, z, depth, accent);
                }
            }
            Academic => {
                // A transverse gallery terminates in a square clock turret.
                let x = hand * span * 0.32;
                self.piece([0., y, z], [depth, rise * 0.62, span], accent, Vault)
                    .yaw += std::f32::consts::FRAC_PI_2;
                let width = (span * 0.24).min(depth * 0.84);
                self.slab([x, y, z], [width, rise * 1.29, width], wall);
                self.piece(
                    [x, y + rise * 1.29, z],
                    [width * 1.14, rise * 0.72, width * 1.14],
                    trim,
                    Hip,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Project the complete rotated envelope, including sheet thickness and
    // quarter-turned hips. Use the same 1.5 m side limit as citywide coverage.
    fn extents(h: House, b: &Block) -> (f32, f32, f32) {
        let axis = |v: Pos| v.rotated(b.yaw - h.yaw, b.pitch, b.roll);
        let a = axis(Pos::new(b.size.x, 0., 0.));
        let c = axis(Pos::new(0., b.size.y, 0.));
        let d = axis(Pos::new(0., 0., b.size.z));
        (
            (a.x.abs() + c.x.abs() + d.x.abs()) * 0.5,
            (a.y.abs() + c.y.abs() + d.y.abs()) * 0.5,
            (a.z.abs() + c.z.abs() + d.z.abs()) * 0.5,
        )
    }

    #[test]
    fn rotated_setbacks_preserve_the_well_deck_and_skyline_budget() {
        let h = House {
            c: Pos::new(-925., 11., 515.),
            sx: 4.,
            sz: 2.,
            yaw: 0.67,
            seed: 1,
            floors: 6,
        };
        let plate @ Rect(px, pz, w, d) = Rect(1.5, -1., 85., 28.);
        let well @ Rect(cx, cz, cw, cd) = Rect(-3., 2., 14., 9.);
        let mut out = Vec::new();
        for idiom in [
            Lantern, Heritage, Marble, Terracotta, Steel, Glass, Garden, Alpine, Academic,
        ] {
            for key in [0, 0x170, 0x200, 0x270, 0x400, 0x570] {
                for court in [None, Some(well)] {
                    out.clear();
                    Street {
                        h,
                        out: &mut out,
                        family: Family::Hall,
                        style: Style { idiom, ..h.style() },
                        key,
                        range: 250.,
                    }
                    .roofscape(plate, court);
                    let limit = if court.is_some() { 16 } else { 10 };
                    assert!(
                        !out.is_empty() && out.len() <= limit,
                        "{idiom:?} {key}: {}",
                        out.len()
                    );
                    let mut supports = 0;
                    for b in &out {
                        let (x, z) = h.metric(b.pos);
                        let (rx, ry, rz) = extents(h, b);
                        assert!(rx > 0. && ry > 0. && rz > 0.);
                        if court.is_some() {
                            assert!(
                                (x - cx).abs() - rx >= cw * 0.5 - 0.001
                                    || (z - cz).abs() - rz >= cd * 0.5 - 0.001,
                                "court: {idiom:?} {b:?}"
                            );
                        }
                        if b.pos.y + ry <= h.y(h.floors) + 0.001 {
                            continue;
                        }
                        assert!(
                            (x - px).abs() + rx < w * 0.5 + 1.5
                                && (z - pz).abs() + rz < d * 0.5 + 0.75,
                            "plate: {idiom:?} {b:?}"
                        );
                        if b.pos.y - ry < h.y(h.floors) + 2.25 {
                            supports += 1;
                            assert!(
                                (x - px).abs() - rx >= w * 0.5 - 0.001,
                                "access: {idiom:?} {b:?}"
                            );
                        }
                        if court.is_none() {
                            if key & 0x200 != 0 {
                                assert!(z - rz > pz - d * 0.2);
                            }
                            if key & 0x400 != 0 {
                                assert!(z + rz < pz + d * 0.15);
                            }
                        }
                    }
                    assert_eq!(supports, if court.is_some() { 4 } else { 2 });
                }
            }
        }
    }

    #[test]
    fn idioms_change_geometry_without_relying_on_color_or_address() {
        let h = House {
            sx: 1.,
            sz: 1.,
            c: Pos::default(),
            yaw: 0.,
            seed: 0,
            floors: 4,
        };
        let mut profiles = std::collections::HashSet::new();
        for idiom in [
            Lantern, Heritage, Marble, Terracotta, Steel, Glass, Garden, Alpine, Academic,
        ] {
            let mut out = Vec::new();
            Street {
                h,
                out: &mut out,
                family: Family::Shop,
                style: Style { idiom, ..h.style() },
                key: 0,
                range: 250.,
            }
            .pavilion(Rect(0., 0., h.w(), h.d() + 1.), false);
            assert!(out.len() <= 9);
            let profile: Vec<_> = out
                .iter()
                .map(|b| {
                    (
                        b.shape as u32,
                        b.size.x.to_bits(),
                        b.size.y.to_bits(),
                        b.roll.to_bits(),
                    )
                })
                .collect();
            assert!(profiles.insert(profile), "{idiom:?}");
            for b in &out[2..] {
                let low = b.pos.y - (b.size.y + b.size.x * b.roll.sin().abs()) * 0.5;
                assert!(low >= h.y(h.floors) + 2.25, "{idiom:?}: {b:?}");
            }
        }
    }

    #[test]
    fn three_sections_per_tradition_are_distinct_without_color_or_address() {
        // Keep the key's height and orientation bits fixed. Coordinates,
        // colours and world transforms are deliberately not part of the key.
        let mut profiles = std::collections::HashSet::new();
        for (idiom, rural) in [
            (Lantern, false),
            (Heritage, false),
            (Marble, false),
            (Terracotta, false),
            (Steel, false),
            (Glass, false),
            (Academic, false),
            (Garden, false),
            (Garden, true),
            (Alpine, false),
        ] {
            let h = House {
                c: Pos::new(if rural { 3000. } else { -925. }, 11., 515.),
                sx: 1.1,
                sz: 1.,
                yaw: 0.43,
                seed: 0,
                floors: 3,
            };
            for key in [0, 0x100, 0x200] {
                let mut out = Vec::new();
                Street {
                    h,
                    out: &mut out,
                    family: Family::Home,
                    style: Style { idiom, ..h.style() },
                    key,
                    range: 250.,
                }
                .pavilion(Rect(0., 0., h.w(), h.d() + 1.), false);
                assert!(out.len() <= 9);
                let profile: Vec<_> = out[2..]
                    .iter()
                    .map(|b| {
                        let low = b.pos.y - (b.size.y + b.size.x * b.roll.sin().abs()) * 0.5;
                        assert!(low >= h.y(h.floors) + 2.25, "{idiom:?}: {b:?}");
                        (
                            b.shape as u32,
                            b.size.x.to_bits(),
                            b.size.y.to_bits(),
                            b.size.z.to_bits(),
                            b.roll.to_bits(),
                        )
                    })
                    .collect();
                assert!(
                    profiles.insert(profile),
                    "{idiom:?} rural={rural} key={key}"
                );
            }
        }
    }
}
