//! Public and working rooms. The two wings share the main passage, but
//! circulation within each tenancy depends on who needs to cross it.
use super::*;

impl<F: FnMut(Fixture)> Wing<F> {
    pub(super) fn institution(&mut self, family: Family, purpose: &str, variant: u32) -> bool {
        if self.w < 5.3 || self.d < 9.2 {
            return false;
        }
        let linked = (variant & 1 != 0) == (self.sign > 0.);
        match family {
            Family::Clinic => self.consulting(linked, purpose == "Herbal pharmacy"),
            Family::Campus => self.teaching(purpose, linked),
            Family::Industrial => self.loading(purpose, variant & 2 != 0),
            Family::Hall if matches!(purpose, "Printing museum" | "Alpine museum") => {
                // Stitch the staggered display screens into a walk, rather
                // than allowing a short cut along either edge of every screen.
                self.wall(Rect(self.w, self.d * 0.5, 0.14, self.d));
                self.partition(true, 0., (0., self.d), self.d - 1.35, 1.9);
                self.gallery(false);
            }
            Family::Hall => {
                self.chamber(matches!(purpose, "Banquet house" | "Common room"), linked)
            }
            _ => return false,
        }
        true
    }

    // Patients come from the waiting room. In a group practice the staff
    // office has a communicating door; otherwise it opens only to the spine.
    // Additional exam rooms always have their own patient entrance.
    fn consulting(&mut self, linked: bool, pharmacy: bool) {
        let (w, d) = (self.w, self.d);
        let waiting = 3.45;
        let staff = d - 2.55;
        self.wall(Rect(w, d * 0.5, 0.14, d));
        self.wall(Rect(w * 0.5, 0., w, 0.14));
        self.counter(w - 1.30, 1.58);
        self.seat(1.06, 0.55, 1.52, -1.);
        if pharmacy {
            self.shelf(w - 0.5, staff + 1.28, false);
        } else {
            self.washroom(staff);
        }
        self.desk(1.49, d - 0.55);
        self.partition(true, 0., (staff, d), staff + 1.15, 1.38);
        if linked {
            self.partition(false, staff, (0., w), 1.16, 1.26);
        } else {
            self.wall(Rect(w * 0.5, staff, w, 0.14));
        }
        let count = ((staff - waiting) / 3.2).floor().max(1.) as usize;
        let pitch = (staff - waiting) / count as f32;
        for i in 0..count {
            let a = waiting + i as f32 * pitch;
            let b = a + pitch;
            if i == 0 {
                self.partition(false, a, (0., w), 1.33, 1.6);
                self.wall(Rect(0., a + pitch * 0.5, 0.14, pitch));
            } else {
                self.wall(Rect(w * 0.5, a, w, 0.14));
                self.partition(true, 0., (a, b), a + 1.25, 1.6);
            }
            // Narrow upholstered examination couch, accessible on both sides.
            let x = w - 1.56;
            let z = (a + b) * 0.5 + 0.31;
            let top = Rect(x, z, 0.82, 1.96);
            self.fitting(Usage::Exam, top, 0.59, STEEL, Shape::Box);
            self.part(top, 0.59, 0.12, TILE, Shape::Bevel);
            self.part(
                Rect(x, z + 0.73, 0.7, 0.42),
                0.71,
                0.11,
                LINEN,
                Shape::Bevel,
            );
            self.sink(2.44, b - 0.55);
            if w >= 7.3 && pitch >= 4.55 {
                self.desk(3.26, a + 1.5);
            }
        }
    }

    // The side entrance opens behind the students. Continue past the
    // teaching wall to prep/collections or, in the open study plan, come
    // in from the front through that room as well.
    fn teaching(&mut self, purpose: &str, linked: bool) {
        let (w, d) = (self.w, self.d);
        let stacks = matches!(
            purpose,
            "Reading room"
                | "University library"
                | "Campus library"
                | "Manuscript archive"
                | "Special collections"
                | "Civic records"
        );
        let lab = matches!(
            purpose,
            "Research lab"
                | "Field laboratory"
                | "Science faculty"
                | "Weather station"
                | "Fire lookout"
        );
        let prep = 3.1;
        self.wall(Rect(w, d * 0.5, 0.14, d));
        self.wall(Rect(0., prep * 0.5, 0.14, prep));
        self.partition(true, 0., (prep, d), d - 1.34, 1.9);
        if linked && !lab && !matches!(purpose, "Manuscript archive" | "Special collections") {
            self.partition(false, 0., (0., w), w - 1.35, 1.84);
        } else {
            self.wall(Rect(w * 0.5, 0., w, 0.14));
        }
        self.partition(false, prep, (0., w), w - 1.35, 1.8);
        if stacks {
            let mut x = 0.62;
            while x < w - 2.65 {
                self.shelf(x, 1.03, true);
                x += 2.06;
            }
        } else {
            self.desk(1.42, 2.34);
            if lab {
                self.sink(w - 2.85, 0.62);
            }
            self.part(
                Rect(1.55, prep + 0.13, 2.52, 0.1),
                0.87,
                1.36,
                0x214f47,
                Shape::Box,
            );
        }
        // Keep the last two metres open across the rows. Chairs face -Z.
        let mut x = 1.5;
        while x + 0.77 < w - 1.25 {
            let mut z = prep + 2.14;
            while z + 3.15 < d {
                self.table(x, z, 1.54);
                self.seat(x, z + 0.86, 0.56, 1.);
                if lab {
                    self.part(Rect(x + 0.43, z, 0.19, 0.19), 0.74, 0.34, TILE, Shape::Drum);
                } else if stacks {
                    self.seat(x, z - 0.86, 0.56, -1.);
                }
                z += if stacks { 3.68 } else { 2.88 };
            }
            x += 3.02;
        }
    }

    // Dispatch occupies only a corner. The marked through lane is never
    // behind its door; a second door can connect directly to the work floor.
    fn loading(&mut self, purpose: &str, through: bool) {
        let (w, d) = (self.w, self.d);
        let stock = matches!(
            purpose,
            "Dock warehouse" | "Bonded storage" | "Seed loft" | "Equipment barn"
        );
        let booth = w - 3.1;
        let start = if self.sign > 0. {
            self.partition(true, booth, (0., 3.8), 1.14, 1.6);
            self.wall(Rect(w - 1.55, 0., 3.1, 0.14));
            self.wall(Rect(w, 1.9, 0.14, 3.8));
            self.desk(w - 0.98, 2.6);
            let glass = if through {
                self.partition(false, 3.8, (booth, booth + 1.48), booth + 0.74, 1.06);
                1.62
            } else {
                3.1
            };
            let x = w - glass * 0.5;
            self.block(Rect(x, 3.8, glass, 0.14), 0.96, SLATE);
            self.part(Rect(x, 3.8, glass, 0.1), 0.96, 1.46, TILE, Shape::Glass);
            self.part(
                Rect(x, 3.8, glass, 0.14),
                2.42,
                self.ceiling - 2.42,
                SLATE,
                Shape::Box,
            );
            3.8
        } else {
            0.
        };
        for x in [0.12, 2.02] {
            self.part(Rect(x, d * 0.5, 0.08, d), 0.01, 0.012, 0xe5ad39, Shape::Box);
        }
        let mut x = 3.68;
        while x + 1.18 < w {
            let mut z = start + 2.1;
            while z + 1.02 < d {
                if stock {
                    self.block(Rect(x, z, 1.22, 1.04), 0.16, TIMBER);
                    for dx in [-0.29, 0.29] {
                        self.part(Rect(x + dx, z, 0.54, 0.92), 0.16, 0.89, OAK, Shape::Box);
                        self.part(Rect(x + dx, z, 0.1, 0.92), 1.05, 0.03, SLATE, Shape::Box);
                    }
                } else {
                    self.block(Rect(x, z, 2.08, 0.87), 0.82, STEEL);
                    self.part(Rect(x, z, 2.08, 0.87), 0.82, 0.08, OAK, Shape::Box);
                    self.part(
                        Rect(x + 0.68, z, 0.45, 0.62),
                        0.9,
                        0.43,
                        self.style.accent,
                        Shape::Bevel,
                    );
                }
                z += 2.86;
            }
            x += 3.8;
        }
    }

    // Keep the nave open across both wings. The speaker's backdrop hides a
    // cross-passage; servers get a direct return or a single pantry door.
    fn chamber(&mut self, banquet: bool, linked: bool) {
        let (w, d) = (self.w, self.d);
        let end = d - 3.1;
        self.partition(false, end, (0., w), w - 1.34, 1.84);
        self.wall(Rect(w, end + 1.55, 0.14, 3.1));
        if linked {
            self.partition(true, 0., (end, d), end + 1.19, 1.66);
        } else {
            self.wall(Rect(0., end + 1.55, 0.14, 3.1));
        }
        if banquet {
            self.kitchen(1.62, d - 0.58, 1.);
        } else {
            self.desk(1.88, d - 0.66);
            self.shelf(w - 0.51, d - 1., true);
            self.block(Rect(0.79, end - 1.09, 0.95, 0.68), 1.06, TIMBER);
            self.part(
                Rect(0.79, end - 1.09, 1.1, 0.76),
                1.06,
                0.09,
                self.style.trim,
                self.edge(),
            );
        }
        let mut x = 1.48;
        while x + 1.06 < w - 2.26 {
            let mut z = 1.55;
            while z < end - 2.48 {
                if banquet {
                    self.dining(x, z);
                } else {
                    self.seat(x, z, 1.98, -1.);
                }
                z += if banquet { 3.8 } else { 1.96 };
            }
            x += 3.42;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(family: Family, purpose: &str, variant: u32, w: f32, d: f32) -> Vec<Rect> {
        let mut solids = Vec::new();
        let mut wing = Wing {
            origin: (0., 0.),
            sign: 1.,
            w,
            d,
            ceiling: 3.,
            style: Style {
                idiom: Idiom::Academic,
                wall: 0,
                floor: 0,
                trim: 0,
                wood: 0,
                accent: 0,
                ceiling: 0,
            },
            emit: |p: Fixture| {
                if p.solid {
                    solids.push(p.rect)
                }
            },
        };
        let built = wing.institution(family, purpose, variant);
        assert_eq!(built, !solids.is_empty());
        solids
    }

    #[test]
    fn fallback_emits_nothing() {
        for family in [
            Family::Clinic,
            Family::Campus,
            Family::Hall,
            Family::Industrial,
        ] {
            assert!(plan(family, "", 0, 5.29, 10.).is_empty());
            assert!(plan(family, "", 0, 6., 9.19).is_empty());
        }
        assert!(plan(Family::Office, "", 0, 8., 14.).is_empty());
    }

    // Flood the minimum wing from the intersection of the two shared
    // passages. Neither the outer bypass nor the rear facade is a way in.
    fn reaches(solids: &[Rect], goals: &[(i32, i32)]) -> Vec<bool> {
        let mut seen = std::collections::HashSet::new();
        let mut todo = vec![(-8, -8)];
        while let Some((i, j)) = todo.pop() {
            if !(-10..=49).contains(&i)
                || !(-10..=88).contains(&j)
                || solids
                    .iter()
                    .any(|r| r.hits(i as f32 * 0.1, j as f32 * 0.1))
                || !seen.insert((i, j))
            {
                continue;
            }
            todo.extend([(i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)]);
        }
        goals.iter().map(|p| seen.contains(p)).collect()
    }

    #[test]
    fn blocked_thresholds_distinguish_loops_from_single_entrances() {
        use Family::*;
        // The first goal depends on the opening unless the second route
        // exists. The second goal must remain public in either arrangement.
        for (family, purpose, door, goals) in [
            (
                Clinic,
                "Family practice",
                Rect(1.33, 3.45, 1.6, 0.14),
                [(28, 51), (8, 78)],
            ),
            (
                Campus,
                "Seminar rooms",
                Rect(3.95, 3.1, 1.8, 0.14),
                [(36, 14), (32, 54)],
            ),
            (
                Industrial,
                "Dock warehouse",
                Rect(2.2, 1.14, 0.14, 1.6),
                [(32, 12), (37, 48)],
            ),
            (
                Hall,
                "Banquet house",
                Rect(3.96, 6.1, 1.84, 0.14),
                [(32, 73), (39, 32)],
            ),
        ] {
            for variant in [0, 3] {
                let mut solids = plan(family, purpose, variant, 5.3, 9.2);
                assert_eq!(reaches(&solids, &goals), [true, true], "{purpose}");
                solids.push(door);
                assert_eq!(reaches(&solids, &goals), [variant == 3, true], "{purpose}");
            }
        }
    }

    #[test]
    fn both_sides_of_exam_couch_and_staff_wash_are_reachable() {
        let solids = plan(Family::Clinic, "Clinic", 0, 5.3, 9.2);
        assert_eq!(
            reaches(&solids, &[(28, 51), (47, 51), (38, 81), (39, 24), (39, 8)]),
            [true; 5]
        );
    }
}
