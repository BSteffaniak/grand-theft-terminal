//! The cross-section is shared by the point sampler and the triangle cutter.
//! Distances are measured from the survey, not a grid or a tile origin.
use super::*;

pub(crate) const LANE_EDGE: f32 = 5.62;
pub(super) const REACH: f32 = 12.;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Street {
    Market,
    Avenue,
    Freight,
    Local,
    Country,
    Hill,
}

#[derive(Clone, Copy)]
struct Chord {
    a: Pos,
    dx: f32,
    dz: f32,
    length: f32,
    chain: f32,
    street: Street,
}
impl Chord {
    fn project(self, x: f32, z: f32) -> (f32, f32, f32) {
        let (u, v) = (x - self.a.x, z - self.a.z);
        let along = (u * self.dx + v * self.dz).clamp(0., self.length);
        (
            (u - along * self.dx).powi(2) + (v - along * self.dz).powi(2),
            self.chain + along,
            u * self.dz - v * self.dx,
        )
    }
}
#[derive(Default)]
struct Survey {
    blocks: faces::Blocks,
    chords: Vec<Chord>,
    index: BTreeMap<Bin, Vec<usize>>,
    junctions: BTreeMap<Bin, Vec<Pos>>,
}

// The source network is the ground stratum. Neither the train lines nor
// the elevated span over Meridian are inserted as candidate turn edges.
static ROADS: LazyLock<Survey> = LazyLock::new(|| {
    let mut roads = Survey::default();
    let mut graph = faces::Graph::default();
    for (name, route) in road_routes() {
        let street = match name {
            "Silk Exchange" | "Tea House Lane" | "Chinatown Gate" | "East Market" => Street::Market,
            "Meridian Street" | "Ridge Street" | "Jade Street" | "Observatory Boulevard" => {
                Street::Avenue
            }
            "Copper Quay" | "Railcut Road" => Street::Freight,
            "Cloud Road" | "High Divide" | "South Divide" | "Lighthouse Pass" => Street::Hill,
            _ => Street::Local,
        };
        let mut chain = 0.;
        for (i, &p) in route.iter().enumerate() {
            let town = terrain::downtown(p.x, p.z);
            let Some(&q) = route.get(i + 1) else { continue };
            let length = p.dist(q);
            if length < 0.001 {
                continue;
            }
            if (town || street == Street::Freight)
                && !crate::transit::trench(p.x, p.z)
                && !crate::transit::trench(q.x, q.z)
            {
                graph.link(p, q);
            }
            // Plain countryside has no alignment-specific features. Do not
            // duplicate the region-wide terrain BVH for those segments.
            if town || street != Street::Local || terrain::downtown(q.x, q.z) {
                let (dx, dz) = (q.x - p.x, q.z - p.z);
                for b in bins(
                    p.x + dx * 0.5,
                    p.z + dz * 0.5,
                    14. + dx.abs() * 0.5,
                    14. + dz.abs() * 0.5,
                ) {
                    roads.index.entry(b).or_default().push(roads.chords.len());
                }
                roads.chords.push(Chord {
                    a: p,
                    dx: dx / length,
                    dz: dz / length,
                    length,
                    chain,
                    street,
                });
            }
            chain += length;
        }
    }
    roads.blocks = graph.trace();
    for &p in &roads.blocks.nodes {
        for b in bins(p.x, p.z, 32., 32.) {
            roads.junctions.entry(b).or_default().push(p);
        }
    }
    roads
});

pub(super) fn enclosed(x: f32, z: f32) -> bool {
    ROADS.blocks.contains(x, z)
}

#[derive(Clone, Copy)]
pub struct Section {
    pub lanes: Ground,
    pub strips: [(f32, Ground); 5],
    #[cfg(feature = "client")]
    pub stop: bool,
    #[cfg(feature = "client")]
    pub center: bool,
}
impl Section {
    pub(super) fn at(self, d: f32) -> Option<Ground> {
        if d <= LANE_EDGE {
            return Some(self.lanes);
        }
        self.strips
            .into_iter()
            .find(|&(edge, _)| d <= edge)
            .map(|(_, g)| g)
    }
}

pub(super) fn section(x: f32, z: f32, d: f32) -> Section {
    use Finish::*;
    use Street::*;
    use Use::*;
    let key = bin(x, z);
    let town = terrain::downtown(x, z);
    let mut street = if town { Local } else { Country };
    let mut best = (d + 0.002).powi(2);
    let mut station = 0.;
    let mut side = 0.;
    if let Some(ids) = ROADS.index.get(&key) {
        for &i in ids {
            let c = ROADS.chords[i];
            let (dist, chain, offset) = c.project(x, z);
            if dist < best {
                best = dist;
                station = chain;
                side = offset;
                street = if town || matches!(c.street, Freight | Hill) {
                    c.street
                } else {
                    Country
                };
            }
        }
    }
    if terrain::park(x, z) {
        street = Country;
    }
    let urban = !matches!(street, Country | Hill);
    let radial = ROADS
        .junctions
        .get(&key)
        .into_iter()
        .flatten()
        .map(|p| (x - p.x).powi(2) + (z - p.z).powi(2))
        .fold(f32::INFINITY, f32::min);
    let along = (radial - d * d).max(0.).sqrt();
    let cross = urban && (8.0..10.5).contains(&along);
    let cut = urban && ((7.0..11.5).contains(&along) || street == Market);
    let g = Ground::new;
    let lanes = if cross {
        g(Crossing, if street == Local { Patch } else { Asphalt })
    } else if street == Market {
        g(Road, Setts)
    } else if urban && station.rem_euclid(77.) > 73. && along > 16. {
        g(Road, Patch)
    } else {
        g(Road, Asphalt)
    };
    let strips = if urban {
        // Preserve the continuous 7.7 m walking line. Utility pits and cycle
        // facilities occupy the *outer* strip and end before the sight triangle.
        let target = match street {
            Market => 11.5,
            Avenue => 10.,
            Freight => 9.,
            _ => 8.5,
        };
        // Taper the wider footways into the common junction landing. Keep
        // at least 2.05 m clear between the rolled edge and outer strip.
        let width = 8.5 + (target - 8.5) * ((along - 11.) / 16.).clamp(0., 1.);
        let walk = g(
            Sidewalk,
            match street {
                Market => Brick,
                Freight => Stone,
                _ => Walk,
            },
        );
        let entry_path = door_run(x, z);
        let clear = along > 16. && !entry_path;
        let (outer, edge) = if clear && street == Avenue {
            (width + 2., g(Cycle, Brick))
        } else if clear && street == Local && station.rem_euclid(16.) < 2. {
            (10.5, g(TreePit, Soil))
        } else if street == Freight && !entry_path {
            (12., g(Service, Yard))
        } else {
            (width + 0.5, walk)
        };
        [
            (6., if cross { lanes } else { g(Gutter, Patch) }),
            (6.45, if cut { g(Drop, Walk) } else { g(Curb, Square) }),
            (7., if cross { g(Drop, Tactile) } else { walk }),
            (width, walk),
            (outer, edge),
        ]
    } else {
        let shoulder = g(Shoulder, Gravel);
        let edge = if street == Hill && side > 0. {
            g(Sidewalk, Stone)
        } else if door_run(x, z) {
            g(Approach, Gravel)
        } else {
            g(Ditch, Soil)
        };
        [
            (6., lanes),
            (6.45, shoulder),
            (7., shoulder),
            (8., shoulder),
            (10., edge),
        ]
    };
    Section {
        lanes,
        strips,
        #[cfg(feature = "client")]
        stop: urban && (11.0..12.5).contains(&along),
        #[cfg(feature = "client")]
        center: along >= 12.5 && street != Market,
    }
}

fn door_run(x: f32, z: f32) -> bool {
    LAND.index.get(&bin(x, z)).is_some_and(|ids| {
        ids.iter().any(|&i| {
            let p = &LAND.plots[i];
            let dx = x - p.house.c.x;
            let dz = z - p.house.c.z;
            let (u, v) = (dx * p.cos - dz * p.sin, dx * p.sin + dz * p.cos);
            (u - p.entry).abs() < 2. && v <= -p.house.d() * 0.5 && -v <= p.house.d() * 0.5 + p.run
        })
    })
}
