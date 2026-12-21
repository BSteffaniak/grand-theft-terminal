use super::*;
use crate::model::Shape;
#[path = "architecture.rs"]
mod architecture;
pub(super) mod cache;
use cache::{Cache, Parcel};
use std::cell::RefCell;
#[cfg(feature = "client")]
mod distant;
mod frontage;
mod promenade;
mod public;
mod terraces;

const STEEL: u32 = 0x405064;
const BRASS: u32 = 0xe7ad50;
#[cfg(feature = "client")]
pub(crate) fn skyline(eye: Pos, out: &mut Vec<Block>) {
    let near = if inside(eye) { 110. } else { 160. };
    distant::landmarks(eye, out);
    distant::emit(eye, out);
    detail(eye, near, out);
}

// Settlement lots are immutable. Keep only the ordered candidates for a
// few exact survey windows, never the result of an eye-distance test.
#[cfg(feature = "client")]
fn detail(eye: Pos, near: f32, out: &mut Vec<Block>) {
    type Window = (i32, i32, i32, i32);
    type Candidates = Box<[(House, f32)]>;
    thread_local! {
        static WINDOWS: RefCell<Cache<Window, Candidates>> = RefCell::new(Cache::new(8, 16384));
        static PROFILES: RefCell<Cache<Parcel, Box<[Block]>>> = RefCell::new(Cache::new(2048, 16384));
    }
    let radius = distant::DETAIL;
    let window = (
        cell(eye.x - radius),
        cell(eye.x + radius),
        cell(eye.z - radius),
        cell(eye.z + radius),
    );
    let survey = || {
        let mut lots = Vec::new();
        for i in window.0..=window.1 {
            for j in window.2..=window.3 {
                for &h in settlement::lots(i, j) {
                    if !h.modern() || h.landmark().is_none() {
                        lots.push((h, distant::detail_radius(h)));
                    }
                }
            }
        }
        let count = lots.len();
        (lots.into_boxed_slice(), count)
    };
    WINDOWS.with_borrow_mut(|windows| {
        windows.visit(window, survey, |lots| {
            PROFILES.with_borrow_mut(|profiles| {
                for &(h, limit) in lots.iter() {
                    // Axis rejection only; retain hypot at circular handoffs.
                    if (eye.x - h.c.x).abs() > limit || (eye.z - h.c.z).abs() > limit {
                        continue;
                    }
                    let d = eye.dist(h.c);
                    if d >= limit || d.is_nan() {
                        continue;
                    }
                    if h.modern() {
                        let edge = h.distance_to_edge(eye);
                        if edge > 185. {
                            // Both street_wall and roofscape stop before any
                            // face, floor or eye-dependent detail in this band.
                            profiles.append(h.into(), out, |parts| frontages::emit(h, eye, parts));
                        } else if edge >= 110. {
                            frontage::append(h, eye, edge, out);
                        }
                    } else if d > near {
                        profiles.append(h.into(), out, |parts| architecture::silhouette(h, parts));
                    }
                }
            });
        })
    });
}

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let eye = g.players[seat].pos;
    let radius = if inside(eye) { 110. } else { 160. };
    let range = 205.;
    for i in cell(eye.x - range)..=cell(eye.x + range) {
        for j in cell(eye.z - range)..=cell(eye.z + range) {
            houses(i, j, |h| {
                if h.modern() {
                    let near = h.distance_to_edge(eye);
                    if near < 110. {
                        modern::visible(g, h, eye, near, out);
                        terraces::emit(h, out);
                        if h.landmark().is_some() {
                            monuments::emit(h, eye, out);
                        } else {
                            frontage::append(h, eye, near, out);
                        }
                        if near < 24. {
                            finishes::emit(h, eye, out);
                            residents::emit(g, h, eye, out);
                        }
                    }
                    return;
                }
                let d = eye.dist(h.c);
                if d > radius {
                    return;
                }
                building(g, h, eye, d, out);
            });
            if (i as f32 * 80. + 40. - eye.x).abs() > 170.
                || (j as f32 * 80. + 40. - eye.z).abs() > 170.
            {
                continue;
            }
            fixtures(i, j, |Rect(x, z, w, d), dy, color, y| {
                let range = eye.dist(Pos::new(x, y, z));
                let kind = dy as i32;
                if kind == 3 && range < 120. {
                    foliage(Pos::new(x, y, z), i, j, range, out);
                    return;
                }
                if range > 75. {
                    return;
                }
                // The narrow seat's cushion and legs already come from city::life.
                // Keep the street collision anchor, but not a second solid seat.
                if kind == 0 && w < 1. {
                    promenade::armrests(Pos::new(x, y, z), range, out);
                    return;
                }
                let post = Block::new(Pos::new(x, y + dy / 2., z), w, dy, d, color);
                out.push(match kind {
                    4 => post.shaped(Shape::Column),
                    1 => post.shaped(Shape::Drum),
                    _ => post,
                });
                match kind {
                    4 => out.push(
                        Block::new(Pos::new(x - 0.7, y + 4., z), 1.8, 0.25, 0.6, 0xffde91)
                            .shaped(Shape::Dome),
                    ),
                    0 => out.push(Block::new(
                        Pos::new(x, y + dy - 0.04, z),
                        w + 0.04,
                        0.08,
                        d + 0.04,
                        0xe9cfac,
                    )),
                    1 if range < 24. => promenade::bin(Pos::new(x, y + dy, z), out),
                    _ => (),
                }
            });
        }
    }
    promenade::emit(eye, g.tick, out);
    public::waterfront(eye, g.tick, out);
    #[cfg(feature = "client")]
    public::shelters(eye, g.tick, out);
    bridge_view(eye, out);
}

// The survey and ground are fixed, but visibility, foliage detail and
// armrests are measured from the current eye, not from the cell centre.
fn fixtures(i: i32, j: i32, mut visit: impl FnMut(Rect, f32, u32, f32)) {
    type Fixture = (Rect, f32, u32, f32);
    type StreetCache = Cache<(i32, i32), Box<[Fixture]>>;
    thread_local! {
        static STREETS: RefCell<StreetCache> = RefCell::new(Cache::new(128, 1152));
    }
    STREETS.with_borrow_mut(|streets| {
        streets.visit(
            (i, j),
            || {
                let mut parts = Vec::new();
                street(i, j, |r, dy, color| {
                    parts.push((r, dy, color, height(r.0, r.1)))
                });
                let count = parts.len();
                (parts.into_boxed_slice(), count)
            },
            |parts| {
                for &(r, dy, color, y) in parts.iter() {
                    visit(r, dy, color, y);
                }
            },
        )
    });
}

fn bridge_view(eye: Pos, out: &mut Vec<Block>) {
    let distance = eye.dist(Pos::new(0., 0., 120.));
    if distance < 115. {
        static DECK: std::sync::OnceLock<Vec<Block>> = std::sync::OnceLock::new();
        static DETAIL: std::sync::OnceLock<Vec<Block>> = std::sync::OnceLock::new();
        let compile = |emit: fn(&mut Vec<Block>)| {
            let mut blocks = Vec::new();
            emit(&mut blocks);
            blocks
        };
        out.extend_from_slice(DECK.get_or_init(|| compile(bridge)));
        if distance < 55. {
            out.extend_from_slice(DETAIL.get_or_init(|| compile(bridge_detail)));
        }
    }
}

// Keep trunks on the street collision anchors. Branches and fronds only
// spread above head height and bias away from the neighbouring facade.
fn foliage(p: Pos, i: i32, j: i32, d: f32, out: &mut Vec<Block>) {
    let seed = (i as u32).wrapping_mul(0x9e3779b9) ^ (j as u32).wrapping_mul(0x85ebca6b);
    let palm = matches!(zone(p.x, p.z), 1 | 6 | 9) && seed & 3 != 0;
    let tall = seed & 4 != 0;
    let spread = 3.6 + ((seed >> 9) % 13) as f32 * 0.12;
    let trunk = if palm { 5.2 } else { 3. };
    let mut plant = |shape: Shape, x: f32, base: f32, z: f32, w, h, color| {
        out.push(
            Block::new(
                Pos::new(p.x + x, p.y + base + h * 0.5, p.z + z),
                w,
                h,
                w,
                color,
            )
            .shaped(shape),
        );
    };
    plant(Shape::Column, 0., 0., 0., 0.65, trunk, 0x805637);
    if palm {
        plant(
            Shape::Palm,
            0.,
            trunk - 0.2,
            0.,
            spread + 1.4,
            3.1,
            0x438151,
        );
    } else {
        let leaves = [0x457853, 0x45756a, 0x759645, 0x8e994c, 0xac6339];
        let tint = leaves[(seed as usize >> 12) % leaves.len()];
        let rise = if tall { 5.7 } else { 3.45 };
        plant(Shape::Crown, 0.45, 2.55, 0., spread, rise, tint);
        if d < 52. {
            let side = if seed & 1 == 0 { 1. } else { -1. };
            plant(
                Shape::Crown,
                1.25,
                3.2,
                side * 1.15,
                spread * 0.76,
                rise * 0.67,
                0x69904c,
            );
        }
    }
}

#[test]
fn trees_keep_their_anchor_and_canopy_at_distance() {
    for (i, expected) in [(0, Shape::Crown), (-13, Shape::Palm)] {
        let p = Pos::new(i as f32 * 80. + 70., 0., 32.);
        for d in [5., 110.] {
            let mut tree = Vec::new();
            foliage(p, i, 0, d, &mut tree);
            assert_eq!(tree[0].pos.dist(p), 0.);
            assert_eq!(tree[0].shape, Shape::Column);
            assert_eq!(tree[1].shape, expected);
            assert!(tree[1..].iter().all(|b| b.pos.y - b.size.y / 2. > 2.4));
        }
    }
}

fn bridge(out: &mut Vec<Block>) {
    // Half-metre chords on the two-metre easements (under 5 mm error).
    // Keep the expansion joints flush by making them short deck sections.
    let knots = [
        -30., -29.5, -29., -28.5, -28., -12., -11.5, -11., -10.5, -10., -9.84, 9.84, 10., 10.5,
        11., 11.5, 12., 28., 28.5, 29., 29.5, 30.,
    ];
    for pair in knots.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (ya, yb) = (deck(a), deck(b));
        let x = (a + b) * 0.5;
        let y = (ya + yb) * 0.5;
        let roll = (yb - ya).atan2(b - a);
        let length = (b - a).hypot(yb - ya);
        let ramp = x.abs() > 10.;
        // Anchor the top face, not the centre. Both top corners land on
        // the sampled endpoints even when the local normal tilts in X.
        let mut strip = |z, top, thickness: f32, width, color| {
            out.push(Block::part(
                Pos::new(x, top, z),
                Pos::new(0., -thickness / 2., 0.),
                Pos::new(length, thickness, width),
                color,
                0.,
                0.,
                roll,
            ));
        };
        let joint = !ramp && length < 0.2;
        let surface = if joint { 0x252f39 } else { 0x737a83 };
        // The inclined skin projects inward at the crest. Keep that first
        // half-metre on the slab section so its heel clears the soffit.
        let thickness = if x.abs() > 10.5 { 0.5 } else { 0.25 };
        strip(120., y, thickness, 5., surface);
        for z in [117.5, 122.5] {
            strip(z, y + 1., 1., 0.16, if joint { BRASS } else { STEEL });
        }
        if !ramp {
            continue;
        }
        // Solid fill stops at the lower end of each metre, inside the
        // inclined skin. Never fill the underpass between the abutments.
        let count = (b - a).ceil() as usize;
        let step = (b - a) / count as f32;
        for i in 0..count {
            let left = a + i as f32 * step;
            let mid = left + step * 0.5;
            let base = height(mid, 120.);
            let top = deck(left).min(deck(left + step));
            if mid.abs() < 11. {
                // Split the first metre of fill into a dark
                // plinth, masonry shaft, shadow course and bearing seat.
                let mut bottom = base;
                for (edge, color) in [
                    (base + 0.55, 0x515961),
                    (top - 1.1, 0xb1a48e),
                    (top - 0.95, 0x393f48),
                    (top, 0xd3bea0),
                ] {
                    out.push(Block::new(
                        Pos::new(mid, (bottom + edge) * 0.5, 120.),
                        step,
                        edge - bottom,
                        5.,
                        color,
                    ));
                    bottom = edge;
                }
            } else if top > base {
                out.push(Block::new(
                    Pos::new(mid, (base + top) * 0.5, 120.),
                    step,
                    top - base,
                    5.,
                    0x948b7b,
                ));
            }
        }
    }
    // The slab and these four plate girders share the original 500 mm
    // envelope. Even the bottom flanges clear the full 20 m opening.
    let y = deck(0.);
    for dz in [-2.25, -0.75, 0.75, 2.25] {
        let z = 120. + dz;
        out.push(Block::new(
            Pos::new(0., y - 0.35, z),
            20.,
            0.2,
            0.12,
            0x283747,
        ));
        out.push(Block::new(
            Pos::new(0., y - 0.475, z),
            20.,
            0.05,
            0.44,
            STEEL,
        ));
    }
}

fn bridge_detail(out: &mut Vec<Block>) {
    let y = deck(0.);
    // Cross frames between the webs, with recessed lights between frames.
    for x in [-8., -4., 0., 4., 8.] {
        for dz in [-1.5, 0., 1.5] {
            out.push(Block::new(
                Pos::new(x, y - 0.34, 120. + dz),
                0.16,
                0.18,
                1.38,
                STEEL,
            ));
        }
    }
    for x in [-6., -2., 2., 6.] {
        out.push(Block::new(
            Pos::new(x, y - 0.31, 120.),
            0.34,
            0.12,
            0.94,
            0xffea95,
        ));
    }
    for side in [-1., 1.] {
        let z = 120. + side * 2.5;
        // Brass coping along the straight runs, seated on the rail top.
        for (a, b) in [(-28., -12.), (-10., 10.), (12., 28.)] {
            let rise = deck(b) - deck(a);
            out.push(Block::part(
                Pos::new((a + b) * 0.5, (deck(a) + deck(b)) * 0.5 + 1., z),
                Pos::new(0., 0.04, 0.),
                Pos::new((b - a).hypot(rise), 0.08, 0.16),
                BRASS,
                0.,
                0.,
                rise.atan2(b - a),
            ));
        }
        for x in [-26., -20., -14., -9., -4.5, 0., 4.5, 9., 14., 20., 26.] {
            let top = deck(x) + 1.;
            // Posts sit on the outboard face, never in the walking lane.
            out.push(Block::new(
                Pos::new(x, top - 0.56, z + side * 0.14),
                0.24,
                1.28,
                0.12,
                0x253343,
            ));
            if x.abs() == 9. || x.abs() == 26. {
                out.push(Block::new(
                    Pos::new(x, top + 0.21, z + side * 0.06),
                    0.2,
                    0.26,
                    0.22,
                    0xffde91,
                ));
                out.push(Block::new(
                    Pos::new(x, top + 0.38, z + side * 0.06),
                    0.32,
                    0.08,
                    0.28,
                    BRASS,
                ));
            }
        }
        // Retaining-wall ribs march down each approach, ending below the fascia.
        for x in [-24., -20., -16., -12., 12., 16., 20., 24.] {
            let base = height(x, z);
            let h = deck(x) - base - 0.4;
            out.push(Block::new(
                Pos::new(x, base + h * 0.5, z + side * 0.07),
                0.44,
                h,
                0.14,
                0xb9aa92,
            ));
        }
    }
}

#[test]
fn bridge_profiles_follow_contact_and_leave_the_underpass_open() {
    let mut blocks = Vec::new();
    bridge(&mut blocks);
    for (z, offset, width) in [(117.5, 1., 0.16), (120., 0., 5.), (122.5, 1., 0.16)] {
        let mut end = -30.;
        let mut course = None;
        for b in blocks.iter().filter(|b| b.pos.z == z) {
            assert_eq!(b.size.z, width);
            if b.roll == 0. && b.pos.x.abs() > 10. {
                // Backing and abutment courses stay within the embankment.
                assert!(b.pos.x.abs() - b.size.x / 2. >= 10.);
                let base = course.take().unwrap_or_else(|| height(b.pos.x, z));
                assert!((b.pos.y - b.size.y / 2. - base).abs() < 0.001);
                let top = b.pos.y + b.size.y / 2.;
                let limit = deck(b.pos.x.abs() + b.size.x / 2.);
                assert!(top <= limit + 0.001);
                if top < limit - 0.001 {
                    course = Some(top);
                }
                continue;
            }
            assert!(course.is_none());
            let corner = |side| {
                let v = Pos::new(side * b.size.x / 2., b.size.y / 2., 0.)
                    .rotated(b.yaw, b.pitch, b.roll);
                (b.pos.x + v.x, b.pos.y + v.y)
            };
            let (a, ya) = corner(-1.);
            let (b, yb) = corner(1.);
            assert!((a - end).abs() < 0.0001);
            assert!((ya - deck(a) - offset).abs() < 0.0001);
            assert!((yb - deck(b) - offset).abs() < 0.0001);
            assert!(((ya + yb) / 2. - deck((a + b) / 2.) - offset).abs() < 0.005);
            end = b;
        }
        assert!(course.is_none());
        assert!((end - 30.).abs() < 0.0001);
    }
}

#[test]
fn bridge_walk_over_and_back_under() {
    let mut p = Pos::new(-31., height(-31., 120.), 120.);
    for x in -30..=31 {
        p = walk(p, 1., 0., 0);
        assert!((p.x - x as f32).abs() < 0.001);
        assert!((p.y - deck(p.x)).abs() < 0.01);
    }
    // Turn around the end of the parapet and follow the outside back.
    for (dx, dz) in [(0., 4.), (-31., 0.), (0., -8.)] {
        let start = p;
        p = walk(p, dx, dz, 0);
        assert!(p.dist(Pos::new(start.x + dx, 0., start.z + dz)) < 0.001);
        assert!((p.y - height(p.x, p.z)).abs() < 0.001);
    }
}

#[test]
fn bridge_detail_preserves_both_clearances_and_culls_by_distance() {
    let at = |distance| {
        let mut blocks = Vec::new();
        bridge_view(Pos::new(distance, 0., 120.), &mut blocks);
        blocks
    };
    assert!(at(115.).is_empty());
    let span = at(114.9);
    assert!(!span.is_empty());
    assert_eq!(at(55.).len(), span.len());
    let near = at(54.9);
    assert!(near.len() > span.len());
    assert!(near.len() < 220);
    let soffit = deck(0.) - 0.5;
    for (i, b) in near.iter().enumerate() {
        assert!(b.size.x > 0. && b.size.y > 0. && b.size.z > 0.);
        let (s, c) = b.roll.sin_cos();
        let half_x = (c.abs() * b.size.x + s.abs() * b.size.y) / 2.;
        let half_y = (s.abs() * b.size.x + c.abs() * b.size.y) / 2.;
        if b.pos.x.abs() - half_x < 9.999 {
            assert!(b.pos.y - half_y >= soffit - 0.001);
        }
        if i >= span.len() && (b.pos.z - 120.).abs() - b.size.z / 2. < 2.419 {
            assert!(b.pos.y + half_y <= deck(0.) - 0.25 + 0.001);
        }
    }
    assert!(
        near.iter()
            .any(|b| b.color == 0xffea95 && b.pos.y < deck(0.))
    );
    assert!(
        near.iter()
            .any(|b| b.color == 0xffde91 && b.pos.y > deck(0.))
    );
}

// Work in one unrotated frame for rooms, lights, bays and roofs, then
// turn the complete assembly toward the surveyed street exactly once.
fn building(g: &Game, h: House, eye: Pos, d: f32, out: &mut Vec<Block>) {
    let start = out.len();
    let local = h.local(eye);
    // Measure the room LOD in design metres. A wide hall can contain the
    // player even when its centre is over 24 world metres away.
    let rooms = d < 24. || local.0.hypot(local.1) < 24.;
    if rooms {
        let paint = architecture::exterior(h, local, d, true, out);
        interior(g, eye, h, paint, out);
        interiors::details(h, h.floor(eye.y), out);
    } else {
        architecture::proxy(h, local, d, out);
    }
    if h.yaw != 0. || h.sx != 1. || h.sz != 1. {
        let (s, c) = h.yaw.sin_cos();
        for b in &mut out[start..] {
            let x = (b.pos.x - h.c.x) * h.sx;
            let z = (b.pos.z - h.c.z) * h.sz;
            // Local sideways members run across the plot depth. Decide this
            // before adding the road bearing; storey heights stay in metres.
            let sideways = b.yaw != 0. && b.yaw.cos().abs() < std::f32::consts::FRAC_1_SQRT_2;
            b.size.x *= if sideways { h.sz } else { h.sx };
            b.size.z *= if sideways { h.sx } else { h.sz };
            b.pos.x = h.c.x + x * c + z * s;
            b.pos.z = h.c.z + z * c - x * s;
            b.yaw += h.yaw;
        }
    }
}

fn interior(g: &Game, eye: Pos, h: House, paint: u32, out: &mut Vec<Block>) {
    // Coordinates relative to the centre of this building; Y is the bottom.
    let mut add = |x: f32, y: f32, z: f32, w: f32, dy: f32, d: f32, c: u32| {
        out.push(Block::new(
            Pos::new(h.c.x + x, y + dy / 2., h.c.z + z),
            w,
            dy,
            d,
            c,
        ))
    };
    let style = h.style();
    let domestic = matches!(
        h.purpose(h.floor(eye.y)),
        "Home apartment" | "Alley flats" | "Garden terrace" | "Gallery tenement"
    );
    let top = h.y(h.floors);
    let (lift, docked) = lifts::cabin(h, g.tick, &g.changes);
    // A lined cabin instead of a bare platform in the original station buildings.
    for side in [-1., 1.] {
        add(
            9. + 1.91 * side,
            lift + 0.12,
            -1.,
            0.08,
            2.65,
            3.88,
            style.wood,
        );
        add(9. + 1.83 * side, lift + 0.94, -1., 0.09, 0.06, 3.7, BRASS);
    }
    add(9., lift + 0.38, 0.89, 2.5, 2., 0.06, style.trim);
    add(9., lift + 0.46, 0.84, 2.34, 1.84, 0.05, 0x8ba5ac);
    add(9., lift + 2.83, -1., 2.4, 0.06, 1.2, 0xffedce);
    add(9., lift - 0.15, -1., 4., 0.15, 4., BRASS);
    add(9., lift + 2.9, -1., 4., 0.15, 4., BRASS);
    // Only the +Z end of the stair cutout opens onto the terrace.
    add(2., top - 0.15, 0., 20., 0.15, 18., 0x8a9494);
    for s in [-1., 1.] {
        add(-10., top - 0.15, s * 7., 4., 0.15, 4., 0x8a9494);
        add(12. * s, top, 0., 0.2, 1., 18., paint);
        add(0., top, 9. * s, 24., 1., 0.2, paint);
    }
    add(-8., top, 0., 0.16, 1., 10., BRASS);
    add(-10., top, -5., 4., 1., 0.16, BRASS);

    let f0 = h.floor(eye.y);
    for f in 0..h.floors {
        let y = h.y(f);
        let near = (f - f0).abs() <= 1;
        if !near {
            add(0., y, 0., 24., STOREY, 18., paint);
            continue;
        }
        let foyer = h.foyer(f);
        let floor = if let Some(room) = foyer {
            room.palette().0
        } else if f == 0 {
            style.floor
        } else if domestic && f == f0 {
            style.wood
        } else {
            0x8e6a54
        };
        if let Some(room) = foyer {
            let (_, frame, ceiling) = room.palette();
            add(-0.5, y + 3.39, 0., 15., 0.07, 17.9, ceiling);
            match room {
                interiors::Foyer::Inn => {
                    for z in [-7., -4., -1., 2., 5., 8.] {
                        add(-0.5, y + 3.05, z, 15., 0.34, 0.24, frame);
                        for x in [-3., 3.] {
                            add(x, y + 2.84, z, 0.46, 0.21, 0.46, 0xffc16c);
                        }
                    }
                    add(0., y + 0.025, 0., 2., 0.012, 17.1, 0x94342b);
                    for x in [-0.89, 0.89] {
                        add(x, y + 0.037, 0., 0.065, 0.01, 17.1, BRASS);
                    }
                }
                interiors::Foyer::Observatory => {
                    // Meridian and paired declination tracks under the globe display.
                    for x in [-1.1, 0., 1.1] {
                        add(x, y + 0.025, 0., 0.055, 0.012, 17.1, BRASS);
                    }
                    for i in -8..=8 {
                        add(
                            0.,
                            y + 0.04,
                            i as f32,
                            if i % 4 == 0 { 4. } else { 0.46 },
                            0.01,
                            0.05,
                            0x96dae9,
                        );
                    }
                    for x in [-4., 0., 4.] {
                        add(x, y + 3.21, 0., 0.21, 0.18, 17.9, 0x6cc2d7);
                    }
                }
                interiors::Foyer::Signal => {
                    for i in -3..=3 {
                        let z = i as f32 * 2.3;
                        add(-0.5, y + 3.12, z, 15., 0.27, 0.16, frame);
                        add(-0.5, y + 3.04, z, 3.2, 0.08, 0.19, 0xbdf6f1);
                    }
                    for x in [-1.35, 1.35] {
                        add(x, y + 0.025, 0., 0.16, 0.015, 17.95, 0x154e52);
                    }
                }
                interiors::Foyer::Rescue => {
                    for x in [-1.4, 1.4] {
                        add(x, y + 3.09, 0., 0.21, 0.3, 17.95, frame);
                        for i in -5..=5 {
                            add(x, y + 0.025, i as f32 * 1.6, 0.16, 0.014, 1.05, 0xffda58);
                        }
                    }
                    for z in [-7., -3., 1., 5.] {
                        add(0., y + 3.02, z, 3.4, 0.07, 0.32, 0xfff2cb);
                    }
                    for i in 0..4 {
                        let z = -1.85 - i as f32 * 1.83;
                        add(3.42, y + 0.16, z, 0.09, 1.93, 1.36, 0x843127);
                        add(3.36, y + 1.06, z, 0.05, 0.28, 1.26, 0xffbb41);
                        for j in 0..3 {
                            add(3.36, y + 1.6 + j as f32 * 0.12, z, 0.05, 0.055, 0.83, STEEL);
                        }
                    }
                }
            }
        } else if f == f0 && !h.on_roof(eye) {
            // First Rise's timber apartments sit above a tiled bakery. Keep
            // the stair and lift cutouts clear and all trim behind existing walls.
            let beams = if domestic { 6 } else { 3 };
            for i in 0..beams {
                let z = (i as f32 + 0.5) * 18. / beams as f32 - 9.;
                add(
                    -0.5,
                    y + 3.25,
                    z,
                    15.,
                    0.16,
                    0.19,
                    if domestic { style.wood } else { style.trim },
                );
            }
            for side in [-1., 1.] {
                for (x, width) in [(-4.8, 6.4), (4.3, 5.4)] {
                    add(x, y + 0.02, side * 8.81, width, 0.20, 0.18, style.trim);
                }
                add(-0.5, y + 2.72, side * 8.81, 15., 0.13, 0.18, style.wood);
                for i in 0..8 {
                    let offset = 1.68 + i as f32 * 0.71;
                    add(
                        side * offset,
                        y + 0.02,
                        0.,
                        0.035,
                        0.009,
                        17.7,
                        if domestic { 0x452c22 } else { style.ceiling },
                    );
                    if !domestic {
                        add(
                            -0.5,
                            y + 0.02,
                            side * offset,
                            15.,
                            0.009,
                            0.035,
                            style.ceiling,
                        );
                    }
                }
            }
        }
        // Slabs leave independent openings for the west stairs and east lift.
        for (x, z, w, d) in [
            (-0.5, 0., 15., 18.),
            (-10., -7., 4., 4.),
            (-10., 7., 4., 4.),
            (9., -6., 4., 6.),
            (9., 5., 4., 8.),
            (11.5, 0., 1., 18.),
        ] {
            add(x, y - 0.14, z, w, 0.16, d, floor)
        }
        for s in [-1., 1.] {
            add(s * 12., y, 0., 0.2, STOREY, 18., paint);
            let z = s * 9.;
            for a in [-1., 1.] {
                if let Some(room) = foyer {
                    // Continuous sills keep the original wall contact and door width.
                    let (_, frame, head) = room.palette();
                    add(a * 6.75, y, z, 10.5, 0.72, 0.2, frame);
                    add(a * 6.75, y + 2.82, z, 10.5, 0.78, 0.2, head);
                    for x in [1.59, 5.2, 8.6, 11.88] {
                        add(a * x, y + 0.72, z, 0.18, 2.1, 0.2, frame);
                    }
                } else {
                    add(a * 6.75, y, z, 10.5, STOREY, 0.2, paint);
                }
            }
            add(0., y + 2.7, z, 3., 0.9, 0.2, paint);
            if f > 0 || s > 0. {
                add(0., y, z, 3., 0.95, 0.2, paint);
            }
            // Sliding leaves withdraw behind the frame when anyone approaches.
            let open = |z: f32| {
                g.players.iter().any(|p| {
                    let (u, v) = h.local(p.pos);
                    (p.pos.y - y).abs() < 1. && u.abs() < 2.4 && (v - z).abs() < 2.5
                })
            };
            if let Some(room) = foyer {
                // The public hall has no intermediate sliding partition.
                // A glazed entrance rather than the opaque night shutter.
                if s < 0. && !open(z) {
                    for x in [-0.75, 0.75] {
                        add(x, y, z, 1.49, 0.28, 0.11, room.palette().1);
                    }
                    add(0., y, z, 0.085, 2.7, 0.11, room.palette().1);
                    add(0., y + 1.06, z, 3., 0.075, 0.12, BRASS);
                }
                let on = g.changes.get(&h.light(f, s as i32)) == Some(&1);
                add(
                    0.,
                    y + 2.92,
                    s * 5.,
                    1.2,
                    0.12,
                    0.54,
                    if on { 0xffea95 } else { room.palette().1 },
                );
                add(9. + 2. * s, y, -1., 0.14, STOREY, 4., STEEL);
                continue;
            }
            if f == 0 && s < 0. && !open(z) {
                add(0., y, z, 3., 2.7, 0.1, STEEL)
            }
            if !open(s * 2.) {
                add(0., y, s * 2., 2.6, 2.6, 0.11, 0x577378)
            }
            add(0., y + 2.6, s * 2., 2.6, 1., 0.17, STEEL);
            let on = g.changes.get(&h.light(f, s as i32)) == Some(&1);
            add(
                0.,
                y + 3.1,
                s * 5.,
                1.5,
                0.25,
                1.5,
                if on { 0xffea95 } else { 0x616269 },
            );
            add(
                0.,
                y + 0.025,
                s * 5.,
                3.,
                0.04,
                3.,
                if on { 0xda944e } else { 0x835362 },
            );
            add(9. + 2. * s, y, -1., 0.14, STOREY, 4., STEEL);
        }
        rooms(h, f, |Rect(x, z, w, d), dy, c| add(x, y, z, w, dy, d, c));
        add(9., y, 1., 4., STOREY, 0.15, STEEL);
        if !docked || (y - lift).abs() > 0.1 {
            add(9., y, -3., 4., STOREY, 0.15, 0x637587);
        }
        add(9., y + 2.95, -3.1, 4., 0.5, 0.18, BRASS);
        add(-8., y, 0., 0.16, STOREY, 10., STEEL);
        if h.service(f) {
            let Rect(x, z, w, d) = SERVICE_DOOR;
            add(x, y, z, w, 2.7, d, 0x49646a);
            add(x, y + 2.7, z, w, 0.9, d, 0x72848a);
            let unlocked = g.changes.get(&h.lock(f)) == Some(&1);
            add(
                x,
                y + 1.35,
                z,
                0.5,
                0.22,
                0.24,
                if unlocked { 0x6ed3a6 } else { 0xff7158 },
            );
        }
        for step in 0..20 {
            let n = step as f32;
            add(
                -10.,
                y + STOREY * (n + 1.) / 20. - 0.22,
                -4.75 + n * 0.5,
                4.,
                0.22,
                0.5,
                if domestic && f == f0 {
                    style.wood
                } else if step % 2 == 0 {
                    style.floor
                } else {
                    style.trim
                },
            );
            if f == f0 && domestic {
                add(
                    -10.,
                    y + STOREY * (n + 1.) / 20.,
                    -4.75 + n * 0.5,
                    1.65,
                    0.012,
                    0.5,
                    0x8c4139,
                );
            }
        }
        if f == 0 {
            add(-10., y, 5., 4., 1., 0.15, BRASS)
        }
    }
}

#[test]
fn cliff_halls_keep_views_and_cross_aisles() {
    let mut g = crate::fresh(1);
    let mut plans = std::collections::HashSet::new();
    for &(x, z, ..) in terrain::SCARPS {
        let h = nearby(Pos::new(x, 0., z)).unwrap();
        let eye = h.at(0., h.y(0), -5.);
        g.players[0].pos = eye;
        let mut blocks = Vec::new();
        building(&g, h, eye, 5., &mut blocks);
        let mut mask = Vec::new();
        for i in -10..=10 {
            for j in -16..=16 {
                let (u, v) = (i as f32 / 2., j as f32 / 2.);
                let clear = support(h, h.at(u, h.y(0), v), 0).is_some();
                if i == 0 || j == 0 {
                    assert!(clear, "blocked aisle {h:?} {u} {v}");
                }
                mask.push(clear);
            }
        }
        assert!(plans.insert(mask));
        // A standing visitor can see across the hall and out through
        // either half of the entrance even before its leaves retract.
        for b in blocks {
            let (u, v) = h.local(b.pos);
            if v.abs() <= 9.1 && (b.pos.y - eye.y - 1.55).abs() < b.size.y / 2. {
                assert!(
                    u.abs() - b.size.x / 2. > 0.85 || u.abs() + b.size.x / 2. < 0.1,
                    "{h:?} {b:?}"
                );
            }
        }
    }
    assert_eq!(plans.len(), 4);
}

#[cfg(test)]
mod differential;
