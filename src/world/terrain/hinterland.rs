//! Stateless chunks: neighbours share corner stakes, not a mutable random stream.
use super::{Pos, network, original, port, smooth};
use crate::model::{Block, Shape};
mod alpine;
mod badlands;
mod coast;
#[cfg(test)]
mod tests;

pub(super) fn outside(x: f32, z: f32) -> bool {
    x.abs() > 5000. || z.abs() > 4000.
}

/// Deep sea only. Height is the bottom; the open sea surface is y=0.
/// Neither the historical tidal channel nor inland basins are sea.
pub fn ocean(x: f32, z: f32) -> bool {
    if city_coast(x, z) > 0. {
        return grade(x, z) <= -8.;
    }
    x.is_finite() && z.is_finite() && coast::ocean(x, z)
}

pub fn water_level(x: f32, z: f32) -> Option<f32> {
    if x < -5000.
        && let Some(y) = redstone::water(x, z)
    {
        return Some(y);
    }
    if (x > 5000. || z < -8100. || city_coast(x, z) > 0.) && grade(x, z) < 0. {
        Some(0.)
    } else {
        None
    }
}

// Blend only in the unsurveyed margins, never at a municipal boundary.
fn city_coast(x: f32, z: f32) -> f32 {
    smooth((x - 680.) / 800.)
        * smooth((5930. - x) / 550.)
        * smooth((-z - 4000.) / 770.)
        * smooth((9040. + z) / 500.)
}

fn seed(i: i32, j: i32) -> u32 {
    let n = (i as u32).wrapping_mul(0x9e3779b9) ^ (j as u32).wrapping_mul(0x85ebca6b);
    let n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    n ^ (n >> 15)
}

fn rolling(x: f32, z: f32) -> f32 {
    let (u, v) = (x / 512., z / 512.);
    let (i, j) = (u.floor() as i32, v.floor() as i32);
    let (a, b) = (smooth(u - u.floor()), smooth(v - v.floor()));
    let stake = |i, j| (seed(i, j) & 255) as f32 / 32. - 4.;
    let row = |j| stake(i, j) * (1. - a) + stake(i + 1, j) * a;
    row(j) * (1. - b) + row(j + 1) * b
}

// Local grids extend to 600 m. Leave another street of gentle terrain
// beyond the last lots, then blend back into the surrounding relief.
use crate::world::settlement::{CENTERS, redstone, sunhaven, towns};

fn wilderness(x: f32, z: f32) -> f32 {
    let mut distance = 1020_f32;
    for &(_, a, b) in &CENTERS[2..] {
        if (a - x).abs() < distance && (b - z).abs() < distance {
            distance = distance.min((x - a).hypot(z - b));
        }
    }
    smooth((distance - 660.) / 360.)
}

// A common lowland datum for the two sides of the survey boundary.
// Leave the railway level and keep the combined cross and longitudinal
// slopes below the vehicle limit on the west approach.
pub(super) fn approach(x: f32, z: f32) -> f32 {
    let run = (-5000. - x).max(0.).hypot((z.abs() - 100.).max(0.));
    (48. + 0.45 * rolling(x, z)).min(0.042 * run)
}

fn inland(x: f32, z: f32) -> f32 {
    // The northern pass climbs above the last town to the snow line.
    // Use a steady grade with a vertical curve at each end so the long
    // carriageways can gain height without a sharp pitch at the saddle.
    let ascent = super::climb(z - 6750.) - super::climb(z - 8350.);
    let base = approach(x, z) + ascent;
    let wild = wilderness(x, z);
    let mut y = base;
    if wild > 0. {
        let mut relief = if z > 4500. {
            alpine::height(x, z, base)
        } else {
            badlands::height(x, z, base)
        };
        if x < -5300. && z > 3000. {
            // Folded western forest ridges above a meandering valley floor.
            let ridge = (x + 7650. + 365. * (z / 610.).sin()).abs();
            relief += 255.
                * smooth((ridge - 230.) / 1210.)
                * smooth((z - 3000.) / 2300.)
                * smooth((-5300. - x) / 1150.);
        }
        if relief != base {
            let verge = smooth((network::nearest(x, z, 285.).abs() - 45.) / 240.);
            y += (relief - base) * wild * verge;
        }
    }
    if z > 4500. {
        let basin = alpine::basins(x, z, y);
        if basin != y {
            let shoulder = smooth((network::nearest(x, z, 95.).abs() - 35.) / 60.);
            return y + shoulder * (basin - y);
        }
        return y;
    }
    y
}

// Cut the coach roads into the lower flank, not through the summit. The
// long, shallow terrace meets the natural hill before the western city grid.
fn coastal_grade(x: f32, z: f32) -> f32 {
    let city = sunhaven::elevation(x, z);
    if city <= 49. || x >= 2000. {
        return city;
    }
    let shoulder = 49. + 0.04 * (x - 1300.).max(0.);
    if city <= shoulder {
        return city;
    }
    let verge = smooth((network::nearest(x, z, 110.).abs() - 24.) / 86.);
    city - (city - shoulder).max(0.) * (1. - verge)
}

fn eastbank(x: f32, z: f32, city: f32, bench: f32) -> f32 {
    let west = -5000. - x;
    if west >= 1340. {
        return city;
    }
    // The terminal is at sea level and Foundry Bridge is at 110 m.
    // Climb on two parallel grades separated by the Goods Office bank,
    // which bends north between the highway and the first freight block.
    let bank = 290. + 0.62 * (z - 90.).clamp(0., 220.);
    let freight = 0.077 * west + 9. * smooth((west - bank) / 38.);
    let flank = 0.064 * west + approach(-5000., z);
    let ramp = freight.max(flank);
    // Retain the mesa and its side washes above the inclined survey datum.
    let datum = 110. - 0.065 * (1108. - west).max(0.);
    // In the outer passes the old bench is higher than the east end
    // of the freight grade. Meet it from below on a downhill ramp.
    let floor = approach(-5000., z) - 0.04 * west;
    let target = city + (datum.clamp(floor, ramp) - datum);
    // Off the travel bench, carry the original contours into the collar.
    if west >= 220. {
        return target;
    }
    // Retain the old road crown at the seam. Fade out just the residual
    // above the regional approach, not the rise of the freight ramp.
    let edge = smooth((network::nearest(x, z, 45.).abs() - 12.) / 33.)
        .max(smooth((z.abs() - 3400.) / 500.));
    let residual = bench - approach(x, z);
    target + (residual + (approach(x, z) - target) * edge) * (1. - smooth(west / 220.))
}

pub(super) fn grade(x: f32, z: f32) -> f32 {
    let bay = city_coast(x, z);
    if bay >= 1. {
        return coastal_grade(x, z);
    }
    let bench = regional(x, z);
    if bay > 0. {
        return bench + (coastal_grade(x, z) - bench) * bay;
    }
    if x < -5000. && (-4220. ..5100.).contains(&z) {
        let mut city = redstone::elevation(x, z);
        // Ember Close ends on the west rim, just above the last ledge.
        // Support its shoulder without filling the channel below it.
        let toe = (x + 6690.).hypot(z + 1515.);
        if toe < 65. {
            city += (110. - city) * smooth((65. - toe) / 44.);
        }
        // Descend beyond the headwalls, spreading the fall across both
        // neighbouring towns rather than doubling their local gradients.
        let run = (z + 4220.).min(5100. - z);
        let mesa = smooth(run / 2450.);
        let target = eastbank(x, z, city, bench);
        return bench + (target - bench) * mesa;
    }
    bench
}

fn regional(x: f32, z: f32) -> f32 {
    if x >= 5140. || z <= -8240. {
        return coast::height(x, z, 0.);
    }
    let mut bench = inland(x, z);
    for (id, &(_, a, b)) in CENTERS[2..].iter().enumerate() {
        if (x - a).abs() < 900. && (z - b).abs() < 900. {
            bench += towns::elevation(id, x - a, z - b);
        }
    }
    // Continue the actual old support (including its quay cut) through
    // the collar. The historical port polygons have no eastern end cap.
    let t = smooth(((x.abs() - 5000.) / 460.).max((z.abs() - 4000.) / 285.));
    let y = if t < 1. {
        let old = port::bed(x, z, original(x, z));
        old + (bench - old) * t
    } else {
        bench
    };
    coast::height(x, z, y)
}

pub(super) fn reserved(x: f32, z: f32) -> bool {
    x > 5000.
        || z < -8100.
        || (z < -4300. && x < 0.)
        || (z > 4500. && (x < -5300. || alpine::lake(x, z).is_some() || grade(x, z) > 420.))
}

// One tree per occupied 32 m cell, inset enough that a point query never
// needs a neighbour. The trunk and its collision share the same anchor.
fn redwood(i: i32, j: i32) -> Option<(Pos, f32)> {
    let bits = seed(i, j);
    if bits & 3 == 0 {
        return None;
    }
    let x = (i * 32 + 5 + ((bits >> 4) % 22) as i32) as f32;
    let z = (j * 32 + 5 + ((bits >> 12) % 22) as i32) as f32;
    if !(-10000. ..-5500.).contains(&x)
        || !(4500. ..9000.).contains(&z)
        || wilderness(x, z) < 0.5
        || network::nearest(x, z, 40.).abs() < 38.
    {
        return None;
    }
    Some((
        Pos::new(x, grade(x, z), z),
        48. + (bits >> 26) as f32 * 0.62,
    ))
}

pub(super) fn trunk(p: Pos) -> bool {
    p.x < -5500.
        && p.z > 4500.
        && redwood((p.x / 32.).floor() as i32, (p.z / 32.).floor() as i32)
            .is_some_and(|(q, h)| (p.x - q.x).hypot(p.z - q.z) < 1.65 && p.y <= q.y + h * 0.8)
}

pub(super) fn emit(eye: Pos, out: &mut Vec<Block>) {
    if eye.z < 4000. {
        return;
    }
    alpine::emit(eye, out);
    if eye.x > -5200. || eye.z < 4200. {
        return;
    }
    let (u, v) = ((eye.x / 32.).floor() as i32, (eye.z / 32.).floor() as i32);
    for i in u - 8..=u + 8 {
        for j in v - 8..=v + 8 {
            let Some((p, h)) = redwood(i, j) else {
                continue;
            };
            let d = (eye.x - p.x).hypot(eye.z - p.z);
            if d > 250. {
                continue;
            }
            let mut part = |y, w, dy, color, shape| {
                out.push(Block::new(Pos::new(p.x, p.y + y, p.z), w, dy, w, color).shaped(shape))
            };
            part(h * 0.4 - 1., 2.7, h * 0.8 + 2., 0x843f2b, Shape::Column);
            part(h * 0.74, 15., h * 0.52, 0x1c4939, Shape::Spire);
            if d < 135. {
                part(h * 0.59, 18., h * 0.31, 0x153f35, Shape::Spire);
            }
        }
    }
}
