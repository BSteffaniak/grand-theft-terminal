//! Number both sides by chainage. Vacant plots retain their numbers, so a
//! rejected foundation or a new intersection never renumbers a street.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn regional_address_census() {
    let r = region();
    let mut seen = BTreeSet::new();
    let mut legacy = Vec::new();
    let mut counts = [0; CENTERS.len()];
    let mut homes = counts;
    for &h in r.0.iter().flat_map(|s| &s.lots) {
        let Some(&address) = r.1.get(&h.seed) else {
            if !h.downtown() {
                legacy.push(h.seed);
            }
            continue;
        };
        let (id, _) = registry::catchment(h.c).unwrap();
        assert!(seen.insert(address), "duplicate {address:?}");
        assert!(h.modern() && h.landmark().is_none() && !h.downtown());
        assert!(district_at(h.c).is_some());
        let door = h.point(h.layout().entry, h.c.y, -h.d() / 2.);
        assert_eq!(address_at(door), Some(address));
        assert_eq!(support_live(h, door, 0, &Changes::new()), Some(h.c.y));
        assert!(h.c.x < 5400. && h.c.z > -8500.);
        counts[id] += 1;
        homes[id] += usize::from(h.floors == 1);
    }
    eprintln!(
        "{} numbered addresses: {counts:?}, detached {homes:?}",
        seen.len()
    );
    legacy.sort_unstable();
    assert_eq!(legacy.as_slice(), TITLES.as_slice());
    // Sorted address keys from the original 112-route survey before
    // moving any frontage. A count alone misses replacement lots.
    let fingerprint = legacy
        .iter()
        .fold(0u64, |h, &n| h.wrapping_mul(16777619) ^ n as u64);
    assert_eq!((legacy.len(), fingerprint), (1601, 0xca9b_6bed_1696_32fe));
    assert_eq!(seen.len(), r.1.len());
    assert!(seen.len() >= 12_000);
    assert!(counts[..2].iter().all(|&n| n >= 3000));
    assert!(counts[2..].iter().all(|&n| n >= 250));
    assert!(homes.iter().all(|&n| n >= 50));
    assert_eq!(nearby(spawn()).unwrap().seed, house(0, 0, 0).unwrap().seed);
}

fn frontage(p: Pos, nx: f32, nz: f32, seed: u32) -> Option<House> {
    let (id, distance) = registry::catchment(p)?;
    let suburb = zoning(p) == Some("Garden Belt");
    let cottage = suburb && seed % 5 < 3;
    let floors = match id {
        _ if cottage => 1,
        _ if suburb => 2 + (seed.is_multiple_of(7)) as i32,
        0 if distance < 390. => 11 + (seed % 17) as i32,
        0 if distance < 870. => 4 + (seed % 6) as i32,
        1 if (365. ..730.).contains(&distance) => 6 + (seed % 8) as i32,
        1 if distance < 365. => 3 + (seed % 4) as i32,
        _ => 2 + (seed % 3) as i32,
    };
    // Deep, narrow urban lots; smaller detached houses with front gardens
    // on the rim. Keep the full stair run in multi-storey buildings.
    let sx = if cottage { 0.68 } else { 0.80 } + ((seed >> 8) % 6) as f32 * 0.01;
    let sz = if cottage { 0.78 } else { 0.97 } + ((seed >> 13) % 7) as f32 * 0.025;
    let setback = 12.5
        + 9. * sz
        + if suburb {
            2. + ((seed >> 20) % 5) as f32
        } else {
            0.
        };
    let (x, z) = (p.x + nx * setback, p.z + nz * setback);
    let mut h = House {
        c: Pos::new(x, 0., z),
        sx,
        sz,
        seed,
        yaw: nx.atan2(nz),
        floors,
    };
    let center_gap = road_distance(x, z);
    if registry::catchment(h.c)?.0 != id || terrain::park(x, z) || center_gap < 9.5 + h.d() * 0.5 {
        return None;
    }
    let landing = h.point(h.layout().entry, 0., -h.d() * 0.5 - 2.6 * sz);
    h.c.y = terrain::grade(landing.x, landing.z);
    // A distance field is 1-Lipschitz. A clear bounding circle saves
    // eight network searches on the deeper suburban setbacks.
    let clear = center_gap >= 10. + (h.w() * 0.5).hypot(h.d() * 0.5);
    for u in [-12., 0., 12.] {
        for v in [-9., 0., 9.] {
            let q = h.at(u, 0., v);
            if (!clear && (u != 0. || v != 0.) && road_distance(q.x, q.z) < 10.)
                || (terrain::grade(q.x, q.z) - h.c.y).abs() > 3.8
            {
                return None;
            }
        }
    }
    Some(h)
}

pub(super) fn populate(r: &mut Region, routes: &BTreeMap<&str, &[Pos]>) {
    let mut used: BTreeSet<_> =
        r.0.iter()
            .flat_map(|s| s.lots.iter().map(|h| h.seed))
            .collect();
    for (name, _) in local_streets() {
        let Some(&points) = routes.get(name) else {
            continue;
        };
        let street = name.bytes().fold(2166136261u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(16777619)
        });
        let mut next = 15.;
        let mut number = 1u32;
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let len = a.dist(b);
            if len < 0.001 {
                continue;
            }
            let (dx, dz) = ((b.x - a.x) / len, (b.z - a.z) / len);
            while next <= len {
                let p = Pos::new(a.x + next * dx, 0., a.z + next * dz);
                for side in [-1., 1.] {
                    let n = number;
                    number += 1;
                    let mut seed = (street ^ n).wrapping_mul(0x9e37_79b9);
                    seed ^= seed >> 16;
                    while used.contains(&seed)
                        || seed >> 16 == 0xd70a
                        || (0xfff0_0000..0xfff0_0006).contains(&seed)
                    {
                        seed = seed.wrapping_add(0x85eb_ca6b);
                    }
                    let Some(h) = frontage(p, -side * dz, side * dx, seed) else {
                        continue;
                    };
                    if r.add(h) {
                        used.insert(seed);
                        r.1.insert(seed, (*name, n));
                    }
                }
                next += 28.;
            }
            next -= len;
        }
    }
}
