use super::*;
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
                if d < 24. {
                    interior(g, eye, h, paint, out);
                    return;
                }
                let total = h.floors as f32 * STOREY;
                let Pos { x, y, z } = h.c;
                out.push(Block::new(
                    Pos::new(x, y + total / 2., z),
                    24.,
                    total,
                    18.,
                    paint,
                ));
                if d > 95. {
                    return;
                }
                out.push(Block::new(
                    Pos::new(x, y + total, z),
                    24.5,
                    0.5,
                    18.5,
                    STEEL,
                ));

                if eye.z < z {
                    out.push(Block::new(
                        Pos::new(x, y + 1.35, z - 9.),
                        3.,
                        2.7,
                        0.18,
                        STEEL,
                    ));
                    out.push(Block::new(
                        Pos::new(x, y + 2.8, z - 9.6),
                        6.,
                        0.3,
                        1.5,
                        BRASS,
                    ));
                }
                for f in 0..h.floors {
                    let y = h.y(f) + 1.8;
                    let glass = if h.seed.wrapping_add(f as u32).is_multiple_of(5) {
                        0xffd785
                    } else {
                        0x344b61
                    };
                    if (eye.x - x).abs() > 12. {
                        out.push(Block::new(
                            Pos::new(x + 12. * (eye.x - x).signum(), y, z),
                            0.1,
                            1.55,
                            14.,
                            glass,
                        ));
                    }
                    if (eye.z - z).abs() > 9. && (f != 0 || eye.z > z) {
                        out.push(Block::new(
                            Pos::new(x, y, z + 9. * (eye.z - z).signum()),
                            20.,
                            1.55,
                            0.1,
                            glass,
                        ));
                    }
                }
            });
            street(i, j, |Rect(x, z, w, d), dy, color| {
                let y = height(x, z);
                if eye.dist(Pos::new(x, y, z)) > 75. {
                    return;
                }
                out.push(Block::new(Pos::new(x, y + dy / 2., z), w, dy, d, color));
                match dy as i32 {
                    4 => out.push(Block::new(
                        Pos::new(x - 0.7, y + 4., z),
                        1.8,
                        0.25,
                        0.6,
                        0xffde91,
                    )),
                    3 => out.push(Block::new(Pos::new(x, y + 3.6, z), 3.8, 2.8, 3.8, 0x437158)),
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
    add(0., h.c.y + 2.8, -9.6, 6., 0.3, 1.5, BRASS);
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
