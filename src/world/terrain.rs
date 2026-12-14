//! Terrain survey, roads and vehicle contact. X/Z are horizontal metres.
use super::{House, Pos, cell, deck, nearby, street};
use std::sync::OnceLock;

type Hill = (f32, f32, f32, f32, f32, f32);
const LAND: &[Hill] = &include!("../../data/terrain-land.in");
const DRIVE: &[(f32, f32, f32, f32)] = &include!("../../data/terrain-lantern.in");

fn smooth(v: f32) -> f32 {
    let t = v.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[derive(Clone, Copy)]
struct Link {
    x: f32,
    z: f32,
    dx: f32,
    dz: f32,
    inv: f32,
}
impl Link {
    fn distance2(self, x: f32, z: f32) -> f32 {
        let (a, b) = (x - self.x, z - self.z);
        let t = ((a * self.dx + b * self.dz) * self.inv).clamp(0., 1.);
        (a - t * self.dx).powi(2) + (b - t * self.dz).powi(2)
    }
}

// A grid street is always within 40 m. Bin only the chords that could
// improve that bound, including a full bin diagonal of margin. The same
// bins handle building setbacks, roadway paint and tyre samples.
const BIN: f32 = 16.;
struct Drive {
    left: i32,
    bottom: i32,
    width: usize,
    bins: Vec<Vec<Link>>,
    links: Vec<Link>,
}
impl Drive {
    fn compile() -> Self {
        let mut links = Vec::new();
        for pair in DRIVE.windows(2) {
            let (x, z, u, v) = pair[0];
            let (a, b, c, d) = pair[1];
            let mut prev = (x, z);
            // Cubic Hermite endpoints share tangents. Chords are a few
            // metres long, not one straight approximation per city block.
            for n in 1..=64 {
                let t = n as f32 / 64.;
                let s = 1. - t;
                let h = smooth(t);
                let next = (
                    x + (a - x) * h + t * s * (s * u - t * c),
                    z + (b - z) * h + t * s * (s * v - t * d),
                );
                let (dx, dz) = (next.0 - prev.0, next.1 - prev.1);
                links.push(Link {
                    x: prev.0,
                    z: prev.1,
                    dx,
                    dz,
                    inv: 1. / (dx * dx + dz * dz),
                });
                prev = next;
            }
        }
        let mut left = i32::MAX;
        let mut bottom = i32::MAX;
        let mut right = i32::MIN;
        let mut top = i32::MIN;
        for l in &links {
            for (x, z) in [(l.x, l.z), (l.x + l.dx, l.z + l.dz)] {
                left = left.min(bin(x - 40.));
                right = right.max(bin(x + 40.));
                bottom = bottom.min(bin(z - 40.));
                top = top.max(bin(z + 40.));
            }
        }
        let width = (right - left + 1) as usize;
        let mut bins = vec![Vec::new(); width * (top - bottom + 1) as usize];
        for &l in &links {
            for j in bin(l.z + l.dz.min(0.) - 40.)..=bin(l.z + l.dz.max(0.) + 40.) {
                for i in bin(l.x + l.dx.min(0.) - 40.)..=bin(l.x + l.dx.max(0.) + 40.) {
                    bins[(j - bottom) as usize * width + (i - left) as usize].push(l);
                }
            }
        }
        Self {
            left,
            bottom,
            width,
            bins,
            links,
        }
    }
}
fn bin(x: f32) -> i32 {
    (x / BIN).floor() as i32
}
fn drive() -> &'static Drive {
    static DRIVE_INDEX: OnceLock<Drive> = OnceLock::new();
    DRIVE_INDEX.get_or_init(Drive::compile)
}
pub(super) fn lantern(x: f32, z: f32) -> f32 {
    let index = drive();
    let i = bin(x).saturating_sub(index.left) as usize;
    let j = bin(z).saturating_sub(index.bottom);
    if i >= index.width || j < 0 {
        return 40.;
    }
    let Some(links) = index.bins.get(j as usize * index.width + i) else {
        return 40.;
    };
    links
        .iter()
        .fold(1600_f32, |best, l| best.min(l.distance2(x, z)))
        .sqrt()
}
#[cfg(feature = "client")]
pub fn lantern_route() -> impl Iterator<Item = Pos> {
    drive()
        .links
        .iter()
        .map(|link| Pos::new(link.x, 0., link.z))
}
fn grid(x: f32, z: f32) -> f32 {
    (x - 80. * (x / 80.).round())
        .abs()
        .min((z - 80. * (z / 80.).round()).abs())
}
/// Distance to the nearest at-grade street centre, not an admission test.
pub fn road_distance(x: f32, z: f32) -> f32 {
    grid(x, z).min(lantern(x, z))
}

// Compact C2 relief patches. Unlike a periodic height function, each has a
// named, independent drainage direction and finite influence. The rail
// apron and the abutment bench are survey constraints, not repeating cells.
pub(super) fn grade(x: f32, z: f32) -> f32 {
    if z.abs() <= 64. {
        return 0.;
    }
    let mut y = 0.;
    for &(cx, cz, rx, rz, lean, relief) in LAND {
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
    let bench =
        1. - (1. - smooth((x.abs() - 34.) / 65.)) * (1. - smooth(((z - 120.).abs() - 16.) / 65.));
    // Keep the bench inside the observed flat area at both abutments.
    y *= bench * smooth((z.abs() - 64.) / 180.);
    // Ease a small convex crown into the boulevard, flattening at grid
    // intersections. The shoulders meet the natural land with zero slope.
    if z > 64. {
        let d = lantern(x, z);
        if d < 7. {
            let fade = |a: f32| smooth(((a - 80. * (a / 80.).round()).abs() - 6.) / 8.);
            y += 0.065 * (1. - (d / 7.).powi(2)).powi(2) * fade(x) * fade(z);
        }
    }
    y
}

/// Bare ground including local foundation cuts; bridge decks are separate.
pub fn height(x: f32, z: f32) -> f32 {
    if z.abs() <= 64. {
        return 0.;
    }
    let natural = grade(x, z);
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
    } else if d <= 12. || matches!(super::zone(x, z), 0..=2) {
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
    for link in &drive().links {
        let len = link.dx.hypot(link.dz);
        if !(0.1..=5.).contains(&len) {
            return Err(format!("invalid chord at {},{}", link.x, link.z));
        }
        let (u, v) = (link.dx / len, link.dz / len);
        for offset in [-5., -2., 0., 2., 5.] {
            let (x, z) = (link.x - offset * v, link.z + offset * u);
            let y = height(x, z);
            let slope = (height(x + 0.5 * u, z + 0.5 * v) - height(x - 0.5 * u, z - 0.5 * v)).abs();
            if slope > 0.060
                || solid(Pos::new(x, y + 0.6, z))
                || road_distance(x, z) > 5.01
                || surface(x, z).0 != 1.
            {
                return Err(format!(
                    "Lantern Drive clearance/grade {x:.1},{z:.1}: {slope:.4}"
                ));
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
        && (x - h.c.x).abs() <= 12.1
        && (z - h.c.z).abs() <= 9.1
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn road_index_matches_unbinned_alignment() {
        let mut length = 0.;
        let mut peak = 0_f32;
        let mut low = f32::MAX;
        let mut high = f32::MIN;
        for l in &drive().links {
            let len = l.dx.hypot(l.dz);
            length += len;
            let y = height(l.x, l.z);
            low = low.min(y);
            high = high.max(y);
            peak = peak.max((height(l.x + l.dx, l.z + l.dz) - y).abs() / len);
            assert!(lantern(l.x, l.z) < 0.001);
        }
        for i in -35..=55 {
            for j in 1..=46 {
                let (x, z) = (16. * i as f32, 16. * j as f32);
                let expected = drive()
                    .links
                    .iter()
                    .fold(1600_f32, |best, l| best.min(l.distance2(x, z)))
                    .sqrt();
                assert!((expected - lantern(x, z)).abs() < 0.001);
            }
        }
        println!(
            "Lantern Drive {length:.1}m, elevations {low:.2}..{high:.2}, peak centre chord grade {peak:.4}"
        );
        assert!(length > 1600. && high - low > 12. && peak < 0.060);
        verify_drive().unwrap();
    }
}
