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
        let (u, d, yaw, moving) = if self.exodus() {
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
            goods: false,
            performs: false,
            sweeping: false,
            sheltered: u.abs() > 2. && d <= 2.5,
            seated: self.activity() == Study && !moving,
        })
    }
}
