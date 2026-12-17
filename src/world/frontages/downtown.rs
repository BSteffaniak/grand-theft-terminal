//! Infill lots share a cornice line, not a roof kit. Keep all ornament on
//! the public face and the two returns: +Z belongs to the escape landings.
use super::*;

#[cfg(test)]
mod tests;

impl Street<'_> {
    pub(super) fn street_wall(&mut self, eye: Pos, entry: f32) {
        let h = self.h;
        let (w, d) = (h.w(), h.d());
        let z = -d * 0.5;
        let top = h.y(h.floors);
        let base = h.y(0);
        let Style {
            trim,
            wall,
            accent,
            ceiling,
            ..
        } = self.style;
        if self.range >= crate::world::infill::SHELL {
            self.slab([0., base, 0.], [w, top - base, d], wall);
        }
        // Project the parapet out, never onto the walkable roof. A stepped
        // centre, paired end towers, a fan or a long penthouse brow.
        let order = (self.key >> 12) & 3;
        let cap = top + 0.48;
        self.slab([0., top - 0.36, z - 0.22], [w, 0.84, 0.44], trim);
        self.slab([0., cap, z - 0.42], [w, 0.18, 0.84], ceiling);
        match order {
            0 => {
                self.slab([0., cap + 0.18, z - 0.3], [w * 0.52, 0.6, 0.6], wall);
                self.piece(
                    [0., cap + 0.78, z - 0.3],
                    [w * 0.29, 0.94, 0.6],
                    accent,
                    Bevel,
                );
            }
            1 => {
                for s in SIDES {
                    self.piece(
                        [s * w * 0.42, cap + 0.18, z - 0.36],
                        [w * 0.16, 1.55, 0.72],
                        accent,
                        Hip,
                    );
                }
            }
            2 => {
                self.piece(
                    [entry, cap + 0.18, z - 0.36],
                    [w * 0.46, 1.64, 0.72],
                    accent,
                    Vault,
                );
            }
            _ => {
                self.slab([0., cap + 0.18, z - 0.68], [w, 0.32, 1.36], accent);
                // The distant skyline samples the shaped crown and its peak.
                let x = if self.key & 4 == 0 { -0.3 * w } else { 0.3 * w };
                self.piece([x, cap + 0.5, z - 0.61], [w * 0.21, 2.8, 1.22], trim, Bevel);
                for i in -1_i32..=1 {
                    self.slab(
                        [x + i as f32 * 0.64, cap + 0.5, z - 1.23],
                        [0.26, 3.3 - i.abs() as f32 * 0.82, 0.25],
                        ceiling,
                    );
                }
            }
        }
        if self.range > 185. {
            return;
        }
        let (x, depth) = h.metric(eye);
        if depth < -z + 1. {
            self.upper_wall(order, eye.y);
            self.shopfront(entry, eye.y);
        }
        if self.range < crate::world::infill::SHELL {
            for s in SIDES {
                if s * x > w * 0.5 - 3. {
                    self.alley(s, eye.y);
                }
            }
        }
    }

    fn upper_wall(&mut self, order: u32, eye_y: f32) {
        let h = self.h;
        let w = h.w();
        let z = -h.d() * 0.5;
        let base = h.y(1);
        let top = h.y(h.floors);
        let Style {
            trim,
            accent,
            wood,
            ceiling,
            ..
        } = self.style;
        self.slab([0., base - 0.3, z - 0.31], [w, 0.38, 0.62], trim);
        if h.floors == 1 {
            return;
        }
        let (n, bay, pier) = self.grid(w);
        // The giant order lands on actual upper piers. At distance retain
        // only its outside posts and a few bands of shadow on the proxy.
        for i in 0..=n {
            let end = i == 0 || i == n;
            if !end && (self.range >= 92. || order == 3 || (order == 1 && i % 2 != 0)) {
                continue;
            }
            let x = (i as f32 - n as f32 * 0.5) * bay;
            let projection = [0.86, 0.55, 0.35, 0.25][order as usize];
            self.slab(
                [x, base, z - projection * 0.5],
                [pier * 0.96, top - base, projection],
                if end { accent } else { trim },
            );
        }
        if self.range >= crate::world::infill::SHELL {
            for floor in [1, h.floors - 1] {
                self.slab(
                    [0., h.y(floor) + 0.83, z - 0.04],
                    [w - pier * 2., h.rise(1) - 1.43, 0.08],
                    0x32444d,
                );
                if h.floors == 2 {
                    break;
                }
            }
            return;
        }
        // Cap work on tall lots: detail at eye level, silhouette at the top.
        let focus = h.floor(eye_y).clamp(1, h.floors - 1);
        for f in (focus - 1).max(1)..=(focus + 1).min(h.floors - 1) {
            let y = h.y(f);
            let head = h.y(f + 1) - 0.46;
            match order {
                0 => self.slab([0., y + 0.46, z - 0.21], [w, 0.18, 0.42], wood),
                1 | 2 if self.range < 48. => {
                    for i in 0..n {
                        let x = (i as f32 - (n - 1) as f32 * 0.5) * bay;
                        if order == 1 {
                            self.piece([x, head, z - 0.3], [bay, 0.57, 0.6], ceiling, Vault);
                        } else if (i + f) % 2 == 0 {
                            self.slab([x, y + 0.29, z - 0.47], [bay, 0.26, 0.94], accent);
                            self.slab([x, y + 0.55, z - 0.87], [bay, 0.1, 0.14], wood);
                        }
                    }
                }
                _ => self.slab([0., head, z - 0.48], [w, 0.21, 0.96], ceiling),
            }
        }
    }

    fn shopfront(&mut self, entry: f32, eye_y: f32) {
        let h = self.h;
        let z = -h.d() * 0.5;
        let y = h.y(0);
        let shop = self.family == Family::Shop;
        let Style {
            trim,
            wood,
            ceiling,
            accent,
            ..
        } = self.style;
        let base = y + if shop { 2.78 } else { 2.62 };
        let reach = if shop { 1.92 } else { 1.3 };
        let ink = [0x154e50, 0x792c34, 0x223650, 0x52334e][(self.key & 3) as usize];
        self.slab([entry, base, z - reach * 0.5], [4.5, 0.19, reach], trim);
        self.slab(
            [entry, base, z - reach],
            [4.5, if shop { 1.14 } else { 0.31 }, 0.16],
            if shop { ink } else { accent },
        );
        if self.range >= 85. || eye_y > y + 18. {
            return;
        }
        for s in SIDES {
            let span = h.w() * 0.5 - s * entry - 1.2;
            let (n, bay, pier) = self.grid(span);
            let jamb = entry + s * (1.2 + pier * 0.5);
            self.slab([jamb, y, z - 0.24], [pier * 0.96, base - y, 0.48], wood);
            if shop {
                let run = span - 1.1;
                let mid = entry + s * (2.3 + run * 0.5);
                let fall: f32 = if self.key & 8 == 0 { 0.36 } else { 0.68 };
                self.piece(
                    [mid, base + fall * 0.5, z - 0.8],
                    [run, 0.13, fall.hypot(1.6)],
                    ink,
                    Shape::Box,
                )
                .pitch = fall.atan2(1.6);
                self.slab([mid, base - 0.19, z - 1.6], [run, 0.2, 0.12], accent);
            }
            if self.range >= crate::world::infill::SHELL {
                continue;
            }
            self.slab(
                [entry + s * (1.2 + span * 0.5), y + 0.12, z - 0.18],
                [span, 0.17, 0.36],
                wood,
            );
            for i in 1..=n {
                let x = jamb + s * i as f32 * bay;
                self.slab([x, y, z - 0.14], [pier * 0.9, base - y, 0.28], trim);
                if shop && self.range < 26. {
                    // Sunburst stripes on the valance, one per display.
                    self.slab(
                        [x - s * bay * 0.5, base - 0.19, z - 1.67],
                        [bay * 0.24, 0.2, 0.04],
                        ceiling,
                    );
                }
            }
            self.piece(
                [jamb, base - 0.56, z - 0.55],
                [0.21, 0.49, 0.2],
                0xffdc8a,
                Bevel,
            );
        }
        if shop && self.range < 36. {
            let word = match h.purpose(0) {
                "Tea room" => "TEA",
                "Coffee house" | "Summit cafe" | "Canteen" => "CAFE",
                "Bakery" => "BAKE",
                "Greengrocer" | "Corner grocer" | "Supper club" | "Farm kitchen" => "FOOD",
                _ => "SHOP",
            };
            self.lettering(word, entry, base + 0.57, z - reach - 0.105);
        }
    }

    // Raised enamel strokes. Local +X is screen right looking into the door.
    fn lettering(&mut self, word: &str, entry: f32, y: f32, z: f32) {
        let mut x = entry - (word.len() - 1) as f32 * 0.48;
        for ch in word.bytes() {
            // Horizontal strokes (top, middle, bottom), then left and right
            // stems (uppercase = full length), centre stem and diagonals.
            let strokes = match ch {
                b'A' => "tmLR",
                b'B' => "tmbLR",
                b'C' => "tbL",
                b'D' => "L[]R",
                b'E' => "tmbL",
                b'F' => "tmL",
                b'H' => "mLR",
                b'K' => "L/\\",
                b'O' => "tbLR",
                b'P' => "tmLr",
                b'S' => "tmbls",
                b'T' => "tI",
                _ => unreachable!(),
            };
            for stroke in strokes.bytes() {
                let (u, v, w, height, roll) = match stroke {
                    b't' => (0., 0.38, 0.68, 0.13, 0.),
                    b'm' => (0., 0., 0.68, 0.13, 0.),
                    b'b' => (0., -0.38, 0.68, 0.13, 0.),
                    b'[' => (-0.035, 0.35, 0.59, 0.13, -0.17),
                    b']' => (-0.035, -0.35, 0.59, 0.13, 0.17),
                    b'L' => (-0.275, 0., 0.13, 0.76, 0.),
                    b'R' => (0.275, 0., 0.13, 0.76, 0.),
                    b'I' => (0., 0., 0.13, 0.76, 0.),
                    b'l' => (-0.275, 0.19, 0.13, 0.38, 0.),
                    b'r' => (0.275, 0.19, 0.13, 0.38, 0.),
                    b's' => (0.275, -0.19, 0.13, 0.38, 0.),
                    b'/' => (0., 0.19, 0.67, 0.13, 0.61),
                    b'\\' => (0., -0.19, 0.67, 0.13, -0.61),
                    _ => unreachable!(),
                };
                self.piece(
                    [x + u, y + v - height * 0.5, z],
                    [w, height, 0.06],
                    0xffedba,
                    Shape::Box,
                )
                .roll = roll;
            }
            x += 0.96;
        }
    }

    fn alley(&mut self, s: f32, eye_y: f32) {
        let h = self.h;
        let x = s * h.w() * 0.5;
        let y = h.y(0);
        let (_, _, pier) = self.grid(h.d() - 0.44);
        let z = (h.d() - 0.44 - pier) * 0.5;
        let meter = z - 0.16;
        let top = h.y(h.floors);
        let metal = self.style.trim;
        // Downpipe and weatherhead stay on the last side pier; the utility
        // chase turns along the first slab, never around the rear corner.
        self.piece(
            [x + s * 0.11, y, z],
            [0.18, top - y, 0.18],
            metal,
            Shape::Drum,
        );
        // Keep the climb lane's +X escape and its split balconies clear
        // (centre -0.9, half-run 3.2). Route the pipe behind the landings.
        let start = if s > 0. { 2.55 } else { -z };
        self.slab(
            [x + s * 0.09, h.y(1) - 0.25, (start + z) * 0.5],
            [0.16, 0.16, z - start],
            metal,
        );
        if self.range >= 22. || eye_y > y + 10. {
            return;
        }
        self.piece(
            [x + s * 0.15, y + 0.87, meter],
            [0.3, 1.15, 0.74],
            0x485458,
            Bevel,
        );
        for i in 0..3 {
            self.slab(
                [x + s * 0.31, y + 1.08 + i as f32 * 0.14, meter],
                [0.07, 0.06, 0.55],
                0x26343b,
            );
        }
        self.slab([x + s * 0.16, y + 1.76, meter], [0.32, 0.1, 0.42], 0xffac48);
        self.slab(
            [x + s * 0.24, h.y(1) - 0.33, -z * 0.7],
            [0.48, 0.14, 1.12],
            metal,
        );
        self.slab(
            [x + s * 0.29, h.y(1) - 0.42, -z * 0.7],
            [0.26, 0.09, 0.92],
            0xffe9ac,
        );
    }
}
