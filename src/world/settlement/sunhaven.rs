//! Sunhaven's long residential streets run parallel to the eastern shore.

// West to east, offsets from the market clock.
const FRONTAGES: [(&str, f32); 33] = [
    ("Kestrel Down", -1457.),
    ("Windmill Croft", -1367.),
    ("Golden Broom Rise", -1277.),
    ("Mallowbank Road", -1187.),
    ("Wren Orchard", -1097.),
    ("Pippin Vale", -1007.),
    ("Old Cider Walk", -917.),
    ("Honeycomb Lane", -827.),
    ("Beech Arbour", -737.),
    ("Yellow Kiln Road", -647.),
    ("Glaziers Row", -556.),
    ("Ochre Street", -466.),
    ("Copper Dial Way", -376.),
    ("Carillon Row", -284.),
    ("Nine Chimes Street", -192.),
    ("Almanac Street", -96.),
    ("Meridian Parade", 0.),
    ("Sun Penny Street", 96.),
    ("Gilders Lane", 192.),
    ("Lemon Arcade", 284.),
    ("Orangery Road", 376.),
    ("Glass Palm Terrace", 466.),
    ("Mimosa Steps", 556.),
    ("Coral Fan Avenue", 647.),
    ("Sundiver Road", 737.),
    ("Petrel Gardens", 827.),
    ("Ternwatch Terrace", 917.),
    ("Pilots Rest", 1007.),
    ("Sparmakers Row", 1097.),
    ("Marlinspike Street", 1187.),
    ("Braid Quay", 1277.),
    ("Amber Buoy Road", 1367.),
    ("Sunwake Esplanade", 1457.),
];

const CROSSINGS: [(&str, f32); 13] = [
    ("Sandmartin Crescent", -1415.),
    ("Dune Poppy Way", -1190.),
    ("Salt Meadow Road", -960.),
    ("Oystercatchers Drive", -715.),
    ("Pearl Button Street", -465.),
    ("Morning Ferry Road", -240.),
    ("Clockmarket Avenue", 0.),
    ("Packet Hall Road", 235.),
    ("Red Sails Street", 470.),
    ("Citrus Exchange", 705.),
    ("Caskwright Road", 950.),
    ("Apricot Hill", 1180.),
    ("Swallow Court", 1410.),
];

// Bow the outer terraces gently without moving the two axial approaches
// or changing any stake's distance from the clock.
fn stake(x: f32, z: f32) -> (f32, f32) {
    let (s, c) = (x * z / 80_000_000.).sin_cos();
    (3200. + x * c - z * s, -6500. + z * c + x * s)
}

pub(super) fn streets(out: &mut Vec<super::Street>) {
    const RADIUS: f32 = 1480.;
    let mut cross = CROSSINGS.map(|(name, _)| (name, Vec::new()));
    for (name, x) in FRONTAGES {
        let end = (RADIUS * RADIUS - x * x).sqrt();
        let mut road = Vec::new();
        let mut last_z = 0.;
        for ((_, z), (_, avenue)) in CROSSINGS.into_iter().zip(&mut cross) {
            if z.abs() <= end {
                // Carry the last block to the rim only where there's room for lots.
                if road.is_empty() && z + end >= 75. {
                    road.push(stake(x, -end));
                }
                last_z = z;
                let junction = stake(x, z);
                road.push(junction);
                avenue.push(junction);
            }
        }
        if end - last_z >= 75. {
            road.push(stake(x, end));
        }
        out.push((name, road));
    }
    out.extend(cross);
}
