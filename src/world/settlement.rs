//! A cell is just a spatial index. Each address is
//! surveyed along a named road, with its front door facing the verge.
use super::*;
use std::sync::OnceLock;

pub(super) mod foundations;
mod parcels;
pub(super) mod redstone;
mod registry;
mod reservations;
pub(super) mod sunhaven;
pub(super) mod towns;

use registry::Street;
pub use registry::{CENTERS, district_at, local_streets, zoning};

/// Postal lookup for the atlas and signage. Unlike zoning, this reads the
/// completed parcel index and must never be called while fitting a house.
pub fn address_at(p: Pos) -> Option<(&'static str, u32)> {
    let h = nearby(p)?;
    region().1.get(&h.seed).copied()
}

const TITLES: &[u32; 1601] = &include!("settlement/titles.in");
const SITES: [(f32, f32, f32, f32, f32, i32); 6] = include!("../../data/landmark-sites.in");
const FORECOURT: f32 = 18.;
const MARGIN: f32 = 8.;

impl House {
    pub(super) fn w(self) -> f32 {
        24. * self.sx
    }
    pub(super) fn d(self) -> f32 {
        18. * self.sz
    }
    pub(super) fn metric(self, p: Pos) -> (f32, f32) {
        let (s, c) = self.yaw.sin_cos();
        let (x, z) = (p.x - self.c.x, p.z - self.c.z);
        (x * c - z * s, x * s + z * c)
    }
    pub(super) fn local(self, p: Pos) -> (f32, f32) {
        let (x, z) = self.metric(p);
        (x / self.sx, z / self.sz)
    }
    pub(super) fn at(self, x: f32, y: f32, z: f32) -> Pos {
        self.point(x * self.sx, y, z * self.sz)
    }
    pub(super) fn point(self, x: f32, y: f32, z: f32) -> Pos {
        let (s, c) = self.yaw.sin_cos();
        Pos::new(self.c.x + (x * c + z * s), y, self.c.z + (z * c - x * s))
    }
    pub(super) fn contains(self, p: Pos, pad: f32) -> bool {
        if self.landmark().is_some() {
            let (x, z) = self.metric(p);
            // The grove exclusion (pad 5) also protects the public approach.
            let front = if pad >= 5. { FORECOURT } else { pad };
            return x.abs() <= self.w() / 2. + pad
                && z <= self.d() / 2. + pad
                && z >= -self.d() / 2. - front;
        }
        let (x, z) = self.local(p);
        x.abs() <= 12. + pad && z.abs() <= 9. + pad
    }
}

// One extra sector for rotated plots straddling either map edge.
pub(super) const CELLS: std::ops::Range<i32> = -126..126;
const WIDTH: usize = (CELLS.end - CELLS.start) as usize;
fn index(i: i32, j: i32) -> Option<usize> {
    (CELLS.contains(&i) && CELLS.contains(&j))
        .then(|| (j - CELLS.start) as usize * WIDTH + (i - CELLS.start) as usize)
}
#[derive(Default)]
struct Sector {
    lots: Vec<House>,
    overlap: Vec<House>,
}
struct Region(
    Vec<Sector>,
    std::collections::BTreeMap<u32, (&'static str, u32)>,
    std::collections::HashMap<u32, OnceLock<foundations::Pad>>,
);
// Separating axes of both plots, including a setback for eaves and the
// foundation transition. Close row houses are possible on parallel streets.
// Plot centre and half extents. A landmark's extra land is in front, not
// a scaled-up residential setback cutting through adjacent streets.
fn plot(h: House) -> (Pos, f32, f32) {
    if h.landmark().is_some() {
        let shift = (FORECOURT - MARGIN) / 2.;
        (
            h.point(0., h.c.y, -shift),
            h.w() / 2. + MARGIN,
            h.d() / 2. + MARGIN + shift,
        )
    } else {
        (h.c, 16. * h.sx, 13. * h.sz)
    }
}
fn overlaps(a: House, b: House) -> bool {
    let (pa, aw, ad) = a.fitting_plot(plot);
    let (pb, bw, bd) = b.fitting_plot(plot);
    [a.yaw, b.yaw].into_iter().all(|angle| {
        let span = |h: House, w: f32, d: f32| {
            let (s, c) = (angle - h.yaw).sin_cos();
            (c.abs() * w + s.abs() * d, c.abs() * d + s.abs() * w)
        };
        let (u, v) = span(a, aw, ad);
        let (w, d) = span(b, bw, bd);
        let delta = Pos::new(pa.x - pb.x, 0., pa.z - pb.z).unrotated(angle, 0., 0.);
        delta.x.abs() < u + w - 0.001 && delta.z.abs() < v + d - 0.001
    })
}
// A continuous development gradient along the commuter corridor, secondary
// centers and valleys. The outer band includes gaps rather than a wall.
fn density(p: Pos) -> f32 {
    let core = ((p.x - 55.) / 1550.).hypot((p.z + 0.14 * p.x) / 980.);
    let mut value = (1.28 - core).clamp(0., 1.);
    for (x, z, r) in [
        (-1030., -360., 630.),
        (1150., 480., 740.),
        (135., -950., 540.),
        (-1320., 630., 410.),
        (2000., -970., 420.),
    ] {
        value = value.max(0.66 - p.dist(Pos::new(x, 0., z)) / r);
    }
    value
        .max(0.29 - (p.z + 960.).abs() / 700.)
        .max(0.31 - p.z.abs() / 750.)
}

impl Region {
    fn add(&mut self, h: House) -> bool {
        let p = h.c;
        let Some(n) = index(cell(p.x), cell(p.z)) else {
            return false;
        };
        // Search and register the same rotated envelope. A compound can
        // intersect another plot without either containing the other's centre.
        let (centre, w, d) = plot(h);
        let (s, c) = h.yaw.sin_cos();
        // Include the tree clearance (17 × 14 in legacy half-extents)
        // even at the corners of a diagonally oriented lot.
        let w = w + h.sx;
        let d = d + h.sz;
        let dx = c.abs() * w + s.abs() * d;
        let dz = s.abs() * w + c.abs() * d;
        let cells = (cell(centre.x - dx)..=cell(centre.x + dx)).flat_map(|i| {
            (cell(centre.z - dz)..=cell(centre.z + dz)).filter_map(move |j| index(i, j))
        });
        if cells
            .clone()
            .any(|k| self.0[k].overlap.iter().any(|other| overlaps(*other, h)))
        {
            return false;
        }
        self.0[n].lots.push(h);
        for k in cells {
            self.0[k].overlap.push(h);
        }
        true
    }
    fn compile() -> Self {
        Self::with_infill(true)
    }

    fn with_infill(include_infill: bool) -> Self {
        let mut r = Self(
            (0..WIDTH * WIDTH).map(|_| Sector::default()).collect(),
            Default::default(),
            Default::default(),
        );
        // Original frontages keep their room keys and station approaches.
        for i in -7..=8 {
            if let Some(h) = house(i, 0, 0) {
                r.add(h);
            }
        }
        for i in -1..=0 {
            for j in -1..=0 {
                for k in 0..4 {
                    if let Some(h) = house(i, j, k) {
                        r.add(h);
                    }
                }
            }
        }
        for i in -10..=10 {
            for j in [0, -12] {
                if j == -12 && ![-4, -1, 2, 4].contains(&i) {
                    continue;
                }
                if let Some(h) = house(i * 6, j, 0) {
                    r.add(h);
                }
            }
        }
        // Reserve the four surveyed benches first. The cliff starts beyond
        // the back wall, the road is a short walk out of the front door.
        for (id, &(x, z, nx, nz, _, _)) in terrain::SCARPS.iter().enumerate() {
            r.add(House {
                c: Pos::new(x, terrain::grade(x, z), z),
                yaw: nx.atan2(nz),
                sx: 1.,
                sz: 1.,
                seed: 0xa119_3471u32.wrapping_mul(id as u32 + 1),
                floors: [3, 4, 5, 2][id],
            });
        }
        // Historic addresses have priority. Only use the bare survey here:
        // height(), sites() and street furniture all depend on this index.
        for (id, (x, z, yaw, w, d, floors)) in SITES.into_iter().enumerate() {
            r.add(House {
                c: Pos::new(x, terrain::grade(x, z), z),
                yaw,
                sx: w / 24.,
                sz: d / 18.,
                floors,
                seed: 0xfff0_0000 + id as u32,
            });
        }
        let routes: std::collections::BTreeMap<_, _> = road_routes().collect();
        // The original four surveys have 112 routes. Appended highways
        // must not compete with their second-pass infill for legacy keys.
        let old = reservations::Survey::original();
        // Return for narrow infill sites between the larger anchor lots.
        for infill in [false, true] {
            if infill && !include_infill {
                break;
            }
            for (name, points) in road_routes().take(reservations::ORIGINAL) {
                let mut hash = name.bytes().fold(2166136261u32, |h, b| {
                    (h ^ u32::from(b)).wrapping_mul(16777619)
                });
                let mut distance = 0.;
                let mut next = if infill { 4. } else { 17. };
                for pair in points.windows(2) {
                    let [a, b] = [pair[0], pair[1]];
                    let len = a.dist(b);
                    distance += len;
                    if distance < next || len < 0.01 {
                        continue;
                    }
                    hash = hash.wrapping_mul(1664525).wrapping_add(1013904223);
                    let density = density(a);
                    next = distance
                        + 30.
                        + (1. - density) * (23. + (hash % 74) as f32)
                        + (hash % 9) as f32;
                    if infill {
                        if density < 0.58 {
                            continue;
                        }
                        next = distance + 9.;
                        hash = hash.rotate_left(13);
                    }
                    for side in [-1., 1.] {
                        let seed = if side > 0. {
                            hash
                        } else {
                            hash.rotate_left(17)
                        };
                        // The 3cf8319 deeds are fixed. Highway regrading changes
                        // the landing datum, not which road stations were sold.
                        if TITLES.binary_search(&seed).is_err() {
                            continue;
                        }
                        let (nx, nz) = (side * (a.z - b.z) / len, side * (b.x - a.x) / len);
                        let district = neighborhood(a);
                        let wide = match district {
                            "Exchange" => 1.55,
                            "University" | "Docklands" => 1.72,
                            "Garden Belt" => 1.14,
                            _ => 1.,
                        };
                        let sx = if infill {
                            0.95
                        } else {
                            0.92 + ((seed >> 10) % 101) as f32 * 0.01 * (wide - 0.72)
                        };
                        let sz = if infill {
                            1.
                        } else {
                            0.95 + ((seed >> 19) % 77) as f32 * 0.01 * (wide - 0.66)
                        };
                        let setback =
                            12. + sz * 10. + (1. - density) * (7. + ((seed >> 7) % 11) as f32);
                        let (x, z) = (a.x + nx * setback, a.z + nz * setback);
                        let radius = (12. * sx).hypot(9. * sz);
                        if x.abs() > 4930.
                            || z.abs() > 3950.
                            || z.abs() < radius + 12.
                            || (z + 960.).abs() < radius + 13.
                            || (x + 480.).abs() < radius + 11.
                            || (x.abs() < 55. && (z - 120.).abs() < 31.)
                            || terrain::park(x, z)
                            || old.occupied(x, z, 9. + 9. * sz)
                        {
                            continue;
                        }
                        let y = terrain::grade(x, z);
                        let floors = match neighborhood(Pos::new(x, y, z)) {
                            "Exchange" => 9 + (seed % 19) as i32,
                            "Chinatown" => 3 + (seed % 5) as i32,
                            "Old Town" => 2 + (seed % 4) as i32,
                            "University" => 4 + (seed % 6) as i32,
                            "Docklands" => 2 + (seed % 5) as i32,
                            _ => 2 + ((seed % 6) as f32 * density.powf(1.5)).round() as i32,
                        };
                        let h = House {
                            c: Pos::new(x, y, z),
                            sx,
                            sz,
                            seed,
                            yaw: nx.atan2(nz),
                            floors,
                        };
                        if [-12., 0., 12.].into_iter().any(|u| {
                            [-9., 0., 9.].into_iter().any(|v| {
                                let q = h.at(u, y, v);
                                old.occupied(q.x, q.z, 9.5)
                            })
                        }) {
                            continue;
                        }
                        r.add(h);
                    }
                }
            }
        }
        drop(old);
        // Shrink only after fitting all plots. Otherwise a newly available
        // gap can displace a whole sequence of established addresses.
        for sector in &mut r.0 {
            for h in sector.lots.iter_mut().chain(&mut sector.overlap) {
                if !h.modern() || h.landmark().is_some() {
                    continue;
                }
                // Keep the surveyed centre and key. Vary the depth of
                // the garden and the width of the side passage.
                if h.floors == 2
                    && matches!(
                        neighborhood(h.c),
                        "Garden Belt" | "Countryside" | "Hill Country"
                    )
                    && (h.seed >> 4).is_multiple_of(3)
                {
                    h.floors = 1;
                    h.sx = 0.65 + 0.04 * ((h.seed >> 8) % 7) as f32;
                    h.sz = 0.72 + 0.05 * ((h.seed >> 16) % 5) as f32;
                } else if h.sx < 1.1 && h.sz <= 1.1 {
                    h.sx -= 0.04 * ((h.seed >> 8) % 4) as f32;
                    h.sz -= 0.05 * ((h.seed >> 16) % 4) as f32;
                }
                // Set the pad datum at the outer landing, not the centre of
                // the house. On a hillside a centre datum forces the entire
                // rise under the house into a two-metre strip at the door.
                let landing = h.point(h.layout().entry, 0., -h.d() * 0.5 - h.sz * 2.6);
                h.c.y = terrain::grade(landing.x, landing.z);
            }
        }
        reservations::ease_crossings(&mut r);
        // Fit the measured rows after shrinking the commuter plots so the
        // new alleys neither displace addresses nor inherit garden setbacks.
        if include_infill {
            for h in infill::houses() {
                r.add(h);
            }
        }
        parcels::populate(&mut r, &routes);
        // No changes to the fitting order or the historic survey. Defer the
        // extra grade samples until somebody visits this numbered parcel.
        r.2 = r.1.keys().map(|&seed| (seed, OnceLock::new())).collect();
        r
    }
}

fn region() -> &'static Region {
    static REGION: OnceLock<Region> = OnceLock::new();
    REGION.get_or_init(Region::compile)
}
fn sector(i: i32, j: i32) -> Option<&'static Sector> {
    let n = index(i, j)?;
    Some(&region().0[n])
}
pub(super) fn lots(i: i32, j: i32) -> &'static [House] {
    sector(i, j).map_or(&[], |s| &s.lots)
}
pub(super) fn close(x: f32, z: f32) -> &'static [House] {
    sector(cell(x), cell(z)).map_or(&[], |s| &s.overlap)
}
pub(super) fn foundation(x: f32, z: f32, natural: f32) -> f32 {
    for &h in close(x, z) {
        let p = Pos::new(x, natural, z);
        let t = if h.landmark().is_some() {
            let (u, v) = h.metric(p);
            // Level thresholds and side walks, then ease back into the
            // original hill. Never grade the carriageway or its shoulders.
            let edge = (u.abs() - h.w() / 2.).max(v.abs() - h.d() / 2.);
            if edge <= 1. {
                return h.c.y;
            }
            if edge >= MARGIN {
                continue;
            }
            ((edge - 1.) / (MARGIN - 1.)).max((8. - road_distance(x, z)) / 2.)
        } else {
            let (u, v) = h.local(p);
            if u.abs() >= 16. || v.abs() >= 13. {
                continue;
            }
            if u.abs() <= 12. && v.abs() <= 9. {
                return h.c.y;
            }
            if let Some(pad) = foundations::get(h) {
                return pad.surface(h, u * h.sx, v * h.sz, p);
            }
            ((u.abs() - 12.6) / 3.4).max((v.abs() - 10.4) / 2.6).max(0.)
        };
        if t < 1. {
            return h.c.y + (natural - h.c.y) * (t * t * (3. - 2. * t));
        }
    }
    natural
}

#[cfg(test)]
mod frontage {
    use super::*;
    use std::collections::BTreeMap;

    // Compare the same survey stations in both builds. Cast outward on each
    // side, accepting only a front wall facing this road within 32 metres.
    // Count a gap once, not once per missing station or per title.
    fn gaps(region: &Region) -> (usize, usize, usize) {
        let mut runs = 0;
        let mut missing = 0;
        let mut total = 0;
        for (_, road) in road_routes() {
            for side in [-1., 1.] {
                let mut gap = false;
                let mut next = 0.5;
                for pair in road.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    let len = a.dist(b);
                    if len < 0.001 {
                        continue;
                    }
                    let (dx, dz) = ((b.x - a.x) / len, (b.z - a.z) / len);
                    while next < len {
                        let p = Pos::new(a.x + dx * next, 0., a.z + dz * next);
                        next += 1.;
                        if density(p) < 0.5 {
                            gap = false;
                            continue;
                        }
                        let (nx, nz) = (side * dz, -side * dx);
                        let covered = [12., 24., 32.].into_iter().any(|d| {
                            let cell = index(cell(p.x + nx * d), cell(p.z + nz * d));
                            cell.is_some_and(|k| {
                                region.0[k].overlap.iter().any(|&h| {
                                    let (s, c) = h.yaw.sin_cos();
                                    let dot = nx * s + nz * c;
                                    if dot < 0.8 {
                                        return false;
                                    }
                                    let (x, z) = h.metric(p);
                                    let t = (-h.d() * 0.5 - z) / dot;
                                    (0.0..=32.).contains(&t)
                                        && (x + t * (nx * c - nz * s)).abs() <= h.w() * 0.5
                                })
                            })
                        });
                        total += 1;
                        missing += usize::from(!covered);
                        runs += usize::from(!gap && !covered);
                        gap = !covered;
                    }
                    next -= len;
                }
            }
        }
        (runs, missing, total)
    }

    // A neighbour seals a side opening if its occupied floor plate meets
    // the first metre of the outward normal at window height.
    fn sealed(p: Pos, other: House) -> bool {
        if p.y < other.c.y || p.y >= other.y(other.floors) {
            return false;
        }
        let (x, z) = other.metric(p);
        let floor = (0..other.floors)
            .rev()
            .find(|&f| p.y >= other.y(f))
            .unwrap();
        let Rect(u, v, w, d) = other.plate(floor);
        (x - u).abs() <= w * 0.5 && (z - v).abs() <= d * 0.5
    }

    #[test]
    fn side_opening_rejects_an_abutting_wall_not_a_lower_roof() {
        let h = sites()[0];
        let p = h.point(h.w() * 0.5 + 0.5, h.c.y + 1.5, 0.);
        let mut wall = h;
        wall.c = h.point(h.w() + 0.25, h.c.y, 0.);
        assert!(sealed(p, wall));
        let above = Pos {
            y: wall.y(wall.floors) + 1.,
            ..p
        };
        assert!(!sealed(above, wall));
        wall.c = h.point(h.w() + 2., h.c.y, 0.);
        assert!(!sealed(p, wall));
    }

    #[test]
    #[ignore = "paired regional settlement builds; run serially with --nocapture"]
    fn infill_gaps_and_side_openings() {
        let before = Region::with_infill(false);
        let after = Region::compile();
        let old = gaps(&before);
        let new = gaps(&after);
        let houses: Vec<_> = after.0.iter().flat_map(|s| &s.lots).copied().collect();
        let anchors: usize = before.0.iter().map(|s| s.lots.len()).sum();
        eprintln!(
            "B10 anchors={anchors} built={} dense frontage (gap runs, missing m, total m) \
             before={old:?} after={new:?}",
            houses.len()
        );
        assert_eq!(old.2, new.2);
        assert!(old.2 > 0 && new.1 <= old.1);
        assert!(houses.len() > anchors);
        let mut census = BTreeMap::new();
        let mut blocked = 0;
        for &h in &houses {
            if !h.modern() {
                continue;
            }
            // Match modern::perimeter's side bays (excluding the two end
            // walls); use each floor's actual plate, including setbacks.
            let spacing = match h.layout().family {
                Family::Industrial => 6.,
                Family::Hall => 4.8,
                Family::Home | Family::Flats | Family::Hotel => 3.3,
                _ => 4.,
            };
            let neighbours: Vec<_> = houses
                .iter()
                .filter(|b| {
                    let reach = (h.w().hypot(h.d()) + b.w().hypot(b.d())) / 2. + 1.;
                    b.c != h.c && b.c.dist(h.c) <= reach
                })
                .collect();
            for f in 0..h.floors {
                let Rect(x, z, width, depth) = h.plate(f);
                let span = depth - 2. * 0.22;
                let bays = (span / spacing).round().max(1.) as usize;
                for i in 0..bays {
                    let v = z + span * ((i as f32 + 0.5) / bays as f32 - 0.5);
                    for side in [-1., 1.] {
                        *census.entry(neighborhood(h.c)).or_insert(0_usize) += 1;
                        if neighbours.iter().any(|&&b| {
                            (0..=4).any(|k| {
                                let u = x + side * (width / 2. + k as f32 * 0.25);
                                sealed(h.point(u, h.y(f) + 1.5, v), b)
                            })
                        }) {
                            blocked += 1;
                            eprintln!("sealed {:08x} floor={f} side={side} bay={i}", h.seed);
                        }
                    }
                }
            }
        }
        eprintln!("B10 modern side openings={census:?} sealed={blocked}");
        assert!(!census.is_empty());
        assert_eq!(blocked, 0);
    }
}

#[test]
fn surveyed_compounds_reach_the_street() {
    let sites = sites();
    assert_eq!(sites.len(), SITES.len());
    for (id, &h) in sites.iter().enumerate() {
        assert_eq!(h.seed, 0xfff0_0000 + id as u32);
        assert_eq!(
            neighborhood(h.c),
            [
                "Exchange",
                "Docklands",
                "Old Town",
                "Chinatown",
                "University",
                "Hill Country"
            ][id]
        );
        // One metre grid across the whole plot, not just the centre sector.
        let (w, d) = (h.w().round() as i32, h.d().round() as i32);
        for i in 0..=w {
            for j in 0..=d {
                let p = h.point(i as f32 - h.w() / 2., h.c.y, j as f32 - h.d() / 2.);
                assert_eq!(nearby(p).map(|lot| lot.seed), Some(h.seed));
                assert_eq!(height(p.x, p.z), h.c.y);
                assert!(
                    !terrain::park(p.x, p.z) && road_distance(p.x, p.z) > 9.,
                    "{p:?}"
                );
                assert!((terrain::grade(p.x, p.z) - h.c.y).abs() < 4.1);
            }
        }
        // Walk from the actual carriageway, including the offset hotel door.
        let front = -h.d() / 2.;
        let door = h.point(h.layout().entry, h.c.y, front);
        let mut p = h.point(h.layout().entry, h.c.y, front - 22.);
        assert!(road_distance(p.x, p.z) < 5., "{p:?}");
        p.y = height(p.x, p.z);
        assert_eq!(p.y, terrain::grade(p.x, p.z));
        for t in 0..220 {
            let n = (220 - t) as f32;
            let q = walk(p, (door.x - p.x) / n, (door.z - p.z) / n, t);
            assert!((q.y - p.y).abs() < 0.02, "{p:?} -> {q:?}");
            p = q;
        }
        assert!(
            p.dist(door) < 0.01 && (p.y - door.y).abs() < 0.01,
            "{p:?} {door:?}"
        );
    }
    let hotel = sites[5];
    let rim = hotel.point(0., hotel.c.y, 110.);
    assert!(hotel.c.y - height(rim.x, rim.z) > 100.);
}
