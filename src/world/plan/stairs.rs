//! Longitudinal sections of the modern stair well. All forms keep the full
//! clear width and the same two +Z route endpoints, including the roof exit.
use super::*;

#[derive(Clone, Copy)]
pub(in crate::world) struct Stair {
    well: Rect,
    flights: i32,
    rest: f32,
}

impl Stair {
    // Size once for the tallest rise, so rests stack above one another. Don't
    // buy a landing by making an already cramped stair steeper than 1:1.5.
    pub(in crate::world) fn new(h: House, family: Family, well: Rect) -> Self {
        let (wanted, rest) = match family {
            Family::Home | Family::Shop => (1, 0.),
            Family::Flats | Family::Industrial => (2, 1.2),
            Family::Hotel | Family::Clinic => (2, 1.8),
            Family::Office | Family::Hall | Family::Campus => (3, 1.5),
        };
        // The commissioned walks and the historic tour have authored sections.
        let mut flights = if h.modern() && h.landmark().is_none() {
            wanted
        } else {
            1
        };
        let min_run = 1.5 * h.rise(0);
        while flights > 1 && well.3 - (flights - 1) as f32 * rest < min_run {
            flights -= 1;
        }
        Self {
            well,
            flights,
            rest,
        }
    }

    // (footprint, absolute base Y, rise). Zero rise denotes a level landing,
    // never a degenerate call to the tread/rail generator.
    pub(in crate::world) fn sections(
        self,
        y: f32,
        rise: f32,
    ) -> impl Iterator<Item = (Rect, f32, f32)> {
        let Rect(x, z, w, d) = self.well;
        let run = (d - (self.flights - 1) as f32 * self.rest) / self.flights as f32;
        let climb = rise / self.flights as f32;
        (0..2 * self.flights - 1).map(move |i| {
            let flight = (i / 2) as f32;
            let front = z - d / 2. + flight * (run + self.rest);
            let base = y + flight * climb;
            if i % 2 == 0 {
                (Rect(x, front + run / 2., w, run), base, climb)
            } else {
                (
                    Rect(x, front + run + self.rest / 2., w, self.rest),
                    base + climb,
                    0.,
                )
            }
        })
    }

    // The caller owns the existing wall clearance and adjacent-floor search.
    pub(in crate::world) fn height(self, y: f32, rise: f32, z: f32) -> f32 {
        for (Rect(_, cz, _, d), base, climb) in self.sections(y, rise) {
            let v = z - cz + d / 2.;
            if v <= d {
                return base + climb * v.max(0.) / d;
            }
        }
        y + rise
    }
}

// Continue the two handrails between the newels at each end of the rest.
pub(in crate::world) fn landing(
    r: Rect,
    y: f32,
    style: Style,
    close: bool,
    mut add: impl FnMut(Rect, f32, f32, u32),
) {
    add(r, y - 0.18, 0.18, style.floor);
    if close {
        let Rect(x, z, w, d) = r;
        for side in [-1., 1.] {
            add(
                Rect(x + side * (w / 2. - 0.19), z, 0.08, d),
                y + 0.93,
                0.08,
                style.accent,
            );
        }
    }
}

// Only for checkpoint recovery, never for live support. Recognise the former
// continuous slope within relocate's tolerance; preserve X/Z and flight index.
// The caller must still validate the candidate against current collision.
pub(in crate::world) fn remap(h: House, p: Pos) -> Option<Pos> {
    if !h.modern() || h.landmark().is_some() {
        return None;
    }
    let l = h.layout();
    let r @ Rect(cx, cz, w, d) = l.stair?;
    let (x, z) = h.metric(p);
    let v = z - cz + d / 2.;
    if (x - cx).abs() > w / 2. - (R + 0.10) || !(0.0..d).contains(&v) {
        return None;
    }
    let stair = Stair::new(h, l.family, r);
    let f = h.floor(p.y);
    for k in (f - 1).max(0)..=f {
        let (y, rise) = (h.y(k), h.rise(k));
        if (p.y - (y + rise * v / d)).abs() < 0.001 {
            return Some(Pos {
                y: stair.height(y, rise, z),
                ..p
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_tile_the_well_and_landings_support_both_directions() {
        let h = House {
            sx: 1.,
            sz: 1.4,
            yaw: 0.4,
            c: Pos::new(104., 10., 27.),
            floors: 8,
            seed: 2,
        };
        let r @ Rect(x, z, w, d) = h.layout().stair.unwrap();
        for (family, flights) in [(Family::Shop, 1), (Family::Flats, 2), (Family::Office, 3)] {
            let stair = Stair::new(h, family, r);
            assert_eq!(stair.flights, flights);
            for f in [0, h.floors - 1] {
                let (y, rise) = (h.y(f), h.rise(f));
                let at = |v| stair.height(y, rise, v);
                let mut edge = z - d / 2.;
                for (part @ Rect(px, cz, width, depth), base, climb) in stair.sections(y, rise) {
                    assert_eq!((px, width), (x, w));
                    assert!((edge - (cz - depth / 2.)).abs() < 0.001);
                    assert!((at(edge) - base).abs() < 0.001);
                    edge += depth;
                    assert!((at(edge) - (base + climb)).abs() < 0.001);
                    if climb == 0. {
                        let mut slabs = 0;
                        landing(part, base, h.style(), true, |rect, bottom, height, _| {
                            if rect == part {
                                slabs += 1;
                                for t in [-0.49, 0., 0.49] {
                                    assert!((at(cz + t * depth) - (bottom + height)).abs() < 0.001);
                                }
                            } else {
                                assert!(!rect.hits(x, cz));
                            }
                        });
                        assert_eq!(slabs, 1);
                    }
                }
                assert!((edge - (z + d / 2.)).abs() < 0.001);
                assert!((at(z) - (y + rise / 2.)).abs() < 0.001);
                for dir in [-1., 1.] {
                    let mut v = z - dir * d / 2.;
                    while (v - z) * dir < d / 2. {
                        let next = v + dir * 0.18;
                        assert!((-0.001..0.3).contains(&((at(next) - at(v)) * dir)));
                        v = next;
                    }
                }
            }
        }
        assert_eq!(Stair::new(h, Family::Office, Rect(x, z, w, 4.)).flights, 1);
    }

    #[test]
    fn old_slope_checkpoints_keep_their_flight_and_clearance() {
        let h = (-62..62)
            .flat_map(|i| (-50..50).flat_map(move |j| settlement::lots(i, j).iter().copied()))
            .find(|h| {
                if !h.modern() || h.floors < 3 {
                    return false;
                }
                let l = h.layout();
                Stair::new(*h, l.family, l.stair.unwrap()).flights > 1
            })
            .unwrap();
        let l = h.layout();
        let r @ Rect(x, z, w, d) = l.stair.unwrap();
        let stair = Stair::new(h, l.family, r);
        for f in [0, h.floors - 1] {
            for t in [0.25, 0.75] {
                let old = h.point(x, h.y(f) + h.rise(f) * t, z + (t - 0.5) * d);
                let q = remap(h, old).unwrap();
                assert_eq!((q.x, q.z), (old.x, old.z));
                assert!((q.y - old.y).abs() > 0.01);
                assert_eq!(q.y, stair.height(h.y(f), h.rise(f), h.metric(q).1));
                assert_eq!(support(h, q, 0), Some(q.y));
                assert_eq!(relocate(old, 0), q);
                assert_eq!(relocate(q, 0), q);
                assert!(
                    remap(
                        h,
                        Pos {
                            y: old.y + 0.1,
                            ..old
                        }
                    )
                    .is_none()
                );
                let wall = h.point(x + w / 2. - R, old.y, h.metric(old).1);
                assert!(remap(h, wall).is_none());
                assert_eq!(support(h, wall, 0), None);
            }
        }
    }
}
