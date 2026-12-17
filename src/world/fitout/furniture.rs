//! Raised pieces only. Keep the plinth, usage and contact dimensions in the
//! room builder; these details must fit inside it even on the mirrored wing.
use super::*;
use Collection::*;

impl<F: FnMut(Fixture)> Wing<F> {
    pub(super) fn bed_frame(&mut self, x: f32, z: f32, width: f32) {
        let s = self.style;
        match self.collection {
            Joinery => {
                self.backrest(x, z + 0.92, width, 0.31, 0.92);
                // Half tester: a carved head and a short canopy over the pillows.
                for side in [-1., 1.] {
                    self.part(
                        Rect(x + side * (width * 0.5 - 0.05), z + 0.77, 0.08, 0.08),
                        0.54,
                        1.45,
                        s.trim,
                        Shape::Column,
                    );
                }
                self.part(
                    Rect(x, z + 0.53, width, 0.93),
                    1.99,
                    0.15,
                    s.wood,
                    Shape::Hip,
                );
            }
            Streamline => {
                self.backrest(x, z + 0.92, width, 0.31, 0.78);
                self.part(
                    Rect(x, z - 0.79, width, 0.36),
                    0.63,
                    0.21,
                    LINEN,
                    Shape::Vault,
                );
            }
            Foundry => {
                // Bunk with open ends and an asymmetric guard above the upper deck.
                for side in [-1., 1.] {
                    for end in [-1., 1.] {
                        self.part(
                            Rect(x + side * (width * 0.5 - 0.05), z + end * 0.94, 0.08, 0.09),
                            0.54,
                            1.01,
                            s.trim,
                            Shape::Box,
                        );
                    }
                }
                self.part(Rect(x, z, width, 2.), 1.55, 0.1, s.wood, Shape::Box);
                self.part(Rect(x, z, width, 1.98), 1.65, 0.17, LINEN, Shape::Bevel);
                self.part(
                    Rect(x, z + 0.65, width * 0.8, 0.38),
                    1.82,
                    0.13,
                    s.accent,
                    Shape::Bevel,
                );
                self.part(
                    Rect(x + width * 0.5 - 0.05, z + 0.26, 0.09, 1.43),
                    1.82,
                    0.3,
                    s.accent,
                    Shape::Box,
                );
            }
            Conservatory => self.backrest(x, z + 0.92, width, 0.31, 0.99),
        }
    }

    pub(super) fn workstation(&mut self, x: f32, z: f32) {
        let s = self.style;
        match self.collection {
            Joinery => {
                // Secretary desk: side pigeonholes leave the writing surface free.
                for side in [-1., 1.] {
                    self.part(
                        Rect(x + side * 0.6, z + 0.22, 0.28, 0.34),
                        0.74,
                        0.56,
                        s.wood,
                        Shape::Box,
                    );
                }
                self.part(
                    Rect(x, z + 0.22, 1.5, 0.36),
                    1.3,
                    0.09,
                    s.trim,
                    Shape::Bevel,
                );
                self.part(Rect(x, z + 0.22, 0.71, 0.19), 0.74, 0.44, SLATE, Shape::Box);
            }
            Streamline => {
                self.part(
                    Rect(x, z + 0.12, 0.17, 0.18),
                    0.74,
                    0.18,
                    LINEN,
                    Shape::Drum,
                );
                self.part(
                    Rect(x, z + 0.12, 1.2, 0.13),
                    0.92,
                    0.39,
                    s.accent,
                    Shape::Bevel,
                );
            }
            Foundry => {
                for dx in [-0.35, 0.35] {
                    self.part(
                        Rect(x + dx, z + 0.14, 0.09, 0.12),
                        0.74,
                        0.21,
                        s.trim,
                        Shape::Box,
                    );
                    self.part(
                        Rect(x + dx, z + 0.14, 0.66, 0.09),
                        0.95,
                        0.53,
                        SLATE,
                        Shape::Box,
                    );
                }
            }
            Conservatory => {
                // Low notebook beside a tall mushroom reading lamp.
                self.part(Rect(x, z, 0.51, 0.05), 0.74, 0.32, SLATE, Shape::Bevel);
                self.part(
                    Rect(x + 0.5, z + 0.14, 0.06, 0.06),
                    0.74,
                    0.6,
                    s.trim,
                    Shape::Column,
                );
                self.part(
                    Rect(x + 0.5, z + 0.14, 0.43, 0.43),
                    1.34,
                    0.2,
                    s.accent,
                    Shape::Dome,
                );
            }
        }
    }

    // Right end of the counter only: even the bakery tray ends at x - 0.455.
    pub(super) fn till(&mut self, x: f32, z: f32) {
        let s = self.style;
        match self.collection {
            Joinery => {
                self.part(Rect(x, z, 0.63, 0.52), 0.9, 0.15, s.wood, Shape::Box);
                self.part(Rect(x, z, 0.54, 0.39), 1.05, 0.31, s.trim, Shape::Vault);
            }
            Streamline => {
                self.part(Rect(x, z, 0.19, 0.19), 0.9, 0.41, s.trim, Shape::Drum);
                self.part(Rect(x, z, 0.63, 0.14), 1.31, 0.34, s.accent, Shape::Bevel);
            }
            Foundry => {
                for dx in [-0.35, 0.35] {
                    self.part(Rect(x + dx, z, 0.07, 0.32), 0.9, 0.86, s.trim, Shape::Box);
                }
                self.part(Rect(x, z, 0.81, 0.39), 1.76, 0.13, s.accent, Shape::Box);
                self.part(Rect(x, z, 0.44, 0.37), 0.9, 0.21, SLATE, Shape::Box);
            }
            Conservatory => {
                self.part(Rect(x, z, 0.56, 0.42), 0.9, 0.24, s.wood, Shape::Bevel);
                self.part(
                    Rect(x + 0.35, z, 0.16, 0.16),
                    0.9,
                    0.48,
                    s.trim,
                    Shape::Drum,
                );
                self.part(
                    Rect(x + 0.35, z, 0.23, 0.33),
                    1.38,
                    0.43,
                    s.accent,
                    Shape::Dome,
                );
            }
        }
    }

    // Three descending end-on book bins or pot stands instead of a tall rack.
    pub(super) fn terraces(&mut self, x: f32, z: f32, books: bool) {
        let s = self.style;
        for (dz, height) in [(-0.54, 0.32), (0., 0.78), (0.54, 1.24)] {
            let z = z + dz;
            self.part(Rect(x, z, 0.15, 0.15), 0.18, height, s.trim, Shape::Column);
            self.part(
                Rect(x, z, 0.52, 0.52),
                0.18 + height,
                0.07,
                s.wood,
                Shape::Bevel,
            );
            if books {
                self.part(
                    Rect(x, z, 0.39, 0.43),
                    0.25 + height,
                    0.29,
                    s.accent,
                    Shape::Box,
                );
            } else {
                self.part(
                    Rect(x, z, 0.33, 0.33),
                    0.25 + height,
                    0.23,
                    s.wood,
                    Shape::Drum,
                );
                self.part(
                    Rect(x, z, 0.48, 0.48),
                    0.48 + height,
                    0.31,
                    s.accent,
                    Shape::Dome,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_room_and_idiom_have_four_profiles_without_moving_contacts() {
        let mut style = sites()[0].style();
        style.idiom = Idiom::Heritage;
        for sign in [-1., 1.] {
            for room in [
                "bed", "lounge", "desk", "dining", "shop", "stacks", "display", "press", "kitchen",
            ] {
                let mut contacts = None;
                let mut profiles = Vec::new();
                for collection in [Joinery, Streamline, Foundry, Conservatory] {
                    let mut parts = Vec::new();
                    let mut wing = Wing {
                        emit: |p: Fixture| parts.push(p),
                        origin: (0., 0.),
                        sign,
                        w: 6.,
                        d: 8.,
                        ceiling: 2.87,
                        style, // deliberately identical, including colours
                        collection,
                    };
                    match room {
                        "bed" => wing.bed(2., 3., 1.),
                        "lounge" => wing.living(2., 3.),
                        "desk" => wing.desk(2., 3.),
                        "dining" => wing.dining(2., 3.),
                        "shop" => {
                            wing.counter(2., 3.);
                            Trade::Bakery.dress_counter(&mut wing, 2., 3.);
                        }
                        "stacks" => wing.shelf(2., 3., true),
                        "display" => wing.shelf(2., 3., false),
                        "press" => wing.workbench("Print shop", 2., 3., 1.02),
                        "kitchen" => wing.kitchen(2., 3., 1.),
                        _ => unreachable!(),
                    }
                    assert!(parts.len() <= 24, "{room} {collection:?}");
                    let hits: Vec<_> = parts
                        .iter()
                        .filter(|p| p.solid)
                        .map(|p| (p.rect, p.usage, p.base, p.height))
                        .collect();
                    assert!(!hits.is_empty());
                    if let Some(expected) = &contacts {
                        assert_eq!(&hits, expected, "{room} {collection:?}");
                    }
                    let mut profile = Vec::new();
                    for p in parts {
                        let Rect(x, z, w, d) = p.rect;
                        assert!(
                            w > 0.
                                && d > 0.
                                && p.height > 0.
                                && p.base >= 0.
                                && p.base + p.height <= 2.871
                        );
                        if !p.solid {
                            assert!(p.usage.is_none() && p.base > 0.);
                            // Existing appliance handles and oven glass project up to 45 mm.
                            let slack = if room == "kitchen" { 0.046 } else { 0.001 };
                            assert!(
                                hits.iter()
                                    .any(|(r, ..)| (x - r.0).abs() + w / 2. <= r.2 / 2. + slack
                                        && (z - r.1).abs() + d / 2. <= r.3 / 2. + slack),
                                "{room} {collection:?} {:?}",
                                p.rect
                            );
                            profile.push((p.rect, p.base, p.height, p.shape));
                        }
                    }
                    assert!(!profiles.contains(&profile), "{room} {collection:?}");
                    profiles.push(profile);
                    contacts = Some(hits);
                }
            }
        }
    }
}
