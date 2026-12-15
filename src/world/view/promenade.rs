//! Close finishes for the First Rise fixtures in city/life/view.rs. Keep the
//! interactive bodies, occupancy, bay colours and payment state in that pass.
#[cfg(test)]
mod tests;
use super::*;

const IRON: u32 = 0x344851;
const LIGHT: u32 = 0xffde91;
const SLOT: u32 = 0x172635;

pub(super) fn armrests(anchor: Pos, range: f32, out: &mut Vec<Block>) {
    if range >= 24. {
        return;
    }
    // The seat faces -X. Leave the centre open for sitting and standing up.
    for dz in [-1., 1.] {
        let z = anchor.z + dz;
        out.push(Block::new(
            Pos::new(anchor.x - 0.44, anchor.y + 0.69, z),
            0.58,
            0.07,
            0.08,
            IRON,
        ));
        out.push(Block::new(
            Pos::new(anchor.x - 0.63, anchor.y + 0.57, z),
            0.07,
            0.21,
            0.08,
            IRON,
        ));
    }
}

pub(super) fn bin(top: Pos, out: &mut Vec<Block>) {
    out.push(Block::new(top, 1., 0.07, 1., IRON).shaped(Shape::Drum));
    let opening = Pos::new(top.x, top.y + 0.04, top.z);
    out.push(Block::new(opening, 0.62, 0.02, 0.62, SLOT).shaped(Shape::Drum));
}

pub(super) fn emit(eye: Pos, tick: u64, out: &mut Vec<Block>) {
    // Reject other districts before sampling pavement or the clock.
    if (eye.x - 8.).abs() > 52. || (eye.z - 47.).abs() > 60. {
        return;
    }
    let near =
        |x: f32, z: f32, radius: f32| (eye.x - x).powi(2) + (eye.z - z).powi(2) < radius * radius;
    let mut add = |x, y, z, w, h, d, color| {
        out.push(Block::new(Pos::new(x, y, z), w, h, d, color));
    };
    let dark = crate::env::light(tick) < 0.5;
    // The light sits directly on the live peg. No client-side animation clock.
    let open = urban::furniture::fair(tick);
    // Keep the housings in place after close; only the active lens changes.
    if near(9.5, 56., 32.) {
        let y = height(9.5, 56.) + 1.2;
        let target = urban::furniture::lit_peg(tick);
        for offset in [-0.75, 0., 0.75] {
            let live = open && offset == target;
            add(
                9.5,
                y,
                56. + offset,
                0.23,
                0.12,
                0.23,
                if live { 0x43ff95 } else { IRON },
            );
        }
    }
    if near(9.5, 37., 32.) {
        add(
            9.42,
            height(9.5, 37.) + 1.78,
            37.,
            0.09,
            0.16,
            1.25,
            if open { 0x43ff95 } else { IRON },
        );
    }
    for z in [26., 44., 62.] {
        // The city's coloured housings aren't point lights. Place one lens
        // below each hood, within render.rs's 5 m vertical light cutoff.
        if dark && near(-6.3, z, 36.) {
            add(-6.3, height(-6.65, z) + 4.89, z, 0.62, 0.08, 0.26, LIGHT);
        }
        if !near(-5.8, z, 18.) {
            continue;
        }
        let y = height(-5.8, z);
        for offset in [-0.2, 0., 0.2] {
            add(-5.8, y + 0.045, z + offset, 0.29, 0.012, 0.09, SLOT);
        }
        // Narrow asphalt repair from the gutter to the existing access cover.
        add(-3.34, y + 0.01, z, 4.56, 0.02, 0.48, 0x55585a);
    }
    // Slotted cabinet door, drip cap and hydrant bonnet. The tap stays
    // behind the edge of the red bay; no new uprights in the walking line.
    if near(-6.7, 54., 22.) {
        let y = height(-6.7, 54.);
        add(-6.7, y + 1.22, 54., 0.49, 0.06, 0.88, IRON);
        for h in [0.26, 0.34, 0.42] {
            add(-6.48, y + h, 54., 0.035, 0.04, 0.56, SLOT);
        }
    }
    if near(6.65, 56., 22.) {
        let y = height(6.65, 56.);
        add(6.65, y + 0.78, 56., 0.34, 0.09, 0.34, BRASS);
        add(6.65, y + 0.85, 56., 0.12, 0.08, 0.12, IRON);
        for x in [6.42, 6.88] {
            add(x, y + 0.52, 56., 0.07, 0.2, 0.2, BRASS);
        }
    }
    if near(-6.7, 33., 18.) {
        let y = height(-6.7, 33.);
        // Leave the paid/unpaid housing visible around the coin slot.
        add(-6.55, y + 1.48, 33., 0.025, 0.04, 0.14, SLOT);
        add(-6.7, y + 0.1, 33., 0.23, 0.2, 0.23, IRON);
    }
    if near(9.4, 29., 22.) {
        let y = height(9.4, 29.);
        add(9.38, y + 1.15, 29., 0.6, 0.08, 0.78, 0xbd4938);
        add(9.155, y + 0.54, 29., 0.04, 0.08, 0.51, SLOT);
        for h in [0.82, 0.91] {
            add(9.137, y + h, 29., 0.016, 0.033, 0.39, IRON);
        }
    }
    // Locking heads and a shared foot rail read even when all bikes are out.
    for (x, z) in [(9.4, 34.), (9.4, 61.), (34., 70.6)] {
        if near(x, z, 20.) {
            let y = height(x, z);
            add(x, y + 0.045, z, 0.17, 0.09, 1.65, IRON);
            for dz in [-0.73, 0., 0.73] {
                add(x, y + 0.72, z + dz, 0.18, 0.1, 0.16, BRASS);
            }
        }
    }
}

#[test]
fn plaza_fair_light_tracks_the_throw_window() {
    let noon = (720 - 350) * 450;
    for (tick, target) in [
        (noon - 1, None),
        (noon, Some(56.)),
        (noon + 45, Some(56.75)),
        ((1080 - 350) * 450, None),
    ] {
        let mut detail = Vec::new();
        emit(Pos::new(8.5, height(8.5, 56.), 56.), tick, &mut detail);
        let mut lights = detail
            .iter()
            .filter(|b| b.color == 0x43ff95 && b.pos.x == 9.5);
        assert_eq!(lights.next().map(|b| b.pos.z), target);
        assert!(lights.next().is_none());
    }
}

#[cfg(test)]
fn curb_scene(tick: u64) -> (Game, Vec<Block>) {
    let mut g = Game {
        tick,
        ..Default::default()
    };
    g.players.push(crate::model::Player {
        pos: Pos::new(7.7, height(7.7, 24.), 24.),
        ..Default::default()
    });
    let mut scene = Vec::new();
    crate::city::blocks(&g, 0, &mut scene);
    (g, scene)
}

#[test]
fn curb_meridian_single_booking_at_handoffs() {
    // Compare both ends of every occupied space, including multiplicity:
    // a second booking with the same paint must not collapse into a set.
    let red = 0xbd4938;
    let gold = 0xf6b938;
    let white = 0xe0dbcd;
    let bars = |scene: &[Block]| {
        scene
            .iter()
            .filter(|b| b.size == Pos::new(1.72, 0.03, 0.12))
            .map(|b| (b.pos.x, b.pos.z, b.color))
            .collect::<Vec<_>>()
    };
    for (minute, paint) in [
        (349, red),
        (350, gold),
        (419, gold),
        (420, white),
        (1439, white),
        (0, red),
    ] {
        let tick = (minute + 1440 - 350) % 1440 * 450;
        let (g, scene) = curb_scene(tick);
        // The rank extension must actually be available only after loading.
        let hail = crate::city::street_prompt(&g, 0).is_some_and(|s| s.contains("hail"));
        assert_eq!(hail, paint == white, "minute {minute}");
        let mut actual = bars(&scene);
        let unique = |marks: &[(f32, f32, u32)]| {
            marks
                .iter()
                .enumerate()
                .all(|(i, &(x, z, _))| !marks[..i].iter().any(|&(a, b, _)| a == x && b == z))
        };
        assert!(unique(&actual));
        assert_eq!(actual.len(), 18);
        for (x, z, color) in [
            (-4.7, 15., gold),
            (-4.7, 23., 0x478bd6),
            (-4.7, 33., white),
            (-4.7, 46., white),
            (-4.7, 53., gold),
            (-4.7, 60., red),
            (4.7, 24., paint),
            (4.7, 40., gold),
            (4.7, 56., red),
        ] {
            for end in [z - 3., z + 3.] {
                assert!(actual.contains(&(x, end, color)), "{minute} {x} {end}");
            }
        }
        let hydrant = scene
            .iter()
            .find(|b| b.color == 0xc94229 && b.pos.z == 56.)
            .unwrap();
        assert!(hydrant.pos.x - hydrant.size.x / 2. > 4.7 + 0.86);
        actual.extend([(4.7, 53., white), (4.7, 59., white)]);
        assert!(!unique(&actual));
    }
}

#[test]
fn curb_meridian_supported_spans_and_service_patches() {
    let (_, scene) = curb_scene(0);
    let touches = |a: &Block, b: &Block| {
        let delta = Pos::new(a.pos.x - b.pos.x, a.pos.y - b.pos.y, a.pos.z - b.pos.z);
        delta.x.abs() <= (a.size.x + b.size.x) / 2. + 0.001
            && delta.y.abs() <= (a.size.y + b.size.y) / 2. + 0.001
            && delta.z.abs() <= (a.size.z + b.size.z) / 2. + 0.001
    };
    let poles: Vec<_> = scene
        .iter()
        .filter(|b| b.pos.x == -6.65 && b.size == Pos::new(0.11, 5., 0.11))
        .collect();
    assert_eq!(poles.len(), 3);
    for z in [26., 44., 62.] {
        let pole = poles.iter().find(|p| p.pos.z == z).unwrap();
        assert!((pole.pos.y - 2.5 - height(-6.65, z)).abs() < 0.001);
        if z < 62. {
            let mut cable = *scene
                .iter()
                .find(|b| b.pos.z == z + 9. && b.size == Pos::new(0.04, 0.04, 18.))
                .unwrap();
            let supported = |span: &Block| poles.iter().filter(|p| touches(span, p)).count() == 2;
            assert!(supported(&cable));
            cable.pos.y += 1.;
            assert!(!supported(&cable));
        }
        let mut detail = Vec::new();
        emit(pole.pos, 0, &mut detail);
        let patch = detail
            .iter()
            .find(|b| b.color == 0x55585a && b.pos.z == z)
            .unwrap();
        for x in [-5.8, -1.] {
            assert!(
                scene
                    .iter()
                    .any(|b| b.pos.x == x && b.pos.z == z && touches(patch, b))
            );
        }
    }
}
