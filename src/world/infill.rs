//! Second survey, fitted *after* the historic and commuter addresses. No
//! settlement queries here: the spatial index is still under construction.
use super::*;

#[cfg(test)]
mod tests;

pub(super) const SHELL: f32 = 38.;
const SERIES: u32 = 0xd70a_0000;

impl House {
    // Use in settlement::overlaps only. The broad phase still needs the
    // full plot, including the garden, for tree and foundation queries.
    pub(super) fn fitting_plot(
        self,
        ordinary: impl FnOnce(House) -> (Pos, f32, f32),
    ) -> (Pos, f32, f32) {
        if self.downtown() {
            (self.c, self.w() * 0.5 + 1.6, self.d() * 0.5 + 1.6)
        } else {
            ordinary(self)
        }
    }

    // Call after the footprint test in urban::Plot::sample. Ordinary yard
    // ownership would mark these alleys as private gardens or parking.
    pub(super) fn public_alley(self, side: f32, end: f32) -> bool {
        self.downtown() && side.max(end) <= 3.5
    }

    pub(super) fn downtown(self) -> bool {
        self.seed & 0xffff_0000 == SERIES
    }
}

// Outside corners measured at the street, looking down the row. Widths
// include neither the service passage nor the occasional missing bay. The
// latter makes a court with two ways out, never an enclosed residual lot.
struct Row {
    x: f32,
    z: f32,
    angle: f32,
    bays: &'static [i32],
    floors: i32,
    gap: f32,
}

const QUAY: &[i32] = &[24, 21, 22, 31, 25, 22, 19, 28, 26, 21, 24];
const YARD: &[i32] = &[27, 21, 19, 28, 25, 22, 22, 27, 24, 21, 27];
const ARCADE: &[i32] = &[20, 24, 28, 19, 22, 31, 20, 25];
const MARKET: &[i32] = &[19, 21, 20, 26, 19, 23, 20];
const EXCHANGE: &[i32] = &[31, 22, 28, 35, 24, 26, 22, 33];

fn row(x: f32, z: f32, angle: f32, bays: &'static [i32], floors: i32, gap: f32) -> Row {
    Row {
        x,
        z,
        angle,
        bays,
        floors,
        gap,
    }
}

// Number the rows independently of how many earlier proposals survived.
// West of Foundry Lane, four level runs fold back on one another. The
// short end crossings bypass the larger courts in the rising rows beyond.
fn survey() -> impl Iterator<Item = Row> {
    [
        row(-1350., 20., 0., QUAY, 6, 3.5),
        row(-1350., 41., 0., YARD, 6, 3.5),
        row(-1350., 62., 0., QUAY, 6, 3.5),
        row(-1350., 83., 0., YARD, 6, 3.5),
        row(-1350., 119., -0.03, ARCADE, 9, 5.),
        row(-1346., 149., -0.04, MARKET, 12, 4.),
        row(-1340., 177., -0.08, EXCHANGE, 8, 5.),
        // Saltmarsh. North-facing row turns into the quay. Opposed returns
        // leave a triangular square behind the Milliners Walk bend.
        row(-948., 38., -0.055, QUAY, 5, 4.),
        row(-943., 66., -0.04, MARKET, 7, 5.),
        row(-940., 98., -0.12, ARCADE, 4, 3.5),
        row(-930., 131., -0.17, MARKET, 6, 4.),
        row(-811., 181., 2.98, MARKET, 8, 4.),
        row(-678., 40., -0.05, MARKET, 5, 4.),
        row(-912., -132., 0.29, YARD, 7, 5.),
        row(-914., -224., 0.24, ARCADE, 5, 6.),
        // The copper works, ropewalk and temple courts.
        row(-690., -144., 0.14, MARKET, 5, 4.),
        row(-455., -159., -0.28, MARKET, 7, 3.5),
        row(-404., -61., 0.02, MARKET, 6, 4.),
        row(-302., -149., -0.07, MARKET, 9, 4.5),
        row(-399., 25., -0.04, MARKET, 6, 3.5),
        row(-218., 24., 0.09, MARKET, 8, 4.),
        row(-376., 108., -0.08, MARKET, 5, 3.5),
        row(-174., 119., -0.26, MARKET, 7, 5.),
        // Bellfounders and the narrow fork below the cathedral.
        row(-136., -158., 0.26, ARCADE, 8, 4.),
        row(39., -221., 0.13, MARKET, 6, 3.5),
        row(118., -206., 0.03, ARCADE, 5, 4.),
        row(41., -45., 0., MARKET, 7, 4.),
        row(260., -55., 0.17, ARCADE, 8, 5.),
        row(301., -207., -0.48, MARKET, 5, 4.),
        // The taller banks turn east from Marble Arch. The ribbons behind
        // them descend to the basin in three-storey steps.
        row(353., -258., -0.26, EXCHANGE, 16, 5.),
        row(404., -291., -0.25, ARCADE, 13, 4.),
        row(453., -322., -0.22, MARKET, 10, 4.),
        row(517., -90., 0.12, EXCHANGE, 19, 4.),
        row(529., -195., 0.1, ARCADE, 15, 3.5),
        row(673., -146., 0.14, MARKET, 9, 4.),
        row(706., -237., 0.35, EXCHANGE, 12, 5.),
        row(761., -149., -0.32, ARCADE, 8, 4.),
        row(804., -208., -0.23, MARKET, 6, 4.),
        row(103., 45., -0.04, ARCADE, 11, 3.5),
        row(311., 44., 0.02, EXCHANGE, 17, 4.),
        row(508., 45., -0.02, ARCADE, 14, 4.),
        row(598., 126., 0.08, EXCHANGE, 12, 5.),
        row(314., 201., -0.19, ARCADE, 10, 4.),
        row(311., 236., -0.16, MARKET, 7, 3.5),
        row(325., 267., -0.21, MARKET, 6, 4.),
        // The college's dry courts and short transverse closes.
        row(645., 31., -0.03, QUAY, 8, 3.5),
        row(771., 64., -0.03, ARCADE, 5, 4.),
        row(816., 97., -0.08, MARKET, 7, 4.),
        row(820., 127., 0.01, MARKET, 6, 3.5),
        row(818., 220., -0.26, MARKET, 4, 4.),
        row(845., 259., -0.36, MARKET, 7, 5.),
        row(997., 31., 0., QUAY, 8, 3.5),
        row(999., 56., 0.01, YARD, 10, 4.),
        row(1007., 87., 0.03, EXCHANGE, 7, 4.),
        row(1008., 117., 0.04, MARKET, 5, 5.),
    ]
    .into_iter()
}

// Keep a three-metre-wide walk along the authored cut-throughs, even
// when a station is between two samples of the footprint.
fn crosses_walk(h: House, path: &[(f32, f32)]) -> bool {
    path.windows(2).any(|pair| {
        let [(x, z), (u, v)] = [pair[0], pair[1]];
        if h.c.x < x.min(u) - 28.
            || h.c.x > x.max(u) + 28.
            || h.c.z < z.min(v) - 28.
            || h.c.z > z.max(v) + 28.
        {
            return false;
        }
        let (x, z) = h.metric(Pos::new(x, 0., z));
        let (u, v) = h.metric(Pos::new(u, 0., v));
        let (w, d) = (h.w() * 0.5 + 2., h.d() * 0.5 + 2.);
        x.min(u) <= w
            && x.max(u) >= -w
            && z.min(v) <= d
            && z.max(v) >= -d
            && (x * v - z * u).abs() <= w * (v - z).abs() + d * (u - x).abs()
    })
}

fn sound(h: House) -> bool {
    const WALKS: &[&[(f32, f32)]] = include!("../../data/footways.in");
    let (x, z) = (h.c.x, h.c.z);
    if z.abs() < 24.
        || (x + 480.).abs() < 26.
        || (x.abs() < 76. && z.abs() < 156.)
        || ((x - 565.).abs() < 22. && z > 0. && z < 111.)
        || ((x - 784.).abs() < 42. && (z - 180.).abs() < 44.)
        || road_distance(x, z) < h.d() * 0.5 + 10.
        || terrain::park(x, z)
    {
        return false;
    }
    // A road crossing a rectangular lot must cross its boundary. Sampling
    // the perimeter every <= 3 m leaves margin for a bend between samples.
    let (w, d) = (h.w() * 0.5, h.d() * 0.5);
    for (along, across, swap) in [(w, d, false), (d, w, true)] {
        let n = (along * 2. / 3.).ceil() as i32;
        for i in 0..n {
            let a = along * (2. * i as f32 / n as f32 - 1.);
            for s in [-1., 1.] {
                let (u, v) = if swap {
                    (s * across, s * a)
                } else {
                    (s * a, -s * across)
                };
                let p = h.point(u, 0., v);
                if p.z.abs() < 16.
                    || (p.x + 480.).abs() < 15.
                    || terrain::reserved(p.x, p.z)
                    || terrain::park(p.x, p.z)
                    || road_distance(p.x, p.z) < 11.
                    || (terrain::grade(p.x, p.z) - h.c.y).abs() > 0.85
                {
                    return false;
                }
            }
        }
    }
    !WALKS
        .iter()
        .chain(urban::footways::APRONS)
        .any(|path| crosses_walk(h, path))
}

pub(super) fn houses() -> Vec<House> {
    let mut out = Vec::new();
    for (i, r) in survey().enumerate() {
        let (s, c) = r.angle.sin_cos();
        let mut along = 0.;
        for (j, &width) in r.bays.iter().enumerate() {
            let w = width as f32;
            let at = along + w * 0.5;
            along += w + r.gap;
            // A 16-bay block owns a disjoint set of low ten bits. The
            // high six bits can change tenancy without aliasing a neighbour.
            let key = i * 16 + j;
            assert!(j < 16 && key < 1024);
            let course = i < 4;
            if !course
                && matches!(
                    (i, j),
                    (4, 3) | (5, 3) | (8, 4) | (10, 3) | (30, 4) | (42, 2) | (52, 6)
                )
            {
                continue;
            }
            let recess = if course {
                0.
            } else {
                [0., 1.1, -0.6, 0.45, -1.][key % 5]
            };
            let d = if course {
                17.5
            } else {
                [20., 17.5, 21., 18.5, 24., 19.][key % 6]
            };
            let back = recess + d * 0.5;
            let x = r.x + at * c + back * s;
            let z = r.z - at * s + back * c;
            let mut h = House {
                c: Pos::new(x, terrain::grade(x, z), z),
                yaw: r.angle,
                sx: w / 24.,
                sz: d / 18.,
                seed: SERIES | (key as u16).wrapping_mul(40503) as u32,
                floors: r.floors
                    + if course {
                        0
                    } else {
                        [0, 1, -1, 2, 0, 0, -2, 1][key % 8]
                    },
            };
            if course {
                // Match the *actual* shop section, not just the floor count:
                // clinics, flats and market halls have different slab heights.
                for _ in 0..64 {
                    if h.layout().family == Family::Shop {
                        break;
                    }
                    h.seed = SERIES | ((h.seed as u16).wrapping_add(1024) as u32);
                }
            }
            let p = h.point(h.layout().entry, 0., -d * 0.5 - 2.6 * h.sz);
            h.c.y = terrain::grade(p.x, p.z);
            if sound(h) {
                out.push(h);
            }
        }
    }
    out
}
