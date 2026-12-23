//! Terrain survey, roads and vehicle contact. X/Z are horizontal metres.
use super::{Pos, Rect, cell, nearby, street_filtered};
mod divides;
mod garage;
mod hillside;
mod hinterland;
pub use hinterland::{ocean, water_level};
mod layers;
mod port;
mod structures;
pub(super) use layers::ceiling;
pub(super) fn outdoor_support(p: Pos, airborne: bool) -> Option<f32> {
    if hinterland::trunk(p) {
        return None;
    }
    // The historic reach has no end wall: its inset test alone would
    // classify the entire ocean along the channel axis as a port hazard.
    if p.x > 5000. && port::deep(p.x, p.z) {
        return Some(height(p.x, p.z));
    }
    layers::support(p, airborne)
}
pub(super) use port::{public_walk, works};
pub(super) fn rescue(p: Pos) -> Option<Pos> {
    if p.x > 5000. {
        return None;
    }
    port::rescue(p)
}
pub(super) fn stranded(p: Pos) -> Option<Pos> {
    if p.x > 5000. {
        return None;
    }
    port::stranded(p)
}
pub(super) fn reserved(x: f32, z: f32) -> bool {
    if hinterland::outside(x, z) {
        return hinterland::reserved(x, z);
    }
    garage::apron(x, z) || port::reserved(x, z)
}

pub(super) fn deck(x: f32) -> f32 {
    layers::LEGACY.top(x)
}

pub(super) fn emit(eye: Pos, tick: u64, out: &mut Vec<crate::model::Block>) {
    garage::emit(eye, out);
    port::emit(eye, tick, out);
    structures::emit(eye, out);
    hillside::emit(eye, out);
    hinterland::emit(eye, out);
}
mod network;
pub(super) use network::junction_arms;
pub use network::road_routes;

/// Layered routes for the regional lane compiler, never parcel generators.
pub fn port_routes() -> impl Iterator<Item = (&'static str, &'static [Pos])> {
    port::routes()
}
#[cfg(test)]
mod crossings;
#[cfg(test)]
mod tests;
pub(super) const SCARPS: &[Hill] = &include!("../../data/terrain-scarps.in");
const MOUNTAINS: &[Hill] = &include!("../../data/terrain-mountains.in");

type Hill = (f32, f32, f32, f32, f32, f32);
const LAND: &[Hill] = &include!("../../data/terrain-land.in");
type Station = (f32, f32, f32, f32);
const DRIVE: &[Station] = &include!("../../data/terrain-lantern.in");
const ROUTES: &[(&str, &[Station])] = &include!("../../data/terrain-routes.in");
const PARKS: &[(f32, f32, f32, f32)] = &include!("../../data/terrain-parks.in");

const DISTRICTS: [(f32, f32, f32, f32); 4] = [
    (-415., 16., 376., 238.),
    (-104., 30., 354., 204.),
    (227., -101., 325., 222.),
    (492., 36., 277., 209.),
];

fn district_radii(x: f32, z: f32) -> impl Iterator<Item = (f32, f32)> {
    DISTRICTS
        .into_iter()
        .map(move |(cx, cz, w, h)| (((x - cx) / w).powi(2) + ((z - cz) / h).powi(2), w.min(h)))
}

/// Urban character only. Neither road contact nor parcel residency depends
/// on this outline. The freight apron and old town extend beyond the core.
pub fn downtown(x: f32, z: f32) -> bool {
    district_radii(x, z).any(|(r2, _)| r2 <= 1.)
}

/// Signed taper runs to the town and protected-land boundaries. Scale by
/// the shorter radius so a metre of travel never gains more than a metre
/// of run, including on diagonals and across overlapping districts.
pub(super) fn street_limits(x: f32, z: f32) -> (f32, f32) {
    let town = district_radii(x, z)
        .map(|(r2, r)| (1. - r2.sqrt()) * r)
        .fold(f32::NEG_INFINITY, f32::max);
    let park = PARKS
        .iter()
        .map(|&(w, s, e, n)| (w - x).max(x - e).max(s - z).max(z - n))
        .fold(f32::INFINITY, f32::min);
    (town, park)
}

pub(super) fn park(x: f32, z: f32) -> bool {
    PARKS
        .iter()
        .any(|&(w, s, e, n)| x > w && x < e && z > s && z < n)
}
fn smooth(v: f32) -> f32 {
    let t = v.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Signed shortest distance to the same surveyed chords used by tyres.
#[cfg(any(feature = "client", test))]
pub fn curve_offset(x: f32, z: f32) -> f32 {
    network::nearest(x, z, f32::INFINITY)
}
pub(super) fn curve_distance(x: f32, z: f32) -> f32 {
    network::nearest(x, z, f32::INFINITY).abs()
}
pub(super) fn road_distance_within(x: f32, z: f32, limit: f32) -> f32 {
    network::nearest(x, z, limit).abs()
}
pub fn road_distance(x: f32, z: f32) -> f32 {
    curve_distance(x, z)
}

fn relief(x: f32, z: f32, patches: &[Hill]) -> f32 {
    let mut y = 0.;
    for &(cx, cz, rx, rz, lean, relief) in patches {
        let dz = z - cz;
        if dz.abs() >= rz {
            continue;
        }
        let dx = x - cx - lean * dz;
        if dx.abs() >= rx {
            continue;
        }
        let w = (1. - (dx / rx).powi(2) - (dz / rz).powi(2)).max(0.);
        y += relief * w * w * w;
    }
    y
}
// C1 vertical curve from a level apron into a steady climb.
fn climb(d: f32) -> f32 {
    let t = d.clamp(0., 400.);
    (t * t / 800. + (d - 400.).max(0.)) * 0.061
}
fn corridor(x: f32, z: f32) -> f32 {
    // Distance from the three railway reservations, with finite end caps.
    // A reservation cannot improve the minimum if either component
    // already reaches it. Keep hypot for every possible improvement.
    let mut distance = z.abs();
    let dx = x + 480.;
    if dx.abs() < distance {
        distance = distance.min(dx.hypot(z - z.clamp(-928., 1472.)));
    }
    let dz = z + 960.;
    if dz.abs() < distance {
        distance = distance.min(dz.hypot((x.abs() - 1920.).max(0.)));
    }
    distance
}
/// This survey is also used to compile parcels. It must remain independent
/// of all buildings, street furniture, transit simulation and height().
pub(super) fn grade(x: f32, z: f32) -> f32 {
    if hinterland::outside(x, z) {
        return hinterland::grade(x, z);
    }
    original(x, z)
}

fn original(x: f32, z: f32) -> f32 {
    // Keep the centres of rotated foundation pads crossing the 64 m
    // railway reservation level too (up to 36 m of diagonal reach).
    const LEVEL_APPROACH: f32 = 100.;
    if z.abs() <= LEVEL_APPROACH && x >= -5000. {
        return 0.;
    }
    let bench =
        1. - (1. - smooth((x.abs() - 34.) / 65.)) * (1. - smooth(((z - 120.).abs() - 16.) / 65.));
    let apron = bench * smooth((z.abs() - LEVEL_APPROACH) / 180.);
    let rail = corridor(x, z);
    let d = network::nearest(x, z, 450.).abs();
    let high = smooth((z.abs() - 700.) / 950.);
    let base = relief(x, z, LAND) * (1. - 0.84 * high) * apron;
    // Drainage follows the rail valleys. Keep all three station approaches
    // level across the tracks and ease onto the upland transport benches.
    let mut y = base * smooth((rail - 25.) / 440.) + climb(z - 1190.) + climb(-z - 1280.);
    // Start the descent inside the old survey: the 160 m passes cannot
    // descend to the lowlands in a 285 m collar. Limit only the transport
    // bench; the mountain forms and historic scarps keep their full depth.
    let run = (4000. - z.abs()).min(x + 5000.).max(0.);
    if run < 2100. && d < 170. {
        let target = hinterland::approach(x, z);
        let limit = 0.047 * run;
        let graded = y.clamp(target - limit, target + limit);
        y += (graded - y) * smooth((170. - d) / 125.);
    }
    // The mountains are cut back from the travel corridor. The inner
    // reach has a gently sloping building bench, then rock walls and bowls.
    if d > 50. && rail > 66. {
        let rise = relief(x, z, MOUNTAINS);
        let cut = smooth((d - 50.) / 335.);
        let rock = smooth((rail - 66.) / 310.);
        // Retain the exact bench and back plots. Beyond them the small
        // ripples die away into authored rock and drainage, not a periodic
        // wave across every valley floor. Reclaimed banks keep their datum.
        let inland = if x > 4400. {
            1. - smooth((x - 4400.) / 60.) * smooth((560. - z) / 60.) * smooth(z / 100.)
        } else {
            1.
        };
        let blend = smooth((d - 80.) / 115.) * inland;
        let residual = if blend < 1. {
            11. * (0.012 * x + 0.007 * z).sin() * (0.019 * z - 0.003 * x).sin()
                + 4. * (0.041 * x - 0.027 * z).cos()
        } else {
            0.
        };
        let folds = if blend > 0. {
            residual + (divides::relief(x, z) - residual) * blend
        } else {
            residual
        };
        y += rock * cut * (rise + folds) * apron;
        // Short headwalls on the downhill side of four high road benches.
        // Taper down-valley and along strike, leaving a level approach.
        for &(cx, cz, nx, nz, width, depth) in SCARPS {
            let (u, v) = (x - cx, z - cz);
            if u.abs() > 850. || v.abs() > 850. {
                continue;
            }
            let len = nx.hypot(nz);
            let along = (u * nx + v * nz) / len;
            let across = (u * nz - v * nx) / len;
            let face = smooth((along - 22.) / 80.) * smooth((620. - along) / 360.);
            y -= depth * face * smooth(1. - across.abs() / width) * smooth((d - 50.) / 42.);
        }
    }
    // Restore the south divide on the uphill side of the new highway.
    // This spur has a much narrower rock cut than the old valley roads.
    if (x - 3070.).abs() < 240. && (z + 2930.).abs() < 340. {
        let spur = smooth(1. - (x - 3070.).abs() / 240.) * smooth(1. - (z + 2930.).abs() / 340.);
        y += 300. * spur * smooth((d - 12.) / 30.);
    }
    if d < 7. {
        // Ease the crown out across the flat station apron and the
        // underpass so there is no grade seam at the bridge abutments.
        y += 0.045 * (1. - (d / 7.).powi(2)).powi(2) * apron * smooth((rail - 16.) / 30.);
    }
    y
}

/// Bare ground including local foundation cuts; bridge decks are separate.
pub fn height(x: f32, z: f32) -> f32 {
    // Support, collision and mesh queries share immutable bare ground,
    // never a live deck or a vehicle's choice of layer.
    thread_local! {
        static LAST: std::cell::Cell<Option<(u32, u32, f32)>> = const { std::cell::Cell::new(None) };
    }
    let key = (x.to_bits(), z.to_bits());
    if let Some((a, b, y)) = LAST.get()
        && (a, b) == key
    {
        return y;
    }
    let y = bare_ground(x, z);
    LAST.set(Some((key.0, key.1, y)));
    y
}

fn bare_ground(x: f32, z: f32) -> f32 {
    // A rotated foundation may cross the flat railway apron boundary.
    let natural = grade(x, z);
    let pad = super::foundation(x, z, natural);
    // College Loop's west approach passes the toe of a raised foundation.
    // Retain that pad behind the ditch, not across the walking shoulder.
    if (x - 784.).abs() < 20. && (z - 180.).abs() < 22. {
        let edge = ((x - 784.).abs() - 14.).max((z - 180.).abs() - 16.);
        let blend = smooth((edge / 6.).max((road_distance(x, z) - 8.) / 2.));
        return natural + blend * (pad - natural);
    }
    if hinterland::outside(x, z) {
        pad
    } else {
        port::bed(x, z, pad)
    }
}

/// Excavate only the background mesh and camera floor. Keep the railway
/// survey datum stable; actual contacts always use the garage section.
#[cfg(feature = "client")]
pub(crate) fn mesh_height(x: f32, z: f32) -> f32 {
    garage::cut(x, z).unwrap_or_else(|| height(x, z))
}

/// Dry tyre friction factor and rolling deceleration, m/s². There is no
/// hard road edge; vehicle contact and extent are handled separately.
pub fn surface(x: f32, z: f32) -> (f32, f32) {
    wet_surface(x, z, 0.)
}
pub fn wet_surface(x: f32, z: f32, wet: f32) -> (f32, f32) {
    finish(x, z, layers::paved(x, z)).contact(wet)
}

fn finish(x: f32, z: f32, paved: bool) -> super::urban::Finish {
    if paved {
        super::urban::Finish::Asphalt
    } else {
        super::urban::ground(x, z).material
    }
}

pub(crate) fn tyre_contact(p: Pos) -> (f32, super::urban::Finish) {
    let (support, deck) = layers::tyre(p.x, p.z, p.y);
    let y = support.unwrap_or_else(|| height(p.x, p.z));
    let paved = layers::paved_with_deck(p.x, p.z, || deck);
    (y, finish(p.x, p.z, paved))
}

/// Follow the same support through a crossing, without snapping a vehicle
/// on the lower street to the span above. Ramps are solid embankments.
pub fn drive_height(x: f32, z: f32, previous_y: f32) -> f32 {
    layers::tyre(x, z, previous_y)
        .0
        .unwrap_or_else(|| height(x, z))
}

fn road_height(x: f32, z: f32) -> f32 {
    structures::bridge_height(x, z).unwrap_or_else(|| height(x, z))
}

pub(super) fn verify_drive() -> Result<(), String> {
    for (name, points) in road_routes() {
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let len = a.dist(b);
            if !(0.1..=5.).contains(&len) {
                return Err(format!("{name}: invalid chord {a:?}"));
            }
            let (u, v) = ((b.x - a.x) / len, (b.z - a.z) / len);
            for offset in [-5., -2., 0., 2., 5.] {
                let (x, z) = (a.x - offset * v, a.z + offset * u);
                let y = road_height(x, z);
                let slope = (road_height(x + 0.5 * u, z + 0.5 * v)
                    - road_height(x - 0.5 * u, z - 0.5 * v))
                .abs();
                let limit = if name == "Lantern Drive" { 0.06 } else { 0.08 };
                if !slope.is_finite()
                    || slope > limit
                    || solid(Pos::new(x, y + 0.6, z))
                    || road_distance(x, z) > 5.01
                    || surface(x, z).0 != 1.
                {
                    return Err(format!(
                        "{name}: clearance/grade at {x:.1},{z:.1}: {slope:.4} solid={}",
                        solid(Pos::new(x, y + 0.6, z))
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Point test at vehicle tyre/body height; callers supply footprint samples.
pub fn solid(p: Pos) -> bool {
    let Pos { x, y, z } = p;
    if !x.is_finite()
        || !y.is_finite()
        || !z.is_finite()
        || x.abs() > 10000.
        || z.abs() > 9000.
        || super::urban::civic::rigid(p)
        || hinterland::trunk(p)
        || (x <= 5000. && layers::blocked(p))
    {
        return true;
    }
    if let Some(h) = nearby(p)
        && h.contains(p, 0.1)
        && y < h.y(h.floors) + 1.
    {
        return true;
    }
    street_solid(p)
}

fn street_solid(Pos { x, y, z }: Pos) -> bool {
    let mut hit = false;
    street_filtered(
        cell(x),
        cell(z),
        |Rect(u, v, w, d)| (x - u).abs() <= w / 2. && (z - v).abs() <= d / 2.,
        |Rect(u, v, _, _), dy, _| hit |= y <= height(u, v) + dy,
    );
    hit
}
