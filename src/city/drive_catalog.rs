//! Fleet IDs are persistent. Keep the rows in ID order, not showroom order.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    Compact,
    Sport,
    Muscle,
    Luxury,
    Super,
    Suv,
    Truck,
    Van,
    Classic,
    Rally,
    Utility,
    Bike,
}

#[derive(Clone, Copy)]
pub(super) struct Model {
    pub name: &'static str,
    pub spec: Spec,
    pub class: Class,
    pub roof: f32,
    pub cabin: f32,
    pub glass: f32,
    pub accent: u32,
}

pub(super) const fn pair_reach() -> f32 {
    let mut radius_squared = 0.0_f32;
    let mut i = 0;
    while i < FLEET.len() {
        let s = FLEET[i].spec;
        radius_squared = radius_squared.max(s.length * s.length + s.width() * s.width());
        i += 1;
    }
    // Round up in decimetres, never down at a grazing contact.
    let mut reach = 1;
    while (reach * reach) as f32 <= 400. * radius_squared {
        reach += 1;
    }
    reach as f32 / 10.
}

pub(super) fn model(id: usize) -> Model {
    FLEET[id % FLEET.len()]
}

const fn entry(
    name: &'static str,
    class: Class,
    [mass, kw, front_drive]: [f32; 3],
    [axle, length, track]: [f32; 3],
    [lock, grip, cg, wheel_inertia]: [f32; 4],
    [roof, cabin, glass]: [f32; 3],
    accent: u32,
) -> Model {
    Model {
        name,
        class,
        roof,
        cabin,
        glass,
        accent,
        spec: Spec {
            mode: Mode::Street,
            mass,
            power: kw * 1000.,
            drive_ratio: 1.,
            front_drive,
            axle,
            length,
            track,
            lock,
            grip,
            cg,
            wheel_inertia,
        },
    }
}

// Each trio is short / large / fast. Geometry is half wheelbase, half length,
// half track in metres; the last group is roof height, cabin z, glass half length.
#[rustfmt::skip]
const FLEET: [Model; 72] = {
    use Class::*;
    [
        // 00–11: city traffic
        entry("Quay Finch",     Compact, [1110.,  91., 0.08], [1.26, 2.05, 0.81], [0.61, 1.04, 0.54, 0.98], [1.49, -0.13, 1.22], 0xf3bc49),
        entry("Parcel Lark",    Van,     [1920.,  96., 0.42], [1.62, 2.48, 0.81], [0.49, 0.93, 0.82, 1.85], [2.14, -0.16, 1.89], 0x368bb8),
        entry("Rill Arc",       Sport,   [1380., 207., 0.00], [1.39, 2.22, 0.81], [0.53, 1.19, 0.43, 1.18], [1.29, -0.24, 1.06], 0xe34452),
        entry("Penny Bell",     Bike,    [ 218.,  18., 0.00], [0.68, 1.02, 0.00], [0.68, 0.98, 0.59, 0.34], [1.17, -0.11, 0.34], 0x83dbca),
        entry("Arbor Steps",    Suv,     [1740., 148., 0.60], [1.38, 2.29, 0.83], [0.55, 1.01, 0.70, 1.48], [1.75, -0.21, 1.52], 0xb2c4b0),
        entry("Civicade Six",   Luxury,  [1810., 231., 0.22], [1.49, 2.48, 0.84], [0.52, 1.09, 0.54, 1.40], [1.48, -0.17, 1.43], 0xcbb48a),
        entry("Copper Button",  Classic, [ 894.,  58., 0.00], [1.15, 1.87, 0.69], [0.60, 0.89, 0.58, 0.88], [1.51, -0.22, 1.02], 0xf5e3b9),
        entry("Meter Moth",     Utility, [1520., 103., 1.00], [1.42, 2.23, 0.79], [0.62, 0.97, 0.67, 1.31], [1.94,  0.48, 0.95], 0xff9a23),
        entry("Furnace 8",      Muscle,  [1690., 274., 0.00], [1.42, 2.41, 0.85], [0.50, 1.02, 0.52, 1.52], [1.38, -0.39, 1.13], 0x292733),
        entry("Slate Skip",     Rally,   [1180., 156., 0.48], [1.23, 1.98, 0.80], [0.64, 1.14, 0.55, 1.09], [1.48, -0.08, 1.17], 0xdef345),
        entry("Dockhand 20",    Truck,   [1980., 164., 0.00], [1.65, 2.59, 0.86], [0.51, 0.95, 0.74, 1.89], [1.83,  0.51, 0.98], 0xc45230),
        entry("Sable Needle",   Sport,   [1060., 143., 0.00], [1.17, 1.94, 0.77], [0.59, 1.16, 0.42, 0.91], [1.22, -0.34, 0.82], 0x65e6ef),
        // 12–23
        entry("Loop Pip",       Compact, [ 932.,  67., 1.00], [1.14, 1.76, 0.73], [0.68, 1.00, 0.57, 0.82], [1.56, -0.06, 1.09], 0xff7761),
        entry("Marsh Runner",   Suv,     [2060., 187., 0.44], [1.47, 2.41, 0.86], [0.50, 0.98, 0.78, 1.78], [1.91, -0.19, 1.64], 0xd1b079),
        entry("Vesper Hall",    Luxury,  [2035., 302., 0.35], [1.58, 2.61, 0.86], [0.48, 1.12, 0.51, 1.61], [1.51, -0.24, 1.57], 0xd7deee),
        entry("Foxglove 12",    Classic, [1045.,  86., 0.00], [1.21, 2.04, 0.72], [0.56, 0.96, 0.48, 0.95], [1.31, -0.42, 0.88], 0xf7cd97),
        entry("Bread Shuttle",  Van,     [1685.,  88., 1.00], [1.48, 2.32, 0.80], [0.57, 0.96, 0.73, 1.52], [2.01, -0.11, 1.73], 0xb34b36),
        entry("Prism Flare",    Super,   [1460., 368., 0.24], [1.34, 2.24, 0.88], [0.48, 1.29, 0.39, 1.21], [1.16,  0.14, 0.95], 0x32ffd2),
        entry("Spoke Dart",     Bike,    [ 249.,  57., 0.00], [0.71, 1.07, 0.00], [0.57, 1.12, 0.56, 0.41], [1.12, -0.05, 0.39], 0xff5631),
        entry("Trestle Twin",   Truck,   [2140., 218., 0.36], [1.72, 2.72, 0.88], [0.47, 1.00, 0.77, 1.98], [1.89,  0.29, 1.32], 0x86bacc),
        entry("Ashcan V",       Muscle,  [1550., 252., 0.00], [1.35, 2.33, 0.83], [0.54, 0.99, 0.54, 1.38], [1.42, -0.35, 1.06], 0xe9ab2f),
        entry("Flint Switch",   Rally,   [1265., 196., 0.41], [1.29, 2.09, 0.82], [0.60, 1.18, 0.50, 1.16], [1.44, -0.16, 1.18], 0x34adfb),
        entry("Beacon Crew",    Utility, [1840., 127., 0.50], [1.56, 2.47, 0.84], [0.54, 0.99, 0.71, 1.67], [1.98,  0.35, 1.17], 0xf6e445),
        entry("Kitefoil GT",    Sport,   [1515., 263., 0.28], [1.43, 2.31, 0.85], [0.51, 1.21, 0.46, 1.33], [1.34, -0.20, 1.19], 0xbf96ff),
        // 24–35
        entry("Tuck Sprig",     Compact, [1035.,  82., 1.00], [1.24, 1.93, 0.76], [0.63, 1.03, 0.52, 0.90], [1.46, -0.17, 1.16], 0x8fd248),
        entry("Switchyard 4",   Utility, [2210., 145., 0.32], [1.68, 2.65, 0.87], [0.48, 0.94, 0.80, 1.97], [2.09,  0.66, 1.05], 0xff713b),
        entry("Ion Petal",      Super,   [1275., 331., 0.00], [1.29, 2.13, 0.86], [0.52, 1.31, 0.37, 1.07], [1.11,  0.08, 0.87], 0xf467ba),
        entry("Scree Jack",     Rally,   [1095., 142., 0.72], [1.18, 1.91, 0.78], [0.66, 1.11, 0.58, 1.01], [1.54, -0.04, 1.14], 0xfc8737),
        entry("Night Ferry",    Van,     [2270., 139., 0.00], [1.76, 2.76, 0.86], [0.46, 0.95, 0.84, 2.01], [2.27, -0.18, 2.15], 0x838ddb),
        entry("Regent Glass",   Luxury,  [1925., 265., 0.00], [1.54, 2.54, 0.85], [0.50, 1.08, 0.55, 1.53], [1.47, -0.32, 1.45], 0xe0c496),
        entry("Sundial Club",   Classic, [1220., 108., 0.00], [1.31, 2.21, 0.76], [0.53, 0.95, 0.56, 1.14], [1.46, -0.27, 1.17], 0xe8ecdf),
        entry("Crag House",     Suv,     [2295., 239., 0.47], [1.54, 2.55, 0.89], [0.49, 1.02, 0.79, 1.96], [1.98, -0.24, 1.74], 0xbf936a),
        // Long wheelbase: enough rack travel for the surveyed return loops at 3 m/s.
        entry("Iron Choir",     Muscle,  [1875., 356., 0.00], [1.50, 2.54, 0.88], [0.58, 1.08, 0.53, 1.66],  [1.40, -0.44, 1.23], 0xa82b43),
        entry("Longbow Low",    Bike,    [ 367.,  72., 0.00], [0.85, 1.23, 0.00], [0.49, 1.04, 0.48, 0.59], [1.05, -0.17, 0.43], 0xc6c3be),
        entry("Orchard Mule",   Truck,   [1765., 129., 0.00], [1.53, 2.40, 0.82], [0.56, 0.92, 0.71, 1.61], [1.76,  0.44, 0.89], 0x8ab569),
        entry("Lumen Rift",     Super,   [1570., 458., 0.32], [1.41, 2.35, 0.91], [0.45, 1.34, 0.40, 1.35], [1.19,  0.19, 1.04], 0x5ac8ff),
        // 36–47
        entry("Canal Cub",      Compact, [1165.,  99., 0.65], [1.30, 2.07, 0.79], [0.59, 1.06, 0.56, 1.05], [1.58, -0.14, 1.33], 0x59c8ac),
        entry("Platform Nine",  Van,     [2010., 118., 0.54], [1.66, 2.61, 0.84], [0.51, 0.98, 0.77, 1.79], [2.06, -0.24, 1.98], 0xe9b678),
        entry("Delta Snipe",    Sport,   [1215., 185., 0.00], [1.25, 2.07, 0.80], [0.57, 1.22, 0.40, 1.03], [1.20,  0.02, 0.92], 0xe95725),
        entry("Bridle Trail",   Bike,    [ 235.,  44., 0.00], [0.75, 1.13, 0.00], [0.63, 1.01, 0.66, 0.38], [1.32, -0.08, 0.37], 0xe2fa54),
        entry("Ballast King",   Truck,   [2470., 267., 0.40], [1.81, 2.83, 0.92], [0.46, 0.99, 0.83, 2.19], [2.03,  0.38, 1.36], 0xb3794c),
        entry("Velvet Mile",    Luxury,  [1715., 244., 0.00], [1.44, 2.39, 0.83], [0.54, 1.13, 0.49, 1.31], [1.39, -0.34, 1.24], 0xc89da8),
        entry("Pumice RS",      Rally,   [1335., 219., 0.37], [1.32, 2.15, 0.84], [0.59, 1.20, 0.52, 1.24], [1.47, -0.19, 1.23], 0xf4eafb),
        entry("Timber Gate",    Suv,     [1905., 175., 0.50], [1.42, 2.32, 0.85], [0.57, 0.96, 0.76, 1.73], [1.87, -0.12, 1.57], 0x578267),
        entry("Kiln Hammer",    Muscle,  [1780., 321., 0.18], [1.46, 2.46, 0.87], [0.51, 1.12, 0.50, 1.57], [1.36, -0.31, 1.16], 0xf75136),
        entry("Teacup Twin",    Classic, [ 765.,  42., 1.00], [1.05, 1.68, 0.66], [0.67, 0.91, 0.53, 0.72], [1.43, -0.03, 1.04], 0x80beb7),
        entry("Signal Box",     Utility, [1675., 114., 0.90], [1.49, 2.36, 0.81], [0.58, 1.00, 0.69, 1.42], [1.88,  0.21, 1.25], 0x2b78d5),
        entry("Zenith Veil",    Super,   [1395., 401., 0.00], [1.37, 2.28, 0.89], [0.47, 1.32, 0.36, 1.17], [1.09,  0.21, 0.93], 0xdcfb43),
        // 48–59
        entry("Chalk Chime",    Compact, [ 985.,  78., 0.00], [1.19, 1.84, 0.75], [0.65, 1.05, 0.51, 0.87], [1.42, -0.19, 1.03], 0xf6a3cb),
        entry("Cairn Crest",    Suv,     [2155., 285., 0.33], [1.51, 2.48, 0.88], [0.52, 1.10, 0.67, 1.74], [1.72, -0.26, 1.49], 0xabb7df),
        entry("Thunder Rent",   Muscle,  [1635., 305., 0.00], [1.39, 2.36, 0.86], [0.55, 1.07, 0.48, 1.46], [1.33, -0.41, 1.04], 0x753ccd),
        entry("Bramble Ace",    Classic, [ 952.,  95., 0.00], [1.16, 1.96, 0.73], [0.58, 0.99, 0.45, 0.92], [1.24, -0.36, 0.81], 0xd9b162),
        entry("Cable Tender",   Utility, [2095., 173., 0.38], [1.61, 2.58, 0.85], [0.52, 1.01, 0.75, 1.84], [2.04,  0.54, 1.09], 0xf0cd33),
        entry("Mirage Reed",    Sport,   [1290., 214., 0.15], [1.31, 2.16, 0.82], [0.55, 1.23, 0.44, 1.13], [1.28, -0.29, 0.99], 0x55d589),
        entry("Vane Sprint",    Bike,    [ 265., 103., 0.00], [0.72, 1.06, 0.00], [0.51, 1.23, 0.54, 0.43], [1.14,  0.02, 0.46], 0xfe335f),
        entry("Postmark XL",    Van,     [2380., 151., 0.45], [1.79, 2.79, 0.88], [0.45, 0.92, 0.88, 2.13], [2.39, -0.10, 2.21], 0xd3edff),
        entry("Halo Vector",    Super,   [1660., 496., 0.39], [1.46, 2.39, 0.92], [0.56, 1.35, 0.41, 1.41], [1.23,  0.11, 1.13], 0xed952c),
        entry("Tarmac Flea",    Rally,   [1145., 181., 0.50], [1.21, 1.95, 0.81], [0.62, 1.24, 0.46, 1.04], [1.37, -0.11, 1.08], 0x2cd7cf),
        entry("Gravel Baron",   Truck,   [2255., 245., 0.28], [1.69, 2.66, 0.90], [0.50, 1.04, 0.76, 2.04], [1.95,  0.46, 1.19], 0x997563),
        entry("Marble Court",   Luxury,  [2185., 344., 0.40], [1.64, 2.71, 0.89], [0.47, 1.14, 0.52, 1.72], [1.55, -0.26, 1.66], 0xdbc699),
        // 60–71
        entry("Alley Zest",     Compact, [1085., 122., 0.92], [1.25, 2.01, 0.78], [0.60, 1.11, 0.49, 0.96], [1.40, -0.15, 1.15], 0xffb02d),
        entry("Quarry Ramble",  Truck,   [1895., 196., 0.00], [1.58, 2.51, 0.85], [0.53, 0.98, 0.69, 1.72], [1.79,  0.57, 0.92], 0x9bcecf),
        entry("Silk Current",   Luxury,  [1965., 316., 0.30], [1.52, 2.51, 0.87], [0.51, 1.16, 0.47, 1.48], [1.43, -0.21, 1.38], 0xb5a4d9),
        entry("Driftwood TT",   Rally,   [1235., 205., 0.29], [1.27, 2.06, 0.83], [0.65, 1.16, 0.53, 1.12], [1.50, -0.12, 1.20], 0xe26e44),
        entry("Warden Six",     Utility, [2340., 201., 0.48], [1.71, 2.69, 0.89], [0.49, 1.03, 0.81, 2.08], [2.18,  0.31, 1.42], 0x6ee5ac),
        entry("Redline Psalm",  Muscle,  [1820., 382., 0.00], [1.48, 2.50, 0.89], [0.49, 1.11, 0.51, 1.63], [1.37, -0.46, 1.15], 0xf2d7b8),
        entry("Mosaic Four",    Classic, [1135.,  77., 1.00], [1.28, 2.11, 0.74], [0.62, 0.93, 0.60, 1.02], [1.55, -0.09, 1.28], 0x84a9da),
        entry("Town Lantern",   Van,     [1815., 134., 0.75], [1.55, 2.44, 0.82], [0.56, 1.02, 0.70, 1.57], [1.89, -0.21, 1.75], 0xe8879f),
        entry("Silica Wing",    Sport,   [1435., 288., 0.00], [1.36, 2.26, 0.86], [0.52, 1.26, 0.41, 1.23], [1.25, -0.14, 1.09], 0x378add),
        entry("Coast Pilgrim",  Bike,    [ 328.,  89., 0.00], [0.80, 1.19, 0.00], [0.55, 1.10, 0.61, 0.53], [1.38, -0.03, 0.49], 0xb5c0c6),
        entry("Ridgeline Oak",  Suv,     [1835., 162., 0.58], [1.40, 2.35, 0.84], [0.56, 1.04, 0.68, 1.56], [1.78, -0.17, 1.54], 0xd59f4e),
        entry("Corona Shard",   Super,   [1510., 477., 0.19], [1.38, 2.32, 0.90], [0.46, 1.37, 0.38, 1.26], [1.13,  0.17, 0.99], 0xa567ff),
    ]
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn unique_names_chassis_and_powertrains() {
        let mut names = HashSet::new();
        let mut chassis = HashSet::new();
        let mut powertrains = HashSet::new();
        for m in FLEET {
            let s = m.spec;
            assert!(names.insert(m.name), "{}", m.name);
            assert!(
                chassis.insert([s.axle, s.length, s.track].map(f32::to_bits)),
                "{}",
                m.name
            );
            assert!(
                powertrains.insert([s.power, s.front_drive, s.wheel_inertia].map(f32::to_bits)),
                "{}",
                m.name
            );
            assert_eq!(s.track == 0., m.class == Class::Bike);
            assert!(
                s.axle < s.length && m.cabin.abs() + m.glass <= s.length,
                "{}",
                m.name
            );
        }
    }

    #[test]
    fn stable_balanced_spawn_groups() {
        use Class::*;
        let groups = [
            [Compact, Classic, Rally, Bike],
            [Van, Suv, Truck, Utility],
            [Sport, Muscle, Luxury, Super],
        ];
        for (slot, classes) in groups.iter().enumerate() {
            for class in classes {
                assert_eq!(
                    FLEET
                        .iter()
                        .skip(slot)
                        .step_by(3)
                        .filter(|m| m.class == *class)
                        .count(),
                    6,
                    "{class:?}"
                );
            }
        }
        for (id, m) in FLEET.iter().enumerate() {
            assert_eq!(model(id).name, m.name);
            assert_eq!(model(id + 72).name, m.name);
        }
    }
}
