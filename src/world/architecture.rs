//! Exterior compiler. Street coordinates are relative to the house centre;
//! y=0 is the terrace. Keep projections above the street and outside rooms.
use super::*;
use crate::model::Shape::{Bevel, Column, Crown, Dome, Drum, Hip, Spire, Vault};
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize, Debug, Copy, Clone, PartialEq, Eq)]
enum Design {
    Alley,
    FirstRise,
    Gallery,
    Gardens,
    Hall,
    Ice,
    Silo,
    Customs,
    Market,
    Hotel,
    School,
    Spiral,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hero {
    id: Design,
    x: i32,
    z: i32,
    rise: f32,
    span: f32,
    #[serde(rename = "use")]
    purpose: String,
}
static HEROES: LazyLock<[Hero; 12]> = LazyLock::new(|| {
    let entries: [Hero; 12] =
        serde_json::from_str(include_str!("../../data/buildings/heroes.json"))
            .expect("invalid building source");
    for e in &entries {
        assert!(
            !e.purpose.is_empty() && (3.0..=10.).contains(&e.rise) && (4.0..=10.).contains(&e.span)
        );
    }
    entries
});
// Row-major cells; each of the four slots has a profile and one hex digit.
const MAP: &[u8; 124 * 100 * 9] = include_bytes!("../../data/buildings/infill.txt");
fn infill(h: House) -> (u8, u8) {
    // Only the preserved centre uses the legacy lot index. Roadside houses
    // have arbitrary centres and may even fall outside the old map bounds.
    if h.c.x.abs() > 720. || h.c.z.abs() > 160. {
        let key = variation(h);
        return (b'A' + (key & 7) as u8, ((key >> 8) & 15) as u8);
    }
    let i = (h.c.x / 80.).floor() as i32;
    let j = (h.c.z / 80.).floor() as i32;
    let k =
        usize::from(h.c.x - i as f32 * 80. > 40.) + 2 * usize::from(h.c.z - j as f32 * 80. > 40.);
    let at = ((j + 50) * 124 + i + 62) as usize * 9 + k * 2;
    (
        MAP[at],
        (MAP[at + 1] as char)
            .to_digit(16)
            .expect("building variant") as u8,
    )
}

// Seed the composition independently from the lot profile and storey count.
fn variation(h: House) -> u32 {
    let mut x = h.seed ^ h.c.x.to_bits().rotate_left(13) ^ h.c.z.to_bits().rotate_right(7);
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Croft,
    Longhouse,
    Villa,
    Workshop,
    Arcade,
    Terrace,
    Rotunda,
    Lantern,
    Blade,
    Cliff,
}
use Form::*;

#[derive(Clone, Copy)]
struct Style {
    form: Form,
    wall: u32,
    wing: u32,
    trim: u32,
    side: f32,
    rhythm: u32,
    shop: bool,
}

fn hero_at(h: House) -> Option<&'static Hero> {
    HEROES
        .iter()
        .find(|e| e.x as f32 == h.c.x && e.z as f32 == h.c.z)
}

// The attraction layer supplies these addresses' own counter, awning and
// skyline. Keep the east shopfront and the roof above it free of infill.
fn attraction(h: House) -> bool {
    matches!(
        h.purpose(0),
        "First Rise Bakery"
            | "Market arcade"
            | "Brine Hall"
            | "Hook Nine"
            | "Boxcar Row"
            | "Fir Lookout"
            | "Gull Rotor"
            | "Lock Arcade"
            | "Prism Link"
            | "Lap Bell"
    )
}

// Material families follow the street, not the random parcel type. The
// secondary material is also used on party walls and projecting bays.
fn materials(name: &str, key: u32, fallback: [u32; 3]) -> [u32; 3] {
    let family = match name {
        "Chinatown" => [
            [0xc18c6a, 0x76312a, 0xd5a24b],
            [0xd7c1a2, 0x24554c, 0x9f392d],
            [0x9f5543, 0x422e32, 0xe0ad55],
        ],
        "Old Town" => [
            [0xdab685, 0x814232, 0xf2dbb8],
            [0xcc9074, 0x435c58, 0xeacda1],
            [0xd8c6a8, 0x704539, 0xb76843],
        ],
        "Exchange" => [
            [0x587787, 0x243c50, 0xc5bd9c],
            [0x7597a1, 0x304357, 0xcc9258],
            [0x3b5369, 0x26323b, 0xb0cacb],
        ],
        "University" => [
            [0x945142, 0x364c4c, 0xe5d3ad],
            [0x793e3a, 0x485166, 0xcdba93],
            [0xac674d, 0x326962, 0xe0cfb1],
        ],
        "Garden Belt" => [
            [0xefe1c5, 0x4e7060, 0xb8764b],
            [0xdbbaa5, 0x4b706d, 0xffe4bc],
            [0xe1c479, 0x496045, 0xf4dcb1],
        ],
        "Docklands" => [
            [0x8d5342, 0x374550, 0xe0a43d],
            [0x718080, 0x2e4856, 0xba573a],
            [0x9b7864, 0x394f56, 0xdfd1aa],
        ],
        "Hill Country" => [
            [0x916040, 0x344550, 0xe3be82],
            [0x874631, 0x3c5151, 0xead6aa],
            [0xb78f66, 0x3f413d, 0x952d23],
        ],
        _ => return fallback,
    };
    family[(key as usize >> 10) % family.len()]
}

impl Style {
    fn for_house(h: House) -> Self {
        let key = variation(h);
        let purpose = h.purpose(0);
        let quarter = neighborhood(h.c);
        let shop = matches!(
            purpose,
            "Tea room"
                | "Herbal pharmacy"
                | "Greengrocer"
                | "Bakery"
                | "Print shop"
                | "Tailor"
                | "Banquet house"
                | "Bookshop"
                | "Coffee house"
                | "Florist"
                | "Fish market"
                | "Student cafe"
                | "First Rise Bakery"
                | "Market arcade"
                | "Lock Arcade"
                | "Farm shop"
                | "Trail outfitter"
                | "Canteen"
                | "Plant nursery"
                | "Corner grocer"
                | "Wholesale hall"
                | "Antiques showroom"
                | "Grain exchange"
        );
        let form = if purpose == "Cape Signal House"
            || (h.c.y > 100.
                && (key.is_multiple_of(3)
                    || purpose == "Cloudline Inn"
                    || purpose == "Divide Observatory"
                    || purpose == "Gorge Rescue Lodge"))
        {
            Cliff
        } else if let Some(hero) = hero_at(h) {
            match hero.id {
                Design::FirstRise | Design::Hall => Arcade,
                Design::Alley | Design::Gallery => Terrace,
                Design::Gardens => Croft,
                Design::Ice => Workshop,
                Design::Silo | Design::Spiral => Rotunda,
                Design::Customs | Design::Hotel => Blade,
                Design::Market => Lantern,
                Design::School => Longhouse,
            }
        } else if h.floors <= 3 {
            match purpose {
                "Equipment barn" | "Dairy" | "Pit garage" | "Rail workshop" | "Dock warehouse" => {
                    [Workshop, Longhouse][(key % 2) as usize]
                }
                "Mountain refuge" | "Ranger station" | "Forestry station" => {
                    [Croft, Villa, Longhouse][(key % 3) as usize]
                }
                _ if shop => [Arcade, Workshop, Longhouse][(key % 3) as usize],
                _ => [Croft, Longhouse, Villa, Workshop, Croft, Villa][(key % 6) as usize],
            }
        } else if h.floors <= 6 {
            [Terrace, Arcade, Villa, Workshop, Rotunda, Longhouse][(key % 6) as usize]
        } else {
            [Blade, Lantern, Terrace, Rotunda][(key % 4) as usize]
        };
        // Within a district the same construction system has several
        // sections. Retain authored buildings and special hillside sites.
        let form = if form == Cliff || hero_at(h).is_some() || attraction(h) {
            form
        } else {
            let i = ((key >> 4) % 4) as usize;
            match quarter {
                "Chinatown" => [Terrace, Arcade, Longhouse, Arcade][i],
                "Old Town" => [Villa, Croft, Arcade, Terrace][i],
                "Exchange" => [Blade, Lantern, Rotunda, Terrace][i],
                "University" => [Arcade, Longhouse, Rotunda, Terrace][i],
                "Docklands" => [Workshop, Longhouse, Blade, Workshop][i],
                "Garden Belt" => [Villa, Croft, Terrace, Longhouse][i],
                "Hill Country" => [Cliff, Longhouse, Croft, Villa][i],
                _ => form,
            }
        };
        // Wall, secondary mass and joinery are material sets, not three
        // independent random colours. A district nudges their distribution.
        let palette = match form {
            Cliff => &[
                [0x505860, 0xba7043, 0xf2c372],
                [0x804637, 0x344454, 0xf2e5b8],
                [0xd8c6a7, 0x615047, 0x236959],
                [0x45545d, 0xc64b35, 0xdcb46c],
            ],
            Croft | Longhouse | Villa => &[
                [0xe5ce99, 0x994538, 0x435743],
                [0xecddd0, 0x417973, 0xab572e],
                [0xc58859, 0x654233, 0xffdd95],
                [0x9d483e, 0xf3d697, 0x394b58],
            ],
            Arcade | Terrace | Workshop => &[
                [0xaf5a42, 0x593c41, 0xf3bb60],
                [0xd5b275, 0x295b60, 0xb63c2a],
                [0x748787, 0x314057, 0xe2a041],
                [0xd69a88, 0x774247, 0xebe1bb],
            ],
            _ => &[
                [0x3c6176, 0x88bbc1, 0xf1d594],
                [0x4c465e, 0xc48761, 0xffd189],
                [0xb9c8c8, 0x356576, 0xc58044],
                [0x385956, 0x75a388, 0xf4d5a0],
            ],
        };
        let base = palette[((key >> 12) as usize + zone(h.c.x, h.c.z)) % palette.len()];
        let [wall, wing, trim] = if hero_at(h).is_some() || attraction(h) {
            base
        } else {
            materials(quarter, key, base)
        };
        Self {
            form,
            wall,
            wing,
            trim,
            side: if key & 256 == 0 { 1. } else { -1. },
            rhythm: (key >> 19) % 4,
            shop: shop || (matches!(form, Arcade) && !matches!(quarter, "University" | "Old Town")),
        }
    }
}

struct Shell<'a> {
    origin: Pos,
    height: f32,
    paint: u32,
    close: bool,
    detail: bool,
    out: &'a mut Vec<Block>,
}
impl Shell<'_> {
    fn part(
        &mut self,
        [x, y, z]: [f32; 3],
        [w, h, d]: [f32; 3],
        color: u32,
        [yaw, pitch, roll]: [f32; 3],
    ) {
        let c = Pos::new(self.origin.x + x, self.origin.y + y, self.origin.z + z);
        self.out.push(Block::part(
            c,
            Pos::default(),
            Pos::new(w, h, d),
            color,
            yaw,
            pitch,
            roll,
        ));
    }
    fn slab(&mut self, p: [f32; 3], s: [f32; 3], c: u32) {
        self.part(p, s, c, [0.; 3]);
    }
    // Seat the mesh by its base, so changing the rise never lowers the soffit.
    fn mesh(&mut self, shape: Shape, [x, base, z]: [f32; 3], [w, h, d]: [f32; 3], color: u32) {
        let center = Pos::new(
            self.origin.x + x,
            self.origin.y + base + h * 0.5,
            self.origin.z + z,
        );
        self.out
            .push(Block::new(center, w, h, d, color).shaped(shape));
    }
    // A fascia between two points in elevation, extruded along the street depth.
    fn slope(&mut self, a: [f32; 2], b: [f32; 2], z: f32, depth: f32, thickness: f32, c: u32) {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        self.part(
            [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2., z],
            [dx.hypot(dy), thickness, depth],
            c,
            [0., 0., dy.atan2(dx)],
        );
    }
    // Bay runs from a clear soffit to the given parapet level.
    fn bay(&mut self, x: f32, w: f32, depth: f32, top: f32, c: u32) {
        let low = 4.6 - self.height;
        self.mesh(Bevel, [x, low, -9. - depth / 2.], [w, top - low, depth], c);
        if self.detail {
            let face = -9.04 - depth;
            let arch = (w * 0.3).min((top - low) * 0.32);
            let spring = top - arch - 0.25;
            self.mesh(Vault, [x, spring, face], [w * 0.62, arch, 0.18], GLASS);
            self.slab(
                [x, (low + spring + 0.3) * 0.5, face],
                [w * 0.62, spring - low - 0.3, 0.18],
                GLASS,
            );
            if self.close {
                // The mullion divides the glass below the fanlight; the sill
                // projects past both jambs rather than sitting in the glazing.
                self.mesh(
                    Column,
                    [x, low + 0.25, face - 0.1],
                    [0.17, spring - low, 0.18],
                    BRASS,
                );
                self.mesh(Bevel, [x, low, face], [w * 0.84, 0.32, 0.65], STONE);
                self.mesh(
                    Bevel,
                    [x, spring - 0.08, face],
                    [w * 0.7, 0.16, 0.35],
                    STONE,
                );
            }
        }
    }
    fn gable(&mut self, x: f32, w: f32, rise: f32, z: f32, depth: f32) {
        self.mesh(Hip, [x, 3.35, z], [w + 0.45, rise, depth], TILE);
    }
    fn infill(&mut self, profile: u8, v: u8) {
        let side = if v & 1 == 0 { 1. } else { -1. };
        let rise = 2. + f32::from(v >> 1) * 0.52;
        let w = 4. + f32::from(v % 4) * 1.3;
        let x = side * (12. - w / 2.);
        let p = self.paint;
        match profile {
            b'A' => {
                self.bay(x, w, 1.4, 3.6, p);
                self.mesh(Hip, [-side * 3., 3.35, -1.5], [17., rise * 0.7, 17.], STEEL);
                self.gable(x, w, rise, -3., 14.);
            }
            b'B' => {
                let rise = rise.max(2.85);
                self.bay(x, w, 2., rise, p);
                self.bay(-x, w, 1., 2.8, STEEL);
                self.mesh(
                    Dome,
                    [x, rise, -10.],
                    [w + 0.6, 2. + rise * 0.6, 3.8],
                    PATINA,
                );
                self.mesh(Spire, [-x, 2.8, -9.6], [w, 3. + rise, 3.], STEEL);
            }
            b'C' => {
                self.bay(x, w, 1.3, 3.6, STEEL);
                self.mesh(Vault, [0., 3.4, -2.], [23., rise, 16.], STEEL);
                self.mesh(Vault, [0., 3.4, -10.2], [23.6, rise + 0.3, 0.65], p);
            }
            b'D' => {
                let rise = rise.max(2.85);
                self.bay(x, w, 1.5, 3.4, p);
                self.slab(
                    [side * 12.6, rise * 0.5 - self.height * 0.25, 0.],
                    [1.2, self.height * 0.5 + rise, w],
                    STEEL,
                );
                self.mesh(
                    Spire,
                    [side * 12.6, rise, 0.],
                    [4., rise * 1.7, w + 1.],
                    PATINA,
                );
                self.mesh(Hip, [0., 3.3, -1.5], [23., rise * 0.65, 17.], STEEL);
            }
            b'E' => {
                self.bay(x, w, 1., 3.6, p);
                self.mesh(Crown, [-side * 4., 3.2, 2.], [8., rise + 2., 7.], 0x477d58);
                self.mesh(Bevel, [0., 2.85, -3.], [21., 0.75, 14.], STEEL);
                self.part(
                    [x, 3.6 + rise / 2., -3.],
                    [w, 0.5, 15f32.hypot(rise)],
                    STEEL,
                    [0., rise.atan2(15.), 0.],
                );
            }
            b'F' => {
                self.bay(x, w, 1.7, 3.7, p);
                self.bay(-x, w, 1.7, 3.7, p);
                self.mesh(Dome, [0., 3.45, -2.], [22., rise + 2., 17.], PATINA);
                self.mesh(Spire, [0., 5. + rise, -2.], [2., 3., 2.], BRASS);
            }
            b'G' => {
                let rise = rise.max(2.85);
                self.mesh(Spire, [side * 10., rise, -9.8], [5., rise + 1., 4.], TILE);
                for j in 0..3 {
                    let t = j as f32;
                    self.bay(
                        side * (10. - t * 4.),
                        4.,
                        1. + t * 0.45,
                        rise * (1. - t / 3.),
                        if j == 1 { STEEL } else { p },
                    );
                }
            }
            b'H' => {
                self.bay(x, w, 1., 3.8, STEEL);
                self.slab([x, 3.6, -2.], [w, 0.6, 17.], p);
                self.mesh(Drum, [x, 3.85, -2.], [w, rise, 10.], GLASS);
                self.mesh(
                    Dome,
                    [x, 3.85 + rise, -2.],
                    [w + 0.3, rise * 0.7, 10.3],
                    STONE,
                );
            }
            _ => panic!("unknown infill profile"),
        }
    }
    fn hero(&mut self, e: &Hero) {
        use Design::*;
        let (r, w, p) = (e.rise, e.span, self.paint);
        match e.id {
            Alley => {
                // Stair-step the two street wings by half-storeys.
                for (x, y) in [(-6., r), (6., r - 1.8)] {
                    self.bay(x, w, 1.8, y, p);
                    self.slope([x - 5., y], [x + 5., y + 1.8], -6., 11., 0.5, STEEL);
                }
                self.mesh(Hip, [-6., r + 0.7, -6.], [w, 2.1, 10.], TILE);
                for j in 0..5 {
                    self.slab(
                        [
                            -9. + 4.5 * j as f32,
                            -self.height + 3.5 + 0.7 * j as f32,
                            -11.,
                        ],
                        [4.5, 0.45, 1.6],
                        BRASS,
                    );
                }
            }
            FirstRise => {
                // Bakery arcade leaves the apartment entrance clear between its returns.
                self.bay(-8., w, 2.1, r, 0xa04a33);
                self.bay(9., 4., 1., 0.5, p);
                self.gable(-8., w, r * 0.65, -6., 10.);
                self.slab([4., 3.6, -8.], [16., 0.65, 6.], STEEL);
                self.mesh(
                    Vault,
                    [-8., -self.height + 3.05, -10.7],
                    [w, 2.35, 2.5],
                    0xd58241,
                );
                self.mesh(
                    Vault,
                    [-8., -self.height + 3.06, -12.],
                    [w * 0.69, 1.7, 0.3],
                    0x643123,
                );
                self.mesh(Dome, [4., 3.9, -8.], [12., 3.8, 6.], TILE);
                for j in 1..=4 {
                    self.slab(
                        [5., -self.height + STOREY * j as f32, -10.],
                        [13., 0.32, 2.],
                        BRASS,
                    );
                }
            }
            Gallery => {
                for s in [-1., 1.] {
                    self.bay(s * 9., w, 2.4, r, p);
                    self.mesh(Vault, [s * 9., r - 0.2, 0.], [w, 2.4, 19.], PATINA);
                }
                self.slab([0., r, 7.], [14., 0.55, 4.], STEEL);
                for f in 1..(self.height / STOREY) as i32 {
                    self.slab(
                        [0., STOREY * f as f32 - self.height, -10.],
                        [19., 0.35, 2.],
                        BRASS,
                    );
                }
            }
            Gardens => {
                for j in 0..4 {
                    let x = (j as f32 - 1.5) * 6.;
                    let level = j as f32 * 0.6;
                    self.bay(x, 5.8, 1. + level, 3.6, p);
                    self.gable(x, w, r - level, -4., 14.);
                    self.mesh(
                        Crown,
                        [x, -self.height + 3.86 + level, -11.],
                        [5.5, 1.9, 1.75],
                        0x699547,
                    );
                    self.slab(
                        [x, -self.height + 3.6 + level, -11.],
                        [5.8, 0.7, 1.5],
                        0x568055,
                    );
                }
            }
            Hall => {
                for s in [-1., 1.] {
                    self.bay(s * 10.5, 2.5, 1.8, 3.6, STEEL);
                    self.mesh(Vault, [0., 3.4, -3. + s * 7.5], [24.5, r - 3., 0.6], STEEL);
                }
                self.mesh(Vault, [0., 3.4, -3.], [24., r - 3.3, 15.], p);
                self.slab([0., r + 0.65, -3.], [w, 1.5, 15.], GLASS);
                self.slab([0., r + 1.5, -3.], [w + 1., 0.4, 15.5], STEEL);
            }
            Ice => {
                for j in 0..3 {
                    let x = (j as f32 - 1.) * 8.;
                    self.bay(x, 2., 1., 3.7, p);
                    self.slope(
                        [x - w / 2., 3.5],
                        [x + w / 2., 3.5 + r],
                        -1.,
                        17.,
                        0.45,
                        STEEL,
                    );
                    self.mesh(Vault, [x + w / 2., 3.5 + r, -1.], [1.45, 0.65, 17.], PATINA);
                    self.slab([x + w / 2., 3.5 + r / 2., -1.], [0.24, r, 17.], GLASS);
                }
            }
            Silo => {
                self.bay(-8., w, 2.4, 3.8, p);
                self.mesh(Drum, [-6., 3.5, -5.], [2. * w, r, 2. * w], p);
                self.mesh(Dome, [-6., 3.5 + r, -5.], [2. * w, 2.5, 2. * w], PATINA);
                if self.detail {
                    for j in 0..10 {
                        let a = j as f32 * std::f32::consts::TAU / 10.;
                        let (s, c) = a.sin_cos();
                        self.part(
                            [-6. + w * s, 3.6 + r * j as f32 / 10., -5. + w * c],
                            [3.4, 0.35, 1.6],
                            BRASS,
                            [a, 0., -0.2],
                        );
                    }
                }
                self.slab([-6., 3.5, -5.], [9., 0.55, 10.], STEEL);
            }
            Customs => {
                for j in 0..4 {
                    let t = j as f32;
                    self.bay(9. - t * 5., w / 2., 2.6 - t * 0.6, r - t * 2., p);
                }
                self.mesh(Spire, [9., r, -10.], [4.8, 4.8, 3.8], PATINA);
                self.slope([-12., 3.6], [12., r], -9., 5., 0.65, STEEL);
            }
            Market => {
                for s in [-1., 1.] {
                    self.bay(s * 10., 3., 2., r, p);
                    for j in 0..3 {
                        let t = j as f32;
                        self.slab(
                            [s * (13.5 - t * 0.5), -self.height * (0.73 - 0.24 * t), 0.],
                            [3. - t, self.height * 0.24, w],
                            STEEL,
                        );
                    }
                    self.slab([s * 9., r, -4.], [6., 0.55, 14.], BRASS);
                }
                self.mesh(Dome, [0., 4., -3.], [14.5, 6.7, 14.5], PATINA);
                self.mesh(Drum, [0., 3.65, -3.], [15., 0.45, 15.], BRASS);
                self.mesh(Spire, [0., 10.4, -3.], [2.4, 6., 2.4], BRASS);
                self.slab([0., r, -9.], [18., 0.55, 2.], STEEL);
            }
            Hotel => {
                self.mesh(Spire, [8., r, -5.], [4., 8., 7.], BRASS);
                self.bay(7., w, 2.5, r, STEEL);
                self.bay(-8., 5., 1.2, 3.6, p);
                self.slope([-12., 3.5], [8., r + 2.], -5., 11., 0.75, GLASS);
                self.slope([8., r + 2.], [12., 3.5], -5., 11., 0.6, p);
                self.slab([8., (r + 3.5) / 2., -5.], [1.5, r - 3.5, 10.], STEEL);
            }
            School => {
                for s in [-1., 1.] {
                    self.bay(s * 9., w, 1.2, r, p);
                    self.part(
                        [s * 9., r + 1.5, -1.],
                        [w, 0.55, 19.],
                        STEEL,
                        [0., s * 0.15, 0.],
                    );
                }
                self.mesh(
                    Vault,
                    [0., -self.height + 3.05, -10.],
                    [10., 1.8, 2.],
                    BRASS,
                );
                for x in [-5., -2.5, 0., 2.5, 5.] {
                    self.slab([x, r, 9.25], [0.3, 2. * r, 0.4], STEEL);
                }
            }
            Spiral => {
                self.bay(-10., 3., 1.6, r, p);
                for j in 0..(self.height / STOREY) as i32 {
                    let y = 5.5 + j as f32 * STOREY - self.height;
                    self.slope([-12., y - 0.9], [12., y + 0.9], -10.3, 2.6, 0.5, STEEL);
                    self.part([12.65, y + 1.8, 0.], [1.3, 0.5, 19.], BRASS, [0., 0.1, 0.]);
                }
                self.mesh(Drum, [-6., r - 0.3, -5.], [w + 2., 0.65, 11.], STEEL);
                self.mesh(Vault, [-6., r + 0.35, -5.], [w, 3., 6.], GLASS);
            }
        }
    }
}
// Body dimensions here are measured up from grade. The inhabited core
// stays inside the same walls. Projecting volumes begin above the pavement;
// nothing occupies the west stair opening, lift or accessible deck.
impl Shell<'_> {
    fn mass(&mut self, shape: Shape, [x, y, z]: [f32; 3], size: [f32; 3], color: u32) {
        self.mesh(shape, [x, y - self.height, z], size, color);
    }

    // Street, flank and rear wings are present in *both* LODs. The proxy
    // behind them is replaced by actual floors and rooms inside 24 metres.
    fn body(&mut self, s: Style, proxy: bool) {
        let h = self.height;
        let k = s.side;
        let t = s.rhythm as f32;
        let b = Shape::Box;
        let start = 3.35;
        let upper = h - start;
        if proxy {
            let profile = match s.form {
                Rotunda | Lantern | Villa => Bevel,
                _ => b,
            };
            let plinth = match s.form {
                Workshop | Cliff | Terrace => s.wing,
                _ => s.wall,
            };
            self.mass(profile, [0., 0., 0.], [24., start, 18.], plinth);
            self.mass(profile, [0., start, 0.], [24., upper, 18.], s.wall);
        }
        match s.form {
            Croft => {
                // Two unequal cottages under crossing ridges; masonry chimney.
                self.mass(b, [k * 6.6, start, -10.25], [9.8, upper + 0.8, 2.5], s.wing);
                self.mass(
                    Hip,
                    [k * 6.6, h + 0.6, -10.25],
                    [11.4, 3.1 + t * 0.45, 2.5],
                    s.trim,
                );
                self.mass(b, [-k * 12.7, start, 3.], [1.4, upper + 3.6, 2.5], TILE);
                self.mass(b, [-k * 12.7, h + 3.5, 3.], [1.4, 0.38, 3.], s.trim);
            }
            Longhouse => {
                self.mass(b, [0., start, -10.], [23.8, upper, 2.], s.wing);
                self.mass(Hip, [0., h - 0.25, -10.4], [25., 2.3, 2.8], s.trim);
                self.mass(
                    Bevel,
                    [k * 13.25, start, 1.],
                    [2.5, upper * 0.78, 13.],
                    s.trim,
                );
                self.mass(b, [0., h - 0.32, 10.], [26., 0.4, 2.], s.wing);
            }
            Villa => {
                // Round oriel and a shallow colonnaded garden wing.
                self.mass(
                    Drum,
                    [k * 7., start, -10.65],
                    [8.7, upper + 1.5, 3.3],
                    s.wing,
                );
                self.mass(Dome, [k * 7., h + 1.5, -10.6], [9., 2.9, 3.2], s.trim);
                self.mass(
                    Bevel,
                    [-k * 12.9, start, -1.],
                    [1.8, upper * 0.72, 13.],
                    s.wing,
                );
                self.mass(
                    Vault,
                    [-k * 13.15, start + upper * 0.72, -1.],
                    [2.3, 1.8, 13.4],
                    s.trim,
                );
            }
            Workshop => {
                self.mass(b, [-k * 7., start, -10.1], [10., upper, 2.2], s.wing);
                self.mass(Vault, [-k * 7., h, -10.2], [11., 3.4, 2.4], STEEL);
                for side in [-1., 1.] {
                    self.mass(b, [side * 13., start, 0.], [2., upper * 0.62, 16.], s.wing);
                    self.mass(
                        Hip,
                        [side * 13.25, start + upper * 0.62, 0.],
                        [2.5, 1.8, 17.],
                        s.trim,
                    );
                }
            }
            Arcade => {
                self.mass(Bevel, [-k * 13., start, 0.], [2., upper, 14.], s.wing);
                self.mass(b, [0., start, 10.], [21., upper * 0.6, 2.], s.wing);
                self.mass(b, [0., start, -10.35], [24.8, 0.42, 2.7], s.trim);
                for side in [-1., 1.] {
                    self.mass(
                        Column,
                        [side * 11.3, start, -10.],
                        [1.5, upper + 0.85, 1.5],
                        s.trim,
                    );
                }
            }
            Terrace => {
                for j in 0..3 {
                    let f = j as f32;
                    let rise = upper / 3.;
                    self.mass(
                        b,
                        [k * (13.5 - f * 0.5), start + rise * f, 0.],
                        [3. - f, rise, 17. - f * 3.],
                        if j == 1 { s.trim } else { s.wing },
                    );
                    self.mass(
                        Bevel,
                        [k * (f - 1.) * 2., start + rise * f, -10.35],
                        [21., 0.62, 2.7],
                        s.trim,
                    );
                }
                self.mass(b, [-k * 12.65, start, 4.], [1.3, upper + 1., 6.], s.wing);
            }
            Rotunda => {
                for side in [-1., 1.] {
                    let rise = if side == k { upper + 2. } else { upper * 0.68 };
                    self.mass(Drum, [side * 13.4, start, -1.], [2.8, rise, 15.], s.wing);
                    self.mass(
                        Dome,
                        [side * 13.6, start + rise, -1.],
                        [3.2, 2., 15.5],
                        s.trim,
                    );
                }
                self.mass(Drum, [k * 4., start, 10.6], [16., upper, 3.2], s.wing);
            }
            Lantern => {
                self.mass(Bevel, [0., start, 10.4], [18., upper, 2.8], s.wing);
                for side in [-1., 1.] {
                    self.mass(
                        Bevel,
                        [side * 12.8, start, 0.],
                        [1.6, upper * 0.86, 14.],
                        GLASS,
                    );
                    self.mass(
                        b,
                        [side * 13.75, start, -3.],
                        [0.4, upper + 2. + t, 1.2],
                        s.trim,
                    );
                }
            }
            Blade => {
                self.mass(b, [k * 13.3, start, -1.], [2.6, upper + 4., 8.], s.wing);
                self.mass(
                    Bevel,
                    [-k * 13.1, start, 1.],
                    [2.2, upper * 0.52, 14.],
                    s.trim,
                );
                self.mass(b, [-k * 7., start, 10.], [6., upper + 2., 2.], s.wing);
                self.mass(b, [k * 13.3, h + 4., -1.], [3.1, 0.55, 8.6], s.trim);
            }
            Cliff => {
                // Deep, braced observation gallery with stone end piers and
                // a weather mast, rather than a tower transplanted uphill.
                self.mass(b, [0., start, -10.6], [26., 0.46, 3.2], s.trim);
                self.mass(
                    Bevel,
                    [0., start + 0.46, -10.15],
                    [23., upper - 0.46, 2.3],
                    GLASS,
                );
                self.mass(Hip, [0., h - 0.2, -10.6], [27., 2.9, 3.2], s.wing);
                for side in [-1., 1.] {
                    self.mass(b, [side * 13., start, 0.], [2., upper + 0.9, 16.], s.wing);
                    self.mass(b, [side * 13.5, h + 0.7, 0.], [3., 0.4, 18.], s.trim);
                    self.slope(
                        [side * 11., start + 0.4 - h],
                        [side * 5., -0.2],
                        -11.63,
                        0.45,
                        0.42,
                        s.trim,
                    );
                }
                self.mass(Column, [k * 13., h + 1., 2.], [0.55, 5. + t, 0.55], STEEL);
                self.mass(Spire, [k * 13., h + 6. + t, 2.], [1.1, 1.65, 1.1], BRASS);
            }
        }
    }

    // Keep the actual openings over the door and the centre of the rear wall.
    // A wing's panes sit on its projected face, not behind the outer shell.
    fn windows(&mut self, h: House, s: Style, (u, v): (f32, f32)) {
        // Ordinary streets keep grouped openings after the detailed panes
        // disappear. Preserve the original pane layout on authored addresses.
        let distant = !self.detail;
        let area = neighborhood(h.c);
        let module = match area {
            "Chinatown" => 2.25,
            "Old Town" => 2.7,
            "University" => 3.2,
            "Exchange" => 2.1,
            "Docklands" => 5.4,
            _ => 3. + s.rhythm as f32 * 0.32,
        };
        let ordinary = hero_at(h).is_none() && !attraction(h);
        let curtain = area == "Exchange" && ordinary;
        let n = if distant { 1 } else { bays(8.4 * h.sx, module) };
        let glass = Shape::Box;
        if v.abs() > 9. {
            let front = v < 0.;
            let mut pane = |x: f32, base: f32, w: f32, rise: f32, col| {
                let z = if front && curtain {
                    -9.91
                } else if front {
                    match s.form {
                        Cliff => -11.35,
                        Longhouse => -11.06,
                        Croft if x * s.side > 0. => -11.56,
                        Workshop if x * s.side < 0. => -11.26,
                        Villa if x * s.side > 0. && (x.abs() - 7.).abs() < 2. => -12.25,
                        _ => -9.16,
                    }
                } else {
                    match s.form {
                        Lantern => 11.46,
                        Rotunda if (x - s.side * 4.).abs() < 2. => 12.18,
                        Arcade if base + rise < 3.35 + (self.height - 3.35) * 0.6 => 11.08,
                        _ => 9.16,
                    }
                };
                self.mass(glass, [x, base, z], [w, rise, 0.17], col);
            };
            for sign in [-1., 1.] {
                // Above the pane cutoff, keep the district's proportions
                // rather than stretching the same two slots over every wall.
                if distant && ordinary {
                    let span = h.floors as f32 * STOREY - 4.4;
                    let x = sign * 6.3;
                    match area {
                        "Chinatown" | "Garden Belt" | "Docklands" => {
                            let rows = (h.floors - 1).min(3);
                            let pitch = span / rows as f32;
                            let band = if area == "Docklands" { 0.33 } else { 0.56 };
                            for row in 0..rows {
                                pane(
                                    x,
                                    4. + (row as f32 + 0.2) * pitch,
                                    8.1,
                                    pitch * band,
                                    0x24394a,
                                );
                            }
                        }
                        "Old Town" | "University" => {
                            for dx in [-1.95, 1.95] {
                                pane(
                                    x + dx,
                                    4.,
                                    if area == "Old Town" { 1.75 } else { 2.55 },
                                    span,
                                    0x293c47,
                                );
                            }
                        }
                        "Exchange" => {
                            let w = if s.side == sign { 3.4 } else { 6.8 };
                            pane(x, 4., w, span, 0x7399a8);
                        }
                        _ => pane(x, 4., 7.4, span * 0.78, GLASS),
                    }
                    continue;
                }
                let count = if distant {
                    1
                } else {
                    match s.form {
                        Workshop => 1,
                        Cliff => 3,
                        Arcade => 2,
                        _ => n,
                    }
                };
                let step = 8.4 / count as f32;
                let vertical = (distant && h.floors > 3)
                    || area == "Exchange"
                    || (h.floors > 8 && matches!(s.form, Blade | Lantern | Rotunda));
                for j in 0..count {
                    let x = sign * (2.1 + step * (j as f32 + 0.5));
                    if vertical {
                        pane(
                            x,
                            3.85,
                            step * 0.6,
                            (h.floors as f32 * STOREY) - 4.25,
                            if j % 2 == 0 { GLASS } else { s.wing },
                        );
                    } else {
                        for f in 1..h.floors {
                            let lit = h
                                .seed
                                .wrapping_add((f as u32) * 11 + j + u32::from(sign > 0.))
                                .is_multiple_of(7);
                            let (width, rise) = match area {
                                "Chinatown" => (0.76, 1.9),
                                "Old Town" => (0.48, 2.05),
                                "University" => (0.52, 2.35),
                                "Docklands" => (0.93, 1.16),
                                "Hill Country" => (0.78, 1.7),
                                _ => match s.form {
                                    Workshop => (0.95, 1.),
                                    Terrace => (0.86, 1.8),
                                    Cliff => (0.85, 2.1),
                                    Croft => (0.5, 1.65),
                                    _ => (0.65, 1.9),
                                },
                            };
                            pane(
                                x,
                                STOREY * f as f32 + 0.88,
                                step * width,
                                rise,
                                if lit { 0xffd696 } else { 0x274052 },
                            );
                        }
                    }
                }
            }
        }
        if u.abs() > 12. {
            let side = u.signum();
            let face = |z: f32| {
                side * match s.form {
                    Cliff => 14.06,
                    Blade if side == s.side && z.abs() < 3. => 14.65,
                    Rotunda if side == s.side && z.abs() < 2. => 14.74,
                    Lantern if z.abs() < 4. => 13.66,
                    _ => 12.16,
                }
            };
            let count = if distant {
                1
            } else if matches!(s.form, Workshop | Longhouse) {
                2
            } else {
                bays(11. * h.sz, module)
            };
            let step = 11. / count as f32;
            for j in 0..count {
                let z = (j as f32 + 0.5) * step - 5.5;
                let x = face(z);
                let w = step * if s.form == Croft { 0.4 } else { 0.67 };
                if h.floors <= 3 && !distant {
                    for f in 0..h.floors {
                        self.mass(
                            glass,
                            [
                                if f == 0 { side * 12.16 } else { x },
                                f as f32 * STOREY + 0.85,
                                z,
                            ],
                            [0.16, 1.9, w],
                            GLASS,
                        );
                    }
                } else {
                    self.mass(
                        glass,
                        [x, 3.65, z],
                        [
                            0.15,
                            if s.form == Lantern {
                                (self.height - 4.) * 0.84
                            } else {
                                self.height - 4.
                            },
                            w,
                        ],
                        if j == 0 { s.trim } else { GLASS },
                    );
                }
            }
        }
    }

    // Keep the porch in the reverse view through the open door. The shop
    // displays stay street-side, but the hood shouldn't vanish at the sill.
    fn porch(&mut self, s: Style, bakery: bool) {
        if bakery {
            // Carry the oven return over to the door, not across the
            // reserved east frontage. Open rafters under a rising lean-to.
            self.mass(Shape::Box, [-1., 2.78, -10.42], [6.4, 0.14, 2.84], s.trim);
            self.slope(
                [-4.2, 3.43 - self.height],
                [2.2, 2.96 - self.height],
                -10.42,
                2.84,
                0.16,
                s.wing,
            );
            if self.close {
                for x in [-3.94, -2.88, -1.82, 1.82] {
                    self.mass(Shape::Box, [x, 2.7, -10.48], [0.15, 0.12, 2.96], BRASS);
                }
            }
            return;
        }
        let (hood, w, depth) = match s.form {
            Workshop => (Shape::Box, 10., 2.2),
            Cliff | Longhouse => (Hip, 19., 2.4),
            Croft | Villa => (Hip, 5.5, 2.6),
            Arcade | Rotunda => (Vault, 5., 1.85),
            _ => (Bevel, 7.5, 2.),
        };
        self.mass(
            hood,
            [0., 2.76, -9. - depth * 0.5],
            [w, 0.55, depth],
            s.trim,
        );
    }

    fn frontage(&mut self, s: Style, proxy: bool, reserved: bool) {
        if proxy {
            self.mass(Shape::Box, [0., 0., -9.06], [3., 2.7, 0.14], STEEL);
        }
        for k in [-1., 1.] {
            if reserved && k > 0. {
                continue;
            }
            let x = k * 6.75;
            if s.shop {
                self.mass(Shape::Box, [x, 0.44, -9.16], [8.4, 2.12, 0.16], 0x294356);
                if self.close {
                    for j in -2..=2 {
                        let u = x + j as f32 * 1.63;
                        self.mass(
                            Vault,
                            [u, 2.62, -9.98],
                            [1.63, 0.58, 2.],
                            if j % 2 == 0 { s.wing } else { STONE },
                        );
                        self.mass(Shape::Box, [u, 0.45, -9.27], [0.1, 2.14, 0.12], s.trim);
                    }
                }
            } else if s.form == Workshop {
                self.mass(Shape::Box, [x, 0.1, -9.16], [7.3, 2.8, 0.18], STEEL);
                if self.close {
                    for j in 1..=4 {
                        self.mass(
                            Shape::Box,
                            [x, 0.53 * j as f32, -9.28],
                            [7.15, 0.085, 0.1],
                            s.trim,
                        );
                    }
                }
            } else {
                let count = 2 + (s.rhythm % 2);
                let step = 8.6 / count as f32;
                for j in 0..count {
                    let u = x + (j as f32 - (count - 1) as f32 / 2.) * step;
                    let pane = step
                        * if matches!(s.form, Croft | Villa) {
                            0.46
                        } else {
                            0.74
                        };
                    self.mass(Shape::Box, [u, 0.76, -9.16], [pane, 1.64, 0.16], GLASS);
                    if self.close {
                        if matches!(s.form, Croft | Villa | Longhouse) {
                            for sign in [-1., 1.] {
                                self.mass(
                                    Shape::Box,
                                    [u + sign * pane * 0.65, 0.68, -9.21],
                                    [pane * 0.25, 1.78, 0.17],
                                    s.wing,
                                );
                            }
                        } else {
                            self.mass(Vault, [u, 2.39, -9.16], [pane, 0.56, 0.16], GLASS);
                        }
                    }
                }
            }
            if self.close {
                self.mass(Column, [k * 1.94, 0., -9.12], [0.48, 2.76, 0.34], s.trim);
                self.mass(Bevel, [k * 1.94, 2.57, -9.14], [0.7, 0.2, 0.47], s.wing);
            }
        }
    }
}

// Shared street rules, applied to ordinary parcels only. The room model is
// in design metres; derive bay counts and trim widths from the built width.
fn bays(width: f32, module: f32) -> u32 {
    (width / module).round().clamp(1., 6.) as u32
}

impl Shell<'_> {
    // Large members survive the pane and shopfront cutoffs. Set them forward
    // of the glass, above the doors and entirely outside the occupied plan.
    fn street_frame(&mut self, h: House, s: Style, area: &str) {
        let b = Shape::Box;
        let high = self.height;
        let sill = 3.9;
        let upper = high - sill;
        let k = s.side;
        let t = s.rhythm as f32;
        match area {
            "Exchange" => {
                // Carry the penthouse axis down the curtain wall. A blade,
                // bowed stair, paired fins or slab ends read from across the rail.
                let cap = Ridge::for_house(h);
                let x = cap.x;
                match cap.shape {
                    Drum => {
                        self.mass(Drum, [x, sill, -10.2], [5.4, upper + 3.6, 2.4], s.wall);
                        for y in [sill + upper * 0.45, high + 0.15] {
                            self.mass(Drum, [x, y, -10.45], [5.9, 0.72, 2.9], s.trim);
                        }
                    }
                    Vault => {
                        for dx in [-5., 5.] {
                            self.mass(b, [x + dx, sill, -10.3], [1., upper + 2., 2.6], s.trim);
                        }
                        self.mass(Vault, [x, high + 2., -10.3], [11., 3., 2.6], s.wall);
                    }
                    _ if cap.size[0] < 10. => {
                        self.mass(Bevel, [x, sill, -10.5], [3.6, upper + 5., 3.], s.trim);
                        self.mass(b, [x, sill, -12.04], [1.6, upper + 3., 0.2], s.wing);
                        self.mass(b, [-x * 2., sill, -10.42], [1.6, upper * 0.72, 1.2], s.wall);
                    }
                    _ => {
                        for j in 0..3 {
                            let f = j as f32 / 3.;
                            self.mass(
                                Bevel,
                                [x * (1. - 2. * f), sill + upper * f, -10.95],
                                [17., 0.76, 2.3],
                                s.trim,
                            );
                        }
                    }
                }
            }
            "Chinatown" => {
                // Suspended sign boards hung from the gallery returns.
                for sign in [-1., 1.] {
                    let drop = upper * if sign == k { 0.94 } else { 0.54 };
                    self.mass(
                        b,
                        [sign * 9.4, high - drop, -11.67],
                        [1.65, drop, 0.65],
                        0x9e3022,
                    );
                    self.mass(
                        b,
                        [sign * 9.4, high - drop, -12.06],
                        [1.9, 0.52, 0.22],
                        s.trim,
                    );
                }
            }
            "Old Town" | "University" => {
                // Projecting arched stairs in the gaps between the street bays.
                let w = if area == "Old Town" { 3.2 } else { 5. };
                let x = if area == "Old Town" { 0. } else { k * 8. };
                self.mass(b, [x, sill, -10.32], [w, upper, 2.64], s.trim);
                self.mass(
                    b,
                    [x, sill + 0.42, -11.7],
                    [w * 0.64, upper - 0.55, 0.18],
                    s.wing,
                );
                self.mass(Vault, [x, high, -10.32], [w, 1.9, 2.64], s.trim);
                self.mass(
                    Vault,
                    [x, high - 0.13, -11.7],
                    [w * 0.64, 1.45, 0.18],
                    s.wing,
                );
            }
            "Docklands" => {
                // The hoist rail is carried by a full-height loading frame.
                for dx in [-2., 2.] {
                    self.mass(
                        b,
                        [k * 8. + dx, 3.51, -10.48],
                        [0.8, high - 3.51 + 1.7, 2.96],
                        STEEL,
                    );
                }
                self.mass(b, [k * 8., high + 1.7, -11.24], [6., 0.92, 2.5], s.trim);
                self.slope(
                    [k * 6., sill - high],
                    [k * 10., 1.7],
                    -12.04,
                    0.32,
                    0.54,
                    s.trim,
                );
            }
            "Garden Belt" => {
                // A vine screen hangs across the staggered balcony fronts.
                for x in [k * 9., k * 3.] {
                    self.mass(b, [x, 3.88, -11.85], [0.72, high - 3.88 + 0.6, 0.5], s.wing);
                }
                self.mass(Bevel, [k * 6., high + 0.6, -10.65], [10., 0.54, 3.3], STONE);
            }
            _ => {
                // Pitched timber hood and tie beam over the central landing.
                let span = 4. + t;
                for sign in [-1., 1.] {
                    self.slope(
                        [sign * span, -0.45],
                        [0., 2.6 + t * 0.55],
                        -10.7,
                        3.4,
                        0.5,
                        s.wing,
                    );
                }
                self.mass(b, [0., high - 0.95, -10.7], [2. * span, 0.55, 3.4], s.trim);
            }
        }
    }

    fn street_order(&mut self, h: House, s: Style, front: bool) {
        let area = neighborhood(h.c);
        self.street_frame(h, s, area);
        let b = Shape::Box;
        let high = self.height;
        let k = s.side;
        let t = s.rhythm as f32;
        let width = 24. * h.sx;
        let post = (0.28 / h.sx).clamp(0.13, 0.48);
        let close = front && self.close;
        let detail = front && self.detail;
        match area {
            "Chinatown" => {
                // Narrow shophouse tenancies. A shared gallery spans the
                // shop signs; dark tile drip edges turn up at the returns.
                self.mass(b, [0., 3.29, -10.5], [24., 0.25, 3.], s.wing);
                self.mass(Hip, [0., high - 0.3, -10.5], [25., 1.15, 3.], 0x284e49);
                for end in [-1., 1.] {
                    self.slope(
                        [end * 10., 0.12],
                        [end * 13., 0.97],
                        -11.74,
                        0.47,
                        0.27,
                        0x284e49,
                    );
                    if detail {
                        self.mass(
                            b,
                            [end * 10.95, 3.54, -11.84],
                            [post, high - 3.54, 0.24],
                            s.trim,
                        );
                        self.mass(
                            Bevel,
                            [end * 10.97, 4.1, -12.15],
                            [0.72, 2.65, 0.65],
                            0x952e26,
                        );
                    }
                }
                if detail {
                    let n = bays(width, 4.2);
                    for j in 0..n {
                        let x = ((j as f32 + 0.5) / n as f32 - 0.5) * 21.;
                        self.mass(
                            Drum,
                            [x, 2.53, -11.65],
                            [post * 1.9, 0.72, 0.54 / h.sz.max(0.5)],
                            0xd94a28,
                        );
                        if close {
                            self.mass(
                                Drum,
                                [x, 2.44, -11.65],
                                [post, 0.13, 0.29 / h.sz.max(0.5)],
                                BRASS,
                            );
                        }
                    }
                    self.mass(b, [0., 4.42, -11.9], [22., 0.12, 0.16], s.wing);
                    if close {
                        for x in -5..=5 {
                            self.mass(
                                b,
                                [x as f32 * 2., 3.54, -11.9],
                                [post * 0.45, 0.89, 0.13],
                                s.wing,
                            );
                        }
                    }
                }
            }
            "Old Town" => {
                // A party-wall row, with one stepped street gable per title.
                let n = bays(width, 7.6).min(4);
                let w = 23.8 / n as f32;
                for j in 0..n {
                    let x = (j as f32 + 0.5) * w - 11.9;
                    let rise = 1.7 + ((s.rhythm + j) % 3) as f32 * 0.54;
                    self.mass(b, [x, high - 0.35, -9.4], [w - 0.14, rise, 0.8], s.wall);
                    self.mass(
                        b,
                        [x, high + rise - 0.35, -9.4],
                        [w * 0.63, 0.9, 0.8],
                        s.wall,
                    );
                    self.mass(
                        Hip,
                        [x, high + rise + 0.55, -9.55],
                        [w * 0.72, 0.56, 1.1],
                        s.wing,
                    );
                    if detail {
                        self.mass(
                            Vault,
                            [x, high + rise - 0.85, -9.86],
                            [1.4, 1.02, 0.2],
                            GLASS,
                        );
                    }
                }
                if detail {
                    for sign in [-1., 1.] {
                        self.mass(
                            b,
                            [sign * 11.55, 0., -9.13],
                            [post * 2., high, 0.24],
                            s.trim,
                        );
                        if close {
                            for j in 0..5 {
                                self.mass(
                                    b,
                                    [sign * 11.25, 0.15 + j as f32 * 0.61, -9.19],
                                    [post * 3., 0.38, 0.25],
                                    s.trim,
                                );
                            }
                        }
                    }
                }
            }
            "Exchange" => {
                // Recessed lobby and a vertical curtain wall above a deep
                // stone podium. Separate floor spandrels from the mullions.
                self.mass(Bevel, [0., 3.35, -10.2], [24., 0.52, 2.4], s.trim);
                self.mass(b, [0., 3.87, -9.42], [20., high - 3.87, 0.84], s.wing);
                let n = bays(width, 3.9);
                if detail {
                    for j in 0..=n {
                        self.mass(
                            b,
                            [20. * j as f32 / n as f32 - 10., 3.87, -9.98],
                            [post, high - 3.87, 0.36],
                            s.wall,
                        );
                    }
                    for f in (1..h.floors).step_by(if self.close { 1 } else { 3 }) {
                        self.mass(
                            b,
                            [0., f as f32 * STOREY, -9.86],
                            [20., 0.28, 0.18],
                            0x202e3a,
                        );
                    }
                }
                if close {
                    for sign in [-1., 1.] {
                        self.mass(b, [sign * 2.6, 0., -9.17], [post * 2., 3.35, 0.33], s.trim);
                    }
                }
            }
            "University" => {
                // A limestone portico and clock turret mark civic entrances.
                self.mass(b, [0., 3.25, -10.3], [12., 0.52, 2.6], s.trim);
                self.mass(Hip, [0., 3.77, -10.3], [12.6, 1.62, 2.6], s.wing);
                for x in [-5., -2.35, 2.35, 5.] {
                    self.mass(Column, [x, 0., -9.13], [post * 2., 3.25, 0.34], s.trim);
                }
                if h.purpose(0) == "University library" || s.rhythm == 0 {
                    self.mass(b, [k * 8., high - 0.25, -10.35], [3.6, 4.65, 2.7], s.wall);
                    self.mass(Spire, [k * 8., high + 4.4, -10.35], [4.5, 4., 3.2], PATINA);
                    if detail {
                        self.mass(Vault, [k * 8., high + 2., -11.8], [2.2, 1.55, 0.24], s.trim);
                    }
                }
            }
            "Garden Belt" => {
                // Staggered planted loggias with projecting white balcony lips.
                for f in (1..h.floors).step_by(2) {
                    let x = if f % 4 == 1 { k * 5. } else { -k * 5. };
                    let y = f as f32 * STOREY;
                    self.mass(Bevel, [x, y, -10.5], [13., 0.28, 3.], STONE);
                    if detail {
                        self.mass(b, [x, y + 0.28, -11.7], [12., 0.65, 0.48], s.wing);
                        for dx in [-3., 2.] {
                            self.mass(
                                Crown,
                                [x + dx, y + 0.81, -11.55],
                                [3.1, 1.05, 1.4],
                                0x51804b,
                            );
                        }
                    }
                }
            }
            "Docklands" => {
                // Steel loading apron, end hoist and a row of warehouse trusses.
                self.mass(b, [0., 3.15, -10.55], [23., 0.36, 3.1], STEEL);
                self.mass(b, [k * 8., high - 0.35, -10.75], [0.49, 1.1, 3.5], s.trim);
                if detail {
                    for x in [-10., -5., 5., 10.] {
                        self.mass(b, [x, 3.5, -9.34], [post * 1.5, high - 3.5, 0.68], STEEL);
                        self.slope(
                            [x - 1.5, 3.55 - high],
                            [x, 5.3 - high],
                            -10.4,
                            0.24,
                            0.24,
                            s.trim,
                        );
                    }
                }
            }
            "Hill Country" => {
                self.mass(b, [0., 3.35, 10.35], [25., 0.42, 2.7], s.wing);
                for sign in [-1., 1.] {
                    self.mass(
                        b,
                        [sign * 11., 3.77, 10.5],
                        [post * 2., high - 0.65, 0.52],
                        s.wing,
                    );
                    self.slope(
                        [sign * 11., 3.79 - high],
                        [sign * 7., -0.4],
                        11.1,
                        0.44,
                        0.35,
                        s.trim,
                    );
                }
                if detail {
                    self.mass(b, [0., 4.65, 11.5], [23., 0.17, 0.23], s.trim);
                }
            }
            _ => {
                // A covered entry with slim timber brackets and a rainwater tank.
                self.mass(
                    Drum,
                    [k * 12.95, 3.32, 4.],
                    [1.9, 2.8 + t * 0.35, 3.8],
                    s.wing,
                );
                if close {
                    for side in [-1., 1.] {
                        self.mass(b, [side * 2.5, 0., -9.15], [post, 2.77, 0.28], s.trim);
                    }
                }
            }
        }
    }
}

const STONE: u32 = 0xe3ca9d;
const PATINA: u32 = 0x367d79;
const TILE: u32 = 0x994e3a;
const GLASS: u32 = 0x44657e;
fn shell(h: House, d: f32, paint: u32, out: &mut Vec<Block>) -> Shell<'_> {
    Shell {
        origin: Pos::new(h.c.x, h.y(h.floors), h.c.z),
        height: h.floors as f32 * STOREY,
        paint,
        close: d < 45.,
        detail: d <= 95.,
        out,
    }
}

// The dominant section is also the entire distant cap. Repeated roofs
// collapse across the frontage, retaining their ridge direction and peak.
struct Ridge {
    shape: Shape,
    x: f32,
    base: f32,
    size: [f32; 3],
    color: u32,
    transverse: bool,
    spans: u32,
}

impl Ridge {
    fn for_house(h: House) -> Self {
        let (profile, v) = infill(h);
        let rise = 3. + f32::from(v % 6) * 0.55;
        let side = if v & 1 == 0 { 1. } else { -1. };
        let mut cap = Self {
            shape: Hip,
            x: 0.,
            base: 3.1,
            size: [25.5, rise, 20.],
            color: TILE,
            transverse: false,
            spans: 1,
        };
        match neighborhood(h.c) {
            "Chinatown" => {
                cap.size = [27., rise * 0.58, 21.];
                cap.color = 0x2c504a;
            }
            "Old Town" => {
                cap.spans = bays(h.sx * 24., 7.6).min(4);
                cap.transverse = true;
                cap.size = [24.2, rise * 0.78 + 0.82, 19.];
            }
            "University" => {
                cap.color = 0x40585c;
                cap.size = [25., rise + 1., 19.];
            }
            "Docklands" => {
                cap.spans = bays(h.sx * 24., 9.).min(4);
                cap.shape = Vault;
                cap.size = [24., rise * 0.72, 19.5];
                cap.color = STEEL;
            }
            "Garden Belt" => {
                cap.color = 0x845541;
                cap.size = [26., rise * 0.74, 20.];
                cap.transverse = matches!(profile, b'B' | b'D' | b'F');
            }
            "Exchange" => {
                // Vary the whole penthouse section, not just the paint.
                cap.base = 3.55;
                cap.x = side * 3.5;
                cap.color = GLASS;
                (cap.shape, cap.size) = match (profile, v % 3) {
                    (b'A' | b'D', _) | (b'B', 0) => (Bevel, [8., rise + 4., 14.]),
                    (b'B' | b'F', 1) => (Drum, [13., rise + 1., 13.]),
                    (b'C' | b'H', _) | (b'F', 0) => (Vault, [15., rise + 2., 15.]),
                    _ => (Bevel, [16., rise, 10.]),
                };
            }
            _ if h.c.y > 100. => {
                cap.size = [26., rise + 2., 20.];
                cap.color = STEEL;
            }
            _ if h.floors <= 3 => match profile {
                b'A' | b'E' | b'G' => (),
                b'C' | b'H' => {
                    cap.shape = Vault;
                    cap.color = STEEL;
                }
                _ => {
                    cap.spans = 2;
                    cap.color = PATINA;
                    cap.size[1] += 1.;
                }
            },
            _ => {
                // The taller rural profiles have individual bays and turrets.
                let r = 2. + f32::from(v >> 1) * 0.52;
                (cap.shape, cap.size, cap.color) = match profile {
                    b'B' | b'G' | b'D' => {
                        cap.x = if profile == b'B' { -side } else { side } * 9.;
                        (Spire, [6., r * 1.7, 6.], PATINA)
                    }
                    b'C' => (Vault, [23., r, 16.], STEEL),
                    b'E' => (Bevel, [21., 1., 14.], STEEL),
                    b'F' => (Dome, [22., r + 2., 17.], PATINA),
                    b'H' => {
                        cap.x = side * 8.;
                        (Dome, [8., r * 1.7, 10.], STONE)
                    }
                    _ => (Hip, [24., r, 17.], TILE),
                };
            }
        }
        cap
    }

    // Detailed shells are turned later by building(); skyline pieces are
    // already world-space. Swap dimensions only after scaling the parcel.
    fn block(&self, origin: Pos, yaw: f32, sx: f32, sz: f32) -> Block {
        let [w, rise, d] = self.size;
        let mut b = Block::part(
            origin,
            Pos::new(self.x * sx, self.base + rise / 2., 0.),
            Pos::new(w * sx, rise, d * sz),
            self.color,
            yaw,
            0.,
            0.,
        )
        .shaped(self.shape);
        if self.transverse {
            std::mem::swap(&mut b.size.x, &mut b.size.z);
            b.yaw += std::f32::consts::FRAC_PI_2;
        }
        b
    }
}

fn emit(h: House, d: f32, paint: u32, out: &mut Vec<Block>) {
    let mut shell = shell(h, d, paint, out);
    let Rect(x, z, w, b) = ROOF_PLANT;
    shell.slab([x, 1., z], [w, 2., b], STEEL);
    if let Some(e) = hero_at(h) {
        shell.hero(e);
        return;
    }
    if attraction(h) {
        return;
    }
    let area = neighborhood(h.c);
    if matches!(area, "Hill Country" | "Countryside") && h.c.y <= 100. && h.floors > 3 {
        let (profile, v) = infill(h);
        shell.infill(profile, v);
        return;
    }
    // The stair landing and the entire terrace remain open below the eaves.
    for side in [-1., 1.] {
        shell.mesh(Shape::Box, [side * 12.2, 0., 0.], [0.4, 3.2, 17.], paint);
    }
    let mut cap = Ridge::for_house(h);
    let n = cap.spans;
    if n > 1 {
        let w = 24. / n as f32;
        let peak = cap.size[1];
        for j in 0..n {
            cap.x = (j as f32 + 0.5) * w - 12.;
            cap.size[0] = w + if area == "Docklands" { 0. } else { 0.18 };
            cap.size[1] = peak - if j % 2 == 0 { 0.82 } else { 0. };
            cap.color = match (area, j % 2) {
                ("Old Town", 0) => TILE,
                ("Old Town", _) => 0x704335,
                ("Docklands", 0) => STEEL,
                ("Docklands", _) => 0x6a8083,
                _ => PATINA,
            };
            shell.out.push(cap.block(shell.origin, 0., 1., 1.));
        }
        return;
    }
    shell.out.push(cap.block(shell.origin, 0., 1., 1.));
    match area {
        "Exchange" => {
            shell.mesh(Bevel, [0., 3.1, 0.], [25., 0.46, 18.5], STEEL);
            // A lower mechanical wing steps away from the tall end.
            shell.mesh(
                Bevel,
                [-cap.x * 2., 3.55, 0.],
                [8., cap.size[1] * 0.43, 9.],
                paint,
            );
        }
        "Chinatown" => {
            shell.mesh(Drum, [0., 3.08, -10.5], [26.5, 0.38, 0.72], 0x48322a);
            shell.mesh(
                Hip,
                [0., 3. + cap.size[1] * 0.6, 0.],
                [22., 2.1, 11.],
                0x284e49,
            );
        }
        "University" => shell.mesh(Bevel, [0., 3., -9.3], [25., 0.42, 0.9], STONE),
        "Garden Belt" => shell.mesh(Crown, [7., 3.2, 4.], [5., 3.6, 5.], 0x57885d),
        _ => (),
    }
}

// A single footing through coarse terrain. The twelve rail addresses use
// their authored low-detail sections instead of the generic infill cap.
#[cfg(feature = "client")]
pub(super) fn silhouette(h: House, out: &mut Vec<Block>) {
    let s = Style::for_house(h);
    let hero = hero_at(h);
    let cap = (hero.is_none() && !attraction(h)).then(|| Ridge::for_house(h));
    let height = h.floors as f32 * STOREY + cap.as_ref().map_or(0., |r| r.base);
    out.push(Block::part(
        h.c,
        Pos::new(0., height * 0.5 - 1., 0.),
        Pos::new(h.w(), height + 2., h.d()),
        s.wall,
        h.yaw,
        0.,
        0.,
    ));
    if let Some(e) = hero {
        // The protected street is in world metres and faces -Z. Share the
        // same bays, ridge sections and gaps as the last exterior LOD, but
        // not the roof plant (the detailed stream's first block).
        shell(h, f32::INFINITY, s.wall, out).hero(e);
        return;
    }
    // The attraction layer owns the counter's roof and skyline.
    if let Some(cap) = cap {
        out.push(cap.block(Pos::new(h.c.x, h.y(h.floors), h.c.z), h.yaw, h.sx, h.sz));
    }
}

// Only the unoccupied shell. These are the complete view predicates in
// shell, exterior and windows; never cache room contents or lighting.
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct Exposure {
    close: bool,
    panes: bool,
    detail: bool,
    frontage: bool,
    front_windows: bool,
    rear_windows: bool,
    left: bool,
    right: bool,
}

pub(super) fn proxy(h: House, (u, v): (f32, f32), d: f32, out: &mut Vec<Block>) {
    type ShellCache = Cache<(Parcel, Exposure), Box<[Block]>>;
    thread_local! {
        static SHELLS: RefCell<ShellCache> = RefCell::new(Cache::new(256, 16384));
    }
    let view = Exposure {
        close: d < 45.,
        panes: d < 76.,
        detail: d <= 95.,
        frontage: v < -8.,
        front_windows: v < -9.,
        rear_windows: v > 9.,
        left: u < -12.,
        right: u > 12.,
    };
    SHELLS.with_borrow_mut(|shells| {
        shells.append((h.into(), view), out, |parts| {
            exterior(h, (u, v), d, false, parts);
        })
    });
}

pub(super) fn exterior(
    h: House,
    eye: (f32, f32),
    d: f32,
    rooms: bool,
    out: &mut Vec<Block>,
) -> u32 {
    let s = Style::for_house(h);
    emit(h, d, s.wall, out);
    // Near-range frame detail and full window arrays use separate cutoffs.
    let mut shell = shell(h, d, s.wall, out);
    shell.detail = d < 76.;
    shell.body(s, !rooms);
    if !attraction(h) && hero_at(h).is_none() {
        shell.street_order(h, s, eye.1 < -8.);
    }
    if d <= 95. && (rooms || eye.1 < -8.) {
        shell.porch(s, hero_at(h).is_some_and(|e| e.id == Design::FirstRise));
    }
    if eye.1 < -8. && d <= 95. && !(rooms && h.foyer(0).is_some()) {
        shell.frontage(s, !rooms, attraction(h));
    }
    shell.windows(h, s, eye);
    s.wall
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn parcel(e: &Hero) -> House {
        let h = nearby(Pos::new(e.x as f32, 0., e.z as f32))
            .unwrap_or_else(|| panic!("missing {:?}", e.id));
        assert_eq!((h.c.x, h.c.z), (e.x as f32, e.z as f32));
        h
    }
    // Project all eight rotated corners, not just the unrotated dimensions.
    fn corners(h: House, b: &Block) -> [Pos; 8] {
        std::array::from_fn(|n| {
            let half = |bit| if n & bit == 0 { -0.5 } else { 0.5 };
            let v = Pos::new(b.size.x * half(1), b.size.y * half(2), b.size.z * half(4))
                .rotated(b.yaw, b.pitch, b.roll);
            Pos::new(
                b.pos.x - h.c.x + v.x,
                b.pos.y - h.y(h.floors) + v.y,
                b.pos.z - h.c.z + v.z,
            )
        })
    }
    fn clear(h: House, b: &Block) {
        assert!(b.size.x > 0. && b.size.y > 0. && b.size.z > 0.);
        let v = corners(h, b);
        assert!(
            v.iter().all(|p| p.y + STOREY * h.floors as f32 >= 3.
                && p.x.abs() < 15.5
                && p.z.abs() < 12.9),
            "street clearance {:?} {b:?}",
            h.c
        );
        assert!(
            v.iter().all(|p| p.y > 2.6)
                || v.iter().all(|p| p.x >= 11.99)
                || v.iter().all(|p| p.x <= -11.99)
                || v.iter().all(|p| p.z <= -8.99)
                || v.iter().all(|p| p.z >= 8.99),
            "shell intrusion {:?} {b:?}",
            h.c
        );
    }
    fn visitor(pos: Pos) -> Game {
        Game {
            players: vec![crate::model::Player {
                pos,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn approach(h: House, distance: f32) -> Pos {
        let x = if h.modern() { h.layout().entry } else { 0. };
        h.point(x, h.y(0), -h.d() * 0.5 - distance)
    }

    // Isolate one address from neighbours, trees and moving residents. Return
    // just its street elevation for the monochrome district comparison.
    fn check_assembly(h: House) -> Vec<Block> {
        let eye = approach(h, 1.);
        let g = visitor(eye);
        let mut blocks = Vec::new();
        let mut start = 0;
        if h.modern() {
            modern::emit(&g, h, eye, &mut blocks);
            start = blocks.len();
            assert!(start > 0);
            if h.landmark().is_some() {
                monuments::emit(h, eye, &mut blocks);
            } else {
                frontages::emit(h, eye, &mut blocks);
            }
        } else {
            super::building(&g, h, eye, h.c.dist(eye), &mut blocks);
        }
        assert!(blocks.len() > start, "empty elevation {h:?}");
        let (entry, front) = h.metric(approach(h, 0.));
        let (overhang, apron) = match (h.modern(), h.landmark()) {
            (false, _) => (3.5, 3.9),
            (_, Some(_)) => (8., 8.),
            _ => (1.5, 3.),
        };
        let opening_head = h.modern().then(|| match h.layout().family {
            Family::Home | Family::Flats | Family::Hotel => 2.3,
            _ => 2.55,
        });
        for b in &blocks {
            assert!(
                b.size.x > 0. && b.size.y > 0. && b.size.z > 0.,
                "invalid size {h:?} {b:?}"
            );
            let (x, z) = h.metric(b.pos);
            // Project all three block axes into the parcel frame. Sum the
            // absolute half-extents to bound all eight transformed corners.
            let axis = |v: Pos| v.rotated(b.yaw - h.yaw, b.pitch, b.roll);
            let a = axis(Pos::new(b.size.x, 0., 0.));
            let c = axis(Pos::new(0., b.size.y, 0.));
            let d = axis(Pos::new(0., 0., b.size.z));
            let rx = (a.x.abs() + c.x.abs() + d.x.abs()) * 0.5;
            let ry = (a.y.abs() + c.y.abs() + d.y.abs()) * 0.5;
            let rz = (a.z.abs() + c.z.abs() + d.z.abs()) * 0.5;
            assert!(
                x.abs() + rx < h.w() * 0.5 + overhang && z.abs() + rz < h.d() * 0.5 + apron,
                "out of bounds {h:?} {b:?}: {x}±{rx}, {z}±{rz}"
            );
            let y = b.pos.y - h.y(0);
            // Sweep the entire approach out to the apron, not just a
            // shoulder-width sample at the wall. Include angled braces and
            // check the actual lintel height even on offset hotel doors.
            if let Some(head) = opening_head {
                assert!(
                    y + ry <= 0.03
                        || y - ry >= head - 0.002
                        || (x - entry).abs() - rx >= 1.198
                        || z - rz >= front + 0.25,
                    "intrusion into open approach {h:?} {b:?}"
                );
            }
            // Historic finish floors stand 2 cm above the datum.
            assert!(
                y + ry <= 0.03
                    || y - ry >= 2.1
                    || (x - entry).abs() - rx >= 0.9
                    || (z - front).abs() - rz >= 0.35,
                "blocked threshold {h:?} {b:?}"
            );
        }
        blocks.drain(..start);
        blocks
    }

    #[test]
    fn first_rise_porch_stays_open_in_both_directions() {
        let h = parcel(HEROES.iter().find(|e| e.id == Design::FirstRise).unwrap());
        for distance in [1.5, -1.5] {
            let eye = approach(h, distance);
            let mut blocks = Vec::new();
            super::building(&visitor(eye), h, eye, h.c.dist(eye), &mut blocks);
            let mut covered = false;
            for b in blocks {
                let v = corners(h, &b);
                if v.iter().all(|p| p.z > -8.85)
                    || v.iter().all(|p| p.x >= 1.49)
                    || v.iter().all(|p| p.x <= -1.49)
                {
                    continue;
                }
                let grade = h.y(0) - h.y(h.floors);
                assert!(
                    v.iter().all(|p| p.y <= grade + 0.03) || v.iter().all(|p| p.y >= grade + 2.69),
                    "bakery threshold obstructed: {b:?}"
                );
                covered |= v.iter().any(|p| p.z < -11.5 && p.y < grade + 3.)
                    && v.iter().any(|p| p.x < -1.5)
                    && v.iter().any(|p| p.x > 1.5);
            }
            assert!(covered, "no shelter at {distance} m");
        }
    }

    #[test]
    fn citywide_coverage_and_clearance() {
        let mut counts = [0; 3];
        let mut variants = BTreeSet::new();
        let mut out = Vec::new();
        for i in -63..63 {
            for j in -50..50 {
                houses(i, j, |h| {
                    check_assembly(h);
                    if h.modern() {
                        counts[1 + usize::from(h.landmark().is_some())] += 1;
                    } else {
                        counts[0] += 1;
                        // Also exercise the closed, roomless historic proxy.
                        out.clear();
                        let eye = approach(h, 30.);
                        super::building(&visitor(eye), h, eye, h.c.dist(eye), &mut out);
                        for b in &out {
                            assert!(
                                b.size.x > 0. && b.size.y > 0. && b.size.z > 0.,
                                "invalid historic proxy {h:?} {b:?}"
                            );
                        }
                        variants.insert(infill(h));
                        out.clear();
                        let s = Style::for_house(h);
                        emit(h, 0., s.wall, &mut out);
                        shell(h, 0., s.wall, &mut out).body(s, false);
                        // The first block is the collidable roof plant.
                        for b in &out[1..] {
                            clear(h, b);
                        }
                    }
                });
            }
        }
        eprintln!("historic/modern/landmark: {counts:?}");
        assert!(counts[0] >= HEROES.len() && variants.len() > 1);
        assert!(counts[1] > 1000);
        assert_eq!(counts[2], 6);
    }
    #[test]
    fn body_varies_without_roofs_or_colour_and_stays_clear() {
        let mut forms = BTreeSet::new();
        for (x, y, floors) in [
            (3100., 12., 2),
            (3100., 12., 3),
            (128., 8., 5),
            (460., 8., 12),
            (3110., 135., 2),
        ] {
            let mut sections = BTreeSet::new();
            for seed in 0..32 {
                let h = House {
                    c: Pos::new(x, y, 118.),
                    seed,
                    floors,
                    yaw: 0.,
                    sx: 1.,
                    sz: 1.,
                };
                let s = Style::for_house(h);
                if s.form == Cliff {
                    assert!(y > 100. || neighborhood(h.c) == "Hill Country");
                }
                forms.insert(s.form as u8);
                let mut out = Vec::new();
                shell(h, 150., s.wall, &mut out).body(s, false);
                for b in &out {
                    clear(h, b);
                }
                // Ignore caps and colours. Compare only wings crossing the
                // upper occupied storey, before the detailed windows appear.
                let slice = h.y(1) + 1.;
                let plan: Vec<_> = out
                    .iter()
                    .filter(|b| (b.pos.y - slice).abs() <= b.size.y / 2.)
                    .map(|b| {
                        (
                            (b.pos.x - x).round() as i32,
                            (b.pos.z - h.c.z).round() as i32,
                            b.size.x.round() as i32,
                            b.size.z.round() as i32,
                        )
                    })
                    .collect();
                sections.insert(plan);
            }
            if y <= 100. {
                assert!(sections.len() >= 3, "{floors} floors: {sections:?}");
            }
        }
        assert!(forms.len() >= 8);
    }

    #[test]
    fn scaled_frontages_turn_with_the_parcel() {
        let h = House {
            c: Pos::new(200., 0., -130.),
            sx: 1.68,
            sz: 1.15,
            yaw: 1.17,
            seed: 149,
            floors: 4,
        };
        assert_eq!(neighborhood(h.c), "Old Town");
        let mesh = check_assembly(h);
        let canopy = mesh
            .iter()
            .find(|b| {
                let (_, z) = h.metric(b.pos);
                z < -h.d() * 0.5 - 0.5 && b.size.z > 1. && b.size.x > 3. && b.pos.y < h.y(1)
            })
            .unwrap();
        let (_, z) = h.metric(canopy.pos);
        assert!((canopy.yaw - h.yaw).abs() < 0.001);
        assert!((z + canopy.size.z * 0.5 + h.d() * 0.5).abs() < 0.01);
    }

    #[test]
    fn district_streets_differ_before_color_and_roof() {
        let mut profiles = BTreeSet::new();
        for (area, x, y, z) in [
            ("Chinatown", -260., 0., 100.),
            ("Old Town", 200., 0., -130.),
            ("Exchange", 410., 0., 95.),
            ("University", 730., 0., 320.),
            ("Docklands", -720., 0., -130.),
            ("Garden Belt", -925., 0., 515.),
            ("Hill Country", 2500., 140., 700.),
            ("Countryside", 3600., 0., 2200.),
        ] {
            let h = House {
                c: Pos::new(x, y, z),
                sx: 1.2,
                sz: 1.06,
                yaw: 0.91,
                seed: 22,
                floors: 4,
            };
            assert_eq!(neighborhood(h.c), area);
            let geometry: Vec<_> = [22, 23, 24, 25]
                .into_iter()
                .map(|seed| {
                    let h = House { seed, ..h };
                    let mut parts: Vec<_> = check_assembly(h)
                        .into_iter()
                        .filter(|b| b.pos.y < h.y(h.floors) && h.metric(b.pos).1 < -h.d() * 0.5)
                        .map(|b| {
                            let (x, z) = h.metric(b.pos);
                            [x, b.pos.y - y, z, b.size.x, b.size.y, b.size.z]
                                .map(|u| (u * 10.).round() as i32)
                        })
                        .collect();
                    assert!(!parts.is_empty());
                    parts.sort_unstable();
                    parts
                })
                .collect();
            assert!(profiles.insert(geometry), "{area}");
        }
    }

    #[test]
    fn ordinary_frames_survive_mid_distance_and_leave_the_approach_open() {
        let mut sections = BTreeSet::new();
        for &(area, x, z) in neighborhood_centers() {
            let h = House {
                c: Pos::new(x, 0., z),
                floors: 5,
                seed: 22,
                sx: 1.,
                sz: 1.,
                yaw: 0.,
            };
            assert_eq!(neighborhood(h.c), area);
            let s = Style::for_house(h);
            let mut frame = Vec::new();
            shell(h, 140., s.wall, &mut frame).street_frame(h, s, area);
            assert!((3..=4).contains(&frame.len()));
            for b in &frame {
                clear(h, b);
            }
            for d in [15., 82., 140.] {
                let mut out = Vec::new();
                exterior(h, (0., -d), d, d < 24., &mut out);
                for b in &frame {
                    assert!(
                        out.iter().any(|p| p.pos == b.pos
                            && p.size == b.size
                            && p.shape == b.shape
                            && p.roll == b.roll),
                        "{area} at {d}"
                    );
                }
            }
            // No colour or roof needed to tell these street frames apart.
            let profile: Vec<_> = frame
                .iter()
                .filter(|b| b.pos.y < h.y(h.floors))
                .map(|b| {
                    [b.pos.x - x, b.pos.z - z, b.size.x, b.size.y, b.size.z]
                        .map(|v| (v * 10.).round() as i32)
                })
                .collect();
            assert!(sections.insert(profile), "{area}");
        }
    }

    #[cfg(feature = "client")]
    #[test]
    fn historic_infill_keeps_two_blocks_and_the_starting_street_ridges() {
        let mut forms = BTreeSet::new();
        let mut reserved = 0;
        for i in -63..63 {
            for j in -50..50 {
                for &h in settlement::lots(i, j) {
                    if h.modern() || hero_at(h).is_some() {
                        continue;
                    }
                    let mut sky = Vec::new();
                    silhouette(h, &mut sky);
                    let mut roofs = Vec::new();
                    emit(h, 140., Style::for_house(h).wall, &mut roofs);
                    if attraction(h) {
                        assert_eq!((sky.len(), roofs.len()), (1, 1));
                        reserved += 1;
                        continue;
                    }
                    let s = Style::for_house(h);
                    let mut frame = Vec::new();
                    shell(h, 140., s.wall, &mut frame).street_frame(h, s, neighborhood(h.c));
                    for b in &frame {
                        clear(h, b);
                    }
                    assert_eq!(sky.len(), 2, "{h:?}");
                    let [body, cap] = [sky[0], sky[1]];
                    assert_ne!(cap.shape, Shape::Box);
                    assert!(
                        (body.pos.y + body.size.y / 2. - (cap.pos.y - cap.size.y / 2.)).abs()
                            < 0.001
                    );
                    if neighborhood(h.c) == "Exchange" {
                        assert!(roofs.iter().any(|b| b.pos == cap.pos
                            && b.size == cap.size
                            && b.shape == cap.shape
                            && b.color == cap.color));
                        forms.insert((cap.shape as u8, cap.size.x as i32));
                    }
                }
            }
        }
        assert!(reserved > 0);
        assert!(forms.len() >= 3, "{forms:?}");
    }

    #[test]
    fn street_scene_budget() {
        // Measured blocks (near / skyline including distant roads and masses):
        // spawn 2841/3925, centre 2775/3957, Exchange 6626/3964. Site entrances
        // peak at 5586/4018. Allow roughly 15% growth in each stream.
        let sample = |pos: Pos, limit: usize| {
            let mut out = Vec::new();
            super::blocks(&visitor(pos), 0, &mut out);
            let near = out.len();
            eprintln!("{pos:?}: {near} near blocks");
            assert!((1..=limit).contains(&near), "near {pos:?}: {near}");
            #[cfg(feature = "client")]
            {
                out.clear();
                super::skyline(pos, &mut out);
                eprintln!("{pos:?}: {} skyline blocks", out.len());
                assert!(
                    (1..=4600).contains(&out.len()),
                    "skyline {pos:?}: {}",
                    out.len()
                );
            }
        };
        sample(spawn(), 3300);
        sample(Pos::default(), 3200);
        sample(Pos::new(480., 0., 120.), 7600);
        for &h in sites() {
            let limit = match h.landmark().unwrap() {
                Landmark::Crown => 6400,
                Landmark::Court => 3800,
                Landmark::Hotel => 1900,
                Landmark::Works | Landmark::Guild | Landmark::Glass => 2750,
            };
            sample(approach(h, 1.), limit);
        }
    }

    #[cfg(feature = "client")]
    #[test]
    fn stream_handoff_has_one_shell() {
        let historic = parcel(&HEROES[0]);
        assert!(!historic.modern());
        let sample = |infill| {
            settlement::CELLS
                .flat_map(|i| settlement::lots(i, 0))
                .copied()
                .find(|h| h.modern() && h.landmark().is_none() && h.downtown() == infill)
                .unwrap()
        };
        for h in [historic, sample(false), sample(true)]
            .into_iter()
            .chain(sites().iter().copied())
        {
            // The historic cutoff is from centre. Modern cutoffs are from
            // the footprint: even a long hall must not vanish near its end.
            let cutoff = if h.modern() { 110. } else { 160. - h.d() * 0.5 };
            // Keep the camera outdoors even if the probe overlaps a neighbouring
            // building (the historic indoor cutoff would otherwise be 110 m).
            // Downtown switches to a solid frontage within the near stream,
            // then transfers that same proxy to the skyline at 110 m.
            let shell = if h.downtown() { infill::SHELL } else { cutoff };
            let camera = |range| Pos {
                y: 400.,
                ..approach(h, range)
            };
            let mut detail = Vec::new();
            let mut proxy = Vec::new();
            let eye = camera(shell - 1.);
            if !h.modern() {
                super::building(&visitor(eye), h, eye, h.c.dist(eye), &mut detail);
                silhouette(h, &mut proxy);
            } else {
                modern::emit(&visitor(eye), h, eye, &mut detail);
                if h.landmark().is_some() {
                    monuments::emit(h, camera(cutoff + 1.), &mut proxy);
                } else {
                    frontages::emit(h, camera(cutoff + 1.), &mut proxy);
                }
            }
            // Identify the detailed shell and the distant solid independently:
            // neither an overlap nor a hole can pass by matching the other LOD.
            for range in [shell - 1., cutoff + 1.].into_iter().chain(
                h.downtown()
                    .then_some([shell + 1., cutoff - 1.])
                    .into_iter()
                    .flatten(),
            ) {
                let eye = camera(range);
                let mut near = Vec::new();
                let mut sky = Vec::new();
                super::blocks(&visitor(eye), 0, &mut near);
                super::skyline(eye, &mut sky);
                let count = |stream: &[Block], marker: Block| {
                    stream
                        .iter()
                        .filter(|b| {
                            b.pos == marker.pos && b.size == marker.size && b.shape == marker.shape
                        })
                        .count()
                };
                assert_eq!(
                    (
                        count(&near, detail[0]),
                        count(&near, proxy[0]),
                        count(&sky, detail[0]),
                        count(&sky, proxy[0])
                    ),
                    if range < shell {
                        (1, 0, 0, 0)
                    } else if range < cutoff {
                        (0, 1, 0, 0)
                    } else {
                        (0, 0, 0, 1)
                    },
                    "{h:?} {range}"
                );
            }
        }
    }
    #[cfg(feature = "client")]
    #[test]
    fn protected_street_keeps_its_authored_sections_at_handoff() {
        for e in HEROES.iter() {
            let h = parcel(e);
            assert_eq!((h.sx, h.sz, h.yaw), (1., 1., 0.));
            let mut street = Vec::new();
            let mut sky = Vec::new();
            emit(h, 159., Style::for_house(h).wall, &mut street);
            silhouette(h, &mut sky);
            // The body replaces the roof plant as the stream marker.
            assert_eq!(sky.len(), street.len(), "{:?}", e.id);
            assert!((2..=32).contains(&sky.len()), "{:?}", e.id);
            for (a, b) in street[1..].iter().zip(&sky[1..]) {
                assert_eq!(
                    (a.pos, a.size, a.shape, a.yaw, a.pitch, a.roll),
                    (b.pos, b.size, b.shape, b.yaw, b.pitch, b.roll),
                    "{:?}",
                    e.id
                );
            }
        }
    }

    #[test]
    fn distinct_hero_elevations_and_lod() {
        let mut shapes = BTreeSet::new();
        let mut addresses = BTreeSet::new();
        for e in HEROES.iter() {
            let h = parcel(e);
            assert!(addresses.insert((e.x, e.z)));
            let mut far = vec![];
            emit(h, 150., 0, &mut far);
            let mut near = vec![];
            emit(h, 0., 0, &mut near);
            let key = |b: &Block| {
                corners(h, b).map(|v| {
                    [
                        (v.x * 10.).round() as i32,
                        (v.y * 10.).round() as i32,
                        (v.z * 10.).round() as i32,
                    ]
                })
            };
            assert!(
                far.iter()
                    .any(|b| matches!(b.shape, Hip | Vault | Dome | Spire | Drum)),
                "missing distant silhouette {:?}",
                e.id
            );
            assert!(near.iter().any(|b| b.shape == Column));
            for b in &far {
                assert!(near.iter().any(|n| n.shape == b.shape && key(n) == key(b)));
            }
            // Monochrome X elevation: max height per metre, ignoring plant and trim.
            let mut outline = [0; 30];
            for b in &far[1..] {
                let v = corners(h, b);
                for (i, bin) in outline.iter_mut().enumerate() {
                    let x = i as f32 - 14.5;
                    // Intersect the twelve projected edges with the sample
                    // column. An AABB would turn every pitch into a flat roof.
                    for (n, a) in v.iter().enumerate() {
                        for bit in [1, 2, 4] {
                            let b = v[n ^ bit];
                            if a.x <= x && x < b.x {
                                let y = a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x);
                                *bin = (*bin).max((y * 4.).round() as i32);
                            }
                        }
                    }
                }
            }
            assert!(shapes.insert(outline), "duplicate profile {:?}", e.id);
            let mut p = Pos::new(h.c.x, h.c.y, h.c.z - 12.);
            p = walk(p, 0., 12., 0);
            assert!(inside(p), "{:?}", e.id);
            // Use the west stair in both directions. Each flight ends at
            // +Z; return along the aisle for the next flight.
            p = walk(p, -6., 0., 0);
            for floor in 1..=h.floors {
                for (dx, dz) in [(0., -6.), (-4., 0.), (0., 12.), (4., 0.), (0., -6.)] {
                    p = walk(p, dx, dz, 0);
                }
                assert!((p.y - h.y(floor)).abs() < 0.01, "{:?} {floor}", e.id);
            }
            for floor in (0..h.floors).rev() {
                for (dx, dz) in [(0., 6.), (-4., 0.), (0., -12.), (4., 0.), (0., 6.)] {
                    p = walk(p, dx, dz, 0);
                }
                assert!((p.y - h.y(floor)).abs() < 0.01, "{:?} {floor}", e.id);
            }
            p = walk(p, 6., 0., 0);
            p = walk(p, 0., -12., 0);
            assert!(!inside(p));
        }
    }
}
