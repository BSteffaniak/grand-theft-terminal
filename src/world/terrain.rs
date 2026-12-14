//! Terrain survey, roads and vehicle contact. X/Z are horizontal metres.
use super::{House, Pos, cell, deck, nearby, street};
mod network;
pub use network::road_routes;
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

pub fn downtown(x: f32, z: f32) -> bool {
    x.abs() <= 720. && z.abs() <= 160.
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

// Finite streets: outside the rectangle only the distance to the edge
// (or corner) matters. No projection onto imaginary street extensions.
fn town_offset(x: f32, z: f32) -> f32 {
    if !downtown(x, z) {
        return (x.abs() - 720.).max(0.).hypot((z.abs() - 160.).max(0.));
    }
    let dx = x - (x / 80.).round() * 80.;
    let dz = z - (z / 80.).round() * 80.;
    if dx.abs() < dz.abs() { dx } else { -dz }
}
#[cfg(any(feature = "client", test))]
pub fn curve_offset(x: f32, z: f32) -> f32 {
    let town = town_offset(x, z);
    let curve = network::nearest(x, z, town.abs());
    if curve.abs() < town.abs() {
        curve
    } else {
        town
    }
}
pub(super) fn curve_distance(x: f32, z: f32) -> f32 {
    network::nearest(x, z, f32::INFINITY).abs()
}
pub fn road_distance(x: f32, z: f32) -> f32 {
    network::nearest(x, z, town_offset(x, z).abs()).abs()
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
    let north = (x + 480.).hypot(z - z.clamp(-928., 1472.));
    let coast = (z + 960.).hypot((x.abs() - 1920.).max(0.));
    z.abs().min(north).min(coast)
}
/// This survey is also used to compile parcels. It must remain independent
/// of all buildings, street furniture, transit simulation and height().
pub(super) fn grade(x: f32, z: f32) -> f32 {
    if z.abs() <= 64. {
        return 0.;
    }
    let bench =
        1. - (1. - smooth((x.abs() - 34.) / 65.)) * (1. - smooth(((z - 120.).abs() - 16.) / 65.));
    let apron = bench * smooth((z.abs() - 64.) / 180.);
    let rail = corridor(x, z);
    let d = network::nearest(x, z, 450.).abs();
    let high = smooth((z.abs() - 700.) / 950.);
    let base = relief(x, z, LAND) * (1. - 0.84 * high) * apron;
    // Drainage follows the rail valleys. Keep all three station approaches
    // level across the tracks and ease onto the upland transport benches.
    let mut y = base * smooth((rail - 25.) / 440.) + climb(z - 1190.) + climb(-z - 1280.);
    // The mountains are cut back from the travel corridor. The inner
    // reach has a gently sloping building bench, then rock walls and bowls.
    if d > 50. && rail > 66. {
        let rise = relief(x, z, MOUNTAINS);
        let cut = smooth((d - 50.) / 335.);
        let rock = smooth((rail - 66.) / 310.);
        let folds = 11. * (0.012 * x + 0.007 * z).sin() * (0.019 * z - 0.003 * x).sin()
            + 4. * (0.041 * x - 0.027 * z).cos();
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
    if d < 7. {
        let fade = if downtown(x, z) {
            smooth((town_offset(x, z).abs() - 6.) / 8.)
        } else {
            smooth(town_offset(x, z) / 14.)
        };
        y += 0.045 * (1. - (d / 7.).powi(2)).powi(2) * fade * smooth((rail - 16.) / 30.);
    }
    y
}

/// Bare ground including local foundation cuts; bridge decks are separate.
pub fn height(x: f32, z: f32) -> f32 {
    let natural = grade(x, z);
    if !downtown(x, z) {
        return super::foundation(x, z, natural);
    }
    if z.abs() <= 64. {
        return 0.;
    }
    // Work out the only parcel that can affect this sample. Matching
    // half-gaps guarantee zero contribution on the parcel Voronoi seams.
    let (i, j) = (cell(x), cell(z));
    let (u, v) = (x - i as f32 * 80., z - j as f32 * 80.);
    let k = i32::from(u >= 40.) + 2 * i32::from(v >= 40.);
    let dx = (u - if k & 1 == 0 { 24. } else { 56. }).abs();
    let dz = (v - if k < 2 { 27. } else { 53. }).abs();
    if dx >= 16. || dz >= 13. {
        return natural;
    }
    let Some(House { c, .. }) = super::house(i, j, k) else {
        return natural;
    };
    let t = 1. - (1. - smooth((dx - 12.5) / 3.5)) * (1. - smooth((dz - 10.) / 3.));
    if t >= 1. {
        return natural;
    }
    c.y + (natural - c.y) * t
}

/// Dry tyre friction factor and rolling deceleration, m/s². There is no
/// hard road edge; vehicle contact and extent are handled separately.
pub fn surface(x: f32, z: f32) -> (f32, f32) {
    let d = road_distance(x, z);
    if d <= 6. || (x.abs() <= 30. && (z - 120.).abs() <= 2.5) {
        (1., 0.14)
    } else if d <= 9. {
        (0.86, 0.25)
    } else if d <= 12. || (matches!(super::zone(x, z), 0..=2) && !park(x, z)) {
        (0.67, 0.64)
    } else {
        (0.51, 1.05)
    }
}

/// Follow the same support through a crossing, without snapping a vehicle
/// on the lower street to the span above. Ramps are solid embankments.
pub fn drive_height(x: f32, z: f32, previous_y: f32) -> f32 {
    if x.abs() <= 30. && (z - 120.).abs() <= 2.5 {
        let y = deck(x);
        if x.abs() >= 10. || previous_y > y - 2.5 {
            return y;
        }
    }
    height(x, z)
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
                let y = height(x, z);
                let slope =
                    (height(x + 0.5 * u, z + 0.5 * v) - height(x - 0.5 * u, z - 0.5 * v)).abs();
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
        || x.abs() > 5000.
        || z.abs() > 4000.
        || crate::transit::trench(x, z)
    {
        return true;
    }
    if x.abs() <= 30. && (z - 120.).abs() <= 2.6 {
        let top = deck(x);
        if ((z - 120.).abs() >= 2.4 && y >= top - 0.5 && y <= top + 1.1)
            || (x.abs() >= 10. && y < top - 0.45)
            || (y >= top - 0.5 && y < top - 0.05 && x.abs() < 10.)
        {
            return true;
        }
    }
    if let Some(h) = nearby(p)
        && h.contains(p, 0.1)
        && y < h.y(h.floors) + 1.
    {
        return true;
    }
    let mut hit = false;
    street(cell(x), cell(z), |super::Rect(u, v, w, d), dy, _| {
        if (x - u).abs() <= w / 2. && (z - v).abs() <= d / 2. && y <= height(u, v) + dy {
            hit = true
        }
    });
    hit
}
