//! Metric sections for numbered parcels only. The floor is the surveyed
//! landing, not a district datum. Sample only bare land when planning a pad:
//! both pedestrian support and the ground mesh come back through surface().
use super::*;

pub(in crate::world) fn get(h: House) -> Option<&'static Pad> {
    Some(region().2.get(&h.seed)?.get_or_init(|| Pad::survey(h)))
}

pub(in crate::world) struct Pad {
    entry: f32,
    garage: Option<(f32, f32)>,
    pub(in crate::world) steps: Option<Flight>,
    walls: OnceLock<Vec<Wall>>,
}

pub(in crate::world) const LANDING: f32 = 1.25;
pub(in crate::world) const HALF: f32 = 0.85;

#[derive(Clone, Copy)]
pub(in crate::world) struct Flight {
    pub(in crate::world) x: f32,
    pub(in crate::world) count: usize,
    pub(in crate::world) run: f32,
    pub(in crate::world) rise: f32,
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Pad {
    fn survey(h: House) -> Self {
        let entry = h.layout().entry;
        // Keep the 3.2 m public approach step-free. Take the steeper of
        // the two garden paths off its level cross-landing. Leave room for
        // a feathered toe inside the surveyed plot, even at a small cottage.
        let end = 4. * h.sz - 0.55;
        let steps = [entry - 3.45, entry + 3.45]
            .into_iter()
            .filter_map(|x| {
                let toe = h.point(x, 0., -h.d() * 0.5 - end);
                let delta = terrain::grade(toe.x, toe.z) - h.c.y;
                // Bound the whole tread rectangle against nearby roads, not
                // only the centreline at its lower end.
                let half_run = (end - LANDING) * 0.5;
                let mid = h.point(x, 0., -h.d() * 0.5 - end + half_run);
                if delta.abs() < 0.12 || road_distance(mid.x, mid.z) < 8. + HALF.hypot(half_run) {
                    return None;
                }
                let count = (delta.abs() / 0.16).ceil() as usize;
                let run = (end - LANDING) / count as f32;
                (run >= 0.30).then_some(Flight {
                    x,
                    count,
                    run,
                    rise: delta / count as f32,
                })
            })
            .max_by(|a, b| {
                (a.rise.abs() * a.count as f32).total_cmp(&(b.rise.abs() * b.count as f32))
            });
        Self {
            entry,
            garage: h.rear_gate(),
            steps,
            walls: OnceLock::new(),
        }
    }

    pub(super) fn surface(&self, h: House, x: f32, z: f32, p: Pos) -> f32 {
        let side = x.abs() - h.w() * 0.5;
        let end = z.abs() - h.d() * 0.5;
        let edge = side.max(end);
        if edge <= 0.45 || (p.y == h.c.y && self.steps.is_none()) {
            return h.c.y;
        }
        // A short cut or fill against the masonry, not a level garden.
        // Keep a wider landing only at the doors and across to the steps.
        let apron = if z < 0. {
            1. - ease(((x - self.entry).abs() - 4.4) / 0.9)
        } else {
            self.garage
                .map_or(0., |(u, w)| 1. - ease(((x - u).abs() - w * 0.5) / 0.65))
        };
        // Localise substantial height changes to the same strip occupied
        // by the retaining face. Gentle ground gets a wider soil batter.
        let retained = ease(((p.y - h.c.y).abs() - 0.12) / 0.12);
        let cut = if p.y > h.c.y { 1.02 } else { 0.45 };
        let inner = 0.45 + retained * (cut - 0.45);
        let outer = 1.15 + retained * (cut + 0.13 - 1.15);
        let start = inner + apron * (LANDING - inner);
        let limit = outer + apron * (4. * h.sz - outer);
        let blend = ease(((edge - start) / (limit - start)).max((side - inner) / (outer - inner)));
        let mut y = if blend == 1. {
            p.y
        } else {
            h.c.y + (p.y - h.c.y) * blend
        };
        if z < 0.
            && end >= LANDING
            && let Some(f) = self.steps
        {
            let along = (end - LANDING) / f.run;
            let n = (along.floor() + 1.).min(f.count as f32);
            let tread = h.c.y + n * f.rise;
            let fade = ease(((x - f.x).abs() - HALF) / 0.65)
                .max(ease((end - LANDING - f.run * f.count as f32) / 0.55));
            if fade < 1. {
                y = tread + (y - tread) * fade;
            }
        }
        if y == p.y {
            return p.y;
        }
        // Even oblique corners must release the shoulder before the road.
        let gap = road_distance(p.x, p.z);
        if gap >= 8. {
            y
        } else {
            p.y + (y - p.y) * ease(gap - 7.)
        }
    }

    // Only materialise wall sections for a visible house. Each bay spans
    // from the inner ledge to undisturbed soil, for both cut and fill.
    pub(in crate::world) fn walls(&self, h: House) -> &[Wall] {
        self.walls.get_or_init(|| {
            let mut walls = Vec::new();
            for sign in [-1., 1.] {
                for flank in [false, true] {
                    let (length, depth) = if flank {
                        (h.d(), h.w())
                    } else {
                        (h.w(), h.d())
                    };
                    let bays = (length / 2.4).ceil() as usize;
                    let width = length / bays as f32;
                    for i in 0..bays {
                        let u = (i as f32 + 0.5) * width - length * 0.5;
                        let at_door = if sign < 0. {
                            (u - self.entry).abs() < 5.3 + width * 0.5
                        } else {
                            self.garage
                                .is_some_and(|(x, w)| (u - x).abs() < (w + width) * 0.5 + 0.65)
                        };
                        if !flank && at_door {
                            continue;
                        }
                        let outside = sign * (depth * 0.5 + 1.18);
                        let point = if flank {
                            h.point(outside, 0., u)
                        } else {
                            h.point(u, 0., outside)
                        };
                        let soil = terrain::grade(point.x, point.z);
                        if (soil - h.c.y).abs() >= 0.24 {
                            // Face the high edge of the bank; never cap the
                            // whole slope with a solid ledge above the walk.
                            let offset = if soil > h.c.y { 1.12 } else { 0.48 };
                            let v = sign * (depth * 0.5 + offset);
                            let (x, z, w, d) = if flank {
                                (v, u, 0.20, width)
                            } else {
                                (u, v, width, 0.20)
                            };
                            walls.push(Wall { x, z, w, d, soil });
                        }
                    }
                }
            }
            walls
        })
    }
}

pub(in crate::world) struct Wall {
    pub(in crate::world) x: f32,
    pub(in crate::world) z: f32,
    pub(in crate::world) w: f32,
    pub(in crate::world) d: f32,
    pub(in crate::world) soil: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numbered_lots_receive_new_pads() {
        let r = region();
        assert_eq!(r.2.len(), r.1.len());
        for seed in TITLES {
            assert!(!r.2.contains_key(seed));
        }
        for &h in r.0.iter().flat_map(|s| &s.lots) {
            if !r.1.contains_key(&h.seed) {
                continue;
            }
            let entry = h.layout().entry;
            let door = h.point(entry, h.c.y, -h.d() * 0.5);
            assert_eq!(address_at(door), r.1.get(&h.seed).copied());
            assert_eq!(height(door.x, door.z), h.c.y);
            // Already back to the survey inside the old 4*sx garden.
            let q = h.point(h.w() * 0.5 + 1.4, 0., 0.);
            assert_eq!(height(q.x, q.z), terrain::grade(q.x, q.z));
        }
    }

    #[test]
    fn hillside_steps_follow_the_survey_in_both_directions() {
        let mut flights = 0;
        for &h in region().0.iter().flat_map(|s| &s.lots) {
            let Some(pad) = get(h) else { continue };
            let Some(f) = pad.steps else { continue };
            assert!(f.rise.abs() <= 0.161 && f.run >= 0.30);
            assert!((f.x - pad.entry).abs() - HALF > 1.6);
            let at = |d| h.point(f.x, h.c.y, -h.d() * 0.5 - d);
            let head = at(LANDING - 0.25);
            let toe = at(LANDING + f.count as f32 * f.run);
            let y = terrain::grade(toe.x, toe.z);
            assert!((y - h.c.y - f.rise * f.count as f32).abs() < 0.002);
            for i in 0..f.count {
                let p = at(LANDING + (i as f32 + 0.5) * f.run);
                assert!((height(p.x, p.z) - h.c.y - (i + 1) as f32 * f.rise).abs() < 0.002);
            }
            let q = walk(head, toe.x - head.x, toe.z - head.z, 0);
            assert!(q.dist(toe) < 0.02 && (q.y - y).abs() < 0.02, "{h:?} {q:?}");
            let back = walk(q, head.x - q.x, head.z - q.z, 0);
            assert!(back.dist(head) < 0.02 && (back.y - h.c.y).abs() < 0.02);
            flights += 1;
            if flights == 32 {
                break;
            }
        }
        assert!(flights > 0);
    }
}
