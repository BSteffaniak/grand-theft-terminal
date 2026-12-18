//! Subdivide actual block faces. Odd and even numbers still refer to the old
//! chainage survey, not the order in which buildings pass inspection.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod census;
mod frontage;
use frontage::Face;

// Flyovers aren't ground roads: reserve their pavement without creating
// junctions or frontage. Bound every chord, including both approach ramps.
fn under_flyover(h: House) -> bool {
    port_routes().any(|(name, road)| {
        if !name.ends_with(" Flyover") {
            return false;
        }
        let (a, b) = (road[0], road[road.len() - 1]);
        // These spans are straight. Skip distant decks before inspecting
        // individual chords, allowing for the rotated plot and shoulder.
        let reach = h.w().hypot(h.d()) / 2. + 8.;
        if (h.c.x - h.c.x.clamp(a.x.min(b.x), a.x.max(b.x))).abs() > reach
            || (h.c.z - h.c.z.clamp(a.z.min(b.z), a.z.max(b.z))).abs() > reach
        {
            return false;
        }
        road.windows(2).any(|pair| {
            let (a, b) = (pair[0], pair[1]);
            let mid = Pos::new((a.x + b.x) * 0.5, 0., (a.z + b.z) * 0.5);
            h.distance_to_edge(mid) < 6.25 + a.dist(b) * 0.5
        })
    })
}

// Keep whole foundation plots out of the municipal reservations, including
// plots sold on a cross street. The two limits are in metres along each
// local axis, not distances from a city centre.
fn reserved(h: House) -> bool {
    // Centre, bearing, half width and half depth. The long axis of the
    // greenway follows Gorse Walk from Ochre Terrace to High Orchard Drive.
    const EASEMENTS: [(f32, f32, f32, f32, f32); 3] = [
        (3086., -4952., 0., 78., 100.), // park between Coin and North Gardens
        (-5778., 5., -0.08, 324., 55.), // transfer tracks south of Bonded Stores
        (1718., -7712., 0.177, 33., 172.), // western bluffs greenway
    ];
    under_flyover(h)
        || EASEMENTS.iter().any(|&(x, z, yaw, w, d)| {
            let (dx, dz) = (x - h.c.x, z - h.c.z);
            let (s, c) = yaw.sin_cos();
            let (a, b) = (h.yaw - yaw).sin_cos();
            let (u, v) = (16. * h.sx, 13. * h.sz);
            (dx * c - dz * s).abs() < w + b.abs() * u + a.abs() * v
                && (dx * s + dz * c).abs() < d + b.abs() * v + a.abs() * u
        })
        || [-16., -8., 0., 8., 16.].into_iter().any(|u| {
            // Public paths can be narrower than a wall. Sample across the
            // foundation transition as well as the occupied plate.
            [-13., -6.5, 0., 6.5, 13.].into_iter().any(|v| {
                let p = h.at(u, 0., v);
                terrain::park(p.x, p.z) || super::super::urban::civic::reserve(p.x, p.z)
            })
        })
}

// Retain the room key for a surviving street/number, including the original
// collision sequence. Never take a protected title or a special building ID.
fn key(street: u32, number: u32, used: &BTreeSet<u32>) -> u32 {
    let mut seed = (street ^ number).wrapping_mul(0x9e37_79b9);
    seed ^= seed >> 16;
    while used.contains(&seed) || seed >> 16 == 0xd70a || (0xfff0_0000..0xfff0_0006).contains(&seed)
    {
        seed = seed.wrapping_add(0x85eb_ca6b);
    }
    seed
}

pub(super) fn populate(r: &mut Region, routes: &BTreeMap<&str, &[Pos]>) {
    let mut used: BTreeSet<_> =
        r.0.iter()
            .flat_map(|s| s.lots.iter().map(|h| h.seed))
            .collect();
    let stake = |x: f32, z: f32| (x.to_bits(), z.to_bits());
    let mut seen = BTreeSet::new();
    let mut junctions = BTreeSet::new();
    for (_, road) in local_streets() {
        for &(x, z) in road {
            if !seen.insert(stake(x, z)) {
                junctions.insert(stake(x, z));
            }
        }
    }
    for (name, _) in local_streets() {
        let Some(&points) = routes.get(name) else {
            continue;
        };
        if name.ends_with(" Bridge") {
            continue;
        }
        let street = name.bytes().fold(2166136261u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(16777619)
        });
        let mut start = 0;
        let mut chainage = 0.;
        let mut next = [1, 2];
        for (end, p) in points.iter().enumerate().skip(1) {
            if end + 1 != points.len() && !junctions.contains(&stake(p.x, p.z)) {
                continue;
            }
            let face = Face::new(&points[start..=end]);
            for (i, side) in [-1., 1.].into_iter().enumerate() {
                face.divide(side, street, |station, width, site| {
                    // Nearest original stake (15, 43, ...). A narrow split can
                    // claim the next unused number. Vacancies count too.
                    let slot = ((chainage + station - 15.) / 28.).round() as u32;
                    let number = next[i].max(2 * slot + 1 + i as u32);
                    next[i] = number + 2;
                    let seed = key(street, number, &used);
                    if let Some(h) = site.fit(width, seed)
                        && r.add(h)
                    {
                        used.insert(seed);
                        r.1.insert(seed, (*name, number));
                    }
                });
            }
            chainage += face.length();
            start = end;
        }
    }
}
