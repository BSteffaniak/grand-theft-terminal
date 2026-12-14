use super::*;
use crate::model::Shape;
#[path = "architecture.rs"]
mod architecture;

const STEEL: u32 = 0x405064;
const BRASS: u32 = 0xe7ad50;
const WALL: [u32; 10] = [
    0x876957, 0x58767c, 0xad745a, 0xc08162, 0x7999ae, 0x79927a, 0xc7b095, 0x998477, 0x59768d,
    0x8b8899,
];

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let eye = g.players[seat].pos;
    let radius = if inside(eye) { 110. } else { 160. };
    for i in cell(eye.x - radius)..=cell(eye.x + radius) {
        for j in cell(eye.z - radius)..=cell(eye.z + radius) {
            houses(i, j, |h| {
                let d = eye.dist(h.c);
                if d > radius {
                    return;
                }
                let district = zone(h.c.x, h.c.z);
                let paint = match (h.seed >> 8) % 4 {
                    0 => [
                        0xb26a47, 0x4e9095, 0xebbb76, 0xd99564, 0x577794, 0x708053, 0xd9926b,
                        0xbb8a79, 0x476684, 0xb06455,
                    ][district],
                    1 => [
                        0x605963, 0x45707e, 0x967a72, 0x9c5153, 0x826798, 0x406e67, 0x69a4ae,
                        0x7c7483, 0x33828f, 0x715a74,
                    ][district],
                    _ => WALL[district] + (h.seed % 4) * 0x090909,
                };
                architecture::emit(h, d, paint, out);
                if d <= 95. && eye.z < h.c.z {
                    entry(h, d, out);
                }
                if d < 46. && (eye.x - h.c.x).abs() > 12. {
                    side_windows(h, eye, out);
                }
                if d < 24. {
                    interior(g, eye, h, paint, out);
                    return;
                }
                let total = h.floors as f32 * STOREY;
                let Pos { x, y, z } = h.c;
                out.push(
                    Block::new(Pos::new(x, y + total / 2., z), 24., total, 18., paint)
                        .shaped(Shape::Bevel),
                );
                if d > 95. {
                    return;
                }
                out.push(
                    Block::new(Pos::new(x, y + total, z), 24.5, 0.5, 18.5, STEEL)
                        .shaped(Shape::Bevel),
                );

                if eye.z < z {
                    out.push(Block::new(
                        Pos::new(x, y + 1.35, z - 9.),
                        3.,
                        2.7,
                        0.18,
                        STEEL,
                    ));
                }
                for f in 0..h.floors {
                    let y = h.y(f) + 1.8;
                    let glass = if h.seed.wrapping_add(f as u32).is_multiple_of(5) {
                        0xffd785
                    } else {
                        0x344b61
                    };
                    if d >= 46. && (eye.x - x).abs() > 12. {
                        out.push(
                            Block::new(
                                Pos::new(x + 12. * (eye.x - x).signum(), y, z),
                                0.1,
                                1.55,
                                11.5,
                                glass,
                            )
                            .shaped(Shape::Bevel),
                        );
                    }
                    if (eye.z - z).abs() > 9. && (f != 0 || eye.z > z) {
                        out.push(
                            Block::new(
                                Pos::new(x, y, z + 9. * (eye.z - z).signum()),
                                16.,
                                1.55,
                                0.1,
                                glass,
                            )
                            .shaped(Shape::Bevel),
                        );
                    }
                }
            });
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

// Break up the long flank into arched light wells. One tall pane per
// opening keeps the close-up cost independent of the number of storeys.
fn side_windows(h: House, eye: Pos, out: &mut Vec<Block>) {
    let side = (eye.x - h.c.x).signum();
    let x = h.c.x + side * 12.11;
    let height = h.floors as f32 * STOREY;
    let bays = 3 + (h.seed % 3);
    let step = 11.8 / bays as f32;
    let arch = step * 0.35;
    for i in 0..bays {
        let z = h.c.z + (i as f32 + 0.5) * step - 5.9;
        let sill = h.c.y + 1.;
        let spring = h.c.y + height - arch - 0.6;
        let glass = if i == 1 { 0x677e8d } else { 0x344b61 };
        out.push(Block::new(
            Pos::new(x, (sill + spring) / 2., z),
            0.12,
            spring - sill,
            step * 0.72,
            glass,
        ));
        out.push(
            Block::part(
                Pos::new(x, spring + arch / 2., z),
                Pos::default(),
                Pos::new(step * 0.72, arch, 0.12),
                glass,
                std::f32::consts::FRAC_PI_2,
                0.,
                0.,
            )
            .shaped(Shape::Vault),
        );
    }
    for f in 1..h.floors {
        out.push(Block::new(
            Pos::new(x, h.y(f), h.c.z),
            0.32,
            0.35,
            12.2,
            STEEL,
        ));
    }
}

// The pilasters sit flush against the solid returns beside the sliding door.
fn entry(h: House, d: f32, out: &mut Vec<Block>) {
    let Pos { x, y, z } = h.c;
    let canopy = match h.seed % 3 {
        0 => Shape::Vault,
        1 => Shape::Hip,
        _ => Shape::Dome,
    };
    out.push(Block::new(Pos::new(x, y + 3.12, z - 9.65), 5.8, 0.82, 1.85, BRASS).shaped(canopy));
    if d > 42. {
        return;
    }
    for s in [-1., 1.] {
        let jamb = x + s * 1.94;
        out.push(
            Block::new(Pos::new(jamb, y + 1.35, z - 9.1), 0.47, 2.7, 0.32, 0xdec9a9)
                .shaped(Shape::Column),
        );
        out.push(
            Block::new(Pos::new(jamb, y + 2.61, z - 9.13), 0.71, 0.21, 0.5, STEEL)
                .shaped(Shape::Bevel),
        );
        // Recessed street-level arcade on either side of the entrance.
        for u in [4.6, 8.3] {
            let cx = x + s * u;
            out.push(Block::new(
                Pos::new(cx, y + 1.19, z - 9.1),
                2.75,
                1.45,
                0.14,
                0x304554,
            ));
            out.push(
                Block::new(Pos::new(cx, y + 2.28, z - 9.1), 2.75, 0.75, 0.14, 0x486579)
                    .shaped(Shape::Vault),
            );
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
    let top = h.y(h.floors);
    let (lift, docked) = h.cabin(g.tick);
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
            for s in [-1., 1.] {
                add(0., y + 1., s * 9., 20., 1.5, 0.12, STEEL)
            }
            continue;
        }
        let floor = if f == 0 { 0xbba694 } else { 0x8e6a54 };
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
                    (p.pos.y - y).abs() < 1.
                        && (p.pos.x - h.c.x).abs() < 2.4
                        && (p.pos.z - h.c.z - z).abs() < 2.5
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
                if step % 2 == 0 { 0xa6a9ab } else { 0x95989a },
            )
        }
        if f == 0 {
            add(-10., y, 5., 4., 1., 0.15, BRASS)
        }
    }
}
