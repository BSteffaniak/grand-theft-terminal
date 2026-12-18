//! Ground ownership, in metres. Sample the street and its hinterland separately
//! so a triangle cut at the back of the walk still has a real parcel behind it.
use super::*;
use std::{collections::BTreeMap, sync::LazyLock};
#[cfg(test)]
mod audit;
pub(crate) mod civic;
mod detours;
mod faces;
pub(crate) use furniture::{plaza_prompt, plaza_use};
pub(super) mod footways;
pub(crate) mod furniture;
mod links;
mod parks;
pub(crate) mod streets;
mod walks;

/// Same surveyed door and full-width route used by the regional walk audit.
#[cfg(any(test, feature = "client"))]
pub(crate) fn street_exit(p: Pos) -> Option<Vec<Pos>> {
    let plot = LAND
        .index
        .get(&bin(p.x, p.z))?
        .iter()
        .map(|&i| &LAND.plots[i])
        .find(|plot| {
            let h = plot.house;
            let door = h.point(plot.entry, h.c.y, -h.d() * 0.5);
            p.dist(door) < 0.002 && (p.y - door.y).abs() < 0.002
        })?;
    walks::connection(plot)
}

/// Ground-level feet, including both endpoints. No snap to a different deck.
/// Marked crossings are legal links; callers still handle signals and traffic.
#[allow(dead_code)] // Also built by the headless authority without atlas navigation.
pub(crate) fn accessible_walk(from: Pos, to: Pos) -> Option<Vec<Pos>> {
    walks::route(from, to)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Finish {
    Walk,
    Brick,
    Stone,
    Yard,
    Square,
    Asphalt,
    Setts,
    Patch,
    Timber,
    Gravel,
    Soil,
    Grass,
    Tactile,
}
impl Finish {
    pub fn grip(self) -> (f32, f32) {
        match self {
            // Keep the existing verified dry running envelope, including
            // high-grip stone tables and bonded carriageway repairs.
            Self::Asphalt | Self::Setts | Self::Patch => (1., 0.14),
            Self::Walk | Self::Square | Self::Tactile => (0.86, 0.25),
            Self::Stone => (0.80, 0.34),
            Self::Brick => (0.82, 0.32),
            Self::Yard => (0.76, 0.42),
            Self::Timber => (0.73, 0.36),
            Self::Gravel => (0.67, 0.64),
            Self::Soil => (0.55, 0.94),
            Self::Grass => (0.51, 1.05),
        }
    }
    /// Wetness in 0..1. Pass the result directly to the tyre model, without
    /// multiplying a second time by the legacy rain coefficient.
    pub fn contact(self, wet: f32) -> (f32, f32) {
        let (dry, drag) = self.grip();
        let loss = match self {
            Self::Brick | Self::Setts | Self::Stone => 0.42,
            Self::Timber => 0.5,
            Self::Gravel => 0.27,
            Self::Grass | Self::Soil => 0.46,
            _ => 0.36,
        };
        (dry * (1. - loss * wet.clamp(0., 1.)), drag)
    }
    #[cfg(feature = "client")]
    pub fn color(self, x: f32, z: f32) -> u32 {
        let (scale, a, b) = match self {
            Self::Walk => (4., 0xb9b1a0, 0xb4ab9a),
            Self::Brick => (6., 0xa86c55, 0xb77e64),
            Self::Stone => (5., 0x968d80, 0xa29889),
            Self::Yard => (12., 0x71757a, 0x777b80),
            Self::Square => (8., 0xc7b99e, 0xb7aa94),
            Self::Asphalt => return 0x464e59,
            Self::Setts => (3., 0x82756c, 0x8a7d73),
            Self::Patch => return 0x373f48,
            Self::Timber => (3., 0x9d7451, 0x926747),
            Self::Gravel => (9., 0xa99577, 0xad9b7f),
            Self::Soil => (8., 0x796044, 0x836c50),
            Self::Grass => (11., 0x678350, 0x708c55),
            Self::Tactile => return 0xe3b45a,
        };
        let u = ((x * 0.8 + z * 0.6) / scale).floor() as i32;
        let v = ((z * 0.8 - x * 0.6) / scale).floor() as i32;
        if (u + v) & 1 == 0 { a } else { b }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Use {
    RailCut,
    ChannelBed,
    Quay,
    Road,
    Crossing,
    Gutter,
    Curb,
    Drop,
    Sidewalk,
    Cycle,
    Shoulder,
    Ditch,
    TreePit,
    Building,
    Threshold,
    Approach,
    Forecourt,
    Passage,
    Service,
    BackCourt,
    Parking,
    Works,
    Garden,
    Park,
    Campus,
    Field,
    Vacant,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub usage: Use,
    pub material: Finish,
    /// Settlement seed. Never use a sector-local array index as an address.
    pub owner: Option<u32>,
}
impl Ground {
    fn new(usage: Use, material: Finish) -> Self {
        Self {
            usage,
            material,
            owner: None,
        }
    }
    #[cfg(any(test, feature = "client"))]
    fn finish(self) -> Option<Finish> {
        match self.usage {
            Use::Field | Use::Park | Use::RailCut => None,
            _ => Some(self.material),
        }
    }
}

type Bin = (i32, i32);
fn bin(x: f32, z: f32) -> Bin {
    ((x / 20.).floor() as i32, (z / 20.).floor() as i32)
}
fn bins(x: f32, z: f32, w: f32, d: f32) -> impl Iterator<Item = Bin> {
    let (a, b) = bin(x - w, z - d);
    let (c, e) = bin(x + w, z + d);
    (a..=c).flat_map(move |i| (b..=e).map(move |j| (i, j)))
}

struct Plot {
    house: House,
    entry: f32,
    run: f32,
    bypass: std::sync::OnceLock<Option<(f32, f32)>>,
    district: &'static str,
    developed: bool,
    sin: f32,
    cos: f32,
}
impl Plot {
    fn new(h: House) -> Self {
        let entry = if h.modern() { h.layout().entry } else { 0. };
        let (sin, cos) = h.yaw.sin_cos();
        let door = h.point(entry, h.c.y, -h.d() * 0.5);
        // Distance to a union of chords is 1-Lipschitz. March to the first
        // verge, not through a road into the opposite block. Do not extend
        // a private path through the next house or a railway cutting.
        let mut run = 0.;
        while run < 48. {
            let x = door.x - sin * run;
            let z = door.z - cos * run;
            let gap = road_distance(x, z) - 6.;
            if gap <= 0.
                || crate::transit::trench(x, z)
                || settlement::close(x, z)
                    .iter()
                    .any(|other| other.c != h.c && other.contains(Pos::new(x, 0., z), 1.5))
            {
                break;
            }
            run += gap.clamp(0.5, 2.);
        }
        Self {
            house: h,
            entry,
            run,
            bypass: std::sync::OnceLock::new(),
            district: neighborhood(h.c),
            developed: terrain::downtown(h.c.x, h.c.z) || h.landmark().is_some(),
            sin,
            cos,
        }
    }
    // Survey only physical support, never ground() or streets::section(),
    // while reserving land. Flare the path locally around a trunk or a
    // steep foundation transition; leave intact gardens elsewhere.
    fn bypass(&self, u: f32, front: f32) -> bool {
        let half = self.house.w() * 0.5;
        let lateral = (u - self.entry).abs();
        let side = u.abs() - half;
        let flank =
            (0.0..=4. * self.house.sx + 2.5).contains(&side) && front >= -self.house.d() - 2.;
        if front > self.run || (!flank && (front <= 0. || (lateral > 5. && side > 3.))) {
            return false;
        }
        let Some((start, end)) = *self.bypass.get_or_init(|| walks::obstruction(self)) else {
            return false;
        };
        if lateral <= 5. && (start..=end).contains(&front) {
            return true;
        }
        // A house bench is flat to 1.4 * sz, then blends back into the hill
        // by 4 * sz. Take the walk along the bench to the contour crossing
        // rather than trying to descend the steepest part in front of the
        // door. Return via a level-side collector or take a flank to the
        // road. Leave the intervening garden unpaved.
        if start > 1. || self.house.landmark().is_some() {
            return false;
        }
        let outer = 4. * self.house.sz + 2.5;
        // Some doors face directly downhill. Continue around the corner
        // to the elevation of the house centre, where the side transition
        // may be flush even when the entire front is too steep.
        if flank && front <= outer {
            return true;
        }
        front > 0. && (front <= outer || (-3.3..=4.8).contains(&side))
    }
    fn sample(&self, x: f32, z: f32) -> Option<(u8, f32, Ground)> {
        use Finish::*;
        use Use::*;
        let h = self.house;
        let (dx, dz) = (x - h.c.x, z - h.c.z);
        let (u, v) = (dx * self.cos - dz * self.sin, dx * self.sin + dz * self.cos);
        let side = u.abs() - h.w() * 0.5;
        let front = -v - h.d() * 0.5;
        let end = v.abs() - h.d() * 0.5;
        let dist = side.max(0.).powi(2) + end.max(0.).powi(2);
        let claim = |rank, usage, material| {
            Some((
                rank,
                dist,
                Ground {
                    usage,
                    material,
                    owner: Some(h.seed),
                },
            ))
        };
        let works = self.district == "Docklands" || h.landmark() == Some(Landmark::Works);
        let market = h.landmark() == Some(Landmark::Court) || self.district == "Chinatown";
        let apron = if works {
            Yard
        } else if market {
            Brick
        } else if self.district == "Old Town" {
            Stone
        } else {
            Square
        };
        if side <= 0. && end <= 0. {
            if h.landmark() == Some(Landmark::Court) && u.abs() < 17. && (v - 2.).abs() < 12.5 {
                return claim(0, BackCourt, Brick);
            }
            return claim(0, Building, apron);
        }
        if front > 0. && front <= self.run && (u - self.entry).abs() <= 1.6 {
            return if front <= 2. {
                claim(1, Threshold, Stone)
            } else {
                claim(1, Approach, Walk)
            };
        }
        if h.public_alley(side, end) || self.bypass(u, front) {
            return claim(2, Passage, Stone);
        }
        // Widen the public end of a deep setback into a small arrival square.
        // Keep a narrow neck next to the door and clip to the surveyed frontage.
        // Rank behind every existing public strip (including a neighbour's).
        if self.developed
            && !works
            && front > 18.
            && front <= self.run
            && side <= 0.
            && (u - self.entry).abs() <= 1.6 + (front - 18.).min(4.5)
        {
            return claim(4, Forecourt, apron);
        }
        if dist > 18. * 18. {
            return None;
        }
        if works {
            return if side > 0. && side < 4. {
                claim(2, Service, Yard)
            } else if front > 0. {
                claim(3, Works, Yard)
            } else {
                claim(4, Parking, Gravel)
            };
        }
        let urban = self.developed;
        if front > 0. && side <= 1. && (urban || front <= 2.) {
            // A transverse arcade along the shops and a stone gutter at the
            // edge of the trading floor. Both stay part of the open square.
            let finish = match self.district {
                "Chinatown" if front > 4. && front <= 5.5 => Stone,
                "Exchange" if front <= 3. && (u - self.entry).abs() > 3. => Stone,
                "Old Town" if side > -2. => Brick,
                "University" if front > 5. => Gravel,
                _ => apron,
            };
            return claim(3, Forecourt, finish);
        }
        if side > 0. && side <= 3. && end <= 3. {
            return claim(3, Passage, if urban { Stone } else { Gravel });
        }
        if !urban || self.district == "University" {
            if dist > 64. {
                return None;
            }
            // Paired cultivation beds behind the house, with a turf headland
            // and a worn central aisle. Never grant a route through a garden.
            let rear = v - h.d() * 0.5;
            let finish = if (2.0..=6.5).contains(&rear) && side < -1.5 {
                if u.abs() < 1. { Gravel } else { Soil }
            } else {
                Grass
            };
            return claim(4, Garden, finish);
        }
        if v > 0. && end > 0. && side < 1. {
            return if market && end <= 3. {
                claim(3, BackCourt, Timber)
            } else {
                claim(4, BackCourt, Yard)
            };
        }
        (dist <= 36.).then_some((
            4,
            dist,
            Ground {
                usage: Service,
                material: Stone,
                owner: Some(h.seed),
            },
        ))
    }
}

// The settlement overlap index ends at the eaves in some sectors. Index
// the full oriented reservation, including the door run across sector seams.
#[derive(Default)]
struct Parcels {
    plots: Vec<Plot>,
    index: BTreeMap<Bin, Vec<usize>>,
}
static LAND: LazyLock<Parcels> = LazyLock::new(|| {
    let mut land = Parcels::default();
    for i in settlement::CELLS {
        for j in settlement::CELLS {
            for &h in settlement::lots(i, j) {
                let p = Plot::new(h);
                let margin = if p.district == "Docklands" || p.developed {
                    23.
                } else {
                    18.
                };
                let extension = (p.run - margin).max(0.) * 0.5;
                let (w, d) = (h.w() * 0.5 + margin, h.d() * 0.5 + margin + extension);
                let (s, c) = (p.sin.abs(), p.cos.abs());
                for key in bins(
                    h.c.x - p.sin * extension,
                    h.c.z - p.cos * extension,
                    c * w + s * d,
                    s * w + c * d,
                ) {
                    land.index.entry(key).or_default().push(land.plots.len());
                }
                land.plots.push(p);
            }
        }
    }
    land
});

#[cfg(any(test, feature = "client"))]
pub(crate) fn door_inventory() -> impl Iterator<Item = (u32, Pos)> {
    LAND.plots.iter().map(|p| {
        let h = p.house;
        (h.seed, h.point(p.entry, h.c.y, -h.d() * 0.5))
    })
}

pub(crate) fn hinterland(x: f32, z: f32, d: f32) -> Ground {
    let g = parcel(x, z, d);
    if g.owner.is_none()
        && (matches!(g.usage, Use::Garden) && g.material == Finish::Soil
            || matches!(
                g.usage,
                Use::Field | Use::Park | Use::Campus | Use::Service | Use::Vacant | Use::Works
            ))
        && footways::contains(x, z)
    {
        Ground::new(Use::Passage, Finish::Gravel)
    } else {
        g
    }
}

fn parcel(x: f32, z: f32, d: f32) -> Ground {
    use Finish::*;
    use Use::*;
    if terrain::park(x, z) {
        // Narrow gravel easements for existing doors facing the common.
        if let Some(ids) = LAND.index.get(&bin(x, z)) {
            for &id in ids {
                let plot = &LAND.plots[id];
                let (u, v) = plot.house.metric(Pos::new(x, 0., z));
                let front = -v - plot.house.d() * 0.5;
                if (u - plot.entry).abs() <= 1.6 && (-0.002..=plot.run).contains(&front) {
                    return Ground {
                        usage: Use::Approach,
                        material: Gravel,
                        owner: Some(plot.house.seed),
                    };
                }
            }
        }
        return parks::paving(x, z)
            .map_or_else(|| Ground::new(Park, Grass), |m| Ground::new(Passage, m));
    }
    // Read the terrain owner's reservation and graded bed, not another copy
    // of the channel widths. The water plane and piers are separate layers.
    if x > 4400. && terrain::reserved(x, z) {
        if terrain::public_walk(x, z) {
            return Ground::new(Passage, Walk);
        }
        if height(x, z) < 0. {
            return Ground::new(ChannelBed, Soil);
        }
        if (140.0..=200.).contains(&z) && (4700.0..=4800.).contains(&x) {
            return Ground::new(Quay, Yard);
        }
    }
    if links::path(x, z)
        && !settlement::close(x, z)
            .iter()
            .any(|h| h.contains(Pos::new(x, 0., z), 0.))
    {
        return Ground::new(Passage, Stone);
    }
    // Common between the four protected station-row back courts.
    if (x - 40.).abs() < 3.5 && (z - 40.).abs() < 23. {
        return Ground::new(Garden, Grass);
    }
    let candidates = LAND.index.get(&bin(x, z));
    if let Some(ids) = candidates
        && let Some((_, _, g)) = ids
            .iter()
            .filter_map(|&i| LAND.plots[i].sample(x, z))
            .min_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| a.1.total_cmp(&b.1))
                    .then_with(|| a.2.owner.cmp(&b.2.owner))
            })
    {
        return g;
    }
    let district = neighborhood(Pos::new(x, 0., z));
    if district == "University" {
        return Ground::new(Campus, Grass);
    }
    if terrain::downtown(x, z) {
        return match district {
            "Docklands" => Ground::new(Works, Yard),
            "Chinatown" => Ground::new(Passage, Brick),
            "Old Town" => Ground::new(Passage, Stone),
            "Exchange" if d < 28. => Ground::new(Forecourt, Square),
            _ if d < 16. => Ground::new(Service, Walk),
            _ if streets::enclosed(x, z) => Ground::new(BackCourt, Yard),
            _ => Ground::new(Vacant, Gravel),
        };
    }
    // Catch runoff on unclaimed land only. Never displace a public
    // footway or a neighbouring plot when a yard reaches the fields.
    if let Some(ids) = candidates {
        for &id in ids {
            let plot = &LAND.plots[id];
            let h = plot.house;
            let works = plot.district == "Docklands" || h.landmark() == Some(Landmark::Works);
            if !works && !plot.developed {
                continue;
            }
            let (u, v) = h.metric(Pos::new(x, 0., z));
            let side = (u.abs() - h.w() * 0.5).max(0.);
            // Wrap the same permeable edge around service courts and loading
            // yards. The outer soil swale drains into the unpaved field.
            let end = (v.abs() - h.d() * 0.5).max(0.);
            let distance2 = side * side + end * end;
            if distance2 <= 23. * 23. {
                if works && distance2 <= 21. * 21. {
                    return Ground::new(Service, Gravel);
                }
                if works || side <= 6. || end <= 6. && side <= 10. {
                    return Ground::new(Garden, Soil);
                }
            }
        }
    }
    // Outside the last street block use the signed district taper, not
    // a new ring of city paving. Keep this strip behind the rural ditch.
    if d < 33. && terrain::street_limits(x, z).0 >= -5. {
        return Ground::new(Garden, Soil);
    }
    Ground::new(Field, Grass)
}

/// The ground layer only. A rail cut is a void, never a transfer to the
/// tracks. A bridge's deck is deliberately not part of this layer.
pub fn ground(x: f32, z: f32) -> Ground {
    // The garden taper is the last distance test and is strictly < 33 m.
    sample::<false>(x, z, terrain::road_distance_within(x, z, 33.)).0
}
#[cfg(any(test, feature = "client"))]
fn survey(x: f32, z: f32, d: f32) -> (Ground, Option<streets::Section>) {
    sample::<true>(x, z, d)
}

fn sample<const FULL: bool>(x: f32, z: f32, d: f32) -> (Ground, Option<streets::Section>) {
    if crate::transit::trench(x, z) {
        return (Ground::new(Use::RailCut, Finish::Soil), None);
    }
    if d > 10.
        && let Some(finish) = civic::paving(x, z)
    {
        return (Ground::new(Use::Passage, finish), None);
    }
    if d > streets::REACH + 1.5 {
        return (hinterland(x, z, d), None);
    }
    let mut section = streets::section(x, z, d);
    // Landings and bypasses edit only the fifth strip. Mesh callers need
    // that strip even when sampling the centre of the road.
    if !FULL && d <= section.strips[3].0 {
        return (section.at(d).unwrap(), None);
    }
    // Carry the same widened landing across the drainage strip on a
    // culvert. Do not change the carriageway, curb, or cycle reservation.
    let (outer, margin) = &mut section.strips[4];
    let landing = links::path(x, z) || footways::contains(x, z);
    // A marked link may leave a wide walk on the inside of a taper
    // (East Market, footway 29). Keep its surveyed landing paved up to
    // the old outer limit, not a strip of back court across the path.
    if landing && margin.usage == Use::Sidewalk && margin.material == Finish::Brick {
        *outer = streets::REACH;
    }
    if margin.usage == Use::Cycle && landing {
        *margin = Ground::new(Use::Crossing, Finish::Tactile);
    }
    if matches!(margin.usage, Use::Ditch | Use::TreePit | Use::Service) && landing {
        *margin = Ground::new(Use::Passage, Finish::Stone);
    }

    if margin.usage == Use::Ditch
        && !terrain::park(x, z)
        && let Some(ids) = LAND.index.get(&bin(x, z))
        && let Some(plot) = ids.iter().map(|&i| &LAND.plots[i]).find(|p| {
            let (u, v) = p.house.metric(Pos::new(x, 0., z));
            p.bypass(u, -v - p.house.d() * 0.5)
        })
    {
        *margin = Ground {
            usage: Use::Approach,
            material: Finish::Gravel,
            owner: Some(plot.house.seed),
        };
    }
    let g = section.at(d).unwrap_or_else(|| hinterland(x, z, d));
    (g, Some(section))
}

/// Compatibility query for terrain and horizon. Natural land keeps the
/// terrain renderer's continuous biome shading rather than a flat swatch.
#[cfg(any(test, feature = "client"))]
pub fn finish(x: f32, z: f32, d: f32) -> Option<Finish> {
    sample::<false>(x, z, d).0.finish()
}

#[cfg(feature = "client")]
pub(crate) fn paving(x: f32, z: f32, d: f32) -> (Ground, Option<streets::Section>) {
    survey(x, z, d)
}

#[test]
fn station_block_and_countryside() {
    for (x, z) in [(24., 16.), (-260., 100.), (200., -130.), (410., 95.)] {
        let d = road_distance(x, z);
        let f = finish(x, z, d).unwrap();
        if d > 9. {
            assert_eq!(surface(x, z), f.grip());
        }
    }
    assert_eq!(finish(-80., 400., 40.), None);
    assert_eq!(finish(3500., 2600., 25.), None);
}

#[test]
fn point_material_matches_uncapped_mesh_survey() {
    for (x, z) in [
        (-474., -945.),
        (0., 120.),
        (565., 13.),
        (784., 180.),
        (4750., 250.),
        (-7200., 800.),
        (3150., -6500.),
    ] {
        for i in -80..=80 {
            let x = x + i as f32 * 0.5;
            let d = road_distance(x, z);
            let expected = survey(x, z, d).0;
            assert_eq!(ground(x, z), expected, "{x},{z}");
            assert_eq!(finish(x, z, d), expected.finish());
        }
    }
}
