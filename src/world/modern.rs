//! Occupied building geometry. All dimensions here are metres in the parcel frame.
use super::*;
use crate::model::Shape;
use Idiom::*;

const SLAB: f32 = 0.18;
const WALL: f32 = 0.22;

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

    fn slab(&mut self, f: i32, lined: bool) {
        // The ceiling of the lower plate continues out under a setback terrace.
        let roof = f == self.h.floors;
        let plate = self.h.plate((f - 1).max(0));
        let y = self.h.y(f);
        let style = self.h.style();
        let color = if !roof {
            style.floor
        } else if self.h.landmark().is_some() {
            0x899698
        } else {
            // The exposed part of the pavilion is a finished terrace, not
            // the grey underside of a mechanical penthouse.
            match style.idiom {
                Marble | Terracotta | Lantern | Heritage => style.floor,
                Garden | Alpine => style.wood,
                Glass | Steel | Academic => 0x899698,
            }
        };
        // Ground continues across the courtyard and under the first stair,
        // but the moving car supplies its own floor even at the lowest stop.
        let holes = [
            if f == 0 { None } else { self.plan.stair },
            if roof { None } else { self.plan.lift },
            if roof { None } else { self.plan.second },
            if f == 0 { None } else { self.plan.court },
            self.h.overlook(f),
        ];
        // Keep the ground finish above the coplanar terrain mesh. Only the
        // rendered top moves; slab underside and walking datum stay fixed.
        if let Some(Rect(x, z, w, d)) = self.h.overlook(f) {
            for sign in [-1., 1.] {
                for rail in [
                    Rect(x + sign * w / 2., z, 0.16, d),
                    Rect(x, z + sign * d / 2., w, 0.16),
                ] {
                    self.add(rail, y, 0.9, style.wood);
                    self.add(rail, y + 0.9, 0.15, 0xd99b47);
                }
            }
        }
        let finish = if f == 0 { 0.015 } else { 0. };
        // Only the occupied room needs a separate soffit material. Both
        // layers use the exact same cut so no lining crosses a shaft.
        cut(plate, &holes, &mut |r| {
            if lined {
                self.add(r, y - SLAB, SLAB - 0.04, style.ceiling);
                self.add(r, y - 0.04, 0.04, color);
            } else {
                self.add(r, y - SLAB, SLAB + finish, color);
            }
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
        let paint = self.h.style().wall;
        let (spacing, pier): (f32, f32) = match self.plan.family {
            Family::Industrial => (6., 0.76),
            Family::Hall => (4.8, 0.55),
            _ if domestic => (3.3, 0.85),
            _ => (4., 0.26),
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
            let opening = if first != 0 || side {
                None
            } else if sign < 0. {
                Some((self.plan.entry, 2.4))
            } else {
                self.h.rear_gate()
            };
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
            if let Some((center, width)) = opening {
                let lintel = bottom + if domestic { 2.3 } else { 2.55 };
                let door = center - x;
                bay(-span / 2., door - width / 2.);
                bay(door + width / 2., span / 2.);
                if sign < 0.
                    && let Some(site) = self.h.landmark()
                {
                    // A fanlight above the public door carries the view up to
                    // the porch. Its side lights share the structural sill;
                    // the actual opening and contact stay 2.4 m wide.
                    let (spring, trim) = match site {
                        Landmark::Crown => (3.65, 0x387b78),
                        Landmark::Works => (3.15, 0xd88938),
                        Landmark::Guild => (2.75, 0x905339),
                        Landmark::Court => (2.65, 0xa43421),
                        Landmark::Glass => (3.6, 0x317163),
                        Landmark::Hotel => (3., 0x774933),
                    };
                    self.add(strip(door, width, 0.3), bottom + spring, 0.14, trim);
                    // A continuous plate may span several storeys. Only
                    // open the public floor, not the rooms above the porch.
                    let head = self.h.y(1) - SLAB - 0.34;
                    self.add(strip(door, width, WALL), head, top - head, paint);
                    for s in [-1., 1.] {
                        self.add(
                            strip(door + s * 0.57, 0.07, 0.18),
                            bottom + spring + 0.14,
                            head - bottom - spring - 0.14,
                            trim,
                        );
                    }
                } else {
                    self.add(strip(door, width, WALL), lintel, top - lintel, paint);
                }
                if sign > 0. {
                    for s in [-1., 1.] {
                        self.add(
                            strip(door + s * (width / 2. + 0.07), 0.14, 0.34),
                            bottom,
                            lintel - bottom,
                            self.h.style().wood,
                        );
                    }
                    self.add(
                        strip(door, width + 0.28, 0.36),
                        lintel,
                        0.18,
                        self.h.style().trim,
                    );
                }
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
        if self.h.landmark() == Some(Landmark::Court) && self.plan.court == Some(Rect(x, z, w, d)) {
            for s in [-1., 1.] {
                self.add(
                    Rect(x + s * (w - jamb) / 2., z + d / 2., jamb, 0.16),
                    y,
                    height,
                    color,
                );
            }
            self.add(
                Rect(x, z + d / 2., opening, 0.16),
                y + 2.55,
                height - 2.55,
                color,
            );
        } else {
            self.add(Rect(x, z + d / 2., w, 0.16), y, height, color);
        }
    }

    fn cores(&mut self, g: &Game, level: i32) {
        let h = self.h;
        let y = h.y(0);
        let top = h.y(h.floors);
        let style = h.style();
        if let Some(r @ Rect(x, z, _, d)) = self.plan.court {
            self.enclosure(r, 2.4, style.wall);
            self.add(
                Rect(x, z - d / 2., 2.4, 0.16),
                y + 2.55,
                top - SLAB - y - 2.55,
                style.wall,
            );
        }
        for (id, r @ Rect(x, z, _, d)) in self.plan.shafts() {
            let (car, docked) = id.pose(h, g.tick, &g.changes);
            let near = distance(r, self.eye) < 14.;
            self.enclosure(r, 2., style.wall);
            self.add(r, car - 0.14, 0.14, style.floor);
            self.add(r, car + 2.42, 0.1, style.ceiling);
            if near && (level - h.floor(car)).abs() <= 1 {
                self.cabin(r, car, docked, style);
            }
            let front = Rect(x, z - d / 2., 2., 0.16);
            // A closed shaft reads as one uninterrupted reveal at distance.
            // Split only at the actual open stop, never at every slab.
            if !near {
                let door = if docked { car } else { top };
                if door > y {
                    self.add(front, y, door - y, style.wall);
                }
                if door + 2.3 < top {
                    self.add(front, door + 2.3, top - door - 2.3, style.wall);
                }
                continue;
            }
            for f in 0..h.floors {
                let y = h.y(f);
                if !id.serves(h, f) {
                    self.add(front, y, h.rise(f), style.wall);
                    continue;
                }
                self.add(front, y + 2.3, h.rise(f) - 2.3, style.wall);
                let open = docked && (car - y).abs() <= 0.1;
                if f == level {
                    self.portal(front, y, open, style);
                    // One lit pip over A, two over B. Brass on call and jade
                    // on arrival: readable from the other end of the bank.
                    if self.plan.second.is_some() {
                        let lamp = if open {
                            0x60ffd9
                        } else if id.pending(h, g.tick, &g.changes, f) {
                            0xffc255
                        } else {
                            style.trim
                        };
                        let n = if id == Car::A { 1 } else { 2 };
                        for i in 0..n {
                            self.add(
                                Rect(
                                    x + (i as f32 - (n - 1) as f32 * 0.5) * 0.34,
                                    front.1 - 0.26,
                                    0.24,
                                    0.11,
                                ),
                                y + 2.77,
                                0.18,
                                lamp,
                            );
                        }
                    }
                } else if !open {
                    self.add(front, y, 2.3, style.trim);
                }
            }
        }
        if let Some(r @ Rect(x, z, w, d)) = self.plan.stair {
            for s in [-1., 1.] {
                self.add(
                    Rect(x + s * w / 2., z, 0.14, d),
                    y,
                    top - y + 1.,
                    style.wall,
                );
            }
            self.add(Rect(x, z - d / 2., w, 0.14), top, 1., style.trim);
            let range = distance(r, self.eye);
            for f in 0..h.floors {
                let rise = h.rise(f);
                let y = h.y(f);
                if (level - f).abs() > 1 || range > 32. {
                    self.add(
                        Rect(x, z, w, d.hypot(rise)),
                        y + rise / 2. - 0.2,
                        0.2,
                        style.floor,
                    )
                    .pitch = rise.atan2(d);
                } else {
                    let close = range < 10. && f <= level;
                    for (part, base, climb) in
                        stairs::Stair::new(h, self.plan.family, r).sections(y, rise)
                    {
                        if climb == 0. {
                            stairs::landing(part, base, style, close, |r, y, h, c| {
                                self.add(r, y, h, c);
                            });
                        } else {
                            self.flight(part, base, climb, style, close);
                        }
                    }
                }
            }
        }
    }

    fn flight(&mut self, Rect(x, z, w, d): Rect, y: f32, rise: f32, s: Style, close: bool) {
        // Keep each leading edge within one step of the continuous walk plane.
        let n = (rise / 0.18).ceil() as i32;
        let run = d / n as f32;
        let step = rise / n as f32;
        let (thick, tread, riser) = match s.idiom {
            Lantern => (0.065, s.wood, Some(s.accent)),
            Heritage => (0.09, s.wood, Some(s.wall)),
            Marble => (0.12, s.floor, Some(s.wall)),
            Terracotta => (0.05, s.floor, Some(s.accent)),
            Steel => (0.055, s.trim, None),
            Glass => (0.075, s.ceiling, None),
            Garden => (0.095, s.wood, None),
            Alpine => (0.145, s.wood, None),
            Academic => (0.08, s.floor, Some(s.wood)),
        };
        for i in 0..n {
            let v = z - d / 2. + run * i as f32;
            let top = y + step * (i + 1) as f32;
            let cap = if close { thick } else { step };
            self.add(Rect(x, v + run / 2., w, run), top - cap, cap, tread);
            if !close {
                continue;
            }
            if let Some(color) = riser {
                self.add(
                    Rect(x, v + 0.06, w - 0.14, 0.055),
                    top - step,
                    step - cap,
                    color,
                );
            } else if matches!(s.idiom, Steel) {
                self.add(
                    Rect(x, v + 0.02, w - 0.14, 0.04),
                    top - 0.1,
                    0.045,
                    s.accent,
                );
            }
        }
        if !close {
            return;
        }
        let beam = |b: &mut Self, u, offset, width, depth, color| {
            b.add(
                Rect(u, z, width, d.hypot(rise)),
                y + rise / 2. + offset - depth / 2.,
                depth,
                color,
            )
            .pitch = rise.atan2(d);
        };
        // Cantilevered pale treads on a single spine vs paired side carriages.
        if matches!(s.idiom, Glass) {
            beam(self, x, -0.12, 0.38, 0.32, s.trim);
        }
        for side in [-1., 1.] {
            let u = x + side * (w / 2. - 0.19);
            if !matches!(s.idiom, Glass) {
                beam(self, u, -0.1, 0.16, 0.25, s.trim);
            }
            let (width, height, spacing) = match s.idiom {
                Marble => (0.21, 0.11, 2),
                Alpine => (0.18, 0.16, 4),
                Heritage => (0.115, 0.09, 2),
                Academic => (0.13, 0.07, 3),
                Lantern => (0.12, 0.09, 4),
                Garden => (0.105, 0.08, 3),
                Terracotta => (0.08, 0.06, 2),
                Steel => (0.07, 0.07, 5),
                Glass => (0.06, 0.055, 6),
            };
            beam(self, u, 0.97, width, height, s.accent);
            match s.idiom {
                Glass => beam(self, u, 0.84, 0.04, 0.16, s.ceiling),
                Lantern => {
                    for h in [0.34, 0.72] {
                        beam(self, u, h, 0.075, 0.065, s.wood);
                    }
                }
                Steel => {
                    for h in [0.27, 0.48, 0.69] {
                        beam(self, u, h, 0.033, 0.033, s.trim);
                    }
                }
                Academic => beam(self, u, 0.48, 0.09, 0.8, s.wood),
                Garden => beam(self, u, 0.55, 0.07, 0.19, s.wood),
                _ => (),
            }
            // Evenly distribute newels, including both landing ends. Bound
            // ornament on long exhibition-hall flights.
            let bays = ((n + spacing - 1) / spacing).min(12);
            for i in 0..=bays {
                let t = (0.5 + (n - 1) as f32 * i as f32 / bays as f32) / n as f32;
                let v = z + d * (t - 0.5);
                let base = y + rise * t;
                let post = |size| Rect(u, v, size, size);
                let end = i == 0 || i == bays;
                let size = if end { width.max(0.12) } else { width * 0.65 };
                let shaft = self.add(post(size), base, 0.97, s.trim);
                match s.idiom {
                    Marble | Heritage => {
                        shaft.shape = Shape::Column;
                        self.add(post(width), base + 0.14, 0.14, s.wall);
                    }
                    Terracotta => {
                        self.add(post(0.115), base + 0.49, 0.115, s.accent).roll =
                            std::f32::consts::FRAC_PI_4;
                    }
                    Lantern | Alpine if end => {
                        self.add(post(0.21), base + 0.96, 0.16, s.accent).shape = Shape::Hip;
                    }
                    _ => (),
                }
            }
        }
    }

    // Applied metalwork on the two landing leaves, car doors and rear lining.
    // z is the exposed face; normal points toward the viewer.
    fn panels(&mut self, x: f32, y: f32, z: f32, normal: f32, s: Style) {
        for sign in [-1., 1.] {
            let u = x + sign * 0.5;
            let mut relief = |a: f32, b, w, h, color, angle| {
                self.add(
                    Rect(u + sign * a, z + normal * 0.014, w, 0.028),
                    y + b - h / 2.,
                    h,
                    color,
                )
                .roll = sign * angle;
            };
            match s.idiom {
                Lantern => {
                    relief(0., 1.42, 0.48, 0.48, s.accent, std::f32::consts::FRAC_PI_4);
                    for a in [-0.36, 0.36] {
                        relief(a, 1.15, 0.045, 2.2, s.wood, 0.);
                    }
                }
                Academic => {
                    for b in [0.4, 0.9, 1.4, 1.9] {
                        relief(0., b, 0.71, 0.28, s.wood, 0.);
                    }
                }
                Heritage => {
                    for (b, h) in [(0.5, 0.62), (1.55, 1.1)] {
                        relief(0., b, 0.75, h, s.wood, 0.);
                    }
                    relief(-0.41, 1.1, 0.045, 0.36, s.accent, 0.);
                }
                Marble => {
                    for a in [-0.26, 0., 0.26] {
                        relief(a, 1.15, 0.085, 1.92, s.wall, 0.);
                    }
                }
                Terracotta => {
                    for b in [0.48, 1.15, 1.82] {
                        relief(0., b, 0.36, 0.36, s.accent, std::f32::consts::FRAC_PI_4);
                    }
                }
                Steel => {
                    for b in [0.38, 1.92] {
                        relief(0., b, 0.86, 0.12, s.accent, 0.);
                    }
                    relief(0., 1.15, 0.085, 1.51, s.wall, 0.53);
                }
                Glass => relief(-0.39, 1.15, 0.055, 2.24, 0xd8ffff, 0.),
                Garden => {
                    relief(0., 1.1, 0.04, 1.84, s.wood, 0.);
                    for i in 0..4 {
                        let side = if i % 2 == 0 { -1. } else { 1. };
                        relief(
                            0.18 * side,
                            0.62 + 0.38 * i as f32,
                            0.41,
                            0.11,
                            s.accent,
                            side * 0.62,
                        );
                    }
                }
                Alpine => {
                    for b in [0.64, 1.61] {
                        relief(0., b, 0.12, 1.14, s.wood, if b < 1. { 0.65 } else { -0.65 });
                    }
                }
            }
        }
    }

    fn portal(&mut self, Rect(x, z, _, _): Rect, y: f32, open: bool, s: Style) {
        // All trim stays outside the two-metre opening. The doors themselves
        // meet at x; the recessed centre joint has solid backing.
        if !open {
            self.add(Rect(x, z, 2., 0.12), y, 2.3, s.wood);
            for sign in [-1., 1.] {
                self.add(Rect(x + sign * 0.51, z - 0.07, 0.98, 0.02), y, 2.3, s.trim);
            }
            self.panels(x, y, z - 0.08, -1., s);
        }
        let frame = z - 0.12;
        for sign in [-1., 1.] {
            let u = x + sign * 1.14;
            match s.idiom {
                Marble | Terracotta => {
                    self.add(Rect(u, frame, 0.24, 0.24), y, 2.3, s.trim).shape = Shape::Column;
                    for b in [0., 2.14] {
                        self.add(Rect(u, frame, 0.28, 0.27), y + b, 0.16, s.wall);
                    }
                }
                Glass | Steel => {
                    for offset in [0., 0.12] {
                        self.add(Rect(u - sign * offset, frame, 0.04, 0.11), y, 2.3, s.accent);
                    }
                }
                _ => {
                    self.add(Rect(u, frame, 0.21, 0.19), y, 2.3, s.wood);
                }
            }
        }
        self.add(Rect(x, frame, 2.6, 0.2), y + 2.3, 0.15, s.trim);
        match s.idiom {
            Lantern => {
                self.add(Rect(x, frame, 3.15, 0.44), y + 2.45, 0.31, s.accent)
                    .shape = Shape::Hip;
                for sign in [-1., 1.] {
                    self.add(
                        Rect(x + sign * 1.41, frame, 0.22, 0.22),
                        y + 2.03,
                        0.42,
                        s.accent,
                    )
                    .shape = Shape::Drum;
                }
            }
            Academic => {
                for i in -3..=3 {
                    self.add(
                        Rect(x + 0.36 * i as f32, frame, 0.19, 0.21),
                        y + 2.45,
                        0.13,
                        s.wood,
                    );
                }
            }
            Heritage => {
                for (b, w) in [(2.45, 2.74), (2.54, 2.95)] {
                    self.add(Rect(x, frame, w, 0.29), y + b, 0.09, s.wood);
                }
            }
            Marble | Alpine => {
                for sign in [-1., 1.] {
                    self.add(
                        Rect(x + sign * 0.71, frame, 1.51, 0.25),
                        y + 2.57,
                        0.13,
                        s.accent,
                    )
                    .roll = -sign * 0.27;
                }
            }
            Terracotta => {
                self.add(Rect(x, frame, 0.36, 0.37), y + 2.31, 0.35, s.accent);
            }
            Garden => {
                self.add(Rect(x, frame, 2.64, 0.29), y + 2.45, 0.29, s.accent)
                    .shape = Shape::Vault;
            }
            Steel => {
                for i in -4..=4 {
                    self.add(
                        Rect(x + i as f32 * 0.27, frame - 0.11, 0.11, 0.03),
                        y + 2.322,
                        0.105,
                        s.accent,
                    )
                    .roll = 0.46;
                }
            }
            Glass => {
                self.add(Rect(x, frame, 2.24, 0.25), y + 2.45, 0.05, s.accent);
            }
        }
        // Call plate and arrival lamp, not a physical button in the path.
        self.add(Rect(x + 1.43, frame, 0.19, 0.11), y + 1., 0.41, s.trim);
        self.add(
            Rect(x + 1.43, frame - 0.07, 0.1, 0.04),
            y + 1.15,
            0.1,
            if open { 0xffef97 } else { s.accent },
        );
    }

    fn cabin(&mut self, Rect(x, z, w, d): Rect, y: f32, docked: bool, s: Style) {
        let back = z + d / 2. - 0.12;
        self.add(Rect(x, back, w - 0.16, 0.08), y, 2.42, s.trim);
        self.panels(x, y, back - 0.04, -1., s);
        if !docked {
            let face = z - d / 2. + 0.15;
            for sign in [-1., 1.] {
                self.add(Rect(x + sign * 0.5, face, 1., 0.08), y, 2.3, s.trim);
            }
            self.panels(x, y, face + 0.04, 1., s);
        }
        for sign in [-1., 1.] {
            let u = x + sign * (w / 2. - 0.12);
            self.add(Rect(u, z, 0.08, d - 0.32), y, 2.42, s.wall);
            self.add(
                Rect(u - sign * 0.085, z, 0.09, d - 0.56),
                y + 0.87,
                0.09,
                s.trim,
            );
            self.add(Rect(u - sign * 0.02, z, 0.09, d - 0.32), y, 0.22, s.wood);
        }
        let console = x + 1.24;
        let front = z - d / 2.;
        self.add(
            Rect(console, front + 0.115, 0.33, 0.07),
            y + 0.95,
            0.84,
            s.trim,
        );
        for i in 0..4 {
            self.add(
                Rect(console, front + 0.165, 0.15, 0.03),
                y + 1.04 + 0.18 * i as f32,
                0.08,
                s.accent,
            );
        }
        match s.idiom {
            Steel | Glass | Academic => {
                for sign in [-1., 1.] {
                    self.add(
                        Rect(x + sign * 0.86, z, 0.17, 2.77),
                        y + 2.36,
                        0.06,
                        0xe4fbff,
                    );
                }
            }
            _ => {
                self.add(Rect(x, z, 1.16, 1.16), y + 2.23, 0.19, 0xffe1a2)
                    .shape = Shape::Drum;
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
        if h.landmark() == Some(Landmark::Works) {
            dispatch::structure(|r, base, height, color| {
                self.add(r, y + base, height, color);
            });
        }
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
            // Small, unlit ceiling housings are lost through distant windows.
            // Keep the actual light state visible and retain the full grid indoors.
            if !on && range > 14. {
                continue;
            }
            for i in 0..nx {
                for j in 0..nz {
                    let u = x + w * ((i as f32 + 0.5) / nx as f32 - 0.5);
                    let v = z + side as f32 * d * 0.5 * (j as f32 + 0.5) / nz as f32;
                    if [
                        self.plan.stair,
                        self.plan.lift,
                        self.plan.second,
                        self.plan.court,
                        h.overlook(f + 1),
                    ]
                    .into_iter()
                    .flatten()
                    .any(|Rect(a, b, w, d)| {
                        (a - u).abs() < w / 2. + 0.65 && (b - v).abs() < d / 2. + 0.18
                    }) {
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

// Slab and wall order is interleaved with live room contents. Record
// boundaries, not a single opaque mesh: the ceiling above the viewer may
// require a different cut finish, even on the roof.
struct Frame {
    parts: Box<[Block]>,
    floors: Box<[(usize, usize)]>, // end of slab, end of perimeter
}

impl Frame {
    fn compile(h: House, plan: Layout) -> (Self, usize) {
        let mut parts = Vec::new();
        let mut building = Building {
            h,
            plan,
            eye: (0., 0.),
            out: &mut parts,
        };
        let mut floors = Vec::new();
        let mut first = 0;
        for f in 0..=h.floors {
            building.slab(f, false);
            let slab = building.out.len();
            if f < h.floors && (f == 0 || f + 1 == h.floors || h.plate(f) != h.plate(f + 1)) {
                building.perimeter(first, f + 1);
                first = f + 1;
            }
            floors.push((slab, building.out.len()));
        }
        let cost = parts.len() + floors.len();
        (
            Self {
                parts: parts.into_boxed_slice(),
                floors: floors.into_boxed_slice(),
            },
            cost,
        )
    }
}

pub(super) fn visible(g: &Game, h: House, eye: Pos, range: f32, out: &mut Vec<Block>) {
    use super::view::cache::{Cache, Parcel};
    thread_local! {
        static FRAMES: std::cell::RefCell<Cache<Parcel, Frame>> = std::cell::RefCell::new(Cache::new(128, 32768));
    }
    // In a deep row the eye can be within 110 m of forty shop houses.
    // Use their shared street proxy instead of compiling hidden interiors.
    if h.downtown() && range >= super::infill::SHELL {
        return;
    }
    let local = h.metric(eye);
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
    let plan = building.plan;
    let lined = distance(h.plate(level), local) < 14.;
    FRAMES.with_borrow_mut(|frames| {
        frames.visit(
            h.into(),
            || Frame::compile(h, plan),
            |frame| {
                let mut start = 0;
                for (index, &(slab, end)) in frame.floors.iter().enumerate() {
                    let f = index as i32;
                    if f == level + 1 && lined {
                        building.slab(f, true);
                        start = slab;
                    }
                    building.out.extend_from_slice(&frame.parts[start..end]);
                    start = end;
                    if f == h.floors {
                        break;
                    }
                    if (level == f
                        || ((adjacent || h.overlook(1).is_some()) && (level - f).abs() == 1))
                        && (h.overlook(f).is_some() || eye.y >= h.y(f) - 8.)
                        && eye.y <= h.y(f + 1) + 8.
                    {
                        building.rooms(g, f);
                    }
                }
            },
        )
    });
    building.cores(g, level);
}

#[cfg(test)]
pub(super) fn emit(g: &Game, h: House, eye: Pos, out: &mut Vec<Block>) {
    let range = h.distance_to_edge(eye);
    if h.modern() && range <= 110. {
        visible(g, h, eye, range, out);
    }
}

// Uncached reference traversal for differential tests.
#[cfg(test)]
pub(super) fn reference(g: &Game, h: House, eye: Pos, out: &mut Vec<Block>) {
    let range = h.distance_to_edge(eye);
    if !h.modern() || range > 110. {
        return;
    }
    // In a deep row the eye can be within 110 m of forty shop houses.
    // Use their shared street proxy instead of compiling hidden interiors.
    if h.downtown() && range >= super::infill::SHELL {
        return;
    }
    let local = h.metric(eye);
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
        building.slab(
            f,
            f == level + 1 && distance(h.plate((f - 1).max(0)), local) < 14.,
        );
        if f == 0 || f + 1 == h.floors || h.plate(f) != h.plate(f + 1) {
            building.perimeter(first, f + 1);
            first = f + 1;
        }
        if (level == f || ((adjacent || h.overlook(1).is_some()) && (level - f).abs() == 1))
            && (h.overlook(f).is_some() || eye.y >= h.y(f) - 8.)
            && eye.y <= h.y(f + 1) + 8.
        {
            building.rooms(g, f);
        }
    }
    building.slab(
        h.floors,
        h.floors == level + 1 && distance(h.plate(h.floors - 1), local) < 14.,
    );
    building.cores(g, level);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cores_change_geometry_not_just_colors_and_keep_distant_cost_flat_per_storey() {
        let h = *sites()
            .iter()
            .find(|h| h.landmark() == Some(Landmark::Crown))
            .unwrap();
        let mut blocks = Vec::new();
        let mut b = Building {
            h,
            plan: h.layout(),
            eye: (200., 200.),
            out: &mut blocks,
        };
        b.cores(&Game::default(), 0);
        // One ramp, header and (at most) one door per remote storey.
        assert!(b.out.len() <= 10 + 3 * h.floors as usize);
        let geometry = |items: &[Block]| {
            items
                .iter()
                .map(|b| (b.shape, b.pos, b.size, b.pitch, b.roll))
                .collect::<Vec<_>>()
        };
        let mut stairs = Vec::new();
        let mut lifts = Vec::new();
        for idiom in [
            Lantern, Heritage, Marble, Terracotta, Steel, Glass, Garden, Alpine, Academic,
        ] {
            let style = Style { idiom, ..h.style() };
            b.out.clear();
            b.flight(Rect(0., 0., 2.65, 8.), 0., 3.2, style, true);
            let flight = geometry(b.out);
            assert!(
                !stairs.contains(&flight),
                "{idiom:?} duplicates another stair"
            );
            stairs.push(flight);
            b.out.clear();
            b.portal(Rect(0., 0., 2., 0.16), 0., false, style);
            let portal = geometry(b.out);
            assert!(
                !lifts.contains(&portal),
                "{idiom:?} duplicates another portal"
            );
            lifts.push(portal);
        }
    }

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
        building.cores(&Game::default(), 0);
        building.slab(1, true);
        building.slab(h.floors, false);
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
    fn dispatched_tower_lift_renders_at_the_requested_landing() {
        let h = *sites()
            .iter()
            .find(|h| h.landmark() == Some(Landmark::Crown))
            .unwrap();
        let Rect(x, z, _, d) = h.layout().lift.unwrap();
        let mut g = Game::default();
        let f = 3;
        lifts::request(h, g.tick, &mut g.changes, f);
        // Choose a stop that the uncalled shuttle would not be serving.
        g.tick = (0..4 * LEG)
            .find(|&t| {
                let (y, open) = lifts::cabin(h, t, &g.changes);
                let (other, _) = lifts::cabin(h, t, &Default::default());
                open && (y - h.y(f)).abs() < 0.01 && (other - y).abs() > 0.5
            })
            .expect("direct trip to F4");
        let mut blocks = Vec::new();
        emit(&g, h, h.point(x, h.y(f), z), &mut blocks);
        let occupied = |y: f32, v: f32| {
            blocks.iter().any(|b| {
                let (a, c) = h.metric(b.pos);
                (a - x).abs() < b.size.x / 2.
                    && (c - v).abs() < b.size.z / 2.
                    && (b.pos.y - y).abs() < b.size.y / 2.
            })
        };
        assert!(occupied(h.y(f) - 0.05, z));
        assert!(!occupied(h.y(f) + 1.6, z - d / 2.));
        assert!(occupied(h.y(0) + 1.6, z - d / 2.));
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
