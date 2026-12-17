//! Redstone grew outwards from the assay office, one circular claim at a time.

const CENTER: (f32, f32) = (-7200., 800.);
const RINGS: [&str; 16] = [
    "Assay Circle",
    "Stamp Mill Row",
    "Bullion Exchange",
    "Crucible Street",
    "Prospectors Parade",
    "Vermilion Arcade",
    "Salt Wagon Road",
    "Water Ticket Way",
    "Cottonwood Tank Drive",
    "Painted Jar Boulevard",
    "Rain Barrel Lane",
    "Gambel Oak Terrace",
    "Quailbrush Drive",
    "Sundog Crescent",
    "Desert Marigold Way",
    "Ember Rim Parkway",
];

// Each successive survey bisects the blocks of the previous one. New streets
// start at a T on an existing ring rather than converging on the old square.
const SPOKES: [(usize, &[&str]); 3] = [
    (
        3,
        &[
            "Mica Cut",
            "Roan Mule Road",
            "Tin Star Avenue",
            "Chalk Pass",
        ],
    ),
    (
        5,
        &[
            "Fire Opal Road",
            "Kiln Wash",
            "Pitcher Street",
            "Cistern Steps",
            "Ore Cart Avenue",
            "Split Pick Road",
            "Flint Ledger Way",
            "Jackrabbit Grade",
        ],
    ),
    (
        10,
        &[
            "Copper Kite Lane",
            "Garnet Spur",
            "Iron Bloom Road",
            "Saffron Clay Way",
            "Hopi Tea Lane",
            "Potters Wheel Road",
            "Little Gourd Street",
            "Singing Well Way",
            "Quartz Finch Road",
            "Starlight Corral",
            "Saddle Horn Street",
            "Long Lariat Lane",
            "Pinyon Gate",
            "Dry Thunder Road",
            "Moon Ladder Way",
            "Cinder Cone Drive",
        ],
    ),
];

pub(super) fn streets(out: &mut Vec<super::Street>) {
    // Half-block stakes keep the outer curves smooth. Reuse the survey for
    // every crossing and copy the first stake verbatim to close each loop.
    let mut rings = Vec::new();
    for (i, name) in RINGS.into_iter().enumerate() {
        let radius = 91. * (i + 1) as f32;
        let mut ring = Vec::with_capacity(65);
        for j in 0..64 {
            // Keep exact shared stakes with the regional approaches even
            // where sin(3π/2) and cos(3π/2) are rounded differently.
            let (s, c) = match j {
                0 => (0., 1.),
                16 => (1., 0.),
                32 => (0., -1.),
                48 => (-1., 0.),
                _ => (std::f32::consts::TAU * j as f32 / 64.).sin_cos(),
            };
            ring.push((CENTER.0 + radius * c, CENTER.1 + radius * s));
        }
        ring.push(ring[0]);
        rings.push((name, ring));
    }

    for (name, axis) in [("Headframe Avenue", 0), ("Sunbrick Street", 16)] {
        let mut road: Vec<_> = rings
            .iter()
            .rev()
            .map(|(_, ring)| ring[axis + 32])
            .collect();
        road.push(CENTER);
        road.extend(rings.iter().map(|(_, ring)| ring[axis]));
        out.push((name, road));
    }
    for (first, names) in SPOKES {
        let step = 64 / names.len();
        for (i, &name) in names.iter().enumerate() {
            let bearing = i * step + step / 2;
            let road = rings[first - 1..]
                .iter()
                .map(|(_, ring)| ring[bearing])
                .collect();
            out.push((name, road));
        }
    }
    out.extend(rings);
}
