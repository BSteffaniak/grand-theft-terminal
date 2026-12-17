//! Historic floors are unscaled metres, front toward -Z. Keep the sliding
//! doors, stair circuit, lift approach and service interlock in the shell's frame.
mod cliffs;
use super::{House, Rect, STOREY, Style, neighborhood};
use crate::model::{Block, Pos, Shape};
pub(super) use cliffs::Foyer;

/// A single commission per address, independent of floor, room plan and
/// neighbourhood. Keep the local plaster and slab colours as a through line
/// to the street; change the fitted materials, not the building shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Collection {
    Joinery,
    Streamline,
    Foundry,
    Conservatory,
}

impl Collection {
    pub(super) fn at(h: House) -> Self {
        // Purpose, core side and floor plans already use low bits of the
        // parcel seed. Mix before taking high bits to avoid matching them.
        match h.seed.wrapping_mul(0x85eb_ca6b) >> 30 {
            0 => Self::Joinery,
            1 => Self::Streamline,
            2 => Self::Foundry,
            _ => Self::Conservatory,
        }
    }

    pub(super) fn palette(self, s: Style) -> Style {
        let [trim, wood, accent, ceiling] = match self {
            Self::Joinery => [0x482e2c, 0x8b4a2e, 0xe5b351, 0xffe3b1],
            Self::Streamline => [0x183b5c, 0xe7e2cd, 0x369fd0, 0xe6f6ff],
            Self::Foundry => [0x27343e, 0x975535, 0xf47838, 0x9eaeb0],
            Self::Conservatory => [0x255444, 0xd3aa73, 0x83ae46, 0xf5f4ce],
        };
        Style {
            trim,
            wood,
            accent,
            ceiling,
            ..s
        }
    }
}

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
    TeaHouse,
    Apothecary,
    Printworks,
    Guildhall,
    Reception,
    Boardroom,
    TradingFloor,
    Clinic,
    Produce,
}
use Room::*;

type Plan = (&'static str, Room, Room);
const FLAT: Plan = ("Courtyard apartment", Lounge, Bedroom);
const INN: Plan = ("Guest suites", Bedroom, Lounge);
const OFFICE: Plan = ("Dispatch office", Desks, Stacks);
const READING: Plan = ("Reading room", Stacks, Lounge);
const MERCHANT: Plan = ("Merchant flat", Kitchen, Bedroom);
const CLINIC: Plan = ("Family practice", Waiting, Clinic);
const MEETING: Plan = ("Conference suites", Boardroom, Lounge);
const RESEARCH: Plan = ("Research lab", Lab, Desks);
const GARDEN: Plan = ("Plant nursery", Shop, Nursery);
const SCHOOL: Plan = ("Classrooms", Classroom, Classroom);
const STUDIO: Plan = ("Design studio", Gallery, Desks);
const DINER: Plan = ("Canteen", Dining, Kitchen);

impl House {
    pub(super) fn purpose(self, f: i32) -> &'static str {
        if self.modern() {
            if let Some(site) = self.landmark() {
                return site.name();
            }
            // A single storey always has the Home layout, even on a
            // commercial street with no upper residential tenancy.
            if self.floors == 1 {
                return if neighborhood(self.c) == "Garden Belt" {
                    "Farmhouse"
                } else {
                    "Single-storey home"
                };
            }
        }
        // The street tenancy selects the building family. Upper tenancies
        // supply fitout's per-floor specializations, not a second layout lookup.
        self.plan(f).0
    }

    fn plan(self, f: i32) -> Plan {
        let Pos { x, z, .. } = self.c;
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
            (-4487, 3371, _) => return INN,
            (2301, 3325, _) => return ("Weather station", Lab, Desks),
            (-3852, -3102, _) => return ("Signal watch", Desks, Dorm),
            (-44, -3510, _) => return ("Rescue quarters", Dorm, Kitchen),
            (24, 27, _) => return FLAT,
            (-456, 27, _) | (-936, 27, _) | (-2856, 27, _) => return OFFICE,
            (-536, 27, _) => return ("Grain loft", Freight, Stacks),
            (504, 27, _) => return ("Market offices", Desks, Boardroom),
            (1464, 27, _) | (-1896, -933, _) => return RESEARCH,
            (-456, -933, _) => return ("Restoration studio", Workshop, Gallery),
            (984, -933, _) => return OFFICE,
            (1944, -933, _) => return ("Race control", TradingFloor, Boardroom),
            _ => {}
        }
        // Choose a tenancy once per address. The storefront, work floors
        // and living quarters belong together; only their order uses f.
        let key = (self.seed ^ (self.seed >> 12)).rotate_left(5) as usize;
        // A full trading or banquet floor needs both frontage and depth.
        // A deep, narrow shophouse still has only one public bay.
        let compact = self.sx < 1. || self.sz < 1. || self.sx * self.sz < 1.08;
        let broad = !compact && self.sx >= 1.1 && self.sz >= 1.05;
        let tower = self.floors >= 6;
        let (street, work, crown) = match neighborhood(self.c) {
            "Chinatown" => {
                if broad && key.is_multiple_of(3) {
                    (
                        ("Banquet house", TeaHouse, Kitchen),
                        ("Private dining", Dining, TeaHouse),
                        ("Association hall", Guildhall, Boardroom),
                    )
                } else {
                    let shops = [
                        (
                            ("Tea room", TeaHouse, Kitchen),
                            ("Tea merchants", Apothecary, Stacks),
                        ),
                        (
                            ("Supper club", TeaHouse, Kitchen),
                            ("Private dining", Dining, TeaHouse),
                        ),
                        (("Herbal pharmacy", Apothecary, Clinic), CLINIC),
                        (
                            ("Greengrocer", Produce, Freezer),
                            ("Produce office", Desks, Stacks),
                        ),
                        (("Bakery", Oven, Shop), ("Bakers' kitchen", Kitchen, Dining)),
                        (
                            ("Print shop", Printworks, Shop),
                            ("Newspaper office", Desks, Printworks),
                        ),
                        (
                            ("Tailor", Shop, Workshop),
                            ("Cutting room", Workshop, Stacks),
                        ),
                    ];
                    let (ground, trade) = shops[key % shops.len()];
                    (ground, if compact { MERCHANT } else { trade }, MERCHANT)
                }
            }
            "Old Town" => {
                if !compact && key.is_multiple_of(4) {
                    (
                        ("Town hall", Reception, Guildhall),
                        ("Civic records", Stacks, Desks),
                        ("Council chamber", Guildhall, Boardroom),
                    )
                } else {
                    [
                        (
                            ("Bookshop", Shop, Stacks),
                            ("Bindery", Printworks, Workshop),
                            MERCHANT,
                        ),
                        (("Coffee house", Dining, Kitchen), INN, INN),
                        (
                            ("Antiques showroom", Gallery, Shop),
                            ("Restoration studio", Workshop, Gallery),
                            FLAT,
                        ),
                        (
                            ("Printing museum", Gallery, Printworks),
                            READING,
                            ("Manuscript archive", Stacks, Stacks),
                        ),
                        (("Guesthouse", Reception, Dining), INN, INN),
                        (("Ceramics studio", Gallery, Workshop), STUDIO, FLAT),
                    ][(key / 3) % 6]
                }
            }
            "Exchange" if tower || broad => {
                let lobby = match key % 6 {
                    0 | 1 => ("Exchange lobby", Reception, Waiting),
                    2 => ("Coffee house", Dining, Kitchen),
                    3 => ("Canteen", Dining, Kitchen),
                    4 => CLINIC,
                    _ => ("Bank branch", Reception, Desks),
                };
                let offices = if f == 1 && broad && !matches!(lobby.1, Waiting) {
                    ("Trading floor", TradingFloor, TradingFloor)
                } else if tower && f == self.floors - 2 {
                    MEETING
                } else if compact {
                    ("Private offices", Desks, Boardroom)
                } else {
                    ("Open plan offices", Desks, TradingFloor)
                };
                (lobby, offices, ("Executive floor", Reception, Boardroom))
            }
            "Exchange" => [
                (("Post office", Reception, Freight), OFFICE, OFFICE),
                (CLINIC, ("Consulting rooms", Clinic, Desks), OFFICE),
                (DINER, ("Accountants", Desks, Stacks), MEETING),
                (("Copy centre", Printworks, Shop), STUDIO, MEETING),
            ][key % 4],
            "University" if compact => (
                DINER,
                ("Student rooms", Dorm, Kitchen),
                ("Study loft", Stacks, Desks),
            ),
            "University" => [
                (
                    ("University library", Reception, Stacks),
                    READING,
                    ("Special collections", Gallery, Stacks),
                ),
                (
                    ("Science faculty", Gallery, Classroom),
                    RESEARCH,
                    ("Faculty offices", Desks, Boardroom),
                ),
                (
                    ("Lecture hall", Guildhall, Classroom),
                    SCHOOL,
                    ("Seminar rooms", Boardroom, Classroom),
                ),
                (
                    ("Residence hall", Reception, Dining),
                    ("Student rooms", Dorm, Kitchen),
                    ("Common room", Lounge, Kitchen),
                ),
            ][key % 4],
            "Garden Belt" => {
                let street = [
                    GARDEN,
                    ("Corner grocer", Produce, Freezer),
                    CLINIC,
                    ("Bakery", Oven, Shop),
                    ("Florist", Nursery, Shop),
                    ("Community centre", Guildhall, Kitchen),
                ][key % 6];
                (
                    street,
                    FLAT,
                    if compact {
                        FLAT
                    } else {
                        ("Garden apartment", Nursery, Bedroom)
                    },
                )
            }
            "Docklands" if compact => [
                (("Boatwright", Workshop, Shop), OFFICE, MERCHANT),
                (
                    DINER,
                    ("Crew quarters", Dorm, Kitchen),
                    ("Crew quarters", Dorm, Kitchen),
                ),
                (("Freight agent", Reception, Stacks), OFFICE, MEETING),
            ][key % 3],
            "Docklands" => [
                (
                    ("Dock warehouse", Freight, Freezer),
                    ("Bonded storage", Freight, Stacks),
                    OFFICE,
                ),
                (
                    ("Rail workshop", Workshop, Freight),
                    ("Parts store", Stacks, Workshop),
                    OFFICE,
                ),
                (
                    ("Ferry terminal", Waiting, Reception),
                    ("Port authority", Desks, Boardroom),
                    ("Harbour watch", TradingFloor, Lounge),
                ),
                (
                    ("Fish market", Produce, Freezer),
                    OFFICE,
                    ("Crew quarters", Dorm, Kitchen),
                ),
            ][key % 4],
            "Hill Country" => {
                let bunks = ("Climbers' bunks", Dorm, Dorm);
                let weather = ("Weather station", Lab, Desks);
                [
                    (("Mountain refuge", Dining, Dorm), bunks, weather),
                    (("Trail outfitter", Shop, Workshop), OFFICE, MERCHANT),
                    (("Ranger station", Desks, Garage), bunks, weather),
                    (("Fire lookout", Lab, Dorm), bunks, weather),
                    (("Climbing school", Classroom, Garage), SCHOOL, bunks),
                    (("Summit cafe", Dining, Kitchen), INN, INN),
                    (("Ski workshop", Workshop, Freight), OFFICE, MERCHANT),
                    (("Alpine museum", Gallery, Stacks), READING, RESEARCH),
                    (("Summit lodge", Lounge, Bedroom), INN, INN),
                ][key % 9]
            }
            "Countryside" => {
                let home = ("Farmhouse", Kitchen, Bedroom);
                let loft = ("Seed loft", Nursery, Freight);
                [
                    (("Farm shop", Produce, Nursery), loft, home),
                    (("Dairy", Freezer, Kitchen), OFFICE, home),
                    (("Equipment barn", Garage, Workshop), loft, home),
                    (("Farm kitchen", Kitchen, Dining), home, home),
                    (("Orchard store", Produce, Freight), loft, home),
                    (("Plant centre", Nursery, Waiting), loft, home),
                    (("Field laboratory", Lab, Nursery), RESEARCH, OFFICE),
                    (("Sawmill", Workshop, Freight), OFFICE, home),
                    (("Roadhouse", Lounge, Dining), INN, INN),
                ][key % 9]
            }
            _ => (DINER, FLAT, FLAT),
        };
        if f == 0 {
            street
        } else if top {
            crown
        } else {
            work
        }
    }
}

// Each fixture has a solid base. Decoration sits on that same footprint;
// there is no second set of coordinates for the collision path to drift from.
#[derive(Clone, Copy)]
enum Finish {
    Plain,
    Hearth,
    Orrery,
    Beacon,
    Stretcher,
    Locker,
    BreadRack,
    Basin,
    Toilet,
    Hob,
    Coverlet,
    Banquette,
    Globe,
    Hopper,
    Quilt,
    Bread,
    Leaves,
    Monitor,
    Books,
    Motor,
    Anemometer,
    Parcel,
    Wheelset,
    Sculpture,
    Lamp,
    TeaSet,
    Jars,
    Fruit,
}
use Finish::*;

const WOOD: u32 = 0x95623f;
const IRON: u32 = 0x485961;
const LINEN: u32 = 0xd7c6a7;
const TILE: u32 = 0x88aba8;

fn layout(h: House, f: i32, mut put: impl FnMut(Rect, f32, u32, Finish)) {
    if h.service(f) {
        // Jambs, lock cabinet and return wall. Never allow a shortcut around
        // the locked door, even when the adjacent bay is an open hall.
        put(Rect(6.5, 4.5, 3., 0.16), STOREY, 0x72848a, Plain);
        put(Rect(11., 4.5, 2., 0.16), STOREY, 0x72848a, Plain);
        put(Rect(6.5, 7.5, 1.8, 1.), 1.35, 0x698a8b, Plain);
    }
    if let Some(foyer) = h.foyer(f) {
        if h.service(f) {
            put(Rect(5., 6.75, 0.16, 4.5), STOREY, IRON, Plain);
        }
        foyer.furnish(put);
        return;
    }
    let (name, front, rear) = h.plan(f);
    for (s, room) in [(-1., front), (1., rear)] {
        let mut part = |x, z, w, d, y, c, finish| put(Rect(x, s * z, w, d), y, c, finish);
        // The central sliding doors always have a pocket on either side.
        // Enclosed rooms have long returns; public halls spill out to the
        // stair aisle, and the workshops have a short sound baffle instead.
        // Keep the three freight offices stacked above their street trades.
        // Each has a different route from dispatch to the records room.
        let records = if s > 0. && !h.modern() && name == OFFICE.0 {
            match (h.c.x as i32, h.c.z as i32) {
                (-936, 27) => Some(Records::Quay),
                (-2856, 27) => Some(Records::Rail),
                (984, -933) => Some(Records::Link),
                _ => None,
            }
        } else {
            None
        };
        let (west, east, paint) = match room {
            Stacks if records.is_some() => (7., 7., 0x81938c),
            // The stair gallery wraps round the ticket island. At the arcade
            // a transverse lane runs between the stalls all the way to the lift.
            Waiting if name == "Brine Hall" => (0., 7., 0x547375),
            Shop if name == "Market arcade" => (0., 0., 0x366c65),
            Freezer if name == "Canal cold store" => (7., 7., 0x88a6b2),
            Lounge if name == "Alley flats" => (7., 7., 0xc88b63),
            Oven if name == "First Rise Bakery" => (3., 1.96, 0xa64b32),
            TeaHouse | Apothecary => (5., 7., 0x934337),
            Guildhall | Printworks => (2.6, 5., 0xa9845d),
            Clinic | Boardroom => (7., 7., 0x93a8a8),
            Reception | TradingFloor | Produce => (0., 2., 0x547375),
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
        // On service floors the entire rear bay belongs to the lock cabinet.
        if name == "Home apartment" && s < 0. {
            // A separate bedsit entered off the lift landing, with a
            // short return screening the bed from the open cabin.
            part(5.5, 5.25, 1., 0.16, STOREY, paint, Plain);
            part(9.55, 5.25, 4.9, 0.16, STOREY, paint, Plain);
            part(7.18, 5.93, 0.16, 1.2, STOREY, paint, Plain);
            part(10.35, 7.32, 1.42, 2.08, 0.32, WOOD, Coverlet);
            part(8.45, 5.72, 2.1, 0.72, 0.84, TILE, Basin);
            part(6.38, 8.26, 2.25, 0.68, 0.74, WOOD, TeaSet);
            part(5.87, 7.42, 0.46, 0.46, 0.45, WOOD, Plain);
        } else if (s < 0. || !h.service(f)) && name != "First Rise Bakery" {
            match room {
                Workshop | Garage | Freight | Freezer | Printworks => {
                    part(10.5, 7., 1.6, 3., 1.3, IRON, Motor);
                    part(7., 8., 2., 1., 1.6, WOOD, Plain);
                }
                Bedroom | Dorm | Lounge | Dining | TeaHouse | Guildhall => {
                    part(8.5, 8., 4.2, 1., 0.5, TILE, Quilt);
                    part(10.3, 6., 0.9, 0.9, 0.67, WOOD, Lamp);
                }
                Lab | Desks | Classroom | Stacks | TradingFloor | Boardroom | Clinic => {
                    // Side study with an opening toward the lift landing.
                    part(7.5, 7.1, 0.16, 3.8, 2.7, paint, Plain);
                    part(9.6, 8., 3.2, 1., 0.82, WOOD, Monitor);
                }
                Gallery | Nursery | Waiting | Reception => {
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
                Produce | Apothecary => {
                    part(
                        8.6,
                        7.6,
                        4.2,
                        1.,
                        1.2,
                        WOOD,
                        if room == Produce { Fruit } else { Jars },
                    );
                }
                Oven | Kitchen | Shop => {
                    part(8.5, 7., 4.5, 1., 1., WOOD, Bread);
                    part(10.4, 5.7, 0.7, 1.6, 1., WOOD, Plain);
                }
            }
        }
        if let Some(records) = records {
            records.furnish(paint, &mut part);
            continue;
        }
        if !h.modern() && h.c.z == 27. && historic_bay(h.c.x as i32, f, s > 0., room, &mut part) {
            continue;
        }
        match room {
            TeaHouse => {
                // Screened booths face a shared tea counter across the aisle.
                for z in [3.7, 6.5] {
                    part(-2.65, z, 1.45, 1., 0.72, 0x723828, TeaSet);
                    for dz in [-0.87, 0.87] {
                        part(-2.65, z + dz, 1.8, 0.49, 0.46, 0xb64835, Plain);
                    }
                }
                part(-2.65, 5.1, 2.6, 0.12, 1.85, 0xb5874e, Plain);
                part(2.9, 6.5, 3., 0.97, 0.98, 0x723828, TeaSet);
                part(4., 4.4, 0.8, 3.2, 1.5, WOOD, Jars);
            }
            Apothecary => {
                // Drawer banks behind a dispensing bench; a separate weighing table.
                for z in [3.4, 4.95, 6.5, 8.05] {
                    part(-3.35, z, 0.85, 1.4, 1.78, WOOD, Jars);
                }
                part(-1.5, 5.5, 0.79, 3.9, 0.98, 0x87482e, Jars);
                part(3., 6.5, 2.3, 1.5, 0.9, TILE, Jars);
                part(3., 3.2, 3., 1., 1.32, WOOD, Books);
            }
            Produce => {
                for z in [3.5, 5., 6.5] {
                    part(3., z, 3., 1.03, 0.68, WOOD, Fruit);
                }
                part(-2.8, 6., 2.2, 0.85, 0.96, IRON, Monitor);
                part(-3.2, 3.8, 1.3, 1.6, 1.2, WOOD, Fruit);
            }
            Printworks => {
                part(-2.6, 5.4, 2., 3.2, 0.9, IRON, Motor);
                part(3., 6.5, 2.8, 1.8, 0.94, WOOD, Books);
                for x in [1.65, 2.85, 4.05] {
                    part(x, 3.3, 0.9, 1.1, 1.48, 0xb39c78, Plain);
                }
            }
            Guildhall => {
                for z in [3.4, 4.95, 6.5] {
                    for x in [-2.55, 3.] {
                        part(x, z, 2.45, 0.58, 0.5, WOOD, Plain);
                    }
                }
                part(-2.5, 8., 2., 0.75, 1.18, WOOD, Books);
                part(3., 8., 2.8, 0.6, 1.7, 0x74452d, Lamp);
            }
            Reception => {
                part(1.85, 5.25, 0.92, 3.5, 1.02, IRON, Monitor);
                part(3.55, 6.5, 2.48, 1., 1.02, IRON, Lamp);
                part(-3.28, 5.4, 1., 4., 0.5, TILE, Quilt);
                part(-1.75, 5.35, 0.87, 1.9, 0.48, WOOD, Books);
            }
            TradingFloor => {
                // Long cable spines carry paired terminals on the larger floors.
                for x in [-2.45, 3.] {
                    for z in [3.7, 6.5] {
                        for dx in [-0.64, 0.64] {
                            part(x + dx, z, 1.23, 1., 0.79, IRON, Monitor);
                        }
                        part(x, z + 0.95, 1.9, 0.52, 0.49, 0x486573, Plain);
                    }
                }
            }
            Boardroom => {
                part(2.9, 5.55, 1.42, 4.1, 0.8, WOOD, Monitor);
                for z in [4., 5.5, 7.] {
                    for x in [1.55, 4.25] {
                        part(x, z, 0.62, 0.68, 0.48, IRON, Plain);
                    }
                }
                part(-3.4, 5.5, 0.4, 4.5, 2.4, 0x35495a, Plain);
                part(-1.9, 4., 1., 1., 1.15, WOOD, Books);
            }
            Clinic => {
                part(-2.75, 6.5, 1.5, 2.35, 0.81, LINEN, Quilt);
                part(-2.65, 4.7, 2.6, 0.14, 2.22, TILE, Plain);
                part(3., 6.5, 2.4, 1., 0.82, LINEN, Monitor);
                part(3.8, 3.3, 1.55, 1., 1.55, TILE, Jars);
            }
            Bedroom if name == INN.0 => {
                // A pair of independently entered 18/25 m² rooms. The
                // shared entry gallery ends at the centre window.
                for (x, jamb) in [(-2.65, -1.17), (3.18, 1.17)] {
                    part(jamb, 2.62, 0.16, 1.08, STOREY, paint, Plain);
                    part(jamb, 6.64, 0.16, 4.72, STOREY, paint, Plain);
                    part(x, 2.56, 2.22, 0.78, 0.74, WOOD, Lamp);
                    part(x, 7.02, 1.5, 2.06, 0.32, WOOD, Coverlet);
                }
                part(4.52, 4.52, 0.68, 2.1, 2.12, WOOD, Plain);
            }
            Bedroom => {
                part(-2.65, 5., 2.7, 0.16, 2.7, paint, Plain);
                part(-3.15, 3.5, 1.1, 2., 2.3, WOOD, Plain);
                part(3., 6.5, 1.65, 2.08, 0.32, WOOD, Coverlet);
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
                part(
                    3.,
                    5.65,
                    1.6,
                    4.8,
                    0.8,
                    0xb36e37,
                    if name == "Boxcar Row" {
                        Wheelset
                    } else {
                        Motor
                    },
                );
            }
            Freight => {
                for (x, z, y) in [
                    (-2.7, 3.8, 1.6),
                    (-2.7, 6., 2.5),
                    (-2.7, 8., 1.2),
                    (3., 6.5, 1.9),
                    (1.65, 4., 0.9),
                ] {
                    part(
                        x,
                        z,
                        1.8,
                        1.7,
                        y,
                        0xa77b49,
                        if matches!(name, "Hook Nine" | "Prism Link") {
                            Parcel
                        } else {
                            Plain
                        },
                    );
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
                part(
                    3.,
                    6.5,
                    2.6,
                    2.6,
                    0.58,
                    IRON,
                    if matches!(name, "Gull Rotor" | "Weather station") {
                        Anemometer
                    } else {
                        Sculpture
                    },
                );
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

enum Records {
    Quay,
    Rail,
    Link,
}

impl Records {
    fn furnish(self, paint: u32, mut part: impl FnMut(f32, f32, f32, f32, f32, u32, Finish)) {
        match self {
            Self::Quay => {
                // Manifest counter on arrival. Turn past its end into the
                // sorting room; a second opening leads to the bound ledgers.
                part(-2.7, 3.12, 2.1, 0.76, 0.92, WOOD, Monitor);
                part(3.05, 3.12, 3., 0.76, 0.92, WOOD, Books);
                part(-2.55, 4.7, 2.9, 0.16, STOREY, paint, Plain);
                part(3.05, 4.7, 3.9, 0.16, STOREY, paint, Plain);
                part(1.1, 5.6, 0.16, 1.64, STOREY, paint, Plain);
                part(1.1, 8.58, 0.16, 0.84, STOREY, paint, Plain);
                part(3.18, 6.5, 2.42, 0.62, 1.12, WOOD, Books);
                part(3.18, 8.32, 2.42, 0.62, 1.12, WOOD, Books);
                part(-2.56, 6.88, 1.95, 1., 0.76, WOOD, Lamp);
                part(-2.56, 7.78, 0.5, 0.5, 0.45, TILE, Plain);
            }
            Self::Rail => {
                // A through passage serves two independent clerks' rooms.
                // The near door opens west for waybills, the far one east
                // for collection, beyond the long run of pigeonholes.
                part(-1.2, 2.36, 0.16, 0.72, STOREY, paint, Plain);
                part(-1.2, 6.68, 0.16, 4.64, STOREY, paint, Plain);
                part(1.3, 4.4, 0.16, 4.8, STOREY, paint, Plain);
                part(1.3, 8.7, 0.16, 0.6, STOREY, paint, Plain);
                part(-2.62, 5.36, 2.15, 0.8, 0.76, WOOD, Monitor);
                part(-2.62, 6.22, 0.5, 0.5, 0.45, TILE, Plain);
                part(-2.62, 8.28, 2.15, 0.58, 1.22, WOOD, Books);
                for z in [2.68, 4.58, 6.48] {
                    part(3.62, z, 2.16, 0.58, 1.32, IRON, Books);
                }
            }
            Self::Link => {
                // Open reference library around a walk-through copying
                // booth. Enter from the lobby side or the window aisle.
                part(-1.24, 5.48, 0.16, 3.12, STOREY, paint, Plain);
                part(-3.46, 3.92, 1.08, 0.16, STOREY, paint, Plain);
                part(-1.72, 7.04, 0.96, 0.16, STOREY, paint, Plain);
                part(-3.42, 5.28, 0.82, 1.32, 0.86, IRON, Motor);
                part(3.08, 4.16, 2.6, 0.82, 0.76, TILE, Monitor);
                part(3.08, 3.24, 0.5, 0.5, 0.45, WOOD, Plain);
                part(3.08, 6.5, 2.6, 0.64, 1.15, WOOD, Books);
                part(3.08, 8.38, 2.6, 0.64, 1.15, WOOD, Books);
            }
        }
    }
}

// The twelve preserved elevations on Bakery Row share door pockets and
// service returns but replace the standard furniture inside selected bays.
fn historic_bay(
    address: i32,
    f: i32,
    rear: bool,
    room: Room,
    mut part: impl FnMut(f32, f32, f32, f32, f32, u32, Finish),
) -> bool {
    match (address, rear) {
        (24, false) if f == 0 => {
            // The oven faces the street; its peel shelf runs into the
            // bread counter. The east opening leads to window booths.
            part(-2.55, 3.2, 2.45, 2.1, 0.89, 0x963f29, Hearth);
            part(-2.55, 4.6, 2.45, 0.7, 0.85, IRON, Bread);
            part(-1.67, 6.34, 0.69, 2.78, 0.96, WOOD, Plain);
            // Street merchandise (places.rs) sits at z=-6.5, bottom 1 m.
            // Keep the cross aisle at -4.75 clear of both counter and rack.
            part(2.82, 5.72, 3.38, 0.6, 0.91, 0x98442e, BreadRack);
            part(3., 6.52, 2.1, 1., 1., WOOD, Plain);
            part(4.42, 3.05, 0.8, 1.85, 1.23, TILE, Jars);
            for x in [7.15, 10.15] {
                part(x, 8.18, 2.1, 0.68, 0.33, WOOD, Banquette);
                part(x, 7.24, 1.58, 0.82, 0.74, WOOD, TeaSet);
                part(x, 6.47, 0.49, 0.49, 0.46, 0xcc5833, Plain);
            }
        }
        (24, true) if f == 0 => {
            // Dough benches and cooling shelves face the scullery.
            part(-2.55, 2.55, 2.56, 0.8, 0.84, TILE, Basin);
            part(-3.43, 5.54, 0.78, 5.16, 0.92, TILE, Plain);
            part(-1.6, 6.04, 0.76, 2.4, 0.86, WOOD, Jars);
            part(3., 6.5, 3.1, 1.17, 0.88, WOOD, Bread);
            part(3., 2.68, 3.1, 0.9, 0.57, IRON, BreadRack);
            part(4.3, 8.19, 1., 1., 0.46, WOOD, Hopper);
        }
        (24, true) => {
            // A 9 x 7 m flat, not a bedroom dependent on the kitchen across
            // the landing. Wet rooms stack above the bakery scullery. The
            // 1.1 m washroom door faces the galley, not the bed or landing.
            part(-1.2, 2.62, 0.2, 1.08, STOREY, 0x54817e, Plain);
            part(-1.2, 4.58, 0.2, 0.64, STOREY, 0x54817e, Plain);
            part(-2.22, 2.55, 1.48, 0.8, 0.84, TILE, Basin);
            part(-3.45, 2.58, 0.64, 0.85, 0.38, LINEN, Toilet);
            part(-2.64, 4.52, 2.4, 0.54, 0.88, TILE, Plain);
            // L-shaped working kitchen and tall pantry inside the door.
            part(1.81, 2.51, 0.85, 0.78, 2.14, LINEN, Plain);
            part(2.97, 2.51, 1.44, 0.78, 0.84, TILE, Basin);
            part(4.28, 2.51, 1.18, 0.78, 0.87, WOOD, Hob);
            part(4.52, 3.85, 0.7, 1.9, 0.9, WOOD, Jars);
            // Full-height crosswall and a recessed bedside opening. Leave
            // both starting seats a straight path under the existing light.
            part(-2.5, 4.98, 2.84, 0.16, STOREY, 0x54817e, Plain);
            part(3., 4.98, 3.84, 0.16, STOREY, 0xc7ae94, Plain);
            part(1.56, 7.76, 0.16, 2.48, STOREY, 0xc7ae94, Plain);
            part(3.12, 7.22, 1.6, 2.08, 0.32, WOOD, Coverlet);
            part(4.43, 7.96, 0.61, 0.64, 0.55, WOOD, Lamp);
            part(
                -2.42,
                8.09,
                2.61,
                0.84,
                0.74,
                WOOD,
                if f == 5 { Monitor } else { TeaSet },
            );
            part(-2.47, 7.17, 0.49, 0.5, 0.45, 0x34635e, Plain);
            part(-3.52, 6.14, 0.68, 1.92, 1.04, WOOD, Books);
        }
        (24, false) if f == 5 => {
            part(-2.56, 2.55, 2.55, 0.8, 0.84, TILE, Basin);
            part(-3.49, 5.22, 0.69, 4.52, 0.91, TILE, Jars);
            part(-1.95, 6.96, 2.38, 0.78, 0.91, WOOD, Bread);
            part(3., 8.11, 3.47, 0.72, 0.33, WOOD, Banquette);
            part(3., 6.71, 1.86, 1., 0.74, WOOD, TeaSet);
            for x in [2.42, 3.58] {
                part(x, 5.76, 0.52, 0.52, 0.45, 0xbb583b, Plain);
            }
            part(4., 2.59, 1.62, 0.79, 2.04, LINEN, Plain);
        }
        (-456, false) if f == 0 => {
            // Ticket island: queue from the portico or pass behind the
            // clerks on the stair side. The east benches face the wicket.
            part(-2.83, 5.4, 0.22, 3.4, STOREY, 0x547375, Plain);
            for z in [4.24, 6.56] {
                part(-1.97, z, 1.5, 1.08, 1., WOOD, Monitor);
            }
            part(-3.38, 5.4, 0.88, 3.4, 0.92, IRON, Books);
            for z in [3.36, 5.47, 7.58] {
                part(3., z, 2.58, 0.61, 0.33, IRON, Banquette);
            }
        }
        (-376, false) => {
            // A transverse insulated wall separates receiving from the
            // compressor chamber. Leave a central pallet lane and two
            // working aisles, rather than inaccessible rows of chests.
            part(-2.51, 5.6, 2.82, 0.26, STOREY, 0xb5d5de, Plain);
            part(3.01, 5.6, 3.82, 0.26, STOREY, 0xb5d5de, Plain);
            for x in [-2.62, 2.86] {
                part(x, 7.92, 2.25, 1.12, 1.19, 0xb5d5de, Plain);
                part(x, 2.95, 1.65, 1.04, 1.3, IRON, Motor);
            }
            part(4.36, 4.1, 0.86, 2.5, 2.4, IRON, Plain);
        }
        (-536, false) => {
            for z in [3.49, 5.61, 7.73] {
                part(-2.52, z, 1.98, 1.92, 0.54, IRON, Hopper);
            }
            part(2.05, 5.42, 0.86, 4.95, 0.93, WOOD, Jars);
            part(3.6, 7.62, 2.22, 0.55, 1.04, WOOD, Books);
        }
        (-296, false) => {
            for x in [-2.61, 3.] {
                part(x, 4., 2.42, 0.92, 1.03, TILE, Monitor);
                part(x, 6.43, 0.16, 3.93, 1.1, 0x375561, Plain);
            }
        }
        (504, false) if f == 0 => {
            // Paired L-shaped stalls bookend a through arcade at z=-5.
            // Inner posts mark the corners; the outer ends are open.
            for (x, side) in [(-2.96, -1.), (3.35, 1.)] {
                part(x, 2.72, 3.1, 0.88, 0.9, WOOD, Fruit);
                part(x, 7.98, 3.1, 0.88, 0.9, WOOD, Bread);
                part(x + side * 1.15, 3.6, 0.8, 0.88, 1., WOOD, Jars);
                part(x - side * 1.15, 6.84, 0.8, 1.4, 1., WOOD, Jars);
                part(x - side * 1.33, 3.33, 0.26, 0.26, STOREY, IRON, Plain);
            }
        }
        (504, true) if room == Lab => {
            part(3., 6.5, 1.76, 1.76, 0.72, IRON, Globe);
            part(-2.66, 5.22, 1., 4.86, 0.87, TILE, Monitor);
            part(3., 2.64, 3.36, 0.74, 1.09, WOOD, Books);
        }
        (424, false) if f == 0 => {
            part(2., 4.46, 1., 4.53, 1.01, 0x703940, Monitor);
            part(3.68, 6.27, 2.35, 0.91, 1.01, WOOD, Lamp);
            part(-2.5, 7.99, 2.68, 0.79, 0.43, WOOD, Banquette);
            part(-2.5, 6.73, 1.53, 0.77, 0.53, WOOD, TeaSet);
            part(-3.22, 3., 1.11, 1.1, 0.89, 0xb99349, Leaves);
        }
        (584, true) => {
            part(3., 6.51, 2.79, 1.59, 0.81, WOOD, Globe);
            for z in [3., 4.66, 6.32, 7.98] {
                part(-2.59, z, 2.03, 0.67, 0.75, WOOD, Books);
                part(-1.31, z, 0.46, 0.46, 0.43, TILE, Plain);
            }
        }
        (664, false) if room == Garage => {
            for x in [-3.46, 3.93] {
                part(x, 5.63, 0.42, 5.24, 0.18, 0xe0ac39, Plain);
                part(x, 2.6, 0.84, 0.8, 1.29, IRON, Motor);
            }
        }
        (104, false) => {
            // Enter the sleeping alcove sideways at the foot of the bed.
            part(-2.54, 5.6, 2.76, 0.16, STOREY, 0x427370, Plain);
            part(-1.24, 7.84, 0.16, 2.32, STOREY, 0x427370, Plain);
            part(-2.49, 4.96, 2.72, 0.83, 0.33, WOOD, Banquette);
            part(-2.95, 7.63, 1.54, 2., 0.32, WOOD, Coverlet);
            part(3., 6.51, 2.32, 0.89, 0.78, WOOD, Monitor);
        }
        (-56, true) => {
            // Twin study rooms entered off opposite sides of a narrow
            // gallery. Bookshelves screen the beds from the desk doors.
            for (x, jamb) in [(-2.65, -1.22), (3., 1.22)] {
                part(jamb, 2.63, 0.16, 1.1, STOREY, 0xad784d, Plain);
                part(jamb, 5.16, 0.16, 1.68, STOREY, 0xad784d, Plain);
                part(jamb, 8.2, 0.16, 1.6, STOREY, 0xad784d, Plain);
                part(x, 6.99, 1.1, 2.04, 0.32, WOOD, Coverlet);
                part(x, 5.28, 2.24, 0.42, 1.13, WOOD, Books);
                part(x, 2.57, 2.27, 0.74, 0.74, WOOD, Lamp);
            }
        }
        (184, true) => {
            for z in [3.5, 6.5] {
                for x in [-2.64, 3.] {
                    part(x, z, 2.4, 0.92, 0.69, 0xaa603c, Leaves);
                    part(x, z + 1.02, 1.8, 0.52, 0.44, WOOD, Plain);
                }
            }
        }
        _ => return false,
    }
    true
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
            Orrery => {
                top(Drum, 0., 0., 0., 2.3, 0.23, 2.3, IRON);
                top(Column, 0., 0.23, 0., 0.22, 1.42, 0.22, 0xe5bd6a);
                for (i, c) in [0xf09e47, 0x52b7c9, 0xc66e4b].into_iter().enumerate() {
                    let a = i as f32 * 2.4;
                    let (dx, dz) = (a.cos() * 0.96, a.sin() * 0.96);
                    let y = 0.57 + i as f32 * 0.38;
                    top(
                        Drum,
                        0.,
                        y,
                        0.,
                        2.14 - i as f32 * 0.16,
                        0.045,
                        2.14 - i as f32 * 0.16,
                        0xc49650,
                    );
                    top(Dome, dx, y + 0.04, dz, 0.42, 0.3, 0.42, c);
                }
                top(Dome, 0., 1.65, 0., 0.92, 0.76, 0.92, 0xffc459);
            }
            Beacon => {
                top(Drum, 0., 0., 0., 1.25, 0.26, 1.25, IRON);
                for i in 0..6 {
                    top(
                        Drum,
                        0.,
                        0.26 + i as f32 * 0.18,
                        0.,
                        1.03,
                        0.18,
                        1.03,
                        if i % 2 == 0 { 0xffcc68 } else { 0xe37730 },
                    );
                }
                for side in [-1., 1.] {
                    top(Column, side * 0.56, 0.26, 0., 0.09, 1.08, 0.09, IRON);
                }
                top(Dome, 0., 1.34, 0., 1.32, 0.48, 1.32, 0x1c4347);
            }
            Stretcher => {
                top(Bevel, 0., 0., 0., w, 0.19, d, 0x358f96);
                top(Bevel, 0., 0.19, 1., 1.1, 0.21, 0.68, LINEN);
                for side in [-1., 1.] {
                    top(
                        Shape::Box,
                        side * 0.68,
                        0.18,
                        0.,
                        0.07,
                        0.18,
                        2.45,
                        0xfda542,
                    );
                    top(Shape::Box, 0., 0.19, side * 0.54, w, 0.05, 0.18, 0xf47332);
                }
            }
            Locker => {
                top(Bevel, 0., 0., 0., w, 0.21, d, 0xfcac44);
            }
            Hearth => {
                top(Vault, 0., 0., 0., w, 1.24, d, 0xb45531);
                top(Vault, 0., 0., -0.48 * d, 1.55, 0.78, 0.14, 0x392227);
                top(Vault, 0., 0., -0.49 * d, 1.24, 0.47, 0.14, 0xfc9036);
                top(Drum, 0., 1.14, 0.32, 0.55, 1.35, 0.55, IRON);
            }
            BreadRack => {
                for side in [-1., 1.] {
                    top(
                        Shape::Box,
                        side * (w / 2. - 0.05),
                        0.,
                        0.,
                        0.1,
                        0.86,
                        d,
                        WOOD,
                    );
                }
                for tier in [0., 0.39, 0.78] {
                    top(Bevel, 0., tier, 0., w - 0.2, 0.08, d, 0x573537);
                    for i in -2..=2 {
                        top(
                            Vault,
                            i as f32 * w * 0.18,
                            tier + 0.08,
                            0.,
                            w * 0.15,
                            0.19,
                            d * 0.78,
                            if i % 2 == 0 { 0xe9b153 } else { 0xc57531 },
                        );
                    }
                }
            }
            Basin => {
                top(Bevel, 0., 0., 0., w, 0.06, d, 0xf7e4cd);
                top(Bevel, 0., 0.06, 0., 0.77, 0.02, 0.46, IRON);
                top(Column, 0., 0.06, -0.3, 0.06, 0.34, 0.06, IRON);
                top(Bevel, 0., 0.35, -0.18, 0.07, 0.06, 0.28, IRON);
            }
            Toilet => {
                top(Drum, 0., 0., 0.1, 0.54, 0.08, 0.56, 0xfff7ea);
                top(Bevel, 0., 0., -0.29, 0.59, 0.49, 0.23, 0xfff7ea);
                top(Drum, 0., 0.49, -0.29, 0.08, 0.02, 0.08, IRON);
            }
            Hob => {
                top(Bevel, 0., 0., 0., w, 0.03, d, IRON);
                for dx in [-0.24, 0.24] {
                    top(Drum, dx, 0.03, 0., 0.34, 0.03, 0.34, 0x24282b);
                }
            }
            Coverlet => {
                let head = z.signum() * d;
                top(Bevel, 0., 0., 0., w, 0.18, d, 0xffefd4);
                top(Bevel, 0., 0.18, -0.13 * head, w, 0.09, d * 0.74, 0x286765);
                top(Bevel, 0., 0.27, -0.36 * head, w, 0.06, 0.32, 0xd96b3a);
                for side in [-1., 1.] {
                    top(
                        Bevel,
                        side * w * 0.24,
                        0.18,
                        head * 0.36,
                        w * 0.43,
                        0.16,
                        0.44,
                        0xfff7db,
                    );
                }
            }
            Banquette => {
                top(Bevel, 0., 0., 0., w, 0.12, d, 0x347674);
                top(
                    Bevel,
                    0.,
                    0.12,
                    z.signum() * (d / 2. - 0.1),
                    w,
                    0.53,
                    0.2,
                    0x215255,
                );
            }
            Globe => {
                top(Drum, 0., 0., 0., 0.84, 0.12, 0.84, 0xb48339);
                top(Column, 0., 0.12, 0., 0.17, 0.43, 0.17, IRON);
                top(Drum, 0., 0.55, 0., 1.28, 0.09, 1.28, 0xe0ac54);
                top(Dome, 0., 0.64, 0., 1.12, 0.58, 1.12, 0x33818c);
            }
            Hopper => {
                top(Drum, 0., 0., 0., w * 0.91, 1.38, d * 0.91, 0xd2a75f);
                top(Drum, 0., 1.38, 0., w, 0.13, d, IRON);
                top(Dome, 0., 1.51, 0., w * 0.94, 0.42, d * 0.94, 0xf5ca77);
            }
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
            Anemometer => {
                top(Drum, 0., 0., 0., 0.74, 0.18, 0.74, IRON);
                top(Column, 0., 0.18, 0., 0.14, 1.23, 0.14, TILE);
                top(Shape::Box, 0., 1.41, 0., 1.84, 0.08, 0.08, IRON);
                top(Shape::Box, 0., 1.49, 0., 0.08, 0.08, 1.84, IRON);
                for side in [-1., 1.] {
                    top(Dome, side * 0.92, 1.49, 0., 0.42, 0.26, 0.42, 0xe79e38);
                    top(Dome, 0., 1.57, side * 0.92, 0.42, 0.26, 0.42, 0xe79e38);
                }
            }
            Parcel => {
                for side in [-1., 1.] {
                    top(Shape::Box, side * 0.54, 0., 0., 0.12, 0.045, d, IRON);
                }
                top(Bevel, 0., 0., -0.28, 0.56, 0.04, 0.42, LINEN);
            }
            Wheelset => {
                // Pairs of flanged wheels laid flat on the inspection bed.
                for dz in [-1.32, 0., 1.32] {
                    top(Drum, 0., 0., dz, 1.23, 0.12, 1.23, 0x303a45);
                    top(Drum, 0., 0.12, dz, 1.08, 0.24, 1.08, IRON);
                    top(Drum, 0., 0.36, dz, 0.41, 0.19, 0.41, 0xd09b4a);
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
            TeaSet => {
                top(Drum, 0., 0., 0., 0.35, 0.21, 0.35, 0x3b827b);
                top(Dome, 0., 0.21, 0., 0.3, 0.09, 0.3, 0xc99752);
                for side in [-1., 1.] {
                    top(Drum, side * 0.32, 0., 0., 0.15, 0.13, 0.15, 0xf6eee0);
                }
            }
            Jars | Fruit => {
                let fruit = matches!(finish, Fruit);
                let r = (w * 0.27).min(d * 0.75);
                for (i, color) in [0xc45c31, 0xe4ae36, 0x849855].into_iter().enumerate() {
                    top(
                        if fruit { Dome } else { Drum },
                        (i as f32 - 1.) * w * 0.31,
                        0.,
                        0.,
                        r,
                        if fruit { 0.26 } else { 0.39 },
                        r,
                        color,
                    );
                }
            }
            Lamp => {
                top(Column, 0., 0., 0., 0.08, 0.44, 0.08, 0x8b6340);
                top(Dome, 0., 0.44, 0., 0.48, 0.24, 0.48, 0xffcb77);
            }
        }
    });
}

#[cfg(test)]
mod walks;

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
    fn first_rise_furniture_and_side_routes() {
        let h = nearby(spawn()).unwrap();
        for f in 0..h.floors {
            assert!(verify_plan(h, f), "First Rise floor {f}");
        }
        let clear = |f, x, z| {
            let y = h.y(f);
            super::super::support(h, h.at(x, y, z), 0) == Some(y)
        };
        // Walk from the central route to the sink, bedside and booths.
        for i in 0..=80 {
            let t = i as f32 / 80.;
            assert!(clear(5, 1.35 * t, 6.));
            assert!(clear(5, -2.6 * t, 3.72));
            assert!(clear(0, 10. * t, -4.75));
        }
        assert!(!clear(5, 2.78, 6.97));
        assert!(!clear(0, -2.55, -3.2));
        assert!(!clear(0, 7.15, -7.24));
    }

    #[test]
    fn tenancy_tracks_frontage_and_floor() {
        let sample = |x, z| House {
            c: Pos::new(x, 0., z),
            floors: 6,
            seed: 0,
            sx: 1.17,
            sz: 1.12,
            ..nearby(spawn()).unwrap()
        };
        let wide = sample(-260., 100.);
        let narrow = House { sx: 0.95, ..wide };
        assert_eq!(wide.purpose(0), "Banquet house");
        assert_eq!(wide.purpose(1), "Private dining");
        assert_eq!(wide.purpose(5), "Association hall");
        assert_eq!(narrow.purpose(0), "Tea room");
        assert_eq!(narrow.purpose(1), "Merchant flat");
        let town = sample(200., -130.);
        assert_eq!(town.purpose(0), "Town hall");
        assert_eq!(town.purpose(1), "Civic records");
        assert_eq!(town.purpose(5), "Council chamber");
        let office = sample(410., 95.);
        assert_eq!(
            (0..6).map(|f| office.purpose(f)).collect::<Vec<_>>(),
            [
                "Exchange lobby",
                "Trading floor",
                "Open plan offices",
                "Open plan offices",
                "Conference suites",
                "Executive floor"
            ]
        );
        let shallow = House { sz: 0.97, ..office };
        assert_eq!(shallow.purpose(1), "Private offices");
        let count = |h| {
            let mut n = 0;
            rooms(h, 1, |_, _, _| n += 1);
            n
        };
        assert!(count(office) > count(shallow));
    }

    #[test]
    fn verify_entrances_and_routes() {
        let mut checked = HashSet::new();
        for i in -62..62 {
            for j in -50..50 {
                houses(i, j, |h| {
                    for f in 0..h.floors {
                        let name = h.purpose(f);
                        // Equal tenancies can have different historic partitions.
                        if h.modern() && !checked.insert((name, f == 0, h.service(f))) {
                            continue;
                        }
                        if h.modern() {
                            // Metric layouts have a different entrance and cores.
                            let l = h.layout();
                            let y = h.y(f);
                            let Rect(_, z, _, d) = h.plate(f);
                            let lobby = h.point(l.entry, y, z - d * 0.5 + 2.);
                            assert_eq!(
                                super::super::support(h, lobby, 0),
                                Some(y),
                                "{name} {h:?} floor {f}"
                            );
                            if let Some(site) = h.landmark() {
                                assert_eq!(name, site.name());
                            }
                        } else {
                            assert!(verify_plan(h, f), "{name} {h:?} floor {f}");
                        }
                    }
                });
            }
        }
    }

    #[test]
    fn real_floor_plans_keep_routes_and_have_distinct_footprints() {
        let mut footprints = HashSet::new();
        for i in -62..62 {
            for j in -50..50 {
                houses(i, j, |h| {
                    // Only historic floors use design-space rooms and details.
                    if h.modern() {
                        return;
                    }
                    for f in 0..h.floors {
                        let name = h.purpose(f);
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
