//! East of Sunrise Pass, north of the Ridge reservation. The extruded
//! reaches meet on 2 m terrain vertices. Datum zero is the quay coping.
use super::{Pos, smooth};
use crate::model::Block;

const LEVEL: f32 = -0.32;
const AXIS: f32 = 240.;
// Head creek, mill canal, turning basin and open estuary. The former mill
// sill is drowned: no fictitious uphill flow or tidal step at the joins.
const REACHES: [(f32, f32, f32); 4] = [
    (4480., 4624., 12.),
    (4624., 4704., 20.),
    (4704., 4800., 40.),
    (4800., 5000., 50.),
];

pub(in crate::world) fn reserved(x: f32, z: f32) -> bool {
    x >= 4460. && (48.0..=440.).contains(&z) || (x - 2568.).abs() < 5. && z.abs() < 20.
}

fn width(x: f32) -> Option<f32> {
    REACHES
        .iter()
        .find(|&&(a, b, _)| x >= a && x < b)
        .map(|r| r.2)
}

// Distance inland from the nearest wet boundary, including end walls
// where the channel gets wider. Avoid a submerged dam at each joint.
fn inset(x: f32, z: f32) -> f32 {
    if x < 4480. || (z - AXIS).abs() > 50. {
        return -1.;
    }
    let dz = (z - AXIS).abs();
    REACHES
        .iter()
        .map(|&(a, _, w)| (x - a).min(w - dz))
        .fold(-1., f32::max)
}

pub(super) fn bed(x: f32, z: f32, natural: f32) -> f32 {
    if x < 4400. || !(40.0..500.).contains(&z) {
        return natural;
    }
    let bench = smooth((x - 4400.) / 60.) * smooth((z - 40.) / 12.) * smooth((500. - z) / 60.);
    let d = inset(x, z).max(0.);
    // Four metres of wading shelf before the dredged channel.
    natural * (1. - bench) - 0.15 * d.min(4.) - 3.4 * smooth((d - 4.) / 4.)
}

pub(super) fn deep(x: f32, z: f32) -> bool {
    inset(x, z) > 4.
}
pub(super) fn vehicle_blocked(x: f32, z: f32) -> bool {
    inset(x, z) > 0. || fixture(x, z, 0.).is_some()
}

// Finger piers on the public bank. Their tops meet the promenade flush;
// water and terrain continue below. No cars on the timber fingers.
const PIERS: [(f32, f32, f32, f32); 3] = [
    (4736., 280., 4., 18.),
    (4780., 280., 4., 18.),
    (4940., 290., 8., 26.),
];

pub(super) fn pier(x: f32, z: f32) -> bool {
    x >= 4734.
        && (262.0..=290.).contains(&z)
        && PIERS
            .iter()
            .any(|&(cx, bank, w, d)| (x - cx).abs() <= w * 0.5 && (bank - d..=bank).contains(&z))
}

pub(in crate::world) fn stranded(p: Pos) -> Option<Pos> {
    if p.y > 0. || pier(p.x, p.z) {
        return None;
    }
    rescue(Pos { y: LEVEL, ..p })
}

/// A fall into the dredged reach returns to the near bank, not onto an
/// overhead deck. Clear the bridge abutments before placing the player.
pub(in crate::world) fn rescue(p: Pos) -> Option<Pos> {
    if p.y > LEVEL || !deep(p.x, p.z) || pier(p.x, p.z) {
        return None;
    }
    let mut x = p.x.min(4996.);
    for (centre, radius) in [(4544., 7.), (4880., 12.)] {
        if (x - centre).abs() < radius {
            x = centre + radius;
        }
    }
    let sign = if p.z < AXIS { -1. } else { 1. };
    // Stay on the shelf, away from the warehouse and quay fittings.
    let z = AXIS + sign * (width(x)? - 1.);
    let y = if pier(x, z) { 0. } else { super::height(x, z) };
    Some(Pos::new(x, y, z))
}

// The lower service road is a separate ground surface, not a second
// entry in the planar road network (which would spawn lots in the cut).
pub(super) fn paved(x: f32, z: f32) -> bool {
    (x - 4680.).abs() <= 5. && (56.0..=210.).contains(&z)
}

// Footprints used by walking, jumps, vehicles and the scene. Keep the
// strips along both banks free of fittings for step-free egress.
struct Fixture {
    x: f32,
    z: f32,
    w: f32,
    d: f32,
    h: f32,
    color: u32,
}
const QUAY: [Fixture; 6] = [
    Fixture {
        x: 4730.,
        z: 164.,
        w: 38.,
        d: 24.,
        h: 9.,
        color: 0x866252,
    },
    Fixture {
        x: 4784.,
        z: 170.,
        w: 12.,
        d: 14.,
        h: 5.,
        color: 0x546978,
    },
    Fixture {
        x: 4730.,
        z: 190.,
        w: 3.,
        d: 3.,
        h: 15.,
        color: 0xd39542,
    },
    Fixture {
        x: 4760.,
        z: 190.,
        w: 3.,
        d: 3.,
        h: 15.,
        color: 0xd39542,
    },
    Fixture {
        x: 4710.,
        z: 140.,
        w: 12.,
        d: 3.,
        h: 2.6,
        color: 0x37717b,
    },
    Fixture {
        x: 4724.,
        z: 140.,
        w: 12.,
        d: 3.,
        h: 2.6,
        color: 0xa95139,
    },
];
pub(super) fn fixture(x: f32, z: f32, pad: f32) -> Option<f32> {
    if x < 4700. || !(135.0..195.).contains(&z) {
        return None;
    }
    QUAY.iter()
        .find(|f| (x - f.x).abs() < f.w * 0.5 + pad && (z - f.z).abs() < f.d * 0.5 + pad)
        .map(|f| f.h)
}

pub(super) fn emit(eye: Pos, out: &mut Vec<Block>) {
    for (a, b, w) in REACHES {
        if (eye.x - eye.x.clamp(a, b)).hypot(eye.z - AXIS) > 1250. {
            continue;
        }
        let mut x = a;
        while x < b {
            let end = (x + 16.).min(b);
            let mid = (x + end) * 0.5;
            let shade = (mid - 4544.).abs() <= 8. || (mid - 4880.).abs() <= 8.;
            out.push(Block::new(
                Pos::new(mid, LEVEL - 0.05, AXIS),
                end - x,
                0.1,
                2. * w,
                if shade { 0x194450 } else { 0x287784 },
            ));
            if (eye.x - mid).hypot(eye.z - AXIS) < 255. {
                for sign in [-1., 1.] {
                    let edge = AXIS + sign * w;
                    out.push(Block::new(
                        Pos::new(mid, 0., edge + sign * 3.),
                        end - x,
                        0.04,
                        6.,
                        0xb6ab91,
                    ));
                    out.push(Block::new(
                        Pos::new(mid, -0.29, edge - sign * 2.),
                        end - x,
                        0.04,
                        0.28,
                        0xe8bd60,
                    ));
                }
            }
            x = end;
        }
    }
    for (x, bank, w, d) in PIERS {
        if (x - eye.x).hypot(bank - eye.z) > 500. {
            continue;
        }
        out.push(Block::new(
            Pos::new(x, -0.12, bank - d * 0.5),
            w,
            0.24,
            d,
            0xa37a53,
        ));
        for side in [-1., 1.] {
            for end in [d - 1., d * 0.5] {
                out.push(Block::new(
                    Pos::new(x + side * (w * 0.5 - 0.25), -2., bank - end),
                    0.35,
                    4.,
                    0.35,
                    0x574236,
                ));
            }
        }
    }
    if (eye.x - 4720.).hypot(eye.z - 150.) > 600. {
        return;
    }
    out.push(Block::new(
        Pos::new(4680., 0., 133.),
        10.,
        0.04,
        154.,
        0x636674,
    ));
    for f in &QUAY {
        out.push(Block::new(
            Pos::new(f.x, f.h * 0.5, f.z),
            f.w,
            f.h,
            f.d,
            f.color,
        ));
        if f.h == 15. {
            out.push(Block::new(Pos::new(f.x, 15., 201.), 1.6, 1.4, 34., f.color));
            out.push(Block::new(Pos::new(f.x, 13., 184.), 3.2, 4., 6., 0x344656));
        }
    }
}
