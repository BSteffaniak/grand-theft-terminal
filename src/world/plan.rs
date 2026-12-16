//! Shared architectural section. Horizontal dimensions are physical metres;
//! cores stay vertically aligned even when the occupied plate steps back.
use super::*;
pub(super) mod dispatch;
pub(super) mod stairs;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Landmark {
    Crown,
    Works,
    Guild,
    Court,
    Glass,
    Hotel,
}
impl Landmark {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Crown => "Tidal Crown",
            Self::Works => "Northlight Works",
            Self::Guild => "Tide Guildhall",
            Self::Court => "Lantern Court",
            Self::Glass => "Estuary Conservatory",
            Self::Hotel => "Overlook Hotel",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Family {
    Home,
    Flats,
    Shop,
    Office,
    Hall,
    Industrial,
    Hotel,
    Clinic,
    Campus,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Layout {
    pub entry: f32,
    pub stair: Option<Rect>,
    // A retains the old anchor and through service. B is an independent
    // shaft; skipped floors still need a slab opening and a sealed wall.
    pub lift: Option<Rect>,
    pub second: Option<Rect>,
    pub court: Option<Rect>,
    pub family: Family,
    pub service: (f32, f32),
}
impl Layout {
    pub(super) fn shafts(self) -> impl Iterator<Item = (Car, Rect)> {
        [(Car::A, self.lift), (Car::B, self.second)]
            .into_iter()
            .filter_map(|(id, r)| Some((id, r?)))
    }
    pub(super) fn nearest(self, x: f32) -> Option<(Car, Rect)> {
        let a = self.lift?;
        if let Some(b) = self.second
            && (x - b.0).abs() < (x - a.0).abs()
        {
            return Some((Car::B, b));
        }
        Some((Car::A, a))
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Car {
    A,
    B,
}
impl Car {
    pub(super) fn serves(self, h: House, f: i32) -> bool {
        (0..h.floors).contains(&f)
            && (self == Self::A
                || match h.landmark() {
                    // Lobby, podium transfer and the upper blade (F39–56).
                    Some(Landmark::Crown) => matches!(f, 0 | 3 | 38..),
                    Some(Landmark::Hotel) => true,
                    _ => false,
                })
    }
}
impl House {
    pub(super) fn landmark(self) -> Option<Landmark> {
        use Landmark::*;
        [Crown, Works, Guild, Court, Glass, Hotel]
            .get(self.seed.wrapping_sub(0xfff00000) as usize)
            .copied()
    }
    pub(super) fn modern(self) -> bool {
        // Protected tour, rail and starting stops have authored fixed positions.
        !(self.sx == 1.
            && self.sz == 1.
            && (self.yaw == 0.
                || matches!(
                    (self.c.x as i32, self.c.z as i32),
                    (-4487, 3371) | (2301, 3325) | (-3852, -3102) | (-44, -3510)
                )))
    }
    fn family(self) -> Family {
        use Family::*;
        if let Some(site) = self.landmark() {
            return match site {
                Landmark::Crown => Office,
                Landmark::Works => Industrial,
                Landmark::Guild => Hall,
                Landmark::Court => Shop,
                Landmark::Glass => Campus,
                Landmark::Hotel => Hotel,
            };
        }
        if self.floors == 1 {
            return Home;
        }
        match self.purpose(0) {
            "Family practice" | "Herbal pharmacy" | "Clinic" => Clinic,
            "Banquet house" | "Community centre" | "Town hall" | "Lecture hall" | "Guildhall" => {
                Hall
            }
            "Dock warehouse" | "Boatwright" | "Freight agent" | "Print shop" | "Repair shop"
            | "Machinery shed" => Industrial,
            "Residence hall" | "Science faculty" | "Campus library" => Campus,
            "Hotel lobby" | "Guest house" | "Mountain lodge" | "Roadhouse" => Hotel,
            "Coffee house" | "Supper club" | "Tea room" | "Farm shop" | "Greengrocer"
            | "Corner grocer" | "Florist" | "Bakery" | "Canteen" | "Tailor" | "Farm kitchen"
            | "Summit cafe" => Shop,
            _ => match neighborhood(self.c) {
                "University" => Campus,
                "Chinatown" => Shop,
                "Docklands" => Industrial,
                "Exchange" => Office,
                "Hill Country" if self.seed.is_multiple_of(3) => Hotel,
                _ if self.floors <= 2 => Home,
                _ if self.floors >= 7 => Office,
                _ => Flats,
            },
        }
    }
    // Over the west seating bank the archive floor stops short. The court
    // beyond is open to the sky; this opening is entirely indoors.
    pub(super) fn overlook(self, f: i32) -> Option<Rect> {
        (f == 1 && self.landmark() == Some(Landmark::Guild)).then_some(Rect(-9., -13.4, 12., 8.))
    }
    pub(super) fn plate(self, f: i32) -> Rect {
        let (w, d) = match (self.landmark(), f) {
            (Some(Landmark::Crown), 38..) => (41., 32.),
            (Some(Landmark::Crown), 3..) => (55., 43.),
            _ => (self.w(), self.d()),
        };
        Rect(0., 0., w, d)
    }
    // Secondary doors face the rear yard (+Z). Keep the public entrance,
    // service point and street reservation independent of the loading route.
    pub(super) fn rear_gate(self) -> Option<(f32, f32)> {
        if self.landmark() == Some(Landmark::Court) {
            Some((0., 2.4))
        } else if self.floors == 1
            && self.w() > 18.
            && self.d() > 14.
            && self.purpose(0) == "Farmhouse"
        {
            // Centre a single car bay between the west wall and utility hall.
            Some((-self.w() / 2. + 2.18, 3.2))
        } else {
            None
        }
    }
    pub(super) fn layout(self) -> Layout {
        let family = self.family();
        let site = self.landmark();
        let Rect(_, _, w, d) = self.plate(self.floors - 1);
        let entry = if matches!(
            family,
            Family::Home | Family::Flats | Family::Shop | Family::Hotel
        ) && matches!(site, None | Some(Landmark::Hotel))
        {
            -0.12 * w
        } else {
            0.
        };
        let side = if self.seed & 1 == 0 { -1. } else { 1. };
        let run = (self.rise(0) * 2.45).min(d - 7.).clamp(4., 27.);
        let stair = (self.floors > 1).then_some(Rect(side * (w * 0.5 - 1.95), 0., 2.65, run));
        let lift = (self.floors > 2 || self.floors > 1 && site.is_some()).then_some(Rect(
            -side * (w * 0.5 - 2.2),
            0.,
            3.25,
            3.6,
        ));
        let court = match site {
            Some(Landmark::Court) => Some(Rect(0., 2., 34., 25.)),
            Some(Landmark::Guild) => Some(Rect(0., 3., 26., 17.)),
            _ => None,
        };
        Layout {
            entry,
            stair,
            lift,
            // Keep the west cross-passage at x=-69 clear at the hotel.
            second: lift.and_then(|Rect(_, z, w, d)| match site {
                Some(Landmark::Crown) => Some(Rect(14.95, z, w, d)),
                Some(Landmark::Hotel) => Some(Rect(-66.6, z, w, d)),
                _ => None,
            }),
            court,
            family,
            service: (entry, -self.d() * 0.5 + 2.5),
        }
    }
    pub(super) fn rise(self, f: i32) -> f32 {
        if !self.modern() {
            return STOREY;
        }
        let (base, upper) = match self.landmark() {
            Some(Landmark::Crown) => (8., 4.3),
            Some(Landmark::Works) => (16., 16.),
            Some(Landmark::Guild) => (12., 6.),
            Some(Landmark::Court) => (5., 3.6),
            Some(Landmark::Glass) => (14., 14.),
            Some(Landmark::Hotel) => (6., 3.6),
            None => match self.family() {
                Family::Home | Family::Flats => (3.2, 3.05),
                Family::Office => (5.6, 3.9),
                Family::Hall | Family::Industrial => (6.2, 4.1),
                Family::Shop => (4.3, 3.15),
                Family::Hotel => (5.2, 3.35),
                _ => (4.6, 3.65),
            },
        };
        if f == 0 { base } else { upper }
    }
    pub(super) fn distance_to_edge(self, p: Pos) -> f32 {
        let (x, z) = self.metric(p);
        (x.abs() - self.w() / 2.)
            .max(0.)
            .hypot((z.abs() - self.d() / 2.).max(0.))
    }
}

pub(super) fn sites() -> &'static [House] {
    static SITES: std::sync::OnceLock<Vec<House>> = std::sync::OnceLock::new();
    SITES.get_or_init(|| {
        let mut v = Vec::new();
        for i in -62..62 {
            for j in -50..50 {
                houses(i, j, |h| {
                    if h.landmark().is_some() {
                        v.push(h)
                    }
                });
            }
        }
        v.sort_by_key(|h| h.seed);
        v
    })
}
#[cfg(feature = "client")]
pub fn landmarks() -> Vec<(&'static str, Pos, f32, f32, f32)> {
    sites()
        .iter()
        .map(|h| (h.landmark().unwrap().name(), h.c, h.yaw, h.w(), h.d()))
        .collect()
}
