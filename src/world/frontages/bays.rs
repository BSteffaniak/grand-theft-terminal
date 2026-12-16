//! One structural accent per uninterrupted run, not one assembly per window.
//! The street door and yard gate split the ground grid just as in perimeter.
use super::*;

impl Street<'_> {
    pub(super) fn bays(&mut self, side: f32, floor: i32, opening: Option<(f32, f32)>) {
        let edge = self.h.w() * 0.5;
        if let Some((x, width)) = opening {
            self.run(side, floor, -edge, x - width * 0.5);
            self.run(side, floor, x + width * 0.5, edge);
        } else {
            self.run(side, floor, -edge, edge);
        }
    }

    pub(super) fn bay_group(&self, n: i32, floor: i32, rear: bool) -> (i32, i32) {
        use Family::*;
        let group = match self.family {
            Home if self.key & 16 == 0 => 1,
            Home | Flats => 2,
            Hotel | Industrial => 1,
            Clinic => n,
            Hall | Office => 3,
            Shop | Campus => 2,
        }
        .min(n);
        // Keep structural stacks aligned; only the planted windows stagger.
        let first = match self.family {
            Clinic | Hall => (n - group) / 2,
            Industrial if rear => {
                if self.key & 1 == 0 {
                    0
                } else {
                    n - group
                }
            }
            Flats => ((self.key >> 9) as i32 + floor / 2) % (n - group + 1),
            _ => (self.key >> 7) as i32 % (n - group + 1),
        };
        (first, group)
    }

    fn run(&mut self, side: f32, floor: i32, left: f32, right: f32) {
        use Family::*;
        // The short return beside a garage has no room for a second frame.
        if right - left < 1.8 {
            return;
        }
        let (n, pitch, pier) = self.grid(right - left);
        let rear = side > 0.;
        let ground = floor == 0;
        // Deep fins stop overhead; leave the walk clear at grade.
        let toe: f32 = if ground { 2.35 } else { 0. };
        let detail = self.range < 39. && (ground || self.range < 26.);
        let (first, group) = self.bay_group(n, floor, rear);
        let width = group as f32 * pitch;
        let x = left + pier * 0.5 + first as f32 * pitch + width * 0.5;
        let y = self.h.y(floor);
        let top = self.h.y(floor + 1);
        let wall = self.h.d() * 0.5;
        let z = |depth: f32| side * (wall + depth * 0.5);
        let Style {
            trim,
            wood,
            accent,
            ceiling,
            ..
        } = self.style;
        // Fit the head inside 0.48 m (0.60 domestic), including slab.
        // Anything taller or lower must be confined to piers or solid sills.
        match self.family {
            Home => {
                if rear {
                    // Potting ledge with two timber knees, below the kitchen view.
                    self.slab([x, y + 0.70, z(0.56)], [width, 0.12, 0.56], wood);
                    if detail {
                        for s in SIDES {
                            self.piece(
                                [x + s * width * 0.35, y + 0.44, z(0.44)],
                                [0.10, 0.10, 0.66],
                                trim,
                                Shape::Box,
                            )
                            .pitch = side * 0.78;
                        }
                    }
                } else {
                    // A projecting bonnet over one window or a coupled pair.
                    self.piece([x, top - 0.57, z(0.88)], [width, 0.54, 0.88], accent, Hip);
                    if detail {
                        self.slab([x, top - 0.59, z(0.92)], [width, 0.09, 0.92], wood);
                    }
                }
            }
            Flats => {
                // A planted sill, not a balcony advertising a nonexistent door.
                let depth = if rear { 0.42 } else { 0.62 };
                self.piece([x, y + 0.19, z(depth)], [width, 0.33, depth], trim, Bevel);
                self.piece(
                    [x, y + 0.52, z(depth)],
                    [width - 0.26, 0.29, depth - 0.06],
                    0x4b7549,
                    Bevel,
                );
            }
            Hotel => {
                // Barrel brows over the same room stack. Pair them at the arrival.
                let depth = if rear { 0.78 } else { 1.24 };
                self.piece(
                    [x, top - 0.58, z(depth)],
                    [width, 0.55, depth],
                    ceiling,
                    Vault,
                );
                if detail {
                    for s in SIDES {
                        self.slab(
                            [x + s * width * 0.5, y + toe.max(0.8), z(depth)],
                            [pier * 0.24, top - y - toe.max(0.8) - 0.56, depth],
                            trim,
                        );
                    }
                }
            }
            Shop => {
                // The sales floor has separate cloth shades in threshold. A
                // shallow lapped shed protects the workroom side and upper bays.
                let depth: f32 = if rear && ground { 1.62 } else { 0.84 };
                self.piece(
                    [x, top - 0.29, z(depth)],
                    [width, 0.09, depth.hypot(0.26)],
                    wood,
                    Shape::Box,
                )
                .pitch = -side * 0.26_f32.atan2(depth);
                if detail {
                    self.slab([x, top - 0.46, z(depth * 2.)], [width, 0.13, 0.11], trim);
                }
            }
            Office => {
                // A bank of deep blades, each rooted on an actual mullion.
                let depth = if rear { 0.96 } else { 1.31 };
                for i in 0..=group {
                    let u = x - width * 0.5 + i as f32 * pitch;
                    self.slab([u, y + toe, z(depth)], [0.13, top - y - toe, depth], trim);
                }
            }
            Clinic => {
                // Unbroken twin light shelves. Shorter return on the service side.
                let depth = if rear { 0.86 } else { 1.44 };
                self.slab([x, top - 0.47, z(depth)], [width, 0.09, depth], ceiling);
                self.slab(
                    [x, top - 0.24, z(depth * 0.7)],
                    [width, 0.09, depth * 0.7],
                    trim,
                );
            }
            Campus => {
                // A deep rectangular reading bay with a solid desk-height apron.
                let depth = if rear { 0.79 } else { 1.12 };
                self.slab([x, top - 0.46, z(depth)], [width, 0.28, depth], wood);
                self.slab(
                    [x, y, z(0.34)],
                    [width, if ground { 0.3 } else { 0.65 }, 0.34],
                    trim,
                );
                if detail {
                    for s in SIDES {
                        self.slab(
                            [x + s * width * 0.5, y + toe, z(depth)],
                            [0.20, top - y - toe - 0.44, depth],
                            wood,
                        );
                    }
                }
            }
            Industrial => {
                // Cantilevered runway: the long rail projects into the yard.
                let depth = if rear { 2.48 } else { 1.36 };
                self.slab([x, top - 0.42, z(0.82)], [width, 0.33, 0.82], trim);
                self.slab([x, top - 0.46, z(depth)], [0.32, 0.41, depth], wood);
                if detail {
                    self.slab([x, top - 0.47, z(depth)], [0.55, 0.08, depth], accent);
                }
            }
            Hall => {
                // Folded lintel echoes the span of the assembly room.
                let depth = if rear { 0.91 } else { 1.46 };
                for s in SIDES {
                    self.slab_slope(
                        [x + s * width * 0.5, top - 0.36],
                        [x, top - 0.12],
                        z(depth),
                        depth,
                        ceiling,
                    );
                }
            }
        }
    }
}
