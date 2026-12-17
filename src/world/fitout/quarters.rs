//! Units measured from the common passage. A pair of hotel rooms shares
//! one threshold off the passage; a flat has its own front door and night wing.
use super::*;

impl<F: FnMut(Fixture)> Wing<F> {
    pub(super) fn quarters(&mut self, guest: bool, variant: u32) {
        let (w, d) = (self.w, self.d);
        if w < 5.3 || d < 9.2 {
            return self.suites(guest);
        }
        let count = (d / 9.2) as usize;
        let pitch = d / count as f32;
        self.wall(Rect(w, d * 0.5, 0.14, d));
        self.wall(Rect(w * 0.5, 0., w, 0.14));
        for i in 0..count {
            let start = i as f32 * pitch;
            let end = start + pitch;
            self.wall(Rect(w * 0.5, end, w, 0.14));
            let plan = (variant ^ i as u32) & 3;
            if guest {
                self.paired_rooms(start, end, plan);
            } else {
                self.flat(start, end, plan);
            }
        }
    }

    // Two doors facing each other, or a dogleg with the second door at
    // the end of the lobby. Neither room is a route through to the other.
    fn paired_rooms(&mut self, start: f32, end: f32, plan: u32) {
        let w = self.w;
        let mid = (start + end) * 0.5;
        let lobby = 1.92;
        self.partition(true, 0., (start, end), mid, 1.6);
        self.partition(false, mid - 1.1, (0., lobby), 0.96, 1.1);
        self.wall(Rect(lobby, mid - 0.55, 0.14, 1.1));
        self.wall(Rect((lobby + w) * 0.5, mid, w - lobby, 0.14));
        if plan & 1 == 0 {
            self.wall(Rect(lobby, mid + 0.55, 0.14, 1.1));
            self.partition(false, mid + 1.1, (0., lobby), 0.96, 1.1);
        } else {
            self.partition(true, lobby, (mid, mid + 1.9), mid + 0.95, 1.1);
            self.wall(Rect(lobby * 0.5, mid + 1.9, lobby, 0.14));
        }
        self.block(Rect(1.1, start + 0.55, 1.6, 0.62), 2.05, self.style.wood);
        self.block(Rect(0.55, end - 1.14, 0.64, 1.72), 2.05, self.style.wood);
        for z in [start, mid] {
            let back = z + (end - start) * 0.5;
            self.washroom(z);
            self.bed(w - 1.48, back - 1.18, 1.54);
            if w >= 7.8 {
                self.desk(3.2, back - 0.61);
            }
            if back - z >= 7.6 {
                self.living(w - 1.48, z + 2.98);
            }
        }
    }

    fn flat(&mut self, start: f32, end: f32, plan: u32) {
        let w = self.w;
        let wet = end - 5.1;
        let hall = w - 2.05;
        // Enter through the day room, through a little forked entrance,
        // or directly into the dressing hall between the two rooms.
        if plan == 2 {
            self.partition(true, 0., (start, end), wet - 0.9, 1.1);
            self.partition(false, wet - 1.8, (0., 1.92), 0.96, 1.1);
            self.wall(Rect(1.92, wet - 0.9, 0.14, 1.8));
            self.partition(false, wet, (0., hall), 0.96, 1.1);
        } else {
            let door = if plan == 3 { wet + 1.15 } else { start + 1.95 };
            self.partition(true, 0., (start, end), door, 1.1);
            self.partition(false, wet, (0., hall), hall - 1.12, 1.1);
        }
        self.wall(Rect(w - 1.025, wet, 2.05, 0.14));
        self.washroom(wet);
        if plan != 0 {
            // Complete the bathroom return across the hall. Visitors can
            // use the basin without passing through the sleeping room.
            self.partition(false, wet + 2.3, (0., hall), 1.64, 1.1);
        }
        self.bed(w - 1.58, end - 1.29, 1.6);
        self.block(Rect(0.55, end - 1.24, 0.64, 1.9), 2.1, self.style.wood);
        self.kitchen(1.54, start + 0.54, -1.);
        self.living(w - 1.36, wet - 2.12);
        if wet - start >= 9. {
            // In a deep unit, enclose the kitchen and breakfast table;
            // the off-centre door leaves the sitting area on the far side.
            self.partition(false, start + 3.9, (0., w), 1.42, 1.1);
            self.shelf(0.54, start + 5.12, true);
        }
        if w >= 7.6 {
            self.dining(4.24, start + 1.98);
            self.desk(3., end - 0.61);
        } else if wet - start >= 6.5 && w >= 5.95 {
            self.dining(w - 1.36, start + 1.63);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Flood a single isolated wing from the common passage. Plugging a door
    // should cut exactly the approaches that depend on that threshold.
    fn walk<const N: usize>(
        guest: bool,
        plan: u32,
        size: (f32, f32),
        plug: Option<Rect>,
        goals: [(f32, f32); N],
    ) -> [bool; N] {
        let (w, d) = size;
        let mut obstacles = Vec::new();
        Wing {
            emit: |p: Fixture| {
                if p.solid {
                    obstacles.push(p.rect);
                }
            },
            origin: (0., 0.),
            sign: 1.,
            w,
            d,
            ceiling: 3.,
            collection: Collection::Joinery,
            style: Style {
                idiom: Idiom::Garden,
                wall: 0,
                floor: 0,
                trim: 0,
                wood: 0,
                accent: 0,
                ceiling: 0,
            },
        }
        .quarters(guest, plan);
        obstacles.extend(plug);
        let mut seen = std::collections::HashSet::new();
        let mut todo = vec![(-4, 0)];
        while let Some((i, j)) = todo.pop() {
            let (x, z) = (i as f32 * 0.2, j as f32 * 0.2);
            if !(-1.0..=w).contains(&x)
                || !(0.0..=d).contains(&z)
                || obstacles.iter().any(|r| r.hits(x, z))
                || !seen.insert((i, j))
            {
                continue;
            }
            todo.extend([(i - 1, j), (i + 1, j), (i, j - 1), (i, j + 1)]);
        }
        goals.map(|(x, z)| seen.contains(&((x * 5.).round() as i32, (z * 5.).round() as i32)))
    }

    #[test]
    fn guest_doors_branch_after_a_shared_threshold() {
        let goals = [(2.4, 3.), (3.8, 1.4), (2.4, 8.), (3.8, 6.)];
        for plan in [0, 1] {
            let access = |plug| walk(true, plan, (5.3, 9.2), plug, goals);
            assert_eq!(access(None), [true; 4]);
            assert_eq!(access(Some(Rect(0., 4.6, 0.14, 1.6))), [false; 4]);
            assert_eq!(
                access(Some(Rect(0.96, 3.5, 1.1, 0.14))),
                [false, false, true, true]
            );
            // Block just beyond the facing door, clear of the end-door turn.
            assert_eq!(
                access(Some(Rect(0.96, 6., 1.92, 0.14))),
                [true, true, plan == 1, plan == 1]
            );
        }
    }

    #[test]
    fn flat_thresholds_separate_cooking_bathing_and_sleeping() {
        for plan in 0..4 {
            let access = |plug| {
                walk(
                    false,
                    plan,
                    (5.3, 9.2),
                    plug,
                    [(1.6, 1.4), (3.8, 5.6), (2.2, 8.)],
                )
            };
            assert_eq!(access(None), [true; 3]);
            assert_eq!(
                access(Some(Rect(1.64, 6.4, 1.1, 0.14))),
                [true, true, plan == 0]
            );
            assert_eq!(
                access(Some(Rect(1.625, 4.1, 3.25, 0.14))),
                [plan != 3, plan == 3, plan == 3]
            );
        }
    }

    #[test]
    fn deep_and_repeated_units_keep_their_approaches() {
        for plan in 0..4 {
            for (w, d) in [(5.3, 15.2), (7.8, 18.2), (7.8, 18.4)] {
                let start = if d >= 18.4 { d * 0.5 } else { 0. };
                let mid = (start + d) * 0.5;
                assert_eq!(
                    walk(
                        false,
                        plan,
                        (w, d),
                        None,
                        [(1.6, start + 1.4), (w - 1.5, d - 3.7), (w - 3., d - 1.2)]
                    ),
                    [true; 3]
                );
                assert_eq!(
                    walk(
                        true,
                        plan,
                        (w, d),
                        None,
                        [
                            (w - 1.5, start + 1.4),
                            (w - 3., mid - 1.2),
                            (w - 1.5, mid + 1.4),
                            (w - 3., d - 1.2)
                        ]
                    ),
                    [true; 4]
                );
            }
        }
    }
}
