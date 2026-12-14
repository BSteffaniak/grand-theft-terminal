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

pub(super) fn emit(eye: Pos, out: &mut Vec<Block>) {
    if eye.x < 4200. || (eye.z - AXIS).abs() > 320. {
        return;
    }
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
                Pos::new(x + 4., LEVEL + 0.01, z - sign * 10.),
                0.28,
                0.04,
                next - w,
                0xe8bd60,
            ));
        }
    }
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
