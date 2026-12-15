use super::*;

impl Program {
    pub(super) fn exodus(&self) -> bool {
        self.site.kind == Exchange && self.activity() == Shift && self.time.minute >= 1020
    }

    pub(super) fn first_readers(&self, start: u32) -> bool {
        self.site.kind == Campus
            && self.activity() == Study
            && !self.time.weekend()
            && start == 1140 * 450
    }

    // All distances are along the surveyed frontage, not a straight chord
    // across the wall. The ordinary slot ledger still owns every departure.
    pub(super) fn procession(
        &self,
        slot: u32,
        id: u32,
        elapsed: u32,
        remaining: u32,
        wet: f32,
    ) -> Option<Visit> {
        let side = if slot.is_multiple_of(2) { 1. } else { -1. };
        let rank = (slot / 2) as f32;
        let x = side * (6.8 - rank * 1.05);
        let (start, end) = self.batch();
        let (u, d, yaw, moving) = if self.activity() == Pickup {
            // Single file to the fork, then two pairs per side. Keep a wider
            // gap between households. Closest to the door leaves first, so
            // nobody crosses a waiting pair even during a rain diversion.
            let at = [6.8, 5.9, 4.35, 3.45, 2.4][slot as usize / 2];
            let origin = if self.site.kind == School { -2.5 } else { 5.8 };
            let target = 4.65 - 2.6 * wet;
            let mut pose = path(
                &[(0., origin), (0., 3.), (side * at, 3.), (side * at, target)],
                elapsed.min(remaining) as f32 / 20.,
                remaining < elapsed,
            );
            if !pose.3 {
                pose.2 = if slot == 8 {
                    PI
                } else if slot % 4 < 2 {
                    -side * FRAC_PI_2
                } else {
                    side * FRAC_PI_2
                };
                pose.3 = wet > 0. && wet < 1.;
            }
            pose
        } else if self.site.kind == Works && self.activity() == Shift {
            // Outgoing crew from the hall, relief crew from the public gates.
            // Two files per side meet across a clear strip, exchange satchels,
            // then retrace their own routes. Never walk through the hoist base.
            let relief = slot >= 4;
            let bay = side * if (slot % 4 < 2) != relief { 6.25 } else { 4.4 };
            let from = if relief {
                (side * 7.75, 5.75)
            } else {
                (0., -2.5)
            };
            let lane = if relief { 5.25 } else { 2.05 };
            let meet = 3.65 - wet * 1.42 + if relief { 0.5 } else { -0.5 };
            let mut pose = path(
                &[from, (from.0, lane), (bay, lane), (bay, meet)],
                elapsed.min(remaining) as f32 / 20.,
                remaining < elapsed,
            );
            if !pose.3 {
                pose.2 = if relief { 0. } else { PI };
                pose.3 = wet > 0. && wet < 1.;
            }
            pose
        } else if self.exodus() {
            // Queue under the glass, then peel off towards the garage side
            // exits. The head of each line leaves first, never via the lobby.
            let left = end - self.time.now - (self.window.capacity - 1 - slot) * 22;
            if left < elapsed {
                path(
                    &[(side * 13., 4.), (x, 4.), (x, 2.1)],
                    left as f32 / 20.,
                    true,
                )
            } else {
                path(
                    &[(0., -2.5), (0., 2.1), (x, 2.1)],
                    elapsed as f32 / 20.,
                    false,
                )
            }
        } else if self.activity() == Bell {
            // Two files under the repaired arches. The outermost pairs go
            // farthest along the river walk and come back last. In rain the
            // files stop under stone rather than losing their reservations.
            let arch = side * 4.85;
            let lane = 5.1 - wet * 3.;
            let target = side * (12. - rank * 1.1 - wet * 5.4);
            path(
                &[
                    (0., -2.5),
                    (0., 2.1),
                    (arch, 2.1),
                    (arch, lane),
                    (target, lane),
                ],
                elapsed.min(remaining) as f32 / 20.,
                remaining < elapsed,
            )
        } else if self.activity() == Practice {
            // Three members of the final class run parallel shuttles. Finish
            // on the cross-aisle exactly where the reading walk starts.
            let left = end - self.time.now;
            let mut pose = path(
                &[(0., -2.5), (0., 3.), (x, 3.)],
                elapsed as f32 / 20.,
                false,
            );
            if !pose.3 {
                let t = elapsed.saturating_sub(260).min(left) % 200;
                let stride = t.min(200 - t) as f32 / 100.;
                let reach = 2.5 - 3.5 * wet;
                let back = (t >= 100) ^ (left < elapsed.saturating_sub(260)) ^ (reach < 0.);
                pose = (x, 3. + stride * reach, if back { 0. } else { PI }, true);
            }
            pose
        } else if self.first_readers(start) {
            if elapsed < remaining {
                path(&[(x, 3.), (x, 1.84)], elapsed as f32 / 20., false)
            } else {
                path(
                    &[(0., -2.5), (0., 3.), (x, 3.), (x, 1.84)],
                    remaining as f32 / 20.,
                    true,
                )
            }
        } else {
            return None;
        };
        Some(Visit {
            id,
            p: self.site.point(u, d),
            yaw: self.site.yaw + yaw,
            moving,
            goods: self.site.kind == Works
                && (slot >= 4) == (self.time.now >= start + (end - start) / 2),
            performs: false,
            sweeping: false,
            sheltered: u.abs() > 2. && d <= if self.site.kind == Works { 2.75 } else { 2.5 },
            seated: self.activity() == Study && !moving,
        })
    }
}
