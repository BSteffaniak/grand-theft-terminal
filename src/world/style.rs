//! Architectural conservation areas overlay zoning, not parcel generation.
//! The same address keeps its identity upstairs, even high above the valley.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Idiom {
    Lantern,
    Heritage,
    Marble,
    Terracotta,
    Steel,
    Glass,
    Garden,
    Alpine,
    Academic,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Style {
    pub idiom: Idiom,
    pub wall: u32,
    pub floor: u32,
    pub trim: u32,
    pub wood: u32,
    pub accent: u32,
    pub ceiling: u32,
}

// Marble Arch and the East Basin; the market streets north of Sun Court.
pub(super) const QUARTERS: [(&str, f32, f32); 2] =
    [("Greektown", 585., -245.), ("Little Italy", 105., 362.)];
fn quarter_at(p: Pos) -> Option<&'static str> {
    for ((name, x, z), (width, depth, lean)) in QUARTERS
        .into_iter()
        .zip([(212., 170., -0.44), (246., 141., 0.48)])
    {
        let dz = p.z - z;
        if ((p.x - x - lean * dz) / width).powi(2) + (dz / depth).powi(2) < 1. {
            return Some(name);
        }
    }
    None
}
#[cfg(feature = "client")]
pub fn quarter(p: Pos) -> &'static str {
    let site = nearby(p)
        .filter(|h| h.distance_to_edge(p) < 0.01)
        .map_or(p, |h| h.c);
    quarter_at(site).unwrap_or_else(|| neighborhood(site))
}
impl House {
    // Tenant IDs repeat. Keep the masonry, bay layout and roof tied to the
    // surveyed address across both the occupied and skyline renderers.
    pub(super) fn frontage_key(self) -> u32 {
        let mut key =
            self.seed ^ self.c.x.to_bits().rotate_left(9) ^ self.c.z.to_bits().rotate_right(11);
        key = (key ^ (key >> 16)).wrapping_mul(0x7feb352d);
        key ^ (key >> 15)
    }

    pub(super) fn style(self) -> Style {
        use Idiom::*;
        let idiom = match self.landmark() {
            Some(Landmark::Crown) => Glass,
            Some(Landmark::Works) => Steel,
            Some(Landmark::Guild) => Heritage,
            Some(Landmark::Court) => Lantern,
            Some(Landmark::Hotel) => Alpine,
            Some(Landmark::Glass) => Garden,
            None => match quarter_at(self.c).unwrap_or_else(|| neighborhood(self.c)) {
                "Greektown" => Marble,
                "Little Italy" => Terracotta,
                "Chinatown" => Lantern,
                "Old Town" => Heritage,
                "Exchange" => Glass,
                "University" => Academic,
                "Docklands" => Steel,
                "Hill Country" => Alpine,
                _ => Garden,
            },
        };
        // Plaster, walking surface, architectural metal/trim, joinery, feature, soffit.
        let [wall, floor, trim, wood, accent, ceiling] = match idiom {
            Lantern => [0xe6c798, 0x976242, 0x23564f, 0x71362a, 0xc13a23, 0xf4dcb5],
            Heritage => [0xd1ac84, 0xa28060, 0x554039, 0x663a25, 0xb4823c, 0xe3d3b5],
            Marble => [0xf4efe0, 0xc3ccc9, 0x285a8e, 0x98734e, 0x127daa, 0xfff9ed],
            Terracotta => [0xe5a777, 0xb16443, 0x355b45, 0x70412d, 0xa93124, 0xffdfb6],
            Steel => [0x9f9283, 0x82888a, 0x35444d, 0x886744, 0xe69229, 0xa8b3b4],
            Glass => [0xb6cace, 0x94a3ac, 0x264452, 0x80573d, 0x309699, 0xe2eaeb],
            Garden => [0xefdbb2, 0xc1986d, 0x516653, 0x8b5937, 0x668947, 0xffefcf],
            Alpine => [0xc69a73, 0x926849, 0x433d38, 0x603b28, 0x9c4235, 0xe7c59a],
            Academic => [0xc68b70, 0xab8b69, 0x46403a, 0x663f32, 0x316254, 0xefe3ce],
        };
        // Local construction stock persists across tenancies; a public building
        // gets a harder wearing floor and a residence gets warmer plaster.
        let (wall, floor) = match self.layout().family {
            Family::Home | Family::Flats => (mix(wall, 0xffe5c7), mix(floor, wood)),
            Family::Clinic | Family::Campus => (mix(wall, 0xffffff), mix(floor, 0xd8d3bd)),
            Family::Hall | Family::Office => (wall, mix(floor, 0xb7ad9a)),
            Family::Industrial => (mix(wall, 0xa6a19b), mix(floor, 0x707272)),
            _ => (wall, floor),
        };
        // Whole batches of brick, limewash or curtain wall, never noise per
        // storey. Leave the six authored landmarks and historic stock alone.
        let wall = if self.modern() && self.landmark().is_none() {
            let stock = match idiom {
                Lantern => [0x873126, 0xe39a40, 0xfff5cb],
                Heritage => [0x762e25, 0x8c705a, 0xffedc0],
                Marble => [0xa4cde1, 0xffffff, 0xe8d295],
                Terracotta => [0xb43b28, 0xffdd84, 0xfff3cf],
                Glass => [0x28637a, 0x689f99, 0xdbeaf3],
                Steel => [0x584d48, 0x953f29, 0xc2c8be],
                Academic => [0x663226, 0xa26342, 0xe4daba],
                Garden => [0xa4b798, 0xd58455, 0xfff9db],
                Alpine => [0x523927, 0x93603e, 0xffefdc],
            };
            match self.frontage_key() >> 30 {
                3 => wall,
                i => mix(wall, stock[i as usize]),
            }
        } else {
            wall
        };
        Style {
            idiom,
            wall,
            floor,
            trim,
            wood,
            accent,
            ceiling,
        }
    }
}
fn mix(a: u32, b: u32) -> u32 {
    a - ((a >> 2) & 0x3f3f3f) + ((b >> 2) & 0x3f3f3f)
}

#[test]
fn quarters_have_real_streets() {
    for ((name, x, z), idiom) in QUARTERS.into_iter().zip([Idiom::Marble, Idiom::Terracotta]) {
        let mut counts = [0; 3];
        for i in cell(x - 350.)..=cell(x + 350.) {
            for j in cell(z - 220.)..=cell(z + 220.) {
                houses(i, j, |h| {
                    if h.modern() && h.style().idiom == idiom {
                        counts[0] += 1;
                        counts[1] += usize::from(h.layout().stair.is_some());
                        counts[2] += usize::from(h.layout().lift.is_some());
                        #[cfg(feature = "client")]
                        assert_eq!(quarter(h.point(0., h.y(h.floors - 1), 0.)), name);
                    }
                });
            }
        }
        eprintln!("{name} buildings/stairs/lifts {counts:?}");
        assert!(counts[0] >= 5 && counts[1] >= 2 && counts[2] >= 1);
    }
}
