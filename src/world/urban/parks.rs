//! Gravel circuits set back from Lantern Drive and Garden Crescent. These
//! are ground finishes, not horizontal decks on the sloping lawns.
use super::*;

#[derive(Clone, Copy)]
pub(super) enum Garden {
    Common,
    Winter,
    Saddle,
}

pub(super) const GREENS: &[(f32, f32, Garden)] = &[
    (-120., 254., Garden::Common),
    (360., -548., Garden::Winter),
    (520., 570., Garden::Saddle),
];

pub(super) fn paving(x: f32, z: f32) -> Option<Finish> {
    for &(cx, cz, garden) in GREENS {
        let (u, v) = ((x - cx).abs(), z - cz);
        if u > 9.5 || v.abs() > 48. {
            continue;
        }
        let r2 = u * u + v * v;
        if r2 <= 4. {
            return Some(Finish::Square);
        }
        let approach = match garden {
            Garden::Saddle => v >= -8.,
            _ => v <= 8.,
        };
        if (u <= 1.6 && approach)
            || v.abs() <= 1.6 && u <= 8.
            || (6.5 * 6.5..=9.5 * 9.5).contains(&r2)
        {
            return Some(Finish::Gravel);
        }
    }
    None
}

#[test]
fn circuit_and_cross_aisles_stay_open_at_wheel_width() {
    for &(x, z, _) in GREENS {
        let at = |u: f32, v: f32| Pos::new(x + u, height(x + u, z + v), z + v);
        assert_eq!(ground(x, z).material, Finish::Square);
        for lane in [-0.6, 0., 0.6] {
            for (a, b) in [(at(-8., lane), at(8., lane)), (at(lane, -8.), at(lane, 8.))] {
                assert!(walk(a, b.x - a.x, b.z - a.z, 0).dist(b) < 0.01);
            }
            for i in 0..360 {
                let (s, c) = (i as f32).to_radians().sin_cos();
                let p = at((8. + lane) * s, (8. + lane) * c);
                assert_eq!(ground(p.x, p.z).material, Finish::Gravel);
                assert!(contact(p, 0).is_some(), "{p:?}");
            }
        }
    }
}
