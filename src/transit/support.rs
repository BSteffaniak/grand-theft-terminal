//! Static rail collision queries. All heights are absolute world Y. A caller
//! can combine these with terrain/bridge samples without snapping between
//! stacked streets, tunnel floors and viaducts.
use super::*;

const HALF_WIDTH: f32 = 4.1;
const SOFFIT: f32 = -0.5;

fn sections(p: Pos) -> impl Iterator<Item = (Line, f32, f32)> {
    LINES.into_iter().filter_map(move |line| {
        let (x, side) = line.corridor(p)?;
        (side.abs() <= 5.5).then_some((line, x, side.abs()))
    })
}

/// Rail-head contact, including the lower deck under a covered street. No
/// Y gate; use for swept landings, not unconditional surface replacement.
pub fn rail_deck(p: Pos) -> Option<f32> {
    sections(p)
        .filter(|&(_, _, side)| side <= HALF_WIDTH)
        .map(|(line, x, _)| line.head(x))
        .chain(branch::deck(p))
        .min_by(|a, b| (a - p.y).abs().total_cmp(&(b - p.y).abs()))
}

/// Wheel or walking contact for continuous movement. Do not pull a road
/// user through the portal lid or onto the viaduct overhead.
pub fn rail_support(p: Pos) -> Option<f32> {
    rail_deck(p).filter(|y| (p.y - y).abs() <= 0.32)
}

/// Point material test, excluding the running surface itself. The open
/// tunnel bore is empty even though bare terrain is higher than the train.
pub fn rail_solid(p: Pos) -> bool {
    sections(p).any(|(line, x, side)| {
        let y = line.head(x);
        if side <= HALF_WIDTH && (y - 0.68..y - HEAD).contains(&p.y) {
            return true;
        }
        let covered = line == Line::Ridge && track::covered(x);
        if covered && side <= 5. && (SOFFIT..-0.1).contains(&p.y) {
            return true;
        }
        let k = (x / 8.).floor() as i32;
        let center = k as f32 * 8. + 4.;
        let head = line.head(center);
        let ground = line.ground(center, 0.);
        if side >= 4.5 && head < ground {
            let top = if covered { -0.1 } else { ground + 0.55 };
            return (head - 0.85..top).contains(&p.y);
        }
        side <= 2.
            && (center - x).abs() <= 0.9
            && track::pier(line, k, center, head, ground)
            && (ground..head - 0.5).contains(&p.y)
    })
}

/// Vertical metres of headroom to the nearest rail structure; None means
/// open sky as far as rail is concerned, zero means already inside a solid.
pub fn rail_clearance(p: Pos) -> Option<f32> {
    if rail_solid(p) {
        return Some(0.);
    }
    sections(p)
        .filter_map(|(line, x, side)| {
            let under = line.head(x) - 0.68;
            if side <= HALF_WIDTH && p.y < under {
                Some(under - p.y)
            } else if line == Line::Ridge && track::covered(x) && side <= 5. && p.y < SOFFIT {
                Some(SOFFIT - p.y)
            } else {
                None
            }
        })
        .min_by(f32::total_cmp)
}

#[cfg(test)]
mod tests {
    use crate::transit::{Line, Pos, rail_clearance, rail_deck, rail_solid, rail_support};
    #[test]
    fn street_tunnel_and_viaduct_are_separate() {
        let line = Line::Ridge;
        let bore = line.world(720., line.head(720.), 0.);
        assert_eq!(rail_support(bore), Some(bore.y));
        assert!(!rail_solid(bore));
        assert!(rail_clearance(bore).unwrap() > 5.);
        assert!(rail_solid(Pos { y: -0.3, ..bore }));
        assert!(rail_solid(line.world(720., -2., 5.)));
        let street = Pos { y: 0., ..bore };
        assert_eq!(rail_support(street), None);
        assert!(!rail_solid(street));
        assert_eq!(rail_clearance(street), None);
        let upper = line.world(240., line.head(240.), 0.);
        assert_eq!(rail_support(upper), Some(upper.y));
        assert!(rail_clearance(Pos { y: 0., ..upper }).unwrap() > 5.);
        assert_eq!(rail_deck(Pos::new(240., 0., 0.)), None);
    }
}
