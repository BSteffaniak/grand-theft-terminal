//! Survey stakes are shared with the road compiler. No terrain queries here:
//! roads are themselves an input to grade() and the parcel survey.
use super::*;

pub(super) type Street = (&'static str, Vec<(f32, f32)>);

/// Append-only atlas order. The first two entries are the regional cities.
pub const CENTERS: [(&str, f32, f32); 12] = [
    ("Sunhaven", 3200., -6500.),
    ("Redstone", -7200., 800.),
    (towns::NAMES[0], -7300., 3650.),
    (towns::NAMES[1], 4300., 6000.),
    (towns::NAMES[2], -2350., 5450.),
    (towns::NAMES[3], 1700., 5150.),
    (towns::NAMES[4], -7120., -1950.),
    (towns::NAMES[5], -4800., 5400.),
    (towns::NAMES[6], -220., 6750.),
    (towns::NAMES[7], -5500., -3550.),
    (towns::NAMES[8], 330., -7300.),
    (towns::NAMES[9], 500., -4930.),
];

pub const CITY_RADIUS: f32 = 1500.;
pub const TOWN_RADIUS: f32 = 600.;

pub(super) fn catchment(p: Pos) -> Option<(usize, f32)> {
    CENTERS.iter().enumerate().find_map(|(id, &(_, x, z))| {
        let r = if id < 2 { CITY_RADIUS } else { TOWN_RADIUS };
        let (dx, dz) = (p.x - x, p.z - z);
        (dx.abs() <= r && dz.abs() <= r && dx * dx + dz * dz <= r * r).then(|| (id, dx.hypot(dz)))
    })
}

/// Local names for signage; zoning deliberately uses the existing tenancy
/// families so an atlas label never turns a whole city into default diners.
pub fn district_at(p: Pos) -> Option<&'static str> {
    let (id, d) = catchment(p)?;
    Some(match id {
        0 if d < 390. => "Clockmarket",
        0 if p.x > 4110. || p.z < -7530. => "Sunwake Quays",
        0 if d < 870. => "Gilders",
        0 if p.x < 2720. => "Wren Orchard",
        0 => "Petrel Gardens",
        1 if d < 365. => "Assay Circle",
        1 if d < 730. => "Bullion Exchange",
        1 if d < 1000. => "Painted Jar",
        1 if p.z > 800. => "Cottonwood Tanks",
        1 => "Ember Rim",
        _ => CENTERS[id].0,
    })
}

pub fn zoning(p: Pos) -> Option<&'static str> {
    let (id, d) = catchment(p)?;
    Some(match id {
        0 if d < 390. => "Exchange",
        0 if p.x > 4110. || p.z < -7530. => "Docklands",
        0 if d < 870. && p.z > -6300. => "University",
        0 if d < 870. => "Old Town",
        1 if d < 365. => "Old Town",
        1 if d < 730. => "Exchange",
        1 if d < 1000. => "Chinatown",
        0 | 1 => "Garden Belt",
        _ if d > 285. => "Garden Belt",
        3 | 10 => "Docklands",
        2 | 6 | 9 => "Old Town",
        5 | 7 => "Countryside",
        8 => "University",
        _ => "Exchange",
    })
}

#[test]
fn regional_stakes_and_approaches() {
    use std::collections::BTreeSet;
    let mut names = BTreeSet::new();
    let key = |x: f32, z: f32| (x.to_bits(), z.to_bits());
    let mut connected = BTreeSet::new();
    for (x, z) in [
        (3200., -5090.),
        (3200., -7915.),
        (1743., -6500.),
        (4657., -6500.),
        (-5744., 800.),
        (-8656., 800.),
        (-7200., -656.),
        (-7200., 2256.),
    ] {
        assert!(
            local_streets()
                .iter()
                .any(|(_, road)| road.contains(&(x, z))),
            "missing approach {x},{z}"
        );
        connected.insert(key(x, z));
    }
    let mut pending: Vec<_> = local_streets().iter().collect();
    for (name, road) in local_streets() {
        assert!(names.insert(name), "duplicate {name}");
        assert!(road.len() >= 2 && road.windows(2).all(|p| p[0] != p[1]));
        assert!(road.iter().all(|&(x, z)| x < 5400. && z > -8500.));
    }
    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|(_, road)| {
            if road.iter().any(|&(x, z)| connected.contains(&key(x, z))) {
                connected.extend(road.iter().map(|&(x, z)| key(x, z)));
                false
            } else {
                true
            }
        });
        assert!(pending.len() < before, "unconnected {}", pending[0].0);
    }
    for (_, x, z) in CENTERS {
        assert!(connected.contains(&key(x, z)));
    }
}

pub fn local_streets() -> &'static [Street] {
    static LOCAL: OnceLock<Vec<Street>> = OnceLock::new();
    LOCAL.get_or_init(|| {
        let mut out = Vec::new();
        // Join regional roads at the city rims, never duplicate their radial
        // approaches. Each end copies an actual stake, not an interpolated
        // near miss. The two chains also give the towns a through route.
        let mut ranges = Vec::new();
        sunhaven::streets(&mut out);
        ranges.push(0..out.len());
        let start = out.len();
        redstone::streets(&mut out);
        ranges.push(start..out.len());
        for (id, &(_, x, z)) in CENTERS[2..].iter().enumerate() {
            let start = out.len();
            towns::streets(&mut out, id, x, z);
            ranges.push(start..out.len());
        }
        for (a, b, name, via) in [
            (1, 2, "Shale Coach Road", (-7470., 2900.)),
            (2, 7, "Cider Press Pass", (-6250., 4720.)),
            (7, 4, "Cloth Merchants Way", (-3670., 5260.)),
            (4, 8, "Weavers Divide", (-1150., 6370.)),
            (8, 5, "Seed Exchange Road", (870., 6100.)),
            (5, 3, "Pennant Turnpike", (3020., 5410.)),
            (1, 6, "Smelter Grade", (-6990., -1260.)),
            (6, 9, "Glaziers Pass", (-6480., -2860.)),
            (0, 10, "Plover Coast Road", (1270., -7250.)),
            (10, 11, "Royal Post Road", (190., -6050.)),
        ] {
            let gate = |i: usize| {
                out[ranges[i].clone()]
                    .iter()
                    .flat_map(|road| &road.1)
                    .copied()
                    .min_by(|&(u, v), &(x, z)| {
                        (u - via.0)
                            .hypot(v - via.1)
                            .total_cmp(&(x - via.0).hypot(z - via.1))
                    })
                    .unwrap()
            };
            out.push((name, vec![gate(a), via, gate(b)]));
        }
        out
    })
}
