//! Public rooms on the four cliff benches. Keep the cross-aisle, lift
//! landing and the locked northeast store independent of each public use.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::world) enum Foyer {
    Inn,
    Observatory,
    Signal,
    Rescue,
}

impl House {
    pub(in crate::world) fn foyer(self, f: i32) -> Option<Foyer> {
        if f != 0 || self.modern() {
            return None;
        }
        match self.purpose(0) {
            "Cloudline Inn" => Some(Foyer::Inn),
            "Divide Observatory" => Some(Foyer::Observatory),
            "Cape Signal House" => Some(Foyer::Signal),
            "Gorge Rescue Lodge" => Some(Foyer::Rescue),
            _ => None,
        }
    }
}

impl Foyer {
    pub(in crate::world) fn palette(self) -> (u32, u32, u32) {
        // Walking surface, exposed structure, soffit.
        match self {
            Self::Inn => (0xa5643e, 0x613327, 0xf1ca91),
            Self::Observatory => (0x3c5973, 0x235363, 0x193045),
            Self::Signal => (0x718485, 0x154e52, 0xcee4df),
            Self::Rescue => (0x959998, 0xb63825, 0xe6ded1),
        }
    }
    pub(super) fn furnish(self, mut put: impl FnMut(Rect, f32, u32, Finish)) {
        let (_, frame, _) = self.palette();
        match self {
            Self::Inn => {
                // Hearth room: a masonry chimney against the west end of the
                // cross-aisle, and two dining bays overlooking the ravine.
                put(Rect(-3.15, -1.52, 3.1, 1.18), 0.38, 0x704132, Hearth);
                put(Rect(-3.15, -0.86, 3.1, 0.14), STOREY, 0x9c5736, Plain);
                put(Rect(3.3, -3.2, 3.4, 0.86), 0.95, frame, TeaSet);
                put(Rect(4.7, -4.76, 0.6, 2.26), 1.1, WOOD, Jars);
                put(Rect(-4.6, -5.45, 1.1, 4.), 0.38, WOOD, Banquette);
                put(Rect(-3., -5.35, 1.55, 1.28), 0.72, WOOD, TeaSet);
                for s in [-1., 1.] {
                    put(Rect(3. * s, 2., 0.54, 0.54), STOREY, frame, Plain);
                    put(Rect(3. * s, 5.35, 3.2, 1.1), 0.76, WOOD, TeaSet);
                    put(Rect(3. * s, 6.6, 3.2, 0.72), 0.35, WOOD, Banquette);
                }
            }
            Self::Observatory => {
                // Freestanding instrument islands, not two enclosed galleries.
                put(Rect(-3., -2.25, 2.35, 2.35), 0.32, frame, Orrery);
                put(Rect(3.4, -4.6, 2.2, 2.2), 0.65, frame, Globe);
                put(Rect(3., 2., 2.4, 1.8), 0.58, frame, Globe);
                put(Rect(-3.9, 4.8, 1.35, 5.6), 0.86, IRON, Monitor);
                put(Rect(3., 6.5, 2.8, 1.25), 0.77, IRON, Books);
            }
            Self::Signal => {
                // Open radio gallery on the right, with a sawtooth return
                // of workstations and a west-side bank of signal lanterns.
                for i in 0..3 {
                    let z = -2.05 - i as f32 * 2.3;
                    put(Rect(-3.8, z, 1.35, 1.35), 0.84, IRON, Beacon);
                    put(
                        Rect(2.4 + i as f32 * 0.65, z, 1.85, 0.91),
                        0.82,
                        frame,
                        Monitor,
                    );
                }
                put(Rect(3.2, 2., 3.2, 0.75), 1.28, frame, Books);
                put(Rect(3., 6.5, 3.25, 1.5), 0.9, WOOD, Anemometer);
                for x in [-4.5, -2.] {
                    put(Rect(x, 4.9, 0.57, 5.7), 1.38, IRON, Motor);
                }
            }
            Self::Rescue => {
                // Clear central stretcher lane between the equipment lockers
                // and a long treatment bay. A short privacy return at the head.
                put(Rect(-3., -1.3, 3.4, 0.18), 2.16, 0x529895, Plain);
                put(Rect(-3., -3.4, 1.42, 3.4), 0.61, IRON, Stretcher);
                put(Rect(-4.94, -3.9, 0.54, 4.9), 0.92, LINEN, Jars);
                for i in 0..4 {
                    put(
                        Rect(4., -1.85 - i as f32 * 1.83, 1.08, 1.5),
                        2.14,
                        frame,
                        Locker,
                    );
                }
                put(Rect(3., 2., 3.5, 0.9), 0.94, LINEN, Monitor);
                put(Rect(3., 6.5, 3.2, 1.), 0.4, IRON, Banquette);
                put(Rect(-3., 5.3, 3.5, 1.), 0.4, IRON, Banquette);
            }
        }
    }
}
