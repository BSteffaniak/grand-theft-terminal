//! Local coordinates: front is -Z. Each floor pairs a public room with a
//! second use across the hall. Only the door frames and circulation are fixed.
use super::{House, Rect, STOREY, zone};
use crate::model::{Block, Pos, Shape};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Room {
    Kitchen,
    Bedroom,
    Lounge,
    Oven,
    Shop,
    Waiting,
    Desks,
    Stacks,
    Classroom,
    Workshop,
    Freight,
    Freezer,
    Nursery,
    Dorm,
    Gallery,
    Lab,
    Dining,
    Garage,
}
use Room::*;

type Plan = (&'static str, Room, Room);
const FLAT: Plan = ("Courtyard apartment", Lounge, Bedroom);
const INN: Plan = ("Guest suites", Bedroom, Lounge);
const OFFICE: Plan = ("Dispatch office", Desks, Stacks);
const DEPOT: Plan = ("Freight depot", Freight, Workshop);
const GARDEN: Plan = ("Plant nursery", Shop, Nursery);
const SCHOOL: Plan = ("Classrooms", Classroom, Classroom);
const STUDIO: Plan = ("Design studio", Gallery, Desks);
const DINER: Plan = ("Canteen", Dining, Kitchen);

impl House {
    pub(super) fn purpose(self, f: i32) -> &'static str {
        self.plan(f).0
    }

    fn plan(self, f: i32) -> Plan {
        let Pos { x, y, z } = self.c;
        let top = f == self.floors - 1;
        // The twelve authored elevations and the outlying stamp-tour stops.
        match (x as i32, z as i32, f) {
            (-4487, 3371, 0) => return ("Cloudline Inn", Dining, Kitchen),
            (2301, 3325, 0) => return ("Divide Observatory", Gallery, Lab),
            (-3852, -3102, 0) => return ("Cape Signal House", Workshop, Desks),
            (-44, -3510, 0) => return ("Gorge Rescue Lodge", Garage, Waiting),
            (24, 27, 0) => return ("First Rise Bakery", Oven, Kitchen),
            (24, 27, 5) => return ("Home apartment", Kitchen, Bedroom),
            (104, 27, _) => return ("Alley flats", Lounge, Kitchen),
            (-56, 27, _) => return ("Gallery tenement", Kitchen, Dorm),
            (184, 27, _) => return ("Garden terrace", Lounge, Nursery),
            (-456, 27, 0) => return ("Brine Hall", Waiting, Freight),
            (-376, 27, _) => return ("Canal cold store", Freezer, Freight),
            (-536, 27, 0) => return ("Grain exchange", Shop, Freight),
            (-296, 27, _) => return ("Customs", Waiting, Desks),
            (504, 27, 0) => return ("Market arcade", Shop, Waiting),
            (504, 27, _) if top => return ("Observatory", Gallery, Lab),
            (424, 27, 0) => return ("Fork Hotel lobby", Waiting, Lounge),
            (424, 27, _) => return INN,
            (584, 27, _) => return SCHOOL,
            (664, 27, _) if top => return ("Lookout cafe", Dining, Gallery),
            (664, 27, _) => return ("Parking deck", Garage, Garage),
            (-936, 27, 0) => return ("Hook Nine", Freight, Desks),
            (-2856, 27, 0) => return ("Boxcar Row", Workshop, Garage),
            (1464, 27, 0) => return ("Fir Lookout", Gallery, Nursery),
            (-1896, -933, 0) => return ("Gull Rotor", Lab, Workshop),
            (-456, -933, 0) => return ("Lock Arcade", Shop, Gallery),
            (984, -933, 0) => return ("Prism Link", Desks, Freight),
            (1944, -933, 0) => return ("Lap Bell", Garage, Desks),
            _ => {}
        }
        let variant = (self.seed ^ (self.seed >> 12)).wrapping_add(f as u32) as usize % 3;
        if y >= 70. {
            return if f == 0 {
                [
                    ("Mountain refuge", Dining, Dorm),
                    ("Trail outfitter", Shop, Workshop),
                    ("Ranger station", Desks, Garage),
                    ("Fire lookout", Lab, Dorm),
                    ("Climbing school", Classroom, Garage),
                    ("Summit cafe", Dining, Kitchen),
                    ("Ski workshop", Workshop, Freight),
                    ("Alpine museum", Gallery, Stacks),
                    ("Summit lodge", Lounge, Bedroom),
                ][self.seed.rotate_left(5) as usize % 9]
            } else if top {
                ("Weather station", Lab, Desks)
            } else {
                ("Climbers' bunks", Dorm, Dorm)
            };
        }
        if x.hypot(z) >= 1300. && z.abs() >= 220. && (z + 960.).abs() >= 185. {
            return if f == 0 {
                [
                    ("Farm shop", Shop, Nursery),
                    ("Dairy", Freezer, Kitchen),
                    ("Equipment barn", Garage, Workshop),
                    ("Farm kitchen", Kitchen, Dining),
                    ("Orchard store", Shop, Freight),
                    ("Plant centre", Nursery, Waiting),
                    ("Field laboratory", Lab, Nursery),
                    ("Sawmill", Workshop, Freight),
                    ("Roadhouse", Lounge, Dining),
                ][self.seed.rotate_left(5) as usize % 9]
            } else {
                [
                    ("Farmhouse", Kitchen, Bedroom),
                    ("Seed loft", Nursery, Freight),
                    FLAT,
                ][variant]
            };
        }
        // Most frontages provide everyday neighbourhood services; the
        // remaining lots specialise in the district's main industry.
        if f == 0 && self.seed.rotate_left(9) % 5 < 3 {
            let shops = [
                ("Tailor", Shop, Workshop),
                ("Bakery", Oven, Shop),
                ("Cycle repair", Workshop, Garage),
                ("Family practice", Waiting, Lab),
                ("Dance school", Waiting, Classroom),
                ("Post office", Desks, Freight),
                ("Greengrocer", Shop, Nursery),
                ("Hardware store", Shop, Stacks),
                ("Tea room", Dining, Kitchen),
                ("Library", Stacks, Lounge),
                ("Photo studio", Gallery, Lab),
                ("Barber", Waiting, Lounge),
                ("Guesthouse", Desks, Bedroom),
                ("Music school", Classroom, Desks),
                ("Ceramics studio", Gallery, Workshop),
                ("Delicatessen", Shop, Freezer),
            ];
            return shops[(self.seed.rotate_left(17) as usize) % shops.len()];
        }
        let district = zone(x, z);
        if f > 0 {
            return match district {
                0 | 1 | 6 => [OFFICE, ("Crew quarters", Dorm, Kitchen), DEPOT],
                4 | 8 => [STUDIO, INN, ("Research lab", Lab, Desks)],
                5 => [GARDEN, FLAT, INN],
                _ => [FLAT, ("Reading room", Stacks, Lounge), STUDIO],
            }[variant];
        }
        match district {
            0 => [
                ("Rail workshop", Workshop, Freight),
                OFFICE,
                ("Railway hotel", Waiting, Dorm),
            ][variant],
            1 => [
                ("Dock warehouse", Freight, Freezer),
                DINER,
                ("Boatwright", Workshop, Shop),
            ][variant],
            2 => [
                ("Wholesale hall", Shop, Stacks),
                ("Coffee house", Dining, Kitchen),
                ("Print shop", Workshop, Desks),
            ][variant],
            3 => [DINER, GARDEN, ("Corner grocer", Shop, Freezer)][variant],
            4 => [
                ("Exhibition hall", Gallery, Waiting),
                ("Supper club", Dining, Kitchen),
                ("Bookshop", Shop, Stacks),
            ][variant],
            5 => ("Forestry station", Nursery, Workshop),
            6 => ("Ferry terminal", Waiting, Dining),
            7 => ("Antiques showroom", Gallery, Shop),
            8 => ("Glassworks", Gallery, Workshop),
            _ => ("Pit garage", Garage, Workshop),
        }
    }
}

// Each fixture has a solid base. Decoration sits on that same footprint;
// there is no second set of coordinates for the collision path to drift from.
#[derive(Clone, Copy)]
enum Finish {
    Plain,
    Quilt,
    Bread,
    Leaves,
    Monitor,
    Books,
    Motor,
    Sculpture,
    Lamp,
}
use Finish::*;

fn layout(h: House, f: i32, mut put: impl FnMut(Rect, f32, u32, Finish)) {
    const WOOD: u32 = 0x95623f;
    const IRON: u32 = 0x485961;
    const LINEN: u32 = 0xd7c6a7;
    const TILE: u32 = 0x88aba8;
    if h.service(f) {
        // Jambs, lock cabinet and return wall. Never allow a shortcut around
        // the locked door, even when the adjacent bay is an open hall.
        put(Rect(6.5, 4.5, 3., 0.16), STOREY, 0x72848a, Plain);
        put(Rect(11., 4.5, 2., 0.16), STOREY, 0x72848a, Plain);
        put(Rect(6.5, 7.5, 1.8, 1.), 1.35, 0x698a8b, Plain);
    }
    let (_, front, rear) = h.plan(f);
    for (s, room) in [(-1., front), (1., rear)] {
        let mut part = |x, z, w, d, y, c, finish| put(Rect(x, s * z, w, d), y, c, finish);
        // The central sliding doors always have a pocket on either side.
        // Enclosed rooms have long returns; public halls spill out to the
        // stair aisle, and the workshops have a short sound baffle instead.
        let (west, east, paint) = match room {
            Bedroom | Dorm | Kitchen => (7., 7., 0xc7ae94),
            Lounge | Dining | Oven => (3., 7., 0xc88b63),
            Lab | Freezer | Classroom => (7., 4., 0x88a6b2),
            Stacks | Desks | Shop => (1.8, 3., 0x81938c),
            Workshop | Freight => (4., 1., 0x717f85),
            Gallery | Nursery | Waiting | Garage => (0., 0., 0xb2ab96),
        };
        part(-2.65, 2., 2.7, 0.16, STOREY, paint, Plain);
        part(3.15, 2., 3.7, 0.16, STOREY, paint, Plain);
        if west > 0. {
            part(-4., 2. + west / 2., 0.16, west, STOREY, paint, Plain);
        }
        if east > 0. {
            part(5., 2. + east / 2., 0.16, east, STOREY, paint, Plain);
        }
        if s > 0. && h.service(f) && east < 7. {
            let start = (2.0_f32 + east).max(4.5);
            part(
                5.,
                (9. + start) / 2.,
                0.16,
                9. - start,
                STOREY,
                0x72848a,
                Plain,
            );
        }
        // The bays beyond the lift are not part of the main through route.
        // Give public buildings a side destination and quiet floors a snug.
        // On service floors the entire rear bay belongs to the lock cabinet.
        if s < 0. || !h.service(f) {
            match room {
                Workshop | Garage | Freight | Freezer => {
                    part(10.5, 7., 1.6, 3., 1.3, IRON, Motor);
                    part(7., 8., 2., 1., 1.6, WOOD, Plain);
                }
                Bedroom | Dorm | Lounge | Dining => {
                    part(8.5, 8., 4.2, 1., 0.5, TILE, Quilt);
                    part(10.3, 6., 0.9, 0.9, 0.67, WOOD, Lamp);
                }
                Lab | Desks | Classroom | Stacks => {
                    // Side study with an opening toward the lift landing.
                    part(7.5, 7.1, 0.16, 3.8, 2.7, paint, Plain);
                    part(9.6, 8., 3.2, 1., 0.82, WOOD, Monitor);
                }
                Gallery | Nursery | Waiting => {
                    part(
                        9.,
                        7.,
                        2.,
                        1.6,
                        0.72,
                        LINEN,
                        if room == Gallery { Sculpture } else { Leaves },
                    );
                }
                Oven | Kitchen | Shop => {
                    part(8.5, 7., 4.5, 1., 1., WOOD, Bread);
                    part(10.4, 5.7, 0.7, 1.6, 1., WOOD, Plain);
                }
            }
        }
        match room {
            Bedroom => {
                part(-2.65, 5., 2.7, 0.16, 2.7, paint, Plain);
                part(-3.15, 3.5, 1.1, 2., 2.3, WOOD, Plain);
                part(3., 6.5, 2.1, 2.6, 0.52, 0x50758c, Quilt);
                part(1.45, 7.35, 0.7, 0.8, 0.6, WOOD, Lamp);
            }
            Lounge => {
                part(-2.5, 5., 1.25, 3.6, 0.5, 0x987052, Quilt);
                part(3., 6.5, 2.4, 0.85, 0.7, WOOD, Monitor);
                part(3.85, 3.5, 1.3, 1.3, 0.65, 0x9d5343, Leaves);
            }
            Kitchen => {
                part(-3.25, 5.5, 1., 5.5, 1., TILE, Plain);
                part(-1.95, 7.75, 1.6, 1., 2.25, LINEN, Plain);
                part(3., 6.5, 2.8, 1.5, 0.85, WOOD, Bread);
                part(3., 5.1, 2.3, 0.5, 0.46, WOOD, Plain);
            }
            Oven => {
                part(-2.85, 6.6, 2., 2.5, 1.65, 0xa34e32, Plain);
                part(-2.85, 5.1, 2., 0.5, 0.8, IRON, Bread);
                part(2., 5.6, 1., 4.5, 1., WOOD, Bread);
                part(3.6, 6.5, 2.2, 1., 1., WOOD, Bread);
            }
            Shop => {
                for x in [-2.5, 3.] {
                    part(x, 6.1, 1., 4.3, 1.15, WOOD, Books);
                }
                part(3.5, 2.85, 2.6, 1., 0.94, IRON, Monitor);
            }
            Waiting => {
                for z in [3.5, 5., 6.5] {
                    part(3., z, 3., 0.64, 0.48, 0x537e86, Plain);
                    part(3., z + 0.38, 3., 0.12, 1., IRON, Plain);
                }
                part(-3., 6., 1.2, 1.2, 0.8, LINEN, Leaves);
            }
            Desks => {
                for x in [-2.55, 3.] {
                    for z in [3.65, 6.5] {
                        part(x, z, 2.1, 0.85, 0.78, WOOD, Monitor);
                        part(x, z + 0.95, 0.64, 0.64, 0.53, IRON, Plain);
                    }
                }
            }
            Stacks => {
                for z in [3.8, 6.5] {
                    part(3., z, 3.2, 0.7, 1.96, WOOD, Books);
                }
                part(-2.75, 5.5, 0.78, 5.5, 1.96, WOOD, Books);
            }
            Classroom => {
                part(-3.6, 5.5, 0.22, 4.4, 2.35, 0x30493e, Plain);
                part(-2.15, 4., 1., 2., 0.93, WOOD, Books);
                for x in [1.6, 3.5] {
                    for z in [3.5, 5., 6.5] {
                        part(x, z, 1.2, 0.63, 0.75, 0xb99358, Plain);
                    }
                }
            }
            Workshop => {
                part(-2.7, 4.4, 2., 1.3, 0.9, IRON, Motor);
                part(-2.7, 7., 2., 1.3, 0.9, IRON, Motor);
                part(3., 5.65, 1.6, 4.8, 0.8, 0xb36e37, Motor);
            }
            Freight => {
                for (x, z, y) in [
                    (-2.7, 3.8, 1.6),
                    (-2.7, 6., 2.5),
                    (-2.7, 8., 1.2),
                    (3., 6.5, 1.9),
                    (1.65, 4., 0.9),
                ] {
                    part(x, z, 1.8, 1.7, y, 0xa77b49, Plain);
                }
            }
            Freezer => {
                for x in [-3.15, 3.] {
                    part(x, 5.4, 1.25, 5.75, 2.6, 0x8ab4c4, Plain);
                }
                part(1.55, 3.5, 1., 1., 1.05, IRON, Monitor);
            }
            Nursery => {
                for z in [3.3, 5., 6.7, 8.2] {
                    part(-2.5, z, 2.2, 0.85, 0.54, 0x96583b, Leaves);
                    part(3., z, 3., 0.85, 0.54, 0x96583b, Leaves);
                }
            }
            Dorm => {
                for x in [-2.55, 3.] {
                    for z in [3.7, 6.5] {
                        part(x, z, 2.35, 1.27, 0.52, 0x547d78, Quilt);
                    }
                }
                part(1.05, 3.7, 0.45, 2.6, 1.7, WOOD, Plain);
            }
            Gallery => {
                part(-3.35, 5.6, 0.22, 3.8, 2.85, LINEN, Plain);
                part(-1.9, 5., 1., 1., 0.9, IRON, Sculpture);
                part(3., 6.5, 1.45, 1.45, 1.15, LINEN, Sculpture);
                part(4., 3.5, 0.85, 0.85, 0.8, WOOD, Sculpture);
            }
            Lab => {
                part(-2.6, 5., 1.6, 4.8, 0.92, TILE, Monitor);
                part(3., 6.5, 2.6, 2.6, 0.58, IRON, Sculpture);
                part(3., 3.2, 2.6, 1., 1., LINEN, Monitor);
            }
            Dining => {
                for (x, z) in [(-2.5, 4.1), (-2.5, 7.1), (3., 6.5)] {
                    part(x, z, 1.5, 1.3, 0.8, WOOD, Lamp);
                    for dx in [-1.05, 1.05] {
                        part(x + dx, z, 0.54, 0.54, 0.5, 0x9c503f, Plain);
                    }
                }
            }
            Garage => {
                for x in [-3.4, 3.] {
                    part(x, 6.5, 0.55, 0.55, STOREY, 0xe3ae46, Plain);
                    part(x, 3.25, 0.55, 0.55, STOREY, 0xe3ae46, Plain);
                }
                part(4.25, 5., 0.7, 1.5, 1.5, IRON, Motor);
            }
        }
    }
}

pub(super) fn rooms(h: House, f: i32, mut emit: impl FnMut(Rect, f32, u32)) {
    layout(h, f, |r, y, c, _| emit(r, y, c));
}

/// Same unrotated frame as the shell. A street-facing rotation, if needed,
/// applies to the whole interior once it has been assembled.
pub(super) fn details(h: House, f: i32, out: &mut Vec<Block>) {
    use Shape::{Bevel, Column, Dome, Drum, Spire, Vault};
    layout(h, f, |Rect(x, z, w, d), base, _, finish| {
        let mut top = |shape, dx, dy, dz, width, height, depth, color| {
            let p = Pos::new(
                h.c.x + x + dx,
                h.y(f) + base + dy + height * 0.5,
                h.c.z + z + dz,
            );
            out.push(Block::new(p, width, height, depth, color).shaped(shape));
        };
        match finish {
            Plain => (),
            Quilt => {
                top(Bevel, 0., 0., 0., w, 0.16, d, 0x6a969c);
                top(
                    Bevel,
                    0.,
                    0.16,
                    d * 0.32,
                    w * 0.72,
                    0.17,
                    d * 0.25,
                    0xffedd4,
                );
            }
            Bread => {
                for i in [-1., 0., 1.] {
                    top(
                        Vault,
                        i * w * 0.29,
                        0.,
                        0.,
                        w * 0.23,
                        0.17,
                        d.min(0.48),
                        0xe5a84c,
                    );
                }
            }
            Leaves => {
                for i in [-1., 1.] {
                    top(
                        Dome,
                        i * w * 0.23,
                        0.,
                        0.,
                        w * 0.44,
                        0.7 + i * 0.18,
                        d * 0.85,
                        if i > 0. { 0x519853 } else { 0x96b762 },
                    );
                }
            }
            Monitor => {
                top(Column, 0., 0., 0., 0.12, 0.2, 0.12, 0x313841);
                top(Bevel, 0., 0.2, 0., 0.84, 0.52, 0.14, 0x24435c);
                top(
                    Shape::Box,
                    0.,
                    0.24,
                    -z.signum() * 0.075,
                    0.74,
                    0.44,
                    0.02,
                    0x79d5da,
                );
            }
            Books => {
                for (i, c) in [0xa0513e, 0x498c90, 0xe6be62, 0x756591]
                    .into_iter()
                    .enumerate()
                {
                    top(
                        Shape::Box,
                        (i as f32 - 1.5) * w * 0.22,
                        0.,
                        0.,
                        w * 0.2,
                        0.35 + (i % 2) as f32 * 0.16,
                        d.min(0.44),
                        c,
                    );
                }
            }
            Motor => {
                top(Drum, 0., 0., 0., w.min(0.95), 0.56, d.min(0.95), 0x323d44);
                top(Drum, 0., 0.56, 0., 0.47, 0.16, 0.47, 0xe59a39);
            }
            Sculpture => {
                top(Column, 0., 0., 0., 0.43, 0.5, 0.43, 0x577581);
                top(Spire, 0., 0.5, 0., w.min(1.1), 1.05, d.min(1.1), 0xe3aa56);
            }
            Lamp => {
                top(Column, 0., 0., 0., 0.08, 0.44, 0.08, 0x8b6340);
                top(Dome, 0., 0.44, 0., 0.48, 0.24, 0.48, 0xffcb77);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::super::{houses, nearby, spawn, verify_plan};
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn authored_and_outlying_uses() {
        let home = nearby(spawn()).unwrap();
        assert_eq!(home.purpose(0), "First Rise Bakery");
        assert_eq!(home.purpose(5), "Home apartment");
        let market = nearby(Pos::new(504., 0., 27.)).unwrap();
        assert_eq!(market.purpose(0), "Market arcade");
        assert_eq!(market.purpose(market.floors - 1), "Observatory");
        let farm = House {
            c: Pos::new(2200., 5., 2130.),
            seed: 0,
            ..home
        };
        assert_eq!(farm.purpose(0), "Farm shop");
        let peak = House {
            c: Pos::new(2200., 125., 2130.),
            ..farm
        };
        assert_eq!(peak.purpose(0), "Mountain refuge");
        assert_eq!(peak.purpose(peak.floors - 1), "Weather station");
    }

    #[test]
    fn verify_entrances_and_routes() {
        let mut checked = HashSet::new();
        for i in -62..62 {
            for j in -50..50 {
                houses(i, j, |h| {
                    for f in 0..h.floors {
                        let name = h.purpose(f);
                        if checked.insert((name, f == 0, h.service(f))) {
                            assert!(verify_plan(h, f), "{name} {h:?} floor {f}");
                        }
                    }
                });
            }
        }
    }

    #[test]
    fn real_floor_plans_keep_routes_and_have_distinct_footprints() {
        let mut checked = HashSet::new();
        let mut footprints = HashSet::new();
        for i in -62..62 {
            for j in -50..50 {
                houses(i, j, |h| {
                    for f in 0..h.floors {
                        let name = h.purpose(f);
                        if !checked.insert((name, f == 0, h.service(f))) {
                            continue;
                        }
                        let mut solids = Vec::new();
                        rooms(h, f, |r, y, _| {
                            assert!(r.2 > 0. && r.3 > 0. && y > 0. && y <= STOREY);
                            assert!(r.0.abs() + r.2 / 2. <= 12. && r.1.abs() + r.3 / 2. <= 9.);
                            solids.push(r);
                        });
                        // Sweep the furnished routes independent of the exterior
                        // grade, with extra clearance on the two main axes.
                        let clear = |x, z| !solids.iter().any(|r| r.hits(x, z));
                        for k in -64..=64 {
                            let t = k as f32 / 8.;
                            for offset in [-0.35, 0., 0.35] {
                                assert!(clear(offset, t), "{name}: room aisle at {offset},{t}");
                                if t.abs() <= 6. {
                                    assert!(clear(t, offset), "{name}: corridor at {t},{offset}");
                                }
                            }
                        }
                        if h.service(f) {
                            for k in 0..=32 {
                                let z = 4.5 + k as f32 / 8.;
                                assert!(!clear(5., z), "{name}: open side of locked room at {z}");
                            }
                        }
                        let mut mesh = Vec::new();
                        details(h, f, &mut mesh);
                        for b in mesh {
                            assert!(b.pos.y + b.size.y * 0.5 < h.y(f + 1), "{name} {b:?}");
                            assert!(
                                solids
                                    .iter()
                                    .any(|r| r.hits(b.pos.x - h.c.x, b.pos.z - h.c.z)),
                                "{name} floating detail {b:?}"
                            );
                        }
                        // Sample actual collision occupancy, ignoring paint and height.
                        let mut mask = Vec::new();
                        for x in -10..=10 {
                            for z in -16..=16 {
                                mask.push(
                                    solids.iter().any(|r| r.hits(x as f32 / 2., z as f32 / 2.)),
                                );
                            }
                        }
                        footprints.insert(mask);
                    }
                });
            }
        }
        assert!(
            footprints.len() >= 20,
            "only {} footprints",
            footprints.len()
        );
    }
}
