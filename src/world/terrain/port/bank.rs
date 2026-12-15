//! Public access stays on the dry side of the industrial perimeter. The
//! shelf is still continuous underneath the flood stairs and launch slips.
use super::{AXIS, Block, Fixture, LEVEL, Pos, REACHES, smooth};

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

pub(super) fn yard(out: &mut Vec<Block>) {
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
