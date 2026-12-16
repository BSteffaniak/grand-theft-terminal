//! Public access stays on the dry side of the industrial perimeter. The
//! shelf is still continuous underneath the flood stairs and launch slips.
use super::super::hillside::{FOOT, RIDGE};
use super::{AXIS, Block, Fixture, LEVEL, PIERS, Pos, REACHES, smooth};

// Both ferry fingers lead inland to the same stair, without crossing the
// tunnel road. The lower crosswalk reuses the existing six-metre coping.
const WEST: f32 = PIERS[0].0;
const EAST: f32 = PIERS[1].0;
const TURN: f32 = FOOT - 2.;
const WALK: [(f32, f32, f32, f32); 4] = [
    (WEST - 2., EAST + 2., BANK, BANK + 6.),
    (WEST - 2., WEST + 2., BANK + 6., TURN - 2.),
    (EAST - 2., EAST + 2., BANK + 6., TURN - 2.),
    (RIDGE.x - 2., EAST + 2., TURN - 2., FOOT),
];

pub(in crate::world) fn public_walk(x: f32, z: f32) -> bool {
    x >= RIDGE.x - 2.
        && WALK
            .iter()
            .any(|&(a, b, c, d)| (a..=b).contains(&x) && (c..=d).contains(&z))
}

const GUIDE: u32 = 0xffe3a0;
fn promenade(eye: Pos, out: &mut Vec<Block>) {
    if eye.dist(Pos::new(4750., 0., 318.)) > 180. {
        return;
    }
    for &(a, b, c, d) in &WALK[1..] {
        out.push(Block::new(
            Pos::new((a + b) * 0.5, 0., (c + d) * 0.5),
            b - a,
            0.04,
            d - c,
            0xb6ab91,
        ));
    }
    // Flush luminous pavers: follow the long axis at each fork. Stop short
    // of the warning paint at the ferry tips. No posts in the rescue path.
    let mut mark = |x, z, w, d| out.push(Block::new(Pos::new(x, 0.034, z), w, 0.02, d, GUIDE));
    for x in [WEST, EAST] {
        for i in 0..=11 {
            mark(x, 265. + i as f32 * 8., 0.36, 1.2);
        }
    }
    for i in 0..9 {
        mark(RIDGE.x + 2. + i as f32 * 8., TURN, 1.2, 0.36);
    }
    for i in 0..5 {
        mark(WEST + 4. + i as f32 * 8., BANK + 2., 1.2, 0.36);
    }
    mark(super::COUNTER.x, BANK + 3., 0.36, 1.2);
}

impl Fixture {
    pub(super) const fn fence(x: f32, z: f32, w: f32, d: f32) -> Self {
        Self {
            x,
            z,
            w,
            d,
            h: 2.4,
            color: 0x48585e,
        }
    }
}

// Opposed rescue slips in the canal and by the estuary landing. Ease back
// into the original section outside the 4 m throat, not across a ferry berth.
const SLIPS: [f32; 2] = [4664., 4960.];
pub(super) fn shelf(x: f32) -> f32 {
    let dx = (x - SLIPS[0]).abs().min((x - SLIPS[1]).abs());
    1. / 12. + (0.15 - 1. / 12.) * smooth((dx - 2.) / 6.)
}

const STEPS: f32 = 4756.;
const BANK: f32 = AXIS + REACHES[2].2;
// The first tread projects level from the coping. Each subsequent metre
// drops 15 cm; the last tread remains below the water plane.
pub(super) fn tread(x: f32, z: f32) -> Option<f32> {
    let run = BANK - z;
    ((x - STEPS).abs() <= 3. && (0.0..=4.).contains(&run)).then(|| -0.15 * run.floor().min(3.))
}

// Drowned sill at the mill cut: only the side bays discharge. Keep
// the surveyed central 8 m dredged through the submerged control.
const OUTFALLS: [f32; 2] = [4720., 4784.];
const SPILL: u32 = 0xc5efdf;
const STREAM: u32 = 0x8fcec5;

fn controls(sea: f32, out: &mut Vec<Block>) {
    let x = REACHES[1].0;
    let head = super::stage(x - 1., sea) - sea;
    for side in [-1., 1.] {
        let z = AXIS + side * 6.;
        out.push(Block::new(
            Pos::new(x, LEVEL - 0.6, z),
            0.5,
            1.2,
            4.,
            0x566970,
        ));
        if head > 0.001 {
            out.push(Block::new(
                Pos::new(x + 0.5, sea + head * 0.5, z),
                0.5,
                head,
                4.,
                SPILL,
            ));
        }
    }
    // Non-return flaps on the two yard drains. Tailwater above the
    // invert seals them; exposed mouths drain down to the falling pool.
    let edge = AXIS - REACHES[2].2;
    for x in OUTFALLS {
        out.push(Block::new(
            Pos::new(x, -0.48, edge + 3.),
            1.4,
            0.32,
            0.3,
            0x324655,
        ));
        if sea < LEVEL - 0.001 {
            out.push(Block::new(
                Pos::new(x, (LEVEL + sea) * 0.5, edge + 3.5),
                1.,
                LEVEL - sea,
                0.75,
                STREAM,
            ));
        }
    }
}

pub(super) fn emit(eye: Pos, sea: f32, out: &mut Vec<Block>) {
    if eye.x < 4200. || (eye.z - AXIS).abs() > 320. {
        return;
    }
    promenade(eye, out);
    let (head, _, width) = REACHES[0];
    out.push(Block::new(
        Pos::new(head + 4., super::stage(head, sea) + 0.01, AXIS),
        0.28,
        0.04,
        2. * (width - 4.),
        super::WARNING,
    ));
    for &[(.., w), (x, _, next)] in REACHES.array_windows::<2>() {
        // Return paving around both re-entrant corners. Extend the warning
        // line round the same corner, four metres out on the wet shelf.
        for sign in [-1., 1.] {
            let z = AXIS + sign * ((w + next) * 0.5 + 6.);
            out.push(Block::new(
                Pos::new(x - 3., 0., z),
                6.,
                0.04,
                next - w,
                0xb6ab91,
            ));
            out.push(Block::new(
                Pos::new(x + 4., sea + 0.01, z - sign * 10.),
                0.28,
                0.04,
                next - w,
                super::WARNING,
            ));
        }
    }
    controls(sea, out);
    for x in SLIPS {
        let width = super::width(x).unwrap();
        for sign in [-1., 1.] {
            let z = AXIS + sign * width;
            // High-contrast flush guides leave the entire width accessible.
            for side in [-1., 1.] {
                out.push(Block::new(
                    Pos::new(x + side * 2., 0.03, z + sign * 3.),
                    0.22,
                    0.02,
                    6.,
                    0xffcb54,
                ));
            }
        }
    }
    for n in 0..4 {
        let z = BANK - n as f32 - 0.5;
        let h = tread(STEPS, z).unwrap();
        out.push(Block::new(
            Pos::new(STEPS, h - 0.1, z),
            6.,
            0.2,
            1.,
            0xa8a296,
        ));
        out.push(Block::new(
            Pos::new(STEPS, h, z - 0.43),
            6.,
            0.02,
            0.12,
            0xffcf67,
        ));
    }
}

#[test]
fn midnight_lookout_loop_via_both_piers_and_kitchen() {
    use crate::world::{blocks, prompt, walk};
    let mut g = crate::fresh(1);
    g.tick = (1440 - 350) * 450;
    let route = [
        (4708., 376.),
        (4708., 354.),
        (4736., 354.),
        (4736., 263.),
        (4736., 271.),
        (4737., 271.),
        (4736., 271.),
        (4736., 282.),
        (4768., 282.),
        (4768., 283.),
        (4768., 282.),
        (4780., 282.),
        (4780., 263.),
        (4780., 354.),
        (4708., 354.),
        (4708., 376.),
    ];
    g.players[0].pos = Pos::new(4708., RIDGE.rise, 376.);
    let mut scene = Vec::new();
    blocks(&g, 0, &mut scene);
    let lights: Vec<_> = scene
        .iter()
        .filter(|b| matches!(b.color, GUIDE | 0xffde91))
        .collect();
    for &(x, z) in route.iter().skip(1).chain(route.iter().rev().skip(1)) {
        let start = g.players[0].pos;
        let steps = (start.dist(Pos::new(x, 0., z)) * 8.) as usize;
        let dx = (x - start.x) / steps as f32;
        let dz = (z - start.z) / steps as f32;
        for _ in 0..steps {
            g.tick += 1;
            assert!(crate::env::light(g.tick) < 0.1);
            let p = g.players[0].pos;
            let q = walk(p, dx, dz, g.tick);
            assert_eq!((q.x, q.z), (p.x + dx, p.z + dz), "blocked at {p:?}");
            assert!(
                lights
                    .iter()
                    .any(|b| b.pos.dist(q) < 6. && (b.pos.y - q.y).abs() < 3.),
                "dark gap {q:?}"
            );
            if q.z < FOOT {
                assert_eq!(q.y, 0.);
                if q.z >= BANK {
                    assert!(public_walk(q.x, q.z), "off path {q:?}");
                } else {
                    assert!(super::pier(q.x, q.z));
                }
            }
            g.players[0].pos = q;
        }
        if z == 376. {
            assert_eq!(g.players[0].pos.y, RIDGE.rise);
        } else if z == 263. {
            assert!(crate::ferry::prompt(&g, 0).is_some());
        } else if x == 4737. {
            assert!(prompt(&g, 0).unwrap().contains("Cast"));
        } else if z == 283. {
            assert!(prompt(&g, 0).unwrap().contains("fish supper"));
        }
    }
    assert!(!public_walk(4756., 320.));
}

#[test]
fn mill_weir_outfalls_and_walkable_steps_cycle_with_tailwater() {
    use crate::world::walk;
    for (tick, drains, wet) in [
        (0, false, 1),
        (81_000, false, 2),
        (162_000, false, 1),
        (243_000, true, 1),
        (324_000, false, 1),
    ] {
        let sea = super::tide(tick);
        let mut out = Vec::new();
        super::emit(Pos::new(STEPS, 1., BANK), tick, &mut out);
        let head = super::stage(4623., sea);
        assert!(head >= sea && head >= LEVEL);
        for color in [SPILL, STREAM] {
            let flow: Vec<_> = out.iter().filter(|b| b.color == color).collect();
            assert_eq!(flow.len(), if drains { 2 } else { 0 });
            for b in flow {
                assert!((b.pos.y - b.size.y * 0.5 - sea).abs() < 0.001);
                assert!((b.pos.y + b.size.y * 0.5 - LEVEL).abs() < 0.001);
                assert!(crate::world::height(b.pos.x, b.pos.z) < sea);
            }
        }
        let mut p = Pos::new(STEPS, 0., BANK + 0.5);
        let mut submerged = 0;
        for n in 0..4 {
            p = walk(p, 0., -1., tick);
            let h = -0.15 * n as f32;
            assert!((p.z - (BANK - n as f32 - 0.5)).abs() < 0.01 && p.y == h);
            assert!(out.iter().any(|b| {
                b.color == 0xa8a296
                    && b.pos.dist(p) < 0.01
                    && (b.pos.y + b.size.y * 0.5 - h).abs() < 0.001
            }));
            if h < sea {
                submerged += 1;
            }
        }
        assert_eq!(submerged, wet);
        p = walk(p, 0., -3., tick);
        assert!(p.z >= BANK - 4. && p.z < BANK - 3.8);
        p = walk(p, 0., 6., tick);
        assert!(p.z > BANK + 1. && p.y == 0.);
    }
}

#[test]
fn both_banks_recover_deep_spawns_and_exit_slips() {
    use crate::world::walk;
    for sign in [-1., 1.] {
        for x in [4500., 4544., 4664., 4756., 4880., 4960., 5000.] {
            let spawn = Pos::new(x, 0., AXIS + sign * 6.);
            assert!(super::deep(x, spawn.z));
            let p = walk(spawn, 0., 0., 0);
            assert!(!super::deep(p.x, p.z) && super::stranded(p).is_none());
            let dry = walk(p, 0., sign * 3., 0);
            assert!(dry.y == 0. && (dry.z - p.z) * sign > 2.9, "{p:?} → {dry:?}");
        }
        for x in SLIPS {
            let z = AXIS + sign * super::width(x).unwrap();
            let p = walk(Pos::new(x, 0., z + sign * 2.), 0., -sign * 8., 0);
            assert!((3.8..=4.).contains(&((z - p.z) * sign)));
            assert!((p.y + 1. / 3.).abs() < 0.02 && super::vehicle_blocked(x, p.z));
            let dry = walk(p, 0., sign * 6., 0);
            assert!(dry.y == 0. && (dry.z - z) * sign > 1.9);
        }
    }
}

// Recessed gangway seams, paired rub strips and a tide staff on each
// seaward pile. The fixed datum band disappears at flood; the dark wet
// timber grows on ebb. Nothing stands between the gate and the promenade.
const DATUM: u32 = 0xf3e2b5;
const WET: u32 = 0x365557;
pub(super) fn pier_detail(
    x: f32,
    bank: f32,
    width: f32,
    depth: f32,
    sea: f32,
    out: &mut Vec<Block>,
) {
    let tip = bank - depth;
    let mut part = |x, y, z, w, h, d, c| out.push(Block::new(Pos::new(x, y, z), w, h, d, c));
    for n in 1..depth as usize {
        part(x, 0., tip + n as f32, width - 0.42, 0.012, 0.045, 0x614836);
    }
    for side in [-1., 1.] {
        let edge = x + side * (width * 0.5 - 0.25);
        part(edge, -0.18, bank - depth * 0.5, 0.52, 0.15, depth, 0x443836);
        let high = -0.25;
        if sea < high - 0.001 {
            part(
                edge,
                (sea + high) * 0.5,
                tip + 1.,
                0.41,
                high - sea,
                0.41,
                WET,
            );
        }
        part(edge, LEVEL, tip + 1., 0.44, 0.035, 0.44, DATUM);
    }
}

// The stays meet at the masthead. Keep the spreader stowed up against
// the jib, never hanging down into the launch route or public towpath.
const STAY: u32 = 0x38485b;
pub(super) fn crane(mast: &Fixture, detail: bool, out: &mut Vec<Block>) {
    let (x, y, z) = (mast.x, mast.h, mast.z);
    out.push(Block::new(
        Pos::new(x, y, z + 11.),
        1.6,
        1.4,
        34.,
        mast.color,
    ));
    out.push(Block::new(
        Pos::new(x, y - 2., z - 6.),
        3.2,
        4.,
        6.,
        0x344656,
    ));
    out.push(Block::new(Pos::new(x, y + 4., z), 1.2, 8., 1.2, mast.color));
    for run in [-6.0_f32, 16., 28.] {
        let pitch = (-8.0_f32).atan2(run);
        out.push(Block::part(
            Pos::new(x, y + 4., z + run * 0.5),
            Pos::new(0., 0., 0.),
            Pos::new(0.22, 0.22, run.hypot(8.)),
            STAY,
            0.,
            pitch,
            0.,
        ));
    }
    if detail {
        let mut part = |y, z, w, h, d, c| out.push(Block::new(Pos::new(x, y, z), w, h, d, c));
        part(y + 8., z, 1.3, 0.5, 1.3, 0xf5e5d7);
        part(y - 1., z + 22., 2.4, 0.7, 2., STAY);
        for dz in [21.3, 22.7] {
            part(y - 2.3, z + dz, 0.12, 2., 0.12, STAY);
        }
        part(y - 3.3, z + 22., 5., 0.45, 2., mast.color);
        // Wheeled plinth bridges the two running rails inside customs.
        part(0.55, z, 4., 0.85, 4.4, STAY);
    }
}

// Trace each drain from the building face to the matching flap. Only the
// trench repair, access plate and grate are exposed on the public side.
const PATCH: u32 = 0x767b79;
fn drainage(out: &mut Vec<Block>) {
    let edge = AXIS - REACHES[2].2;
    for (x, building, offset) in [
        (OUTFALLS[0], super::WAREHOUSE, 4.),
        (OUTFALLS[1], super::PUMP, 0.),
    ] {
        let face = building.z + building.d * 0.5;
        // The shed downpipe runs between shutters, with a buried elbow.
        out.push(Block::new(
            Pos::new(x + offset, building.h * 0.5, face),
            0.22,
            building.h,
            0.2,
            0x394b53,
        ));
        if offset > 0. {
            out.push(Block::new(
                Pos::new(x + offset * 0.5, 0.009, face + 0.35),
                offset,
                0.036,
                0.7,
                PATCH,
            ));
        }
        let mut part = |y, z, w, h, d, c| out.push(Block::new(Pos::new(x, y, z), w, h, d, c));
        part(0.009, (face + edge) * 0.5, 0.7, 0.036, edge - face, PATCH);
        part(0.025, edge - 3., 1.1, 0.018, 1.1, 0x47505a);
        part(0.025, edge - 0.65, 1.4, 0.018, 0.78, 0x303e46);
        for n in -2..=2 {
            out.push(Block::new(
                Pos::new(x + n as f32 * 0.25, 0.035, edge - 0.65),
                0.08,
                0.01,
                0.78,
                PATCH,
            ));
        }
    }
}

#[test]
fn tide_staff_tracks_both_extremes_without_a_lip_at_the_gate() {
    for (tick, ebb) in [(81_000, false), (243_000, true)] {
        let sea = super::tide(tick);
        for (x, bank, w, d) in PIERS {
            let mut parts = Vec::new();
            pier_detail(x, bank, w, d, sea, &mut parts);
            assert_eq!(parts.iter().filter(|b| b.color == DATUM).count(), 2);
            assert_eq!(
                parts.iter().filter(|b| b.color == WET).count(),
                if ebb { 2 } else { 0 }
            );
            for b in parts {
                let top = b.pos.y + b.size.y * 0.5;
                assert!(top < 0.01);
                if b.color == DATUM {
                    assert_eq!(b.pos.y > sea, ebb);
                }
                if b.color == WET {
                    assert!((b.pos.y - b.size.y * 0.5 - sea).abs() < 0.001);
                    assert!((top + 0.25).abs() < 0.001);
                }
            }
            assert_eq!(super::landing(x, bank - d + 1.), Some(0.));
        }
    }
}

#[test]
fn working_bank_drains_end_at_the_shelf_and_leave_a_clear_walk() {
    let mut parts = Vec::new();
    drainage(&mut parts);
    let edge = AXIS - REACHES[2].2;
    for x in OUTFALLS {
        assert!(
            parts
                .iter()
                .any(|b| b.color == PATCH && b.pos.x == x && b.pos.z + b.size.z * 0.5 == edge)
        );
        for b in &parts {
            if b.pos.z + b.size.z * 0.5 > edge - 5. {
                assert!(b.pos.y + b.size.y * 0.5 <= 0.041);
                assert!(b.pos.z + b.size.z * 0.5 <= edge);
            }
        }
        for i in -12..=12 {
            assert!(super::fixture(x + i as f32 * 0.25, edge - 3., crate::world::R).is_none());
        }
    }
}

pub(super) fn yard(out: &mut Vec<Block>) {
    drainage(out);
    let shed = super::WAREHOUSE;
    // Sawtooth roof with clerestory lights above the loading floor.
    let pitch = 2.0_f32.atan2(8.);
    for bay in -1..=1 {
        let z = shed.z + bay as f32 * 8.;
        out.push(Block::part(
            Pos::new(shed.x, shed.h + 1., z),
            Pos::new(0., 0., 0.),
            Pos::new(shed.w, 0.24, 8.0_f32.hypot(2.)),
            0x53616b,
            0.,
            pitch,
            0.,
        ));
        out.push(Block::new(
            Pos::new(shed.x, shed.h + 1., z + 4.),
            shed.w,
            2.,
            0.16,
            0x79a6a7,
        ));
    }
    // Crane running rails and warehouse roller shutters face the transfer
    // apron. The weigh deck at the closed gate stays clear of the slips.
    for z in [188., 192.] {
        out.push(Block::new(
            Pos::new(4745., 0.07, z),
            40.,
            0.14,
            0.18,
            0x343e46,
        ));
    }
    for x in [4718., 4730., 4742.] {
        out.push(Block::new(Pos::new(x, 2.5, 176.), 6., 5., 0.1, 0x414953));
        out.push(Block::new(Pos::new(x, 5., 176.1), 6., 0.25, 0.2, 0xffc451));
    }
    out.push(Block::new(
        Pos::new(4756., 0., 145.),
        5.,
        0.08,
        16.,
        0x697681,
    ));
    for side in [-1., 1.] {
        out.push(Block::new(
            Pos::new(4756. + side * 2.4, 0.05, 145.),
            0.2,
            0.04,
            16.,
            0xffc451,
        ));
    }
}
