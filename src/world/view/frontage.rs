//! Middle-distance elevations shared by the street and skyline passes.
//! Keep the far (>185 m) roof-only profiles in their own, cheaper cache.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Exposure {
    Ordinary {
        proxy: bool,
        front: bool,
        rear: bool,
        flanks: [bool; 2],
    },
    Downtown {
        front: bool,
        end_posts_only: bool,
        shop_detail: bool,
    },
}

// Mirror the predicates in frontages::{emit, downtown::street_wall}. Below
// these bands the elevation can depend on individual floors near eye height.
fn exposure(h: House, eye: Pos, range: f32) -> Option<Exposure> {
    if range > 185. {
        return None;
    }
    if h.downtown() {
        if range < infill::SHELL {
            return None;
        }
        let front = h.metric(eye).1 < h.d() * 0.5 + 1.;
        Some(Exposure::Downtown {
            front,
            end_posts_only: front && range >= 92.,
            shop_detail: front && !(range >= 85. || eye.y > h.y(0) + 18.),
        })
    } else {
        // elevation stops after the stack, flank after the coping, and
        // threshold and roofscape only distinguish the solid proxy.
        if range < 65. {
            return None;
        }
        let (x, z) = h.metric(eye);
        Some(Exposure::Ordinary {
            proxy: range >= 110.,
            front: z < h.d() * 0.5 + 2.,
            rear: z > -h.d() * 0.5 - 2.,
            flanks: [-1., 1.].map(|s| s * x > -h.w() * 0.5 - 2.),
        })
    }
}

type Elevations = Cache<(Parcel, Exposure), Box<[Block]>>;
thread_local! {
    static ELEVATIONS: RefCell<Elevations> = RefCell::new(Cache::new(1024, 32768));
    #[cfg(test)]
    static BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn append(h: House, eye: Pos, range: f32, out: &mut Vec<Block>) {
    let Some(view) = exposure(h, eye, range) else {
        return frontages::emit(h, eye, out);
    };
    ELEVATIONS.with_borrow_mut(|cache| {
        cache.append((h.into(), view), out, |parts| {
            #[cfg(test)]
            BUILDS.set(BUILDS.get() + 1);
            frontages::emit(h, eye, parts);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::assert_same_blocks;

    fn lot(seed: u32) -> House {
        House {
            c: Pos::new(0., 12., 0.),
            sx: 1.25,
            sz: 1.,
            yaw: 0.,
            floors: 6,
            seed,
        }
    }

    #[test]
    fn movement_reuses_immutable_parts_but_not_other_parcels() {
        let h = lot(237);
        let shifted = House {
            c: Pos::new(80., 12., 0.),
            ..h
        };
        let before = BUILDS.get();
        for (lot, x) in [(h, 0.), (h, 1.), (shifted, 1.), (h, 2.)] {
            let eye = lot.point(x, 14., -90. + x);
            let mut expected = Vec::new();
            frontages::emit(lot, eye, &mut expected);
            let mut actual = Vec::new();
            append(lot, eye, lot.distance_to_edge(eye), &mut actual);
            assert_same_blocks(&actual, &expected);
            // Landscape/camera edits to the frame must not reach the cache.
            actual[0].pos.x = f32::NAN;
        }
        assert_eq!(BUILDS.get() - before, 2);
    }

    #[test]
    fn eviction_rebuilds_in_order_under_both_limits() {
        let h = lot(237);
        let eye = h.point(0., 14., -90.);
        let mut parts = Vec::new();
        frontages::emit(h, eye, &mut parts);
        assert!(!parts.is_empty());
        for (limit, budget) in [(1, 32768), (1024, parts.len())] {
            let previous = ELEVATIONS.replace(Cache::new(limit, budget));
            let before = BUILDS.get();
            let mut actual = Vec::new();
            let mut expected = Vec::new();
            for p in [eye, eye, h.point(0., 14., 90.), eye] {
                frontages::emit(h, p, &mut expected);
                append(h, p, h.distance_to_edge(p), &mut actual);
            }
            ELEVATIONS.replace(previous);
            assert_same_blocks(&actual, &expected);
            assert_eq!(BUILDS.get() - before, 3);
        }
    }

    #[test]
    fn ordered_frontages_match_across_face_floor_and_lod_handoffs() {
        let mut actual = Vec::new();
        let mut expected = Vec::new();
        for seed in [123, 0xd70a_0123] {
            for yaw in [0., 0.37] {
                let h = House { yaw, ..lot(seed) };
                assert_eq!(h.downtown(), seed != 123);
                for r in [
                    37.99, 38., 64.99, 65., 84.99, 85., 91.99, 92., 109.99, 110., 185., 185.01, 65.,
                ] {
                    let u = h.w() * 0.5 + r;
                    let v = h.d() * 0.5 + r;
                    for (x, z) in [
                        (0., -v),
                        (0., v),
                        (-17., -v),
                        (-16.99, -v),
                        (16.99, -v),
                        (17., -v),
                        (-u, -11.),
                        (-u, -10.99),
                        (u, 9.99),
                        (u, 10.),
                        (u, 10.99),
                        (u, 11.),
                    ] {
                        for y in [30., 30.01] {
                            let eye = h.point(x, y, z);
                            frontages::emit(h, eye, &mut expected);
                            append(h, eye, h.distance_to_edge(eye), &mut actual);
                        }
                    }
                }
            }
        }
        assert_same_blocks(&actual, &expected);
    }
}
