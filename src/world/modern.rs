//! Occupied building geometry. All dimensions here are metres in the parcel frame.
use super::*;

const SLAB: f32 = 0.18;
const WALL: f32 = 0.22;
const STEEL: u32 = 0x536674;

fn distance(Rect(x, z, w, d): Rect, (u, v): (f32, f32)) -> f32 {
    ((u - x).abs() - w * 0.5)
        .max(0.)
        .hypot(((v - z).abs() - d * 0.5).max(0.))
}

// Split only the strips intersected by the next opening. No grid allocation,
// and the same cut works when two cores overlap in just one axis.
fn cut(plate: Rect, holes: &[Option<Rect>], emit: &mut impl FnMut(Rect)) {
    let Some((hole, rest)) = holes.split_first() else {
        return emit(plate);
    };
    let Some(&Rect(x, z, w, d)) = hole.as_ref() else {
        return cut(plate, rest, emit);
    };
    let Rect(cx, cz, width, depth) = plate;
    let (l, r) = (cx - width / 2., cx + width / 2.);
    let (a, b) = (cz - depth / 2., cz + depth / 2.);
    let (left, right) = (l.max(x - w / 2.), r.min(x + w / 2.));
    let (front, back) = (a.max(z - d / 2.), b.min(z + d / 2.));
    if left >= right || front >= back {
        return cut(plate, rest, emit);
    }
    for (x0, x1, z0, z1) in [
        (l, left, a, b),
        (right, r, a, b),
        (left, right, a, front),
        (left, right, back, b),
    ] {
        if x1 > x0 && z1 > z0 {
            cut(
                Rect((x0 + x1) / 2., (z0 + z1) / 2., x1 - x0, z1 - z0),
                rest,
                emit,
            );
        }
    }
}

struct Building<'a> {
    h: House,
    plan: Layout,
    eye: (f32, f32),
    out: &'a mut Vec<Block>,
}

impl Building<'_> {
    fn add(&mut self, Rect(x, z, w, d): Rect, y: f32, height: f32, color: u32) -> &mut Block {
        let mut block = Block::new(self.h.point(x, y + height / 2., z), w, height, d, color);
        block.yaw = self.h.yaw;
        self.out.push(block);
        self.out.last_mut().unwrap()
    }

    fn slab(&mut self, f: i32) {
        // The ceiling of the lower plate continues out under a setback terrace.
        let roof = f == self.h.floors;
        let plate = self.h.plate((f - 1).max(0));
        let y = self.h.y(f);
        let color = if roof {
            0x899698
        } else {
            match self.plan.family {
                Family::Home | Family::Flats => 0xb58c69,
                Family::Hotel => 0x976f62,
                Family::Industrial => 0x929a98,
                Family::Clinic => 0xbacac7,
                _ => 0xc1b39c,
            }
        };
        // Ground continues across the courtyard and under the first stair,
        // but the moving car supplies its own floor even at the lowest stop.
        let holes = [
            if f == 0 { None } else { self.plan.stair },
            if roof { None } else { self.plan.lift },
            if f == 0 { None } else { self.plan.court },
        ];
        // Keep the ground finish above the coplanar terrain mesh. Only the
        // rendered top moves; slab underside and walking datum stay fixed.
        let finish = if f == 0 { 0.015 } else { 0. };
        cut(plate, &holes, &mut |r| {
            self.add(r, y - SLAB, SLAB + finish, color);
        });
    }

    // Group repeated plates: a pier is one continuous member, not one per
    // window per storey. Horizontal bands leave genuine gaps, never opaque glass.
    fn perimeter(&mut self, first: i32, end: i32) {
        let Rect(x, z, w, d) = self.h.plate(first);
        let domestic = matches!(
            self.plan.family,
            Family::Home | Family::Flats | Family::Hotel
        );
        let (spacing, pier, paint): (f32, f32, u32) = match self.plan.family {
            Family::Industrial => (6., 0.76, 0x8c9999),
            Family::Hall => (4.8, 0.55, 0xcfbfa4),
            _ if domestic => (3.3, 0.85, 0xd1bba1),
            _ => (4., 0.26, 0x93a6ab),
        };
        let bottom = self.h.y(first);
        let top = self.h.y(end) - SLAB;
        for (side, sign) in [(false, -1.), (false, 1.), (true, -1.), (true, 1.)] {
            let span = if side { d - WALL * 2. } else { w };
            let strip = |u: f32, len: f32, thickness: f32| {
                if side {
                    Rect(x + sign * (w - WALL) / 2., z + u, thickness, len)
                } else {
                    Rect(x + u, z + sign * (d - WALL) / 2., len, thickness)
                }
            };
            let entry = first == 0 && !side && sign < 0.;
            let door = self.plan.entry - x;
            let mut bay = |a: f32, b: f32| {
                let count = ((b - a) / spacing).round().max(1.) as i32;
                let width = pier.min((b - a) * 0.45);
                for i in 0..=count {
                    let u = a + width / 2. + (b - a - width) * i as f32 / count as f32;
                    self.add(strip(u, width, WALL + 0.02), bottom, top - bottom, paint);
                }
                for f in first..end {
                    let y = self.h.y(f);
                    let sill = if domestic {
                        0.83
                    } else if f == 0 {
                        0.32
                    } else {
                        0.68
                    };
                    let head = if domestic { 0.42 } else { 0.3 };
                    let wall = strip((a + b) / 2., b - a, WALL);
                    self.add(wall, y, sill, paint);
                    self.add(wall, self.h.y(f + 1) - SLAB - head, head, paint);
                }
            };
            if entry {
                bay(-span / 2., door - 1.2);
                bay(door + 1.2, span / 2.);
                let lintel = bottom + if domestic { 2.3 } else { 2.55 };
                self.add(strip(door, 2.4, WALL), lintel, top - lintel, paint);
            } else {
                bay(-span / 2., span / 2.);
            }
        }
    }

    // The back and sides of an enclosure run past the slab edges. Its
    // front has two jambs and a header, with no floor-level threshold.
    fn enclosure(&mut self, Rect(x, z, w, d): Rect, opening: f32, color: u32) {
        let y = self.h.y(0);
        let height = self.h.y(self.h.floors) - y - SLAB;
        let jamb = (w - opening) / 2.;
        for s in [-1., 1.] {
            self.add(Rect(x + s * w / 2., z, 0.16, d), y, height, color);
            self.add(
                Rect(x + s * (w - jamb) / 2., z - d / 2., jamb, 0.16),
                y,
                height,
                color,
            );
        }
        self.add(Rect(x, z + d / 2., w, 0.16), y, height, color);
    }

    fn cores(&mut self, tick: u64, level: i32) {
        let h = self.h;
        let y = h.y(0);
        let top = h.y(h.floors);
        if let Some(r @ Rect(x, z, _, d)) = self.plan.court {
            self.enclosure(r, 2.4, 0xbab19b);
            self.add(
                Rect(x, z - d / 2., 2.4, 0.16),
                y + 2.55,
                top - SLAB - y - 2.55,
                0xbab19b,
            );
        }
        if let Some(r @ Rect(x, z, _, d)) = self.plan.lift {
            let (car, docked) = h.cabin(tick);
            self.enclosure(r, 2., STEEL);
            self.add(r, car - 0.14, 0.14, 0xc6a46e);
            self.add(r, car + 2.42, 0.1, 0xfbe7b1);
            for f in 0..h.floors {
                let y = h.y(f);
                let front = Rect(x, z - d / 2., 2., 0.16);
                self.add(front, y + 2.3, h.rise(f) - 2.3, STEEL);
                if !docked || (car - y).abs() > 0.1 {
                    self.add(front, y, 2.3, 0x8a9ba8);
                }
            }
        }
        if let Some(r @ Rect(x, z, w, d)) = self.plan.stair {
            for s in [-1., 1.] {
                self.add(Rect(x + s * w / 2., z, 0.14, d), y, top - y + 1., 0xaca698);
            }
            self.add(Rect(x, z - d / 2., w, 0.14), top, 1., STEEL);
            for f in 0..h.floors {
                let rise = h.rise(f);
                let y = h.y(f);
                if (level - f).abs() > 1 || distance(r, self.eye) > 55. {
                    self.add(
                        Rect(x, z, w, d.hypot(rise)),
                        y + rise / 2. - 0.2,
                        0.2,
                        0x999b97,
                    )
                    .pitch = rise.atan2(d);
                    continue;
                }
                let n = (rise / 0.18).ceil() as i32;
                let run = d / n as f32;
                for i in 0..n {
                    let tread = Rect(x, z - d / 2. + run * (i as f32 + 0.5), w, run);
                    let height = y + rise * (i + 1) as f32 / n as f32;
                    self.add(
                        tread,
                        height - 0.21,
                        0.21,
                        if i % 2 == 0 { 0xb6b6a9 } else { 0x9b9d96 },
                    );
                }
            }
        }
    }

    fn rooms(&mut self, g: &Game, f: i32) {
        let h = self.h;
        let plate @ Rect(x, z, w, d) = h.plate(f);
        let range = distance(plate, self.eye);
        if range > 48. {
            return;
        }
        let y = h.y(f);
        fitout::visit(h, f, |item| {
            // Preserve partitions and long internal vistas; only drop small
            // furnishings deep behind a distant exterior window.
            if range > 8. && item.height < 1.6 && distance(item.rect, self.eye) > 36. {
                return;
            }
            self.add(item.rect, y + item.base, item.height, item.color)
                .shape = item.shape;
        });
        let nx = (w / 6.).ceil() as i32;
        let nz = (d / 12.).ceil() as i32;
        for side in [-1, 1] {
            let on = g.changes.get(&h.light(f, side)) == Some(&1);
            for i in 0..nx {
                for j in 0..nz {
                    let u = x + w * ((i as f32 + 0.5) / nx as f32 - 0.5);
                    let v = z + side as f32 * d * 0.5 * (j as f32 + 0.5) / nz as f32;
                    if [self.plan.stair, self.plan.lift, self.plan.court]
                        .into_iter()
                        .flatten()
                        .any(|Rect(a, b, w, d)| {
                            (a - u).abs() < w / 2. + 0.65 && (b - v).abs() < d / 2. + 0.18
                        })
                    {
                        continue;
                    }
                    self.add(
                        Rect(u, v, 1.25, 0.32),
                        h.y(f + 1) - SLAB - 0.09,
                        0.09,
                        if on { 0xffe791 } else { 0x696f70 },
                    );
                }
            }
        }
    }
}

pub(super) fn emit(g: &Game, h: House, eye: Pos, out: &mut Vec<Block>) {
    let local = h.metric(eye);
    if !h.modern() || distance(h.plate(0), local) > 110. {
        return;
    }
    let level = h.floor(eye.y);
    let mut building = Building {
        h,
        plan: h.layout(),
        eye: local,
        out,
    };
    // Away from openings a slab occludes furnishings on both adjacent
    // floors. Keep the neighbouring landings visible from stair approaches.
    let (x, z) = local;
    let sheltered = h.plate(level).encloses(x, z, 3.) && eye.y < h.y(h.floors);
    let near_stair = building.plan.stair.is_some_and(|r| distance(r, local) < 7.);
    let adjacent = !sheltered || near_stair;
    let mut first = 0;
    for f in 0..h.floors {
        building.slab(f);
        if f == 0 || f + 1 == h.floors || h.plate(f) != h.plate(f + 1) {
            building.perimeter(first, f + 1);
            first = f + 1;
        }
        if (level == f || (adjacent && (level - f).abs() == 1))
            && eye.y >= h.y(f) - 8.
            && eye.y <= h.y(f + 1) + 8.
        {
            building.rooms(g, f);
        }
    }
    building.slab(h.floors);
    building.cores(g.tick, level);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tower_lift_opens_only_at_the_car_and_roof_caps_the_shaft() {
        let h = *sites()
            .iter()
            .find(|h| h.landmark() == Some(Landmark::Crown))
            .unwrap();
        let Rect(x, z, _, d) = h.layout().lift.unwrap();
        let mut blocks = Vec::new();
        let mut building = Building {
            h,
            plan: h.layout(),
            eye: (x, z),
            out: &mut blocks,
        };
        building.cores(0, 0);
        building.slab(1);
        building.slab(h.floors);
        let occupied = |u: f32, y: f32, v: f32| {
            blocks.iter().any(|b| {
                let (a, c) = h.metric(b.pos);
                (a - u).abs() < b.size.x / 2.
                    && (c - v).abs() < b.size.z / 2.
                    && (b.pos.y - y).abs() < b.size.y / 2.
            })
        };
        let front = z - d / 2.;
        for s in [-1., 1.] {
            assert!(!occupied(x + s * 0.99, h.y(0) + 1.6, front));
            assert!(occupied(x + s * 1.01, h.y(0) + 1.6, front));
        }
        assert!(occupied(x, h.y(1) + 1.6, front));
        assert!(!occupied(x, h.y(1) - 0.05, z));
        assert!(occupied(x, h.y(h.floors) - 0.05, z));
    }

    #[test]
    fn court_has_clear_ground_passages_and_open_sky() {
        let h = *sites()
            .iter()
            .find(|h| h.landmark() == Some(Landmark::Court))
            .unwrap();
        let layout = h.layout();
        let Rect(x, z, _, d) = layout.court.unwrap();
        let mut blocks = Vec::new();
        emit(&Game::default(), h, h.c, &mut blocks);
        let occupied = |u: f32, y: f32, v: f32| {
            blocks.iter().any(|b| {
                let (a, c) = h.metric(b.pos);
                (a - u).abs() < b.size.x / 2.
                    && (c - v).abs() < b.size.z / 2.
                    && (b.pos.y - y).abs() < b.size.y / 2.
            })
        };
        for (u, v) in [(layout.entry, -h.d() / 2. + 0.1), (x, z - d / 2.)] {
            for s in [-1., 1.] {
                assert!(!occupied(u + s * 1.19, h.y(0) + 1.6, v));
                assert!(occupied(u + s * 1.21, h.y(0) + 1.6, v));
            }
        }
        assert!(occupied(x, h.y(0) - 0.05, z));
        for f in 1..=h.floors {
            assert!(!occupied(x, h.y(f) - 0.05, z));
        }
        assert!(occupied(x, h.y(1) + 1.6, z - d / 2.));
    }
}
