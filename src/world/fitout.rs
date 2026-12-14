//! Ordinary floor plans. Dimensions, including the contents of a room, are in
//! metres. Stream directly to the renderer or contact query, without making
//! a floor-sized collection on every step.
use super::*;
use crate::model::Shape;

#[derive(Clone, Copy)]
pub(super) struct Fixture {
    pub rect: Rect,
    pub base: f32,
    pub height: f32,
    pub color: u32,
    pub shape: Shape,
    pub solid: bool,
}

// A tenancy can change upstairs without moving either vertical core.
fn use_on_floor(family: Family, purpose: &str, f: i32) -> Family {
    use Family::*;
    if f == 0 && matches!(family, Home | Clinic | Hall) {
        return family;
    }
    match purpose {
        "Merchant flat"
        | "Courtyard apartment"
        | "Garden apartment"
        | "Student rooms"
        | "Residence hall" => Flats,
        "Farmhouse" => Home,
        "Guest suites" | "Guesthouse" | "Crew quarters" | "Climbers' bunks" | "Mountain refuge"
        | "Summit lodge" | "Roadhouse" => Hotel,
        "Family practice" | "Consulting rooms" | "Herbal pharmacy" => Clinic,
        "Trading floor" | "Open plan offices" | "Private offices" | "Dispatch office"
        | "Market offices" | "Faculty offices" | "Conference suites" | "Accountants"
        | "Executive floor" | "Bank branch" | "Newspaper office" | "Produce office"
        | "Exchange lobby" | "Post office" | "Port authority" | "Harbour watch"
        | "Ranger station" | "Design studio" => Office,
        "Seminar rooms"
        | "Classrooms"
        | "Reading room"
        | "University library"
        | "Manuscript archive"
        | "Special collections"
        | "Research lab"
        | "Field laboratory"
        | "Science faculty"
        | "Study loft"
        | "Climbing school"
        | "Weather station"
        | "Fire lookout"
        | "Civic records" => Campus,
        "Banquet house" | "Lecture hall" | "Council chamber" | "Town hall" | "Association hall"
        | "Community centre" | "Ferry terminal" | "Printing museum" | "Alpine museum"
        | "Common room" => Hall,
        "Equipment barn" | "Sawmill" | "Bonded storage" | "Dock warehouse" | "Rail workshop"
        | "Boatwright" | "Bindery" | "Ski workshop" | "Print shop" | "Seed loft"
        | "Cutting room" | "Dairy" | "Restoration studio" | "Copy centre" => Industrial,
        "Bookshop" | "Florist" | "Antiques showroom" | "Tailor" | "Corner grocer" | "Farm shop"
        | "Greengrocer" | "Coffee house" | "Bakery" | "Canteen" | "Tea room" | "Private dining"
        | "Farm kitchen" | "Supper club" | "Summit cafe" | "Parts store" | "Fish market"
        | "Orchard store" | "Plant centre" | "Plant nursery" | "Trail outfitter"
        | "Tea merchants" | "Ceramics studio" | "Bakers' kitchen" => Shop,
        _ => family,
    }
}

pub(super) fn visit(h: House, f: i32, mut emit: impl FnMut(Fixture)) {
    if h.landmark().is_some() {
        return super::grand_rooms::visit(h, f, emit);
    }
    if !(0..h.floors).contains(&f) || !h.modern() {
        return;
    }
    let layout = h.layout();
    let Rect(cx, cz, width, depth) = h.plate(f);
    let purpose = h.purpose(f);
    let family = use_on_floor(layout.family, purpose, f);
    let variant = (h.seed >> 7) & 3;
    let front = (cz - depth * 0.5 + 3.36).max(layout.service.1 + 0.86);
    let d = cz + depth * 0.5 - 0.34 - front;
    // The central route and the front cross-passage stay open even on a
    // private floor. Keep a continuous bypass alongside each core, so one
    // can turn back from a rear landing without entering a tenant's room.
    for sign in [-1., 1.] {
        let origin = layout.entry
            + sign
                * match family {
                    Family::Home | Family::Flats => 0.91,
                    Family::Hall | Family::Industrial => 1.94,
                    _ => 1.13,
                };
        let mut w = width * 0.5 + (cx - origin) * sign - 0.34;
        for Rect(x, _, size, _) in [layout.stair, layout.lift, layout.court]
            .into_iter()
            .flatten()
        {
            let offset = (x - origin) * sign;
            if offset > 0. {
                w = w.min(offset - size * 0.5 - 1.56);
            }
        }
        let accent =
            [0x42716b, 0xa85243, 0x435e87, 0xad793c][(h.seed.wrapping_add(f as u32) % 4) as usize];
        let mut wing = Wing {
            emit: &mut emit,
            origin: (origin, front),
            sign,
            w,
            d,
            ceiling: h.rise(f) - 0.18,
            accent,
        };
        if w < 3.3 {
            // Narrow strip between two circulation routes: don't squeeze
            // in an unusable room. Put the storage on this side instead.
            if w > 0.83 {
                for z in [d * 0.28, d * 0.72] {
                    wing.shelf(w * 0.5, z, true);
                }
            }
            continue;
        }
        match family {
            Family::Home => wing.house((d * 0.57 + 0.23 * variant as f32).min(d - 4.83)),
            Family::Flats => wing.suites(false),
            Family::Hotel if f == 0 && sign > 0. => wing.shop(true, false, true),
            Family::Hotel => wing.suites(true),
            Family::Hall if matches!(purpose, "Printing museum" | "Alpine museum") => {
                wing.gallery(false)
            }
            Family::Shop if matches!(purpose, "Plant nursery" | "Plant centre" | "Florist") => {
                wing.gallery(true)
            }
            Family::Shop => wing.shop(
                matches!(
                    purpose,
                    "Tea room"
                        | "Canteen"
                        | "Supper club"
                        | "Coffee house"
                        | "Private dining"
                        | "Summit cafe"
                        | "Farm kitchen"
                        | "Bakers' kitchen"
                        | "Bakery"
                ),
                purpose == "Bookshop",
                variant >= 2,
            ),
            Family::Office => wing.office(
                sign < 0. && (variant != 0 || purpose == "Private offices"),
                f == 0,
            ),
            Family::Campus => wing.school(
                matches!(
                    purpose,
                    "Reading room"
                        | "University library"
                        | "Manuscript archive"
                        | "Special collections"
                ),
                matches!(
                    purpose,
                    "Research lab"
                        | "Field laboratory"
                        | "Science faculty"
                        | "Fire lookout"
                        | "Weather station"
                ),
            ),
            Family::Hall => wing.assembly(matches!(purpose, "Banquet house" | "Common room")),
            Family::Clinic => wing.practice(),
            Family::Industrial => wing.works(matches!(
                purpose,
                "Dock warehouse" | "Bonded storage" | "Seed loft"
            )),
        }
    }
}

const TIMBER: u32 = 0x946043;
const OAK: u32 = 0xc19361;
const SLATE: u32 = 0x374554;
const LINEN: u32 = 0xf2ebd6;
const TILE: u32 = 0x97c3bf;
const STEEL: u32 = 0x85949c;

// Local x runs from the circulation route toward the windows, z toward
// the back. Layouts can build on either side without mirroring the house.
struct Wing<F> {
    emit: F,
    origin: (f32, f32),
    sign: f32,
    w: f32,
    d: f32,
    ceiling: f32,
    accent: u32,
}

impl<F: FnMut(Fixture)> Wing<F> {
    // A screened wet room in the outer front corner. The door faces the
    // room, not the shared corridor. A pocket door leaves space at the basin.
    fn washroom(&mut self, z: f32) {
        let x = self.w - 2.05;
        self.partition(true, x, (z, z + 2.3), z + 1.4, 1.06);
        self.wall(Rect(x + 1.025, z + 2.3, 2.05, 0.14));
        self.sink(x + 0.59, z + 0.51);
        self.part(
            Rect(x + 1.54, z + 0.6, 0.53, 0.69),
            0.,
            0.43,
            LINEN,
            Shape::Bevel,
        );
        self.part(
            Rect(x + 1.54, z + 0.38, 0.51, 0.19),
            0.43,
            0.39,
            LINEN,
            Shape::Box,
        );
        self.block(Rect(x + 1.47, z + 1.74, 0.86, 0.84), 0.12, TILE);
        self.part(
            Rect(x + 1.86, z + 1.74, 0.08, 0.84),
            0.12,
            1.85,
            0x87b6be,
            Shape::Glass,
        );
    }

    fn living(&mut self, x: f32, z: f32) {
        self.seat(x, z, 1.94, -1.);
        self.part(Rect(x, z + 1.23, 1.06, 0.54), 0., 0.41, OAK, Shape::Bevel);
    }

    fn house(&mut self, split: f32) {
        let (w, d) = (self.w, self.d);
        self.wall(Rect(w, (split + d) * 0.5, 0.14, d - split));
        if self.sign < 0. {
            // Utility wing: passage turns behind the coat cupboard.
            self.block(Rect(w - 0.47, 1.34, 0.64, 2.25), 2.05, TIMBER);
            self.partition(false, split, (0., w), 1.03, 1.12);
            self.wall(Rect(0., (split + d) * 0.5, 0.14, d - split));
            if w >= 5. {
                self.washroom(split);
            }
            self.bed(w * 0.5, d - 1.32, 1.39);
            if w >= 5.3 {
                self.desk(3.1, split - 1.25);
            }
            return;
        }
        // No public lobby: sitting room opens directly onto the dining
        // area. L-shaped return hides the bed from the porch.
        self.living(1.55, 1.1);
        if w >= 6. && split > 4.95 {
            self.dining(w - 1.57, 1.99);
        }
        self.kitchen(w - 1.51, split - 0.57);
        self.partition(false, split, (0., w), 1.28, 1.1);
        self.wall(Rect(0., (split + d) * 0.5, 0.14, d - split));
        if w >= 6.45 {
            self.wall(Rect(2.55, split + 1.04, 0.14, 2.08));
            self.washroom(split);
        }
        self.bed(w - 1.48, d - 1.29, 1.62);
        if w >= 4. {
            self.block(Rect(0.58, d - 1.24, 0.74, 1.93), 2.1, OAK);
        }
    }

    fn suites(&mut self, guest: bool) {
        let (w, d) = (self.w, self.d);
        let pitch = if guest { 4.84 } else { 6.45 };
        let count = ((d / pitch) as usize).max(1);
        let bay = d / count as f32;
        self.wall(Rect(w * 0.5, 0., w, 0.14));
        self.wall(Rect(w, d * 0.5, 0.14, d));
        for i in 0..count {
            let z = bay * i as f32;
            let end = z + bay;
            self.partition(true, 0., (z, end), z + 1.89, 1.08);
            self.wall(Rect(w * 0.5, end, w, 0.14));
            if w >= 5.3 {
                self.washroom(z);
                if guest {
                    self.block(Rect(1., z + 0.5, 1.38, 0.61), 2.04, TIMBER);
                } else {
                    self.kitchen(1.62, z + 0.53);
                }
            } else {
                self.sink(w - 0.63, z + 0.52);
            }
            let bed_x = if guest { w * 0.49 } else { w - 1.31 };
            self.bed(bed_x, end - 1.29, if w >= 4. { 1.54 } else { 1. });
            if guest && w >= 8. {
                self.desk(1.16, end - 0.72);
            }
            if !guest && w >= 5.3 {
                if w >= 7.6 {
                    // In a larger apartment the wet core becomes a party
                    // wall with a turn into a separate sleeping room.
                    self.partition(true, w - 3.45, (z + 2.3, end), z + 3.36, 1.08);
                    self.wall(Rect(w - 2.75, z + 2.3, 1.4, 0.14));
                }
                self.living(1.67, end - 2.38);
                if w >= 9.4 {
                    self.dining(4.41, end - 1.86);
                }
            }
        }
    }

    fn shop(&mut self, food: bool, books: bool, deep: bool) {
        let (w, d) = (self.w, self.d);
        // Wrap stock or food preparation round one side of the sales floor;
        // leave the other side open to the rear windows.
        let mut end = d;
        if self.sign > 0. {
            end = d - if deep { 4.85 } else { 3.45 };
            self.counter(1.19, 0.42);
            self.partition(false, end, (0., w), w - 1.39, 1.8);
            self.wall(Rect(0., (end + d) * 0.5, 0.14, d - end));
            self.wall(Rect(w, (end + d) * 0.5, 0.14, d - end));
            if food {
                self.kitchen(1.6, d - 0.58);
            } else {
                self.shelf(0.5, d - 1.25, books);
            }
            if w > 5.8 {
                self.table(w - 1.64, d - 0.75, 2.15);
                if deep {
                    self.wall(Rect(3.16, end + 1.31, 0.14, 2.62));
                }
            }
        }
        let mut x = if self.sign > 0. { 4.25 } else { 1.24 };
        while x + 0.74 < w {
            let mut z = 1.67;
            while z + 1.42 < end {
                if food {
                    self.dining(x, z);
                } else {
                    self.shelf(x, z, books);
                }
                z += if food { 3.85 } else { 3.18 };
            }
            x += if food { 3.1 } else { 2.65 };
        }
    }

    // Alternate the openings through the transverse screens. Each bay
    // frames a display as the visitor rounds the end of the previous one.
    fn gallery(&mut self, plants: bool) {
        let (w, d) = (self.w, self.d);
        if self.sign > 0. {
            self.counter(1.19, 0.42);
        }
        let mut z = 3.;
        let mut inner = self.sign > 0.;
        while z < d - 2. {
            let x = if inner { w * 0.29 } else { w * 0.71 };
            self.block(
                Rect(x, z, w * 0.58, 0.16),
                if plants { 1.16 } else { self.ceiling },
                if plants { OAK } else { 0xf0e3c9 },
            );
            self.block(
                Rect(x, z + 0.72, 1.22, 0.78),
                0.81,
                if plants { TIMBER } else { SLATE },
            );
            if plants {
                for side in [-1., 1.] {
                    self.part(
                        Rect(x + side * 0.29, z + 0.72, 0.39, 0.39),
                        0.81,
                        0.36,
                        0xb3694c,
                        Shape::Drum,
                    );
                    self.part(
                        Rect(x + side * 0.29, z + 0.72, 0.53, 0.56),
                        1.17,
                        0.64,
                        0x46835b,
                        Shape::Dome,
                    );
                }
            } else {
                self.part(Rect(x, z + 0.72, 0.76, 0.6), 0.81, 0.68, OAK, Shape::Crown);
                self.part(Rect(x, z + 0.72, 1.2, 0.76), 0.81, 0.97, TILE, Shape::Glass);
            }
            inner = !inner;
            z += 4.27;
        }
    }

    fn practice(&mut self) {
        let (w, d) = (self.w, self.d);
        if self.sign < 0. {
            let staff = d - 4.35;
            self.partition(false, staff, (0., w), 1.48, 1.8);
            self.wall(Rect(0., staff + 2.175, 0.14, 4.35));
            self.wall(Rect(w, staff + 2.175, 0.14, 4.35));
            self.desk(1.47, d - 0.74);
            if w >= 5. {
                self.washroom(staff);
            }
            let mut z = 1.25;
            while z < staff - 1.25 {
                self.seat(w * 0.5, z, 2.12, -1.);
                z += 2.15;
            }
        } else {
            self.counter(1.19, 0.42);
            let count = (((d - 2.7) / 3.95) as usize).max(1);
            let bay = (d - 2.7) / count as f32;
            self.wall(Rect(w * 0.5, 2.7, w, 0.14));
            self.wall(Rect(w, (d + 2.7) * 0.5, 0.14, d - 2.7));
            for i in 0..count {
                let z = 2.7 + bay * i as f32;
                self.partition(true, 0., (z, z + bay), z + 1.4, 1.72);
                self.wall(Rect(w * 0.5, z + bay, w, 0.14));
                self.sink(w - 0.6, z + 0.56);
                self.block(Rect(w - 1.59, z + bay - 1.35, 0.78, 2.), 0.71, STEEL);
                self.part(
                    Rect(w - 1.59, z + bay - 1.35, 0.78, 2.),
                    0.71,
                    0.13,
                    TILE,
                    Shape::Bevel,
                );
                if w > 5.2 {
                    self.desk(1.39, z + bay - 0.73);
                }
            }
        }
    }

    fn office(&mut self, private: bool, reception: bool) {
        let (w, d) = (self.w, self.d);
        let mut start = 0.;
        if reception {
            if self.sign > 0. {
                self.counter(1.48, 0.63);
            } else {
                self.living(1.43, 0.76);
            }
            start = 3.45;
        }
        if private {
            // Individual offices on a side corridor, facing the open desks.
            let n = (((d - start) / 4.1) as usize).max(1);
            let bay = (d - start) / n as f32;
            self.wall(Rect(w * 0.5, start, w, 0.14));
            self.wall(Rect(w, (d + start) * 0.5, 0.14, d - start));
            for i in 0..n {
                let z = start + i as f32 * bay;
                self.partition(true, 0., (z, z + bay), z + 1.3, 1.64);
                self.wall(Rect(w * 0.5, z + bay, w, 0.14));
                self.desk(w * 0.52, z + bay - 1.03);
                if w > 5. {
                    self.shelf(w - 0.49, z + 1.34, true);
                }
            }
            return;
        }
        if self.sign > 0. && w >= 6.2 && d - start >= 8. {
            // Walk all the way round an enclosed meeting island.
            let z = start + 1.84;
            let x = w * 0.5;
            self.partition(true, x - 1.49, (z, z + 4.4), z + 2.2, 1.72);
            self.wall(Rect(x + 1.49, z + 2.2, 0.14, 4.4));
            for edge in [z, z + 4.4] {
                self.wall(Rect(x, edge, 2.98, 0.14));
            }
            self.table(x, z + 2.2, 1.82);
            for dx in [-0.47, 0.47] {
                for side in [-1., 1.] {
                    self.seat(x + dx, z + 2.2 + 0.91 * side, 0.54, side);
                }
            }
            start = z + 6.1;
        }
        let mut x = 1.19;
        while x < w - 0.96 {
            let mut z = start + 1.66;
            while z < d - 0.67 {
                self.desk(x, z);
                z += 3.23;
            }
            x += 3.38;
        }
    }

    fn assembly(&mut self, banquet: bool) {
        let (w, d) = (self.w, self.d);
        // Broad central processional aisle. A side passage behind the
        // speaker's backdrop leads to a serving kitchen or the vestry.
        let end = d - 3.36;
        self.partition(false, end, (0., w), w - 1.31, 1.9);
        self.wall(Rect(0., end + 1.68, 0.14, 3.36));
        self.wall(Rect(w, end + 1.68, 0.14, 3.36));
        if banquet {
            self.kitchen(1.53, d - 0.6);
        } else {
            self.shelf(0.53, d - 1.47, true);
        }
        self.block(Rect(0.83, end - 1.25, 1.15, 0.71), 1.08, TIMBER);
        let mut x = 1.44;
        while x < w - 1.04 {
            let mut z = 1.5;
            while z < end - 2.9 {
                if banquet {
                    self.dining(x, z);
                } else {
                    self.seat(x, z, 1.92, -1.);
                }
                z += if banquet { 3.76 } else { 1.85 };
            }
            x += 3.32;
        }
    }

    fn works(&mut self, storage: bool) {
        let (w, d) = (self.w, self.d);
        let mut start = 0.;
        if self.sign > 0. {
            // Dispatch looks through glazing down the loading lane.
            self.partition(true, 0., (0., 4.2), 1.21, 1.84);
            self.wall(Rect(w * 0.5, 0., w, 0.14));
            self.wall(Rect(w, 2.1, 0.14, 4.2));
            self.block(Rect(w * 0.5, 4.2, w, 0.17), 1., SLATE);
            self.part(Rect(w * 0.5, 4.2, w, 0.13), 1., 1.47, TILE, Shape::Glass);
            self.part(
                Rect(w * 0.5, 4.2, w, 0.17),
                2.47,
                self.ceiling - 2.47,
                SLATE,
                Shape::Box,
            );
            self.desk(w * 0.5, 3.06);
            start = 5.45;
        }
        let mut x = 1.44;
        while x < w - 1.2 {
            let mut z = start + 1.2;
            while z < d - 1.13 {
                if storage || self.sign > 0. {
                    self.block(Rect(x, z, 1.22, 1.04), 0.16, TIMBER);
                    for dx in [-0.29, 0.29] {
                        self.part(Rect(x + dx, z, 0.54, 0.92), 0.16, 0.89, OAK, Shape::Box);
                        self.part(Rect(x + dx, z, 0.1, 0.92), 1.05, 0.03, SLATE, Shape::Box);
                    }
                } else {
                    self.block(Rect(x, z, 2.08, 0.87), 0.92, STEEL);
                    self.part(Rect(x, z, 2.08, 0.87), 0.92, 0.1, OAK, Shape::Box);
                    self.part(
                        Rect(x - 0.63, z, 0.46, 0.59),
                        1.02,
                        0.36,
                        self.accent,
                        Shape::Box,
                    );
                }
                z += 3.3;
            }
            x += 3.8;
        }
    }

    fn school(&mut self, library: bool, lab: bool) {
        let (w, d) = (self.w, self.d);
        if library && self.sign < 0. {
            let mut x = 0.94;
            while x < w - 0.56 {
                let mut z = 1.41;
                while z < d - 1. {
                    self.shelf(x, z, true);
                    z += 3.1;
                }
                x += 2.46;
            }
            return;
        }
        // Seminar rooms open off a shared study gallery. The teaching wall
        // is at the far end, with the door behind the last row.
        let n = if d >= 13.8 && self.sign > 0. { 2 } else { 1 };
        let length = d / n as f32;
        self.wall(Rect(w * 0.5, 0., w, 0.14));
        self.wall(Rect(w, d * 0.5, 0.14, d));
        for i in 0..n {
            let a = i as f32 * length;
            let b = a + length;
            self.partition(true, 0., (a, b), a + 1.38, 1.86);
            self.wall(Rect(w * 0.5, b, w, 0.14));
            self.part(
                Rect(w * 0.5, b - 0.12, 2.58, 0.09),
                0.92,
                1.31,
                0x214f47,
                Shape::Box,
            );
            if lab {
                self.sink(w - 0.67, b - 0.66);
            } else {
                self.table(w * 0.5, b - 1.46, 1.88);
            }
            let mut x = 1.71;
            while x < w - 0.81 {
                let mut z = a + 2.3;
                while z < b - 3.13 {
                    self.table(x, z, 1.27);
                    self.seat(x, z - 0.84, 0.54, -1.);
                    if lab {
                        self.part(Rect(x + 0.27, z, 0.17, 0.17), 0.74, 0.36, TILE, Shape::Drum);
                    }
                    z += 2.57;
                }
                x += 2.77;
            }
        }
    }

    fn part(&mut self, mut rect: Rect, base: f32, height: f32, color: u32, shape: Shape) {
        rect.0 = self.origin.0 + self.sign * rect.0;
        rect.1 += self.origin.1;
        (self.emit)(Fixture {
            rect,
            base,
            height,
            color,
            shape,
            solid: base == 0.,
        });
    }

    fn block(&mut self, rect: Rect, height: f32, color: u32) {
        self.part(rect, 0., height, color, Shape::Box);
    }

    fn wall(&mut self, rect: Rect) {
        self.block(rect, self.ceiling, 0xdccfb7);
    }

    // Full-height separation, not a fence. Door position is the centre of
    // the free opening; the head is visual only, above walking clearance.
    fn partition(&mut self, along_z: bool, at: f32, span: (f32, f32), door: f32, width: f32) {
        let piece = |a: f32, b: f32| {
            let mid = (a + b) * 0.5;
            if along_z {
                Rect(at, mid, 0.14, b - a)
            } else {
                Rect(mid, at, b - a, 0.14)
            }
        };
        let (a, b) = (door - width * 0.5, door + width * 0.5);
        if a > span.0 {
            self.wall(piece(span.0, a));
        }
        if b < span.1 {
            self.wall(piece(b, span.1));
        }
        self.part(piece(a, b), 2.18, self.ceiling - 2.18, TIMBER, Shape::Box);
    }

    fn seat(&mut self, x: f32, z: f32, width: f32, back: f32) {
        self.part(Rect(x, z, width, 0.6), 0., 0.45, self.accent, Shape::Bevel);
        self.part(
            Rect(x, z + back * 0.21, width, 0.16),
            0.45,
            0.47,
            self.accent,
            Shape::Bevel,
        );
    }

    fn table(&mut self, x: f32, z: f32, width: f32) {
        self.block(Rect(x, z, width, 0.8), 0.65, TIMBER);
        self.part(Rect(x, z, width, 0.8), 0.65, 0.09, OAK, Shape::Bevel);
    }

    fn desk(&mut self, x: f32, z: f32) {
        self.table(x, z, 1.5);
        self.seat(x, z - 0.84, 0.53, -1.);
        self.part(Rect(x, z + 0.16, 0.09, 0.08), 0.74, 0.2, STEEL, Shape::Box);
        self.part(Rect(x, z + 0.16, 0.65, 0.08), 0.94, 0.39, SLATE, Shape::Box);
        self.part(Rect(x, z - 0.2, 0.48, 0.16), 0.74, 0.03, SLATE, Shape::Box);
    }

    fn dining(&mut self, x: f32, z: f32) {
        self.table(x, z, 1.25);
        for side in [-1., 1.] {
            self.seat(x, z + side * 0.85, 0.56, side);
            self.part(
                Rect(x, z + side * 0.21, 0.25, 0.25),
                0.74,
                0.04,
                LINEN,
                Shape::Drum,
            );
        }
    }

    fn bed(&mut self, x: f32, z: f32, width: f32) {
        self.block(Rect(x, z, width, 2.), 0.31, TIMBER);
        self.part(Rect(x, z, width, 2.), 0.31, 0.23, LINEN, Shape::Bevel);
        self.part(
            Rect(x, z - 0.23, width, 1.45),
            0.54,
            0.09,
            self.accent,
            Shape::Bevel,
        );
        self.part(
            Rect(x, z + 0.68, width * 0.8, 0.44),
            0.54,
            0.14,
            LINEN,
            Shape::Bevel,
        );
    }

    fn sink(&mut self, x: f32, z: f32) {
        self.block(Rect(x, z, 0.7, 0.62), 0.82, TILE);
        self.part(Rect(x, z, 0.68, 0.6), 0.82, 0.09, LINEN, Shape::Bevel);
        self.part(
            Rect(x, z - 0.05, 0.48, 0.34),
            0.91,
            0.016,
            STEEL,
            Shape::Bevel,
        );
        self.part(Rect(x, z + 0.2, 0.07, 0.08), 0.91, 0.21, SLATE, Shape::Box);
    }

    fn kitchen(&mut self, x: f32, z: f32) {
        self.sink(x - 0.88, z);
        self.block(Rect(x, z, 1., 0.62), 0.9, SLATE);
        for dx in [-0.24, 0.24] {
            self.part(Rect(x + dx, z, 0.31, 0.31), 0.9, 0.04, STEEL, Shape::Drum);
        }
        self.block(Rect(x + 0.9, z, 0.74, 0.68), 1.89, LINEN);
        self.part(Rect(x + 0.9, z, 0.74, 0.68), 1.89, 0.06, STEEL, Shape::Box);
    }

    fn counter(&mut self, x: f32, z: f32) {
        self.block(Rect(x, z, 2.3, 0.74), 0.82, TIMBER);
        self.part(Rect(x, z, 2.3, 0.74), 0.82, 0.08, LINEN, Shape::Box);
        self.part(
            Rect(x + 0.68, z, 0.44, 0.37),
            0.9,
            0.27,
            SLATE,
            Shape::Bevel,
        );
    }

    fn shelf(&mut self, x: f32, z: f32, books: bool) {
        self.block(Rect(x, z, 0.52, 1.64), 0.18, TIMBER);
        self.part(Rect(x + 0.21, z, 0.1, 1.64), 0.18, 1.6, TIMBER, Shape::Box);
        for i in 0..4 {
            let y = 0.18 + i as f32 * 0.4;
            for (j, c) in [self.accent, OAK, TILE].into_iter().enumerate() {
                let r = Rect(x - 0.05, z + (j as f32 - 1.) * 0.5, 0.34, 0.43);
                if books {
                    self.part(r, y, 0.31, c, Shape::Box);
                } else {
                    self.part(r, y, 0.24, c, Shape::Drum);
                }
            }
            self.part(Rect(x, z, 0.52, 1.64), y + 0.34, 0.06, OAK, Shape::Box);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_clearance_and_furniture() {
        let mut plates = 0;
        let mut contents: Vec<Rect> = Vec::new();
        for h in (-62..62).flat_map(|i| (-50..50).flat_map(move |j| settlement::lots(i, j))) {
            if !h.modern() || h.landmark().is_some() {
                continue;
            }
            let l = h.layout();
            for f in 0..h.floors {
                let Rect(cx, cz, w, d) = h.plate(f);
                let rise = h.rise(f);
                contents.clear();
                visit(*h, f, |item| {
                    let r @ Rect(x, z, a, b) = item.rect;
                    assert!(
                        a > 0.
                            && b > 0.
                            && item.height > 0.
                            && item.base >= 0.
                            && item.base + item.height <= rise + 0.001,
                        "{h:?} {f} {r:?}"
                    );
                    assert!(
                        (x - cx).abs() + a / 2. <= w / 2. && (z - cz).abs() + b / 2. <= d / 2.,
                        "{h:?} {f} {r:?}"
                    );
                    if !item.solid {
                        return;
                    }
                    assert!(
                        !r.hits(l.service.0, l.service.1)
                            && (x - l.entry).abs() - a / 2. >= 0.8
                            && z - b / 2. >= cz - d / 2. + 3.2,
                        "{h:?} {f} {r:?}"
                    );
                    for core in [l.lift, l.stair].into_iter().flatten() {
                        assert!(
                            (x - core.0).abs() - (a + core.2) / 2. >= 1.4,
                            "{h:?} {f} {r:?}"
                        );
                    }
                    // Wall joins may overlap. Free-standing furniture may not.
                    if a > 0.2 && b > 0.2 {
                        for other in &contents {
                            assert!(
                                (x - other.0).abs() + 0.001 >= (a + other.2) / 2.
                                    || (z - other.1).abs() + 0.001 >= (b + other.3) / 2.,
                                "{h:?} {f} {} {r:?} {other:?}",
                                h.purpose(f)
                            );
                        }
                        contents.push(r);
                    }
                });
                assert!(!contents.is_empty(), "{h:?} {f}");
                plates += 1;
            }
        }
        assert!(plates > 0);
        eprintln!("checked {plates} ordinary plates");
    }
}
