//! Replace stock shelving with the tools of the tenancy, not extra obstacles.
//! All parts above a plinth stay within its original contact envelope.
use super::*;

#[derive(Clone, Copy)]
pub(super) enum Trade {
    Dining,
    Bakery,
    TeaRoom,
    Tea,
    Produce,
    Fish,
    Tailor,
    Potter,
    Books,
    General,
}

impl Trade {
    pub(super) fn for_shop(purpose: &str) -> Self {
        match purpose {
            "Tea room" => Self::TeaRoom,
            "Tea merchants" => Self::Tea,
            "Bakery" | "Bakers' kitchen" => Self::Bakery,
            "Canteen" | "Supper club" | "Coffee house" | "Private dining" | "Summit cafe"
            | "Farm kitchen" => Self::Dining,
            "Greengrocer" | "Corner grocer" | "Farm shop" | "Orchard store" => Self::Produce,
            "Fish market" => Self::Fish,
            "Tailor" => Self::Tailor,
            "Ceramics studio" => Self::Potter,
            "Bookshop" => Self::Books,
            _ => Self::General,
        }
    }

    pub(super) fn dress_counter(self, wing: &mut Wing<impl FnMut(Fixture)>, x: f32, z: f32) {
        let x = x - 0.4; // leave the till and the handover space clear
        match self {
            Self::Produce | Self::Fish => {
                wing.part(Rect(x, z, 0.46, 0.38), 0.9, 0.22, SLATE, Shape::Bevel);
                wing.part(Rect(x, z, 0.59, 0.5), 1.12, 0.06, STEEL, Shape::Drum);
            }
            Self::TeaRoom | Self::Tea => {
                wing.part(
                    Rect(x, z, 0.44, 0.44),
                    0.9,
                    0.48,
                    wing.style.accent,
                    Shape::Drum,
                );
                wing.part(Rect(x, z, 0.42, 0.42), 1.38, 0.13, OAK, Shape::Dome);
                wing.part(Rect(x + 0.26, z, 0.13, 0.08), 1., 0.07, STEEL, Shape::Box);
            }
            Self::Bakery => {
                wing.part(Rect(x, z, 1.25, 0.57), 0.9, 0.05, TIMBER, Shape::Bevel);
                for dx in [-0.4, 0., 0.4] {
                    wing.part(
                        Rect(x + dx, z, 0.32, 0.47),
                        0.95,
                        0.17,
                        0xd89444,
                        Shape::Vault,
                    );
                }
            }
            _ => (),
        }
    }
}

impl<F: FnMut(Fixture)> Wing<F> {
    pub(super) fn display(&mut self, trade: Trade, x: f32, z: f32, back: bool) {
        use Trade::*;
        let base = Rect(x, z, 0.52, 1.64);
        let s = self.style;
        match trade {
            Produce | Fish => {
                // Open sightline across the market. Sealed ice bed at the
                // quay; stepped fruit bins on the farm and in the city.
                let cold = matches!(trade, Fish);
                self.fitting(
                    Usage::Shelf,
                    base,
                    0.68,
                    if cold { STEEL } else { TIMBER },
                    Shape::Box,
                );
                for (i, c) in [0xb94926, 0xe7ac39, 0x689442].into_iter().enumerate() {
                    let a = z + (i as f32 - 1.) * 0.54;
                    let h = if cold { 0.13 } else { 0.1 + i as f32 * 0.12 };
                    self.part(
                        Rect(x, a, 0.51, 0.51),
                        0.68,
                        h,
                        if cold { LINEN } else { OAK },
                        Shape::Bevel,
                    );
                    if cold {
                        for dx in [-0.1, 0.1] {
                            self.part(
                                Rect(x + dx, a, 0.15, 0.46),
                                0.68 + h,
                                0.09,
                                0x538394,
                                Shape::Dome,
                            );
                        }
                    } else {
                        self.part(Rect(x, a, 0.43, 0.43), 0.68 + h, 0.21, c, Shape::Dome);
                    }
                }
            }
            Tailor if !back => {
                // A freestanding rail with bolts hanging clear of the base.
                self.fitting(Usage::Shelf, base, 0.18, s.wood, Shape::Box);
                for dz in [-0.75, 0.75] {
                    self.part(
                        Rect(x, z + dz, 0.08, 0.08),
                        0.18,
                        1.58,
                        STEEL,
                        Shape::Column,
                    );
                }
                self.part(Rect(x, z, 0.09, 1.6), 1.76, 0.08, s.trim, Shape::Box);
                for (i, c) in [s.accent, LINEN, SLATE, s.wall].into_iter().enumerate() {
                    let h = if i % 2 == 0 { 1.28 } else { 0.97 };
                    self.part(
                        Rect(x, z + (i as f32 - 1.5) * 0.34, 0.46, 0.28),
                        1.76 - h,
                        h,
                        c,
                        Shape::Bevel,
                    );
                }
            }
            Tailor => {
                self.fitting(Usage::Shelf, base, 0.9, s.wood, Shape::Box);
                self.part(Rect(x, z, 0.48, 1.48), 0.9, 0.04, s.accent, Shape::Box);
                self.part(
                    Rect(x, z + 0.55, 0.46, 0.24),
                    0.94,
                    0.23,
                    LINEN,
                    Shape::Vault,
                );
            }
            Potter => {
                self.fitting(
                    Usage::Shelf,
                    base,
                    0.72,
                    if back { SLATE } else { s.wood },
                    Shape::Box,
                );
                for side in [-1., 1.] {
                    let a = z + side * 0.4;
                    let clay = if back { 0xb95f3b } else { s.accent };
                    let h = if back { 0.18 } else { 0.48 + side * 0.19 };
                    self.part(Rect(x, a, 0.49, 0.49), 0.72, 0.07, STEEL, Shape::Drum);
                    self.part(Rect(x, a, 0.41, 0.41), 0.79, h, clay, Shape::Drum);
                    self.part(Rect(x, a, 0.23, 0.23), 0.79 + h, 0.13, clay, Shape::Column);
                }
            }
            Tea => {
                self.fitting(Usage::Shelf, base, 0.8, s.wood, Shape::Box);
                for y in [0.8, 1.36] {
                    for (dz, c) in [(-0.52, s.accent), (0., SLATE), (0.52, TIMBER)] {
                        self.part(Rect(x, z + dz, 0.39, 0.39), y, 0.37, c, Shape::Drum);
                        self.part(
                            Rect(x, z + dz, 0.41, 0.41),
                            y + 0.37,
                            0.06,
                            LINEN,
                            Shape::Drum,
                        );
                    }
                }
                for dz in [-0.78, 0.78] {
                    self.part(Rect(x, z + dz, 0.49, 0.07), 0.8, 0.5, s.trim, Shape::Box);
                }
                self.part(base, 1.3, 0.06, s.wood, Shape::Box);
            }
            _ => self.shelf(x, z, matches!(trade, Books)),
        }
    }

    pub(super) fn prep(&mut self, trade: Trade, x: f32, z: f32) {
        match trade {
            Trade::Fish | Trade::Produce => {
                self.part(Rect(x, z, 1.98, 0.73), 0.74, 0.07, STEEL, Shape::Bevel);
                for dx in [-0.49, 0.49] {
                    self.part(Rect(x + dx, z, 0.84, 0.59), 0.81, 0.02, SLATE, Shape::Bevel);
                }
            }
            Trade::Bakery => {
                self.part(Rect(x, z, 1.91, 0.69), 0.74, 0.05, LINEN, Shape::Box);
                for dx in [-0.68, 0., 0.68] {
                    self.part(
                        Rect(x + dx, z, 0.48, 0.48),
                        0.79,
                        0.19,
                        0xf1ca87,
                        Shape::Dome,
                    );
                }
            }
            _ => (),
        }
    }

    pub(super) fn workbench(&mut self, purpose: &str, x: f32, z: f32, top: f32) {
        let r = Rect(x, z, 2.08, 0.87);
        self.block(r, top - 0.08, STEEL);
        self.part(
            r,
            top - 0.08,
            0.08,
            if purpose == "Dairy" { LINEN } else { OAK },
            Shape::Box,
        );
        match purpose {
            "Print shop" | "Bindery" | "Copy centre" => {
                // Leave the delivery end open beside the press bed.
                for dx in [-0.88, 0.18] {
                    self.part(Rect(x + dx, z, 0.11, 0.52), top, 0.75, SLATE, Shape::Box);
                }
                self.part(
                    Rect(x - 0.35, z, 1.24, 0.62),
                    top + 0.75,
                    0.15,
                    self.style.accent,
                    Shape::Bevel,
                );
                self.part(
                    Rect(x - 0.35, z, 0.86, 0.61),
                    top + 0.43,
                    0.32,
                    STEEL,
                    Shape::Box,
                );
                self.part(Rect(x + 0.65, z, 0.58, 0.64), top, 0.23, LINEN, Shape::Box);
            }
            "Dairy" => {
                for dx in [-0.5, 0.5] {
                    self.part(Rect(x + dx, z, 0.68, 0.68), top, 0.73, STEEL, Shape::Drum);
                    self.part(
                        Rect(x + dx, z, 0.71, 0.71),
                        top + 0.73,
                        0.12,
                        TILE,
                        Shape::Dome,
                    );
                }
            }
            "Ski workshop" | "Boatwright" | "Sawmill" => {
                for dx in [-0.63, 0.63] {
                    self.part(Rect(x + dx, z, 0.14, 0.75), top, 0.19, SLATE, Shape::Box);
                }
                for dz in [-0.19, 0.19] {
                    self.part(
                        Rect(x, z + dz, 2., 0.23),
                        top + 0.19,
                        0.09,
                        self.style.accent,
                        Shape::Bevel,
                    );
                }
            }
            _ => self.part(
                Rect(x + 0.68, z, 0.45, 0.62),
                top,
                0.43,
                self.style.accent,
                Shape::Bevel,
            ),
        }
        // The largest machine reaches z + 0.375. Use only the rear 55 mm
        // for the tool wall, splash guard, inspection bridge or stepped screens.
        let s = self.style;
        let rear = z + 0.405;
        match self.collection {
            Collection::Joinery => {
                self.part(
                    Rect(x - 0.34, rear, 1.34, 0.055),
                    top,
                    1.16,
                    s.wood,
                    Shape::Box,
                );
                self.part(
                    Rect(x - 0.34, rear, 1.34, 0.055),
                    top + 1.16,
                    0.16,
                    s.trim,
                    Shape::Hip,
                );
            }
            Collection::Streamline => {
                self.part(Rect(x, rear, 2., 0.05), top, 0.57, s.accent, Shape::Glass)
            }
            Collection::Foundry => {
                for dx in [-0.95, 0.95] {
                    self.part(
                        Rect(x + dx, rear, 0.12, 0.055),
                        top,
                        1.21,
                        s.trim,
                        Shape::Box,
                    );
                }
                self.part(
                    Rect(x, rear, 2.06, 0.055),
                    top + 1.21,
                    0.12,
                    s.accent,
                    Shape::Box,
                );
                self.part(
                    Rect(x, z + 0.19, 0.76, 0.39),
                    top + 1.13,
                    0.08,
                    LINEN,
                    Shape::Bevel,
                );
            }
            Collection::Conservatory => {
                for (dx, h) in [(-0.68, 0.47), (0., 0.72), (0.68, 0.98)] {
                    self.part(
                        Rect(x + dx, rear, 0.62, 0.05),
                        top,
                        h,
                        s.accent,
                        Shape::Bevel,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn different_silhouettes_share_one_access_envelope() {
        let mut seen = Vec::new();
        for purpose in [
            "Greengrocer",
            "Fish market",
            "Tailor",
            "Ceramics studio",
            "Tea merchants",
            "Bookshop",
            "Parts store",
        ] {
            let mut pieces = Vec::new();
            let mut wing = Wing {
                emit: |p: Fixture| pieces.push(p),
                origin: (0., 0.),
                sign: -1.,
                w: 6.,
                d: 12.,
                ceiling: 2.87,
                collection: Collection::Joinery,
                style: sites()[0].style(),
            };
            wing.display(Trade::for_shop(purpose), 2., 3., false);
            assert!(pieces.len() <= 24);
            assert_eq!(pieces.iter().filter(|p| p.solid).count(), 1);
            assert_eq!(pieces[0].usage, Some(Usage::Shelf));
            assert_eq!(pieces[0].rect, Rect(-2., 3., 0.52, 1.64));
            let mut geometry = Vec::new();
            for p in pieces {
                let Rect(x, z, w, d) = p.rect;
                assert!(
                    (x + 2.).abs() + w / 2. <= 0.261 && (z - 3.).abs() + d / 2. <= 0.821,
                    "{purpose}"
                );
                assert!(p.base + p.height < 2.1);
                geometry.push((p.rect, p.base, p.height, p.shape));
            }
            assert!(!seen.contains(&geometry), "{purpose}");
            seen.push(geometry);
        }
    }
}
