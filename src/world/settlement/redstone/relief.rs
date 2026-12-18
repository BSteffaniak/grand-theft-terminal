//! Heights in metres, plan coordinates in twelve-metre units. This survey
//! is a source for road construction, not a consumer of the network index.
use super::diagram;

const CHANNEL: &[(f32, f32)] = &[
    (247., 0.),
    (230., 55.),
    (250., 90.),
    (216., 130.),
    (221., 177.),
    (197., 210.),
    (180., 252.),
    (225., 296.),
    (196., 360.),
];

// The river is monotone in v. Use the same cross sections for district
// boundaries, the submerged bed, and the water mask, even at the elbows.
pub(super) fn offset(u: f32, v: f32) -> f32 {
    let i = CHANNEL
        .partition_point(|&(_, y)| y < v)
        .clamp(1, CHANNEL.len() - 1);
    let (a, b) = CHANNEL[i - 1];
    let (c, d) = CHANNEL[i];
    u - (a + (c - a) * ((v - b) / (d - b)).clamp(0., 1.))
}

pub(crate) fn water(x: f32, z: f32) -> Option<f32> {
    let (u, v) = diagram(x, z);
    ((0. ..=360.).contains(&v) && offset(u, v).abs() <= 2.5).then_some(40.)
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// A short spine with a flat cap, not a point summit. Negative lifts cut
// side washes. All of the steep faces stop clear of the surveyed roads.
fn spine(u: f32, v: f32, (x, y): (f32, f32), (a, b): (f32, f32), radius: f32, cap: f32) -> f32 {
    let (du, dv) = (a - x, b - y);
    let t = (((u - x) * du + (v - y) * dv) / (du * du + dv * dv)).clamp(0., 1.);
    let d = ((u - x - du * t).powi(2) + (v - y - dv * t).powi(2)).sqrt();
    smooth((radius - d) / (radius - cap))
}

// The north claim and the Assay terrace drain towards the mill sidings.
// Intersect planes instead of summing slopes: even at the seams the grade
// cannot exceed the steepest face (0.72 m per 12 m). The eastern boundary
// retreats along the west rim, behind the Bullion and Foundry abutments.
fn valley(u: f32, v: f32) -> f32 {
    let claim = 33. - 0.29 * (v - 70.) - 0.08 * (u - 130.);
    let assay = 23. - 0.21 * (v - 140.) + 0.13 * (u - 145.);
    let mills = 8. + 0.27 * (v - 195.) - 0.09 * (u - 120.);
    let rim = (192. - u).min(288. - u - 0.56 * v).max(164. - u);
    let rise = claim
        .max(assay)
        .max(mills)
        .min(0.60 * rim)
        .min(0.66 * (u - 32.))
        .min(0.72 * (v - 32.))
        .min(0.68 * (265. - v));
    110. + rise.max(0.)
}

pub(crate) fn elevation(x: f32, z: f32) -> f32 {
    let (u, v) = diagram(x, z);
    // Fall east towards the old survey. Max/min of ramps preserves the
    // steepest component grade (0.78 m per unit = 6.5%), unlike adding.
    let mut y = (110. - 0.78 * (u - 241.).max(0.)).max(0.);
    if u < 192. {
        let mine = 181. - 0.74 * (u - 68.).hypot(v - 58.);
        let copper = 155. - 0.71 * (u - 72.).hypot(v - 249.);
        y = y.max(mine).max(copper).max(valley(u, v));
    }
    if u < 92. {
        y += 235. * spine(u, v, (12., 72.), (17., 121.), 19., 4.);
        y += 227. * spine(u, v, (43., 265.), (45., 305.), 19., 7.);
        y -= 63. * spine(u, v, (4., 104.), (33., 122.), 5., 0.);
        y -= 49. * spine(u, v, (31., 278.), (58., 296.), 6., 1.);
    } else if u > 280. {
        // Chalk Mesa and its detached southern table, divided by the pass.
        y += 346. * spine(u, v, (311., 83.), (322., 117.), 20., 12.);
        y += 289. * spine(u, v, (340., 178.), (363., 184.), 29., 16.);
        y -= 52. * spine(u, v, (301., 91.), (321., 100.), 4., 0.);
        y -= 46. * spine(u, v, (344., 165.), (361., 198.), 6., 1.);
    } else {
        // Three working benches cut below the end of Tailings Track.
        let pit = (u - 175.).hypot(1.2 * (v - 28.));
        for rim in [11., 8., 4.] {
            y -= 17. * smooth((rim - pit) / 1.4);
        }
        y += 201. * spine(u, v, (207., 46.), (211., 65.), 12., 3.);
    }
    let end = v.min(360. - v);
    if end > -3. {
        let d = offset(u, v).abs();
        // The distal walls pinch in above the Ore Highway saddle.
        let rim = 12. - 2.5 * smooth((v - 342.) / 16.);
        if d < rim {
            // Waterline at 2.5, then a gravel shelf, two cliff bands and a
            // narrow ledge. No earth fill across the three elevated spans.
            let shelf = 32. + 16. * smooth((d - 1.) / 3.);
            let ledge = shelf + 22. * smooth((d - 4.) / 2.);
            let bed = ledge + (y - 70.) * smooth((d - 7.) / (rim - 7.));
            // Dry headwalls continue beyond the last wet cross sections.
            let floor = bed.max(40. - 8. * end.max(0.));
            y += (floor - y) * smooth(1. + end / 3.);
        }
    }
    y
}
