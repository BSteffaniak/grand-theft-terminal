//! East of Sunrise Pass, north of the Ridge reservation. The extruded
//! reaches meet on 2 m terrain vertices. Datum zero is the quay coping.
use super::{Pos, smooth};
use crate::model::Block;

mod bank;
pub(in crate::world) mod works;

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
    x >= 4460. && (48.0..=442.).contains(&z)
        || (4790.0..=4890.).contains(&x) && (-22.0..48.).contains(&z)
        || (x - 2568.).abs() < 5. && z.abs() < 20.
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
    let shelf = bank::shelf(x);
    let drop = shelf * d.min(4.);
    natural * (1. - bench) - drop - (4. - 4. * shelf) * smooth((d - 4.) / 4.)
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

fn pier(x: f32, z: f32) -> bool {
    x >= 4734.
        && (262.0..=290.).contains(&z)
        && PIERS
            .iter()
            .any(|&(cx, bank, w, d)| (x - cx).abs() <= w * 0.5 && (bank - d..=bank).contains(&z))
}

pub(super) fn landing(x: f32, z: f32) -> Option<f32> {
    if pier(x, z) {
        Some(0.)
    } else {
        bank::tread(x, z)
    }
}

pub(in crate::world) fn stranded(p: Pos) -> Option<Pos> {
    // An idle pre-fence checkpoint must not leave a walker locked inside.
    if p.y == 0. && (4700.4..=4766.6).contains(&p.x) && (135.4..=194.6).contains(&p.z) {
        return Some(Pos::new(p.x, 0., 196.));
    }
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
    let y = landing(x, z).unwrap_or_else(|| super::height(x, z));
    Some(Pos::new(x, y, z))
}

use super::hillside::{BORE, RIDGE};
use super::layers::SPANS;
use super::network::Network;
use std::sync::OnceLock;

// Do not add these to road_routes: parcels, the planar junction compiler and
// grade() must not see a through junction at the viaduct or grade the river.
// Each run includes intermediate stakes for the regional traffic compiler.
fn roads() -> &'static Network {
    static ROADS: OnceLock<Network> = OnceLock::new();
    ROADS.get_or_init(|| {
        let mut routes = Vec::new();
        let [freight, arch, harbor, _] = SPANS;
        let ground = |x, z| Pos::new(x, 0., z);
        let mut line = |name: &'static str, count: i32, sample: &dyn Fn(f32) -> Pos| {
            routes.push((name, (0..=count).map(|i| sample(i as f32)).collect()));
        };
        line("Quay bypass", 180, &|i| {
            let u = 2. * i - 180.;
            freight.point(u, freight.top(u), 0.)
        });
        line("Quay service", 77, &|i| ground(freight.x, 56. + i * 2.));
        // Two pairs of independent collector lanes. The first 40 m of
        // divergence must clear the rail before the raised approach begins.
        for (name, side, bank) in [
            ("West yard slip", -1., -1.),
            ("West quay slip", -1., 1.),
            ("East yard slip", 1., -1.),
            ("East quay slip", 1., 1.),
        ] {
            line(name, 90, &|i| {
                let d = i * 2.;
                ground(
                    freight.x + side * (180. - d),
                    freight.z + bank * 28. * smooth(d / 80.),
                )
            });
        }
        // Go around the end of the Ridge tracks, not through the station.
        line("Ridge terminal link", 30, &|i| ground(4800. + 2. * i, -16.));
        line("East haul road", 58, &|i| ground(4860., -16. + i * 2.));
        line("Harbor approach", 10, &|i| ground(4860. + i * 2., 44.));
        line("Harbor crossing", 196, &|i| {
            let u = i * 2. - 196.;
            harbor.point(u, harbor.top(u), 0.)
        });
        line("Creek approach", 22, &|i| ground(4500., 100. + i * 2.));
        line("Mill approach", 22, &|i| ground(4500. + i * 2., 144.));
        line("Mill crossing", 123, &|i| {
            let u = i * 2. - 96.;
            arch.point(u, arch.top(u), 0.)
        });
        line("North bank", 23, &|i| ground(4544., BORE + i * 2.));
        line("Lookout lane", 168, &|i| ground(4544. + i * 2., 436.));
        line("Cut road", 10, &|i| ground(4544. + i * 2., BORE));
        line("Stonecut tunnel", 144, &|i| {
            ground(RIDGE.x - RIDGE.end() + i * 2., BORE)
        });
        line("Stonecut summit", 144, &|i| {
            let u = i * 2. - RIDGE.end();
            RIDGE.point(u, RIDGE.top(u), 0.)
        });
        for (name, side) in [("West hairpin", -1.), ("East hairpin", 1.)] {
            line(name, 20, &|i| {
                let (s, c) = (std::f32::consts::PI * i / 20.).sin_cos();
                ground(
                    RIDGE.x + side * (RIDGE.end() + 12. * s),
                    BORE + 12. * (1. - c),
                )
            });
        }
        Network::index(routes)
    })
}

pub(super) fn routes() -> impl Iterator<Item = (&'static str, &'static [Pos])> {
    roads().routes()
}

pub(super) fn paved(x: f32, z: f32) -> bool {
    x >= 4495. && (-21.0..=441.).contains(&z) && roads().nearest(x, z, 6.).abs() <= 5.
}

// Coalesce collinear stakes before drawing. Never lay an extra ribbon at
// datum beneath an elevated route: the spans emit their own angled panels.
fn draw_roads(eye: Pos, out: &mut Vec<Block>) {
    for (name, route) in super::port_routes() {
        let mut a = 0;
        while a + 1 < route.len() {
            let p = route[a];
            let mut b = a + 1;
            if p.y != 0. || route[b].y != 0. {
                a = b;
                continue;
            }
            let (dx, dz) = (route[b].x - p.x, route[b].z - p.z);
            while b + 1 < route.len() && b - a < 12 {
                let q = route[b + 1];
                if q.y != 0. || ((q.x - p.x) * dz - (q.z - p.z) * dx).abs() > 0.01 {
                    break;
                }
                b += 1;
            }
            let q = route[b];
            a = b;
            let x = (p.x + q.x) * 0.5;
            let z = (p.z + q.z) * 0.5;
            let range = (x - eye.x).hypot(z - eye.z);
            if range > 440. {
                continue;
            }
            let bend = dx != 0. && dz != 0.;
            let mut road = Block::new(
                Pos::new(x, 0., z),
                10.,
                if bend { 0.036 } else { 0.04 },
                p.dist(q) + if bend { 0.85 } else { 0. },
                0x565b63,
            );
            road.yaw = (q.x - p.x).atan2(q.z - p.z);
            let yaw = road.yaw;
            out.push(road);
            if range < 180. && (!bend || a.is_multiple_of(3)) {
                let color = if name.ends_with("slip") {
                    0xffce71
                } else {
                    0xece4c7
                };
                let mut stripe = Block::new(Pos::new(x, 0.03, z), 0.15, 0.02, 1.6, color);
                stripe.yaw = yaw;
                out.push(stripe);
            }
        }
    }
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
const QUAY: [Fixture; 10] = [
    // Closed customs fence. Public circulation passes south of the cranes
    // or along the separate 4772 ferry walk, never across the gantry rails.
    Fixture::fence(4701., 165., 0.4, 58.),
    Fixture::fence(4766., 165., 0.4, 58.),
    Fixture::fence(4733.5, 194., 65., 0.4),
    Fixture::fence(4733.5, 136., 65., 0.4),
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
    bank::emit(eye, out);
    for (a, b, w) in REACHES {
        if (eye.x - eye.x.clamp(a, b)).hypot(eye.z - AXIS) > 1250. {
            continue;
        }
        let mut x = a;
        while x < b {
            // Split exactly at the two bridge fascias, not on a tile midpoint.
            let mut end = (x + 16.).min(b);
            let mut shade = false;
            for span in [SPANS[1], SPANS[2]] {
                for edge in [span.x - span.half_width, span.x + span.half_width] {
                    if edge > x {
                        end = end.min(edge);
                    }
                }
                shade |= x >= span.x - span.half_width && x < span.x + span.half_width;
            }
            let mid = (x + end) * 0.5;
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
                        Pos::new(mid, LEVEL + 0.01, edge - sign * 4.),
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
    draw_roads(eye, out);
    bank::yard(out);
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
