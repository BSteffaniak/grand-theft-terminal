use super::*;
use crate::model::Shape;
#[path = "architecture.rs"]
mod architecture;
#[cfg(feature = "client")]
mod distant;

const STEEL: u32 = 0x405064;
const BRASS: u32 = 0xe7ad50;
#[cfg(feature = "client")]
pub(crate) fn skyline(eye: Pos, out: &mut Vec<Block>) {
    let near = if inside(eye) { 110. } else { 160. };
    for &h in sites() {
        let d = h.distance_to_edge(eye);
        if (110.0..=4000.).contains(&d) {
            monuments::emit(h, eye, out);
        }
    }
    distant::emit(eye, out);
    let radius = distant::DETAIL;
    for i in cell(eye.x - radius)..=cell(eye.x + radius) {
        for j in cell(eye.z - radius)..=cell(eye.z + radius) {
            houses(i, j, |h| {
                let d = eye.dist(h.c);
                if h.modern() {
                    if h.landmark().is_none()
                        && d < distant::detail_radius(h)
                        && h.distance_to_edge(eye) >= 110.
                    {
                        frontages::emit(h, eye, out);
                    }
                    return;
                }
                if d > near && d < distant::detail_radius(h) {
                    architecture::silhouette(h, out);
                }
            });
        }
    }
}
pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let eye = g.players[seat].pos;
    let radius = if inside(eye) { 110. } else { 160. };
    let range = 205.;
    for i in cell(eye.x - range)..=cell(eye.x + range) {
        for j in cell(eye.z - range)..=cell(eye.z + range) {
            houses(i, j, |h| {
                let d = eye.dist(h.c);
                if h.modern() {
                    let near = h.distance_to_edge(eye);
                    if near < 110. {
                        modern::emit(g, h, eye, out);
                        if h.landmark().is_some() {
                            monuments::emit(h, eye, out);
                        } else {
                            frontages::emit(h, eye, out);
                        }
                        if near < 24. {
                            finishes::emit(h, eye, out);
                            residents::emit(g, h, eye, out);
                        }
                    }
                    return;
                }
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
            street(i, j, |Rect(x, z, w, d), dy, color| {
                let y = height(x, z);
                let range = eye.dist(Pos::new(x, y, z));
                let kind = dy as i32;
                if kind == 3 && range < 120. {
                    foliage(Pos::new(x, y, z), i, j, range, out);
                    return;
                }
                if range > 75. {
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
                    0 if w > 1. => out.push(Block::new(
                        Pos::new(x, y + dy - 0.04, z),
                        w + 0.04,
                        0.08,
                        d + 0.04,
                        0xe9cfac,
                    )),
                    0 => out.push(Block::new(
                        Pos::new(x + 0.3, y + 0.9, z),
                        0.12,
                        0.6,
                        3.,
                        color,
                    )),
                    _ => (),
                }
            });
        }
    }
    if eye.dist(Pos::new(0., 0., 120.)) < 115. {
        bridge(out);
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
    // The constant grade and the level span need only one chord each.
    let knots = [
        -30., -29.5, -29., -28.5, -28., -12., -11.5, -11., -10.5, -10., 10., 10.5, 11., 11.5, 12.,
        28., 28.5, 29., 29.5, 30.,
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
        strip(120., y, 0.5, 5., if ramp { 0x737a83 } else { STEEL });
        for z in [117.5, 122.5] {
            strip(z, y + 1., 1., 0.16, BRASS);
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
            if top > base {
                out.push(Block::new(
                    Pos::new(mid, (base + top) * 0.5, 120.),
                    step,
                    top - base,
                    5.,
                    0x737a83,
                ));
            }
        }
    }
}

#[test]
fn bridge_profiles_follow_contact_and_leave_the_underpass_open() {
    let mut blocks = Vec::new();
    bridge(&mut blocks);
    for (z, offset, width) in [(117.5, 1., 0.16), (120., 0., 5.), (122.5, 1., 0.16)] {
        let mut end = -30.;
        for b in blocks.iter().filter(|b| b.pos.z == z) {
            assert_eq!(b.size.z, width);
            if b.roll == 0. && b.pos.x != 0. {
                // Embankment backing must stay below the surface and outside the opening.
                assert!(b.pos.x.abs() - b.size.x / 2. >= 10.);
                assert!((b.pos.y - b.size.y / 2. - height(b.pos.x, z)).abs() < 0.001);
                continue;
            }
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
        assert!((end - 30.).abs() < 0.0001);
    }
}

// Work in one unrotated frame for rooms, lights, bays and roofs, then
// turn the complete assembly toward the surveyed street exactly once.
fn building(g: &Game, h: House, eye: Pos, d: f32, out: &mut Vec<Block>) {
    let start = out.len();
    let local = h.local(eye);
    // Measure the room LOD in design metres. A wide hall can contain the
    // player even when its centre is over 24 world metres away.
    let rooms = d < 24. || local.0.hypot(local.1) < 24.;
    let paint = architecture::exterior(h, local, d, rooms, out);
    if rooms {
        interior(g, eye, h, paint, out);
        interiors::details(h, h.floor(eye.y), out);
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
    let (lift, docked) = h.cabin(g.tick);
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
        let floor = if f == 0 {
            style.floor
        } else if domestic && f == f0 {
            style.wood
        } else {
            0x8e6a54
        };
        if f == f0 && !h.on_roof(eye) {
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
                add(a * 6.75, y, z, 10.5, STOREY, 0.2, paint);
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
