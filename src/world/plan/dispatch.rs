//! Northlight's dispatch roof doubles as a picking gallery, not a second
//! storey. The dispatch offices remain occupied underneath it.
use super::*;

pub(in crate::world) const FLIGHT: Rect = Rect(-61.5, -25., 3., 10.);
pub(in crate::world) const DECK: Rect = Rect(-36., -30., 48., 8.);
const LANDING: Rect = Rect(-61.5, -32., 3., 4.);
const TOP: f32 = 3.88;
const RAILS: [Rect; 5] = [
    Rect(-37.5, -33.94, 51., 0.12),
    Rect(-62.94, -32., 0.12, 4.),
    Rect(-60., -28., 0.12, 4.),
    Rect(-12.06, -30., 0.12, 8.),
    Rect(-36., -26.06, 48., 0.12),
];

pub(in crate::world) fn support(x: f32, z: f32, y: f32) -> Option<f32> {
    let Rect(cx, cz, w, d) = FLIGHT;
    let t = (cz + d / 2. - z) / d;
    if (0.0..1.).contains(&t) && (x - cx).abs() < w / 2. + R + 0.06 {
        return ((x - cx).abs() < w / 2. - R - 0.06 && (y - t * TOP).abs() < 0.3)
            .then_some(t * TOP);
    }
    if y > 0.3 {
        return ((DECK.encloses(x, z, -0.001) || LANDING.encloses(x, z, -0.001))
            && !RAILS.iter().any(|r| r.hits(x, z)))
        .then_some(TOP);
    }
    Some(0.)
}

pub(in crate::world) fn structure(mut add: impl FnMut(Rect, f32, f32, u32)) {
    const STEEL: u32 = 0x425362;
    const SAFETY: u32 = 0xe5ad39;
    add(LANDING, TOP - 0.38, 0.38, STEEL);
    let Rect(cx, cz, w, d) = FLIGHT;
    let n = 24;
    let run = d / n as f32;
    for i in 0..n {
        let z = cz + d / 2. - (i as f32 + 0.5) * run;
        let top = TOP * (i + 1) as f32 / n as f32;
        add(Rect(cx, z, w, run), 0., top, STEEL);
        for s in [-1., 1.] {
            add(Rect(cx + s * w / 2., z, 0.12, run), top - 0.16, 1.2, SAFETY);
        }
    }
    for rail in RAILS {
        add(rail, TOP, 0.88, STEEL);
        add(rail, TOP + 0.88, 0.16, SAFETY);
    }
}
