//! East of Sunrise Pass, north of the Ridge reservation. The extruded
//! reaches meet on 2 m terrain vertices. Datum zero is the quay coping.
use super::{Pos, smooth};
use crate::model::Block;

mod bank;
pub(in crate::world) use bank::public_walk;
pub(in crate::world) mod works;

const LEVEL: f32 = -0.32;
const AXIS: f32 = 240.;
// Head creek, mill canal, turning basin and open estuary. Only the mill
// cut retains a head on ebb; all downstream seams share the same stage.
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
    // Match walking clearance exactly: a legal approach to a control must
    // not become a pre-fence checkpoint on the next idle tick.
    if p.y == 0. && COUNTER.contains(p.x, p.z, crate::world::R) {
        return Some(Pos::new(p.x, 0., 283.));
    }
    if p.y == 0. && p.x >= 4700. && (135.0..195.).contains(&p.z) {
        let inside = (4701.0..=4766.).contains(&p.x) && (136.0..=194.).contains(&p.z);
        if inside || fixture(p.x, p.z, crate::world::R).is_some() {
            // The pump house is outside customs. Exit on its control side.
            let z = if p.x > 4770. { 161.8 } else { 196. };
            return Some(Pos::new(p.x, 0., z));
        }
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
impl Fixture {
    fn contains(&self, x: f32, z: f32, pad: f32) -> bool {
        (x - self.x).abs() < self.w * 0.5 + pad && (z - self.z).abs() < self.d * 0.5 + pad
    }
}

// Leave the through walk at z=282 and the serving side unobstructed.
const COUNTER: Fixture = Fixture {
    x: 4768.,
    z: 285.5,
    w: 5.,
    d: 1.,
    h: 1.05,
    color: 0x965c43,
};
const WAREHOUSE: Fixture = Fixture {
    x: 4730.,
    z: 164.,
    w: 38.,
    d: 24.,
    h: 9.,
    color: 0x866252,
};
const PUMP: Fixture = Fixture {
    x: 4784.,
    z: 170.,
    w: 12.,
    d: 14.,
    h: 5.,
    color: 0x546978,
};
const WEST_CRANE: Fixture = Fixture {
    x: 4730.,
    z: 190.,
    w: 3.,
    d: 3.,
    h: 15.,
    color: 0xd39542,
};
const EAST_CRANE: Fixture = Fixture {
    x: 4760.,
    z: 190.,
    w: 3.,
    d: 3.,
    h: 15.,
    color: 0xd39542,
};
const QUAY: [Fixture; 10] = [
    // Closed customs fence. Public circulation passes south of the cranes
    // or along the separate 4772 ferry walk, never across the gantry rails.
    Fixture::fence(4701., 165., 0.4, 58.),
    Fixture::fence(4766., 165., 0.4, 58.),
    Fixture::fence(4733.5, 194., 65., 0.4),
    Fixture::fence(4733.5, 136., 65., 0.4),
    WAREHOUSE,
    PUMP,
    WEST_CRANE,
    EAST_CRANE,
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
    if COUNTER.contains(x, z, pad) {
        return Some(COUNTER.h);
    }
    if x < 4700. || !(135.0..195.).contains(&z) {
        return None;
    }
    QUAY.iter().find(|f| f.contains(x, z, pad)).map(|f| f.h)
}

// Fleet deck is 40 cm above the residual tide. The drowned mill crest
// retains the head creek on ebb; flood water can overtop it. The canal,
// basin and estuary share one continuous plane and one clock.
fn tide(tick: u64) -> f32 {
    crate::ferry::fleet(tick).next().expect("port fleet").y - 0.4
}

fn stage(x: f32, sea: f32) -> f32 {
    if x < REACHES[1].0 {
        sea.max(LEVEL)
    } else {
        sea
    }
}

const WARNING: u32 = 0xe8bd60;
const FOAM: u32 = 0xb0e4df;
const GLINT: u32 = 0x68a7ab;
const LAMP: u32 = 0xffda86;

// Trace the stern along actual past poses, including curved departures.
// No track is stored, so a join or replay gets the same short wake.
fn surface_detail(eye: Pos, tick: u64, sea: f32, out: &mut Vec<Block>) {
    let night = crate::env::light(tick) < 0.5;
    for (id, boat) in crate::ferry::fleet(tick).enumerate() {
        if eye.dist(boat) > 240. {
            continue;
        }
        let mut fleck = |x, z, width, color| {
            if inset(x, z) > 5. && !pier(x, z) {
                out.push(Block::new(
                    Pos::new(x, sea + 0.015, z),
                    width,
                    0.02,
                    0.22,
                    color,
                ));
            }
        };
        for side in [-1., 1.] {
            // Short broken reflections of the two cabin ends on each beam.
            for sign in [-1., 1.] {
                for i in 0..3 {
                    let d = i as f32;
                    fleck(
                        boat.x + sign * 3.3,
                        boat.z + side * (2.25 + d * 0.45),
                        1.4 - d * 0.4,
                        if night { LAMP } else { GLINT },
                    );
                }
            }
        }
        for lag in [15, 30, 45, 60] {
            let Some(t) = tick.checked_sub(lag) else {
                continue;
            };
            let past = crate::ferry::fleet(t).nth(id).unwrap();
            let distance = boat.dist(past);
            if distance < 1. {
                continue;
            }
            let (dx, dz) = ((past.x - boat.x) / distance, (past.z - boat.z) / distance);
            let stern = (4.6 * dx.abs() + 2. * dz.abs()) + 0.5;
            for side in [-1., 1.] {
                let spread = side * (1. + distance * 0.22);
                fleck(
                    past.x + dx * stern - dz * spread,
                    past.z + dz * stern + dx * spread,
                    0.9,
                    FOAM,
                );
            }
        }
    }
}

#[test]
fn customs_controls_keep_legal_feet_and_free_buried_checkpoints() {
    use crate::world::{contact, walk};
    for (x, z) in [
        (4756., 135.45),
        (4766.55, 185.),
        (4700.45, 165.),
        (4756., 194.55),
    ] {
        let p = Pos::new(x, 0., z);
        assert_eq!(contact(p, 0), Some(0.));
        assert_eq!(walk(p, 0., 0., 0), p, "legal approach {p:?}");
    }
    for (x, z, exit) in [
        (4756., 145., 196.),
        (4766., 185., 196.),
        (4784., 170., 161.8),
    ] {
        let q = walk(Pos::new(x, 0., z), 0., 0., 0);
        assert_eq!(q, Pos::new(x, 0., exit));
        assert_eq!(walk(q, 0., 0., 0), q);
        assert!(walk(q, 1., 0., 0).x > x + 0.9);
    }
}

#[test]
fn warnings_follow_deep_returns_and_pier_cutouts() {
    let mut scene = Vec::new();
    for x in [4550., 4900.] {
        emit(Pos::new(x, 2., AXIS), 0, &mut scene);
    }
    scene.retain(|b| b.color == WARNING);
    let marked = |x: f32, z: f32| {
        scene.iter().any(|b| {
            (b.pos.x - x).abs() <= b.size.x * 0.5 + 0.001
                && (b.pos.z - z).abs() <= b.size.z * 0.5 + 0.001
        })
    };
    let open = |x, z| deep(x, z) && !pier(x, z);
    let mut edges = 0;
    for i in 4480..5000 {
        for j in 190..290 {
            let (x, z) = (i as f32 + 0.5, j as f32 + 0.5);
            if !open(x, z) {
                continue;
            }
            for (dx, dz) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                if x + dx < 5000. && !open(x + dx, z + dz) {
                    edges += 1;
                    assert!(
                        marked(x + dx * 0.5, z + dz * 0.5),
                        "unmarked edge from {x},{z} toward {dx},{dz}"
                    );
                }
            }
        }
    }
    assert_eq!(edges, 1224);
    assert!(
        !marked(4706., 276.),
        "false warning before the basin return"
    );
}

#[cfg(test)]
fn water_tiles(tick: u64) -> Vec<Block> {
    let mut out = Vec::new();
    emit(Pos::new(4730., 2., AXIS), tick, &mut out);
    out.retain(|b| matches!(b.color, 0x194450 | 0x287784) && b.size.y == 0.1);
    out.sort_by(|a, b| a.pos.x.total_cmp(&b.pos.x));
    out
}

#[test]
fn creek_to_estuary_has_no_gaps_backfalls_or_shade_leaks() {
    let connected = |tiles: &[Block]| {
        let mut end = 4480.;
        let mut previous = f32::INFINITY;
        for b in tiles {
            let left = b.pos.x - b.size.x * 0.5;
            let top = b.pos.y + b.size.y * 0.5;
            if left != end || top > previous + 0.0001 || b.pos.z != AXIS {
                return false;
            }
            end = left + b.size.x;
            previous = top;
        }
        end == 5000.
    };
    for tick in [0, 81_000, 162_000, 243_000, 324_000] {
        let mut tiles = water_tiles(tick);
        assert!(connected(&tiles));
        for i in 4480..5000 {
            let x = i as f32 + 0.5;
            let b = tiles
                .iter()
                .find(|b| (b.pos.x - x).abs() < b.size.x * 0.5)
                .unwrap();
            let w = match i {
                4480..4624 => 12.,
                4624..4704 => 20.,
                4704..4800 => 40.,
                _ => 50.,
            };
            assert_eq!(b.size.z, 2. * w);
            let shade = (4540..4548).contains(&i) || (4871..4889).contains(&i);
            assert_eq!(b.color == 0x194450, shade, "{tick} x={x}");
            let level = b.pos.y + 0.05;
            assert!((level - stage(x, tide(tick))).abs() < 0.0001);
            for sign in [-1., 1.] {
                let edge = AXIS + sign * w;
                assert!(super::height(x, edge) > level && reserved(x, edge));
                assert!(super::nearby(Pos::new(x, 0., edge)).is_none());
                if i >= 4488 {
                    assert!(super::height(x, AXIS + sign * 3.) < level - 2.);
                }
            }
        }
        tiles[1].pos.y += 0.1;
        assert!(!connected(&tiles), "uphill control");
        tiles.remove(1);
        assert!(!connected(&tiles), "missing reach control");
    }
}

#[test]
fn high_water_excludes_road_stakes_tunnel_and_basement() {
    let tiles = water_tiles(81_000);
    let flooded = |p: Pos| {
        tiles.iter().any(|b| {
            (p.x - b.pos.x).abs() <= b.size.x * 0.5
                && (p.z - b.pos.z).abs() <= b.size.z * 0.5
                && p.y <= b.pos.y + b.size.y * 0.5
        })
    };
    let mut crossings = 0;
    for (name, road) in routes() {
        for pair in road.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            for t in [0., 0.5, 1.] {
                let x = a.x + (b.x - a.x) * t;
                let z = a.z + (b.z - a.z) * t;
                let y = super::drive_height(x, z, a.y);
                assert!(!flooded(Pos::new(x, y, z)), "{name} at {x},{z}");
                if deep(x, z) {
                    crossings += 1;
                    assert!(flooded(Pos::new(x, super::height(x, z), z)));
                    assert!(vehicle_blocked(x, z) && y > 3.);
                }
            }
        }
    }
    assert!(crossings > 100);
    for x in -96..=-72 {
        for z in -68..=-28 {
            let (x, z) = (x as f32, z as f32);
            let floor = super::garage::cut(x, z).unwrap();
            assert!(!flooded(Pos::new(x, floor, z)));
            assert!(flooded(Pos::new(4750., floor, AXIS)), "breach control");
        }
    }
    for x in 4480..=5000 {
        for z in [0., BORE] {
            let x = x as f32;
            assert!(!flooded(Pos::new(x, -8., z)));
            assert_eq!(bed(x, z, 0.), 0.);
        }
    }
}

#[test]
fn moving_ferries_leave_wakes_and_night_reflections_at_both_tides() {
    // Tidal extrema fall halfway through a sailing. One tide later the
    // fleet repeats its directions but the sun is twelve hours out of phase.
    for (start, expected) in [(81_000, -0.25), (243_000, -0.39)] {
        for tick in [start, start + 324_000] {
            let sea = tide(tick);
            assert!((sea - expected).abs() < 0.001);
            let night = crate::env::light(tick) < 0.5;
            assert_eq!(night, tick >= 324_000);
            for (t, underway) in [(tick, true), (tick + 700, false)] {
                let mut out = Vec::new();
                emit(Pos::new(4850., 2., AXIS), t, &mut out);
                let has = |color| out.iter().any(|b| b.color == color);
                assert_eq!(has(FOAM), underway);
                assert_eq!(has(LAMP), night);
                assert_eq!(has(GLINT), !night);
                for boat in crate::ferry::fleet(t) {
                    assert!(out.iter().any(|b| {
                        b.color == (if night { LAMP } else { GLINT })
                            && b.pos.dist(boat) < 5.
                            && (boat.y - b.pos.y - 0.385).abs() < 0.001
                    }));
                }
                for b in out
                    .iter()
                    .filter(|b| matches!(b.color, FOAM | GLINT | LAMP))
                {
                    assert!(deep(b.pos.x, b.pos.z) && !pier(b.pos.x, b.pos.z));
                }
            }
        }
    }
}

pub(super) fn emit(eye: Pos, tick: u64, out: &mut Vec<Block>) {
    if eye.x < REACHES[0].0 - 1250. {
        return;
    }
    let sea = tide(tick);
    bank::emit(eye, sea, out);
    for (a, b, w) in REACHES {
        let level = stage(a, sea);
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
                Pos::new(mid, level - 0.05, AXIS),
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
                    // Each wider reach becomes deep four metres after its
                    // mouth, where the transverse warning stripe meets it.
                    let start = if x == a { x + 4. } else { x };
                    let stop = if end == b && b < 5000. { end + 4. } else { end };
                    out.push(Block::new(
                        Pos::new((start + stop) * 0.5, level + 0.01, edge - sign * 4.),
                        stop - start,
                        0.04,
                        0.28,
                        WARNING,
                    ));
                }
            }
            x = end;
        }
    }
    surface_detail(eye, tick, sea, out);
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
        if eye.dist(Pos::new(x, 0., bank)) < 90. {
            bank::pier_detail(x, bank, w, d, sea, out);
        }
        // Paint the exposed edges on the deck, above the waterline.
        out.push(Block::new(
            Pos::new(x, 0.01, bank - d + 0.1),
            w,
            0.02,
            0.2,
            WARNING,
        ));
        for side in [-1., 1.] {
            out.push(Block::new(
                Pos::new(x + side * (w * 0.5 - 0.1), 0.01, bank - (d + 4.) * 0.5),
                0.2,
                0.02,
                d - 4.,
                WARNING,
            ));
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
    let distance = eye.dist(Pos::new(4720., 0., 150.));
    if distance > 1200. {
        return;
    }
    // Keep the tall working shore legible from the approaches. Only the
    // nearby view needs the customs perimeter and the transfer apron.
    let near = distance <= 600.;
    if near {
        draw_roads(eye, out);
        bank::yard(out);
    }
    for f in QUAY.iter().chain([&COUNTER]) {
        if near || f.h >= PUMP.h {
            out.push(Block::new(
                Pos::new(f.x, f.h * 0.5, f.z),
                f.w,
                f.h,
                f.d,
                f.color,
            ));
        }
    }
    for mast in [WEST_CRANE, EAST_CRANE] {
        bank::crane(&mast, distance < 240., out);
    }
}
