//! North-bank cut. The original pass doubles back above the new freight bore.
//! Keep the floor at quay datum; the rock mass is a second support, NOT a
//! height-field edit (which would also raise the wheels inside the tunnel).
use super::Pos;
use super::layers::{Kind, Section, Span};
use crate::model::Block;

pub(super) const RIDGE: Span = Span {
    kind: Kind::Ridge,
    x: 4708.,
    z: 414.,
    opening: 48.,
    ramp: 96.,
    half_width: 6.,
    rise: 7.2,
};
pub(super) const BORE: f32 = 390.;
const CLEAR: f32 = 5.;
// The guide rail runs the length of both walls. Recess the ribs and
// lamps behind its face so the usable width matches contact at every bay.
const WALL: f32 = 8.;
const GUIDE: f32 = 0.06;
const SOUTH: f32 = 374.;
const STEPS: usize = 36;
const TREAD: f32 = 0.5;
pub(super) const FOOT: f32 = SOUTH - TREAD * STEPS as f32;
const WIDTH: f32 = 2.;

fn step(n: usize) -> f32 {
    RIDGE.rise * n as f32 / STEPS as f32
}

pub(super) fn section(x: f32, z: f32, pad: f32) -> Option<Section> {
    let u = (x - RIDGE.x).abs();
    if u <= WIDTH + pad && (FOOT..SOUTH).contains(&z) {
        let n = ((z - FOOT) / TREAD) as usize + 1;
        return Some(Section {
            top: step(n),
            soffit: 0.,
            fill: true,
            rail: if u >= WIDTH - 0.1 - pad { 1.5 } else { 0. },
            foot_only: true,
        });
    }
    // The crest has an open south shoulder leading out onto the lookout.
    // Only the portal lintel carries a rail; there is no wall across the bore.
    if u <= RIDGE.opening + pad && (SOUTH - pad..=RIDGE.z).contains(&z) {
        let edge = u >= RIDGE.opening - 0.2 - pad && z <= 408.1 + pad
            || z <= SOUTH + 0.2 + pad && u >= WIDTH - 0.1 - pad;
        return Some(Section {
            top: RIDGE.rise,
            soffit: CLEAR,
            fill: (z - BORE).abs() >= WALL - GUIDE - pad,
            rail: if edge { 1.5 } else { 0. },
            foot_only: false,
        });
    }
    RIDGE.section(x, z, pad)
}

#[test]
fn midnight_portal_walk_keeps_the_bore_below_the_roof() {
    use crate::world::walk;
    let midnight = (1440 - 350) * 450;
    for dir in [-1., 1.] {
        let mut p = Pos::new(RIDGE.x - dir * 60., 0., BORE + dir * 6.);
        let mut blocks = Vec::new();
        emit(p, &mut blocks);
        for i in 1..=960 {
            let tick = midnight + i;
            assert!(crate::env::light(tick) < 0.1);
            p = walk(p, dir * 0.125, 0., tick);
            let u = (p.x - RIDGE.x).abs();
            assert_eq!(p.y, 0.);
            if u < 48. {
                assert_eq!(super::ceiling(p), Some(CLEAR - super::layers::BODY));
                // A body probe just inside the visible guide must stop;
                // the clear strip immediately alongside stays usable.
                let face = BORE + dir * (WALL - GUIDE);
                assert!(super::solid(Pos::new(p.x, 0.62, face - dir * 0.03)));
                assert!(!super::solid(Pos::new(p.x, 0.62, face - dir * 0.1)));
                assert!(
                    blocks
                        .iter()
                        .any(|b| b.color == 0xffedbb && b.pos.dist(p) < 5.)
                );
            } else if u > 49. {
                assert_eq!(super::ceiling(p), None);
            }
        }
        assert_eq!(p.x, RIDGE.x + dir * 60.);
    }
}

pub(super) fn emit(eye: Pos, out: &mut Vec<Block>) {
    let range = (eye.x - RIDGE.x).hypot(eye.z - BORE);
    if range > 1400. {
        return;
    }
    let length = RIDGE.opening * 2.;
    let mut slab = |u, y, z, w, h, d, color| {
        out.push(Block::new(Pos::new(RIDGE.x + u, y, z), w, h, d, color));
    };
    let cap = RIDGE.rise - CLEAR;
    slab(0., CLEAR + cap / 2., 391., length, cap, 34., 0x796859);
    // Horizontal strata flanking the opening and backing the summit road.
    for (i, color) in [0x504849, 0x715947, 0x987656, 0x695447, 0x896d54]
        .into_iter()
        .enumerate()
    {
        slab(0., i as f32 + 0.5, 378., length, 1., 8., color);
        slab(0., i as f32 + 0.5, 403., length, 1., 10., color);
    }
    slab(0., 3.2, 414., length, 6.4, 12., 0x695447);
    for sign in [-1., 1.] {
        slab(sign * 47.9, 7.95, 391., 0.2, 1.5, 34., 0x39454a);
        slab(sign * 25., 7.95, 374.1, 46., 1.5, 0.2, 0x39454a);
        // Flush concrete portal and amber clearance band above daylight.
        let end = sign * 48.02;
        slab(end, 5.75, BORE, 0.06, 1.5, 19., 0xb3ab94);
        slab(end + sign * 0.04, 5.18, BORE, 0.04, 0.36, 16., 0xffb33c);
        for side in [-1., 1.] {
            slab(end, 2.5, BORE + side * 8.75, 0.06, 5., 1.5, 0xb3ab94);
        }
    }
    if range > 350. {
        return;
    }
    for i in 1..=STEPS {
        let h = step(i);
        let z = FOOT + (i as f32 - 0.5) * TREAD;
        slab(0., h / 2., z, 4., h, TREAD, 0xb4a188);
        for side in [-1., 1.] {
            slab(side * 1.95, h + 0.75, z, 0.1, 1.5, TREAD, 0x39454a);
            if i % 12 == 6 {
                slab(side * 1.95, h + 1.52, z, 0.12, 0.04, 0.28, 0xffde91);
            }
        }
    }
    for side in [-1., 1.] {
        slab(0., 0.035, BORE + side * 6.5, length, 0.04, 3., 0xa49f8f);
        slab(0., 0.06, BORE + side * 5., length, 0.02, 0.15, 0xffc153);
        for i in -6..6 {
            let u = i as f32 * 8. + 4.;
            let z = BORE + side * (WALL - 0.02);
            slab(u, 3.7, z, 3., 0.32, 0.06, 0xffedbb);
            // Lit ribs and a continuous low guide distinguish the wall from
            // a second carriageway even when viewed straight down the bore.
            slab(u, 2.35, z, 0.45, 4.7, 0.04, 0xb6aa91);
            slab(
                u,
                0.62,
                BORE + side * (WALL - GUIDE / 2.),
                8.,
                0.15,
                GUIDE,
                0xffb435,
            );
            slab(u, 1., z, 2., 0.22, 0.06, 0x6ddbd0);
            slab(u, 0.035, BORE + side * 2.5, 3., 0.02, 4.7, 0x777468);
        }
    }
}
