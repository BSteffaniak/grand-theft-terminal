//! Product journeys use the same 30 Hz authority entry point as the host.
mod buildings;
mod drive;
mod roam;
mod soak;

use super::*;

const FLOUR: &str = "city/first-rise/flour-receipt";
const COURIER: &str = "city/first-rise/receipt";
const DROP: u64 = 2 * transit::LEG + 39 * 22;

// Observe the opening script on its uninterrupted replay, including frames
// inside wait_for, walk_to and ride_lift, not just the named waypoints.
pub(super) fn replay_commute(trip: Trip) {
    let mut g = fresh(2);
    assert_eq!(env::clock(g.tick), "05:50");
    let home = g.players[1].pos;
    let mut boarding = None;
    let mut walked = false;
    let mut rain = false;
    let mut delivery = false;
    for (n, input) in trip.script.into_iter().enumerate() {
        let before = &g.players[0];
        let (from, train) = (before.pos, before.train);
        advance(&mut g, &[input]);
        assert_eq!(g.tick, n as u64 + 1);
        assert_eq!(g.players[1].pos, home);
        let rider = &g.players[0];
        let to = rider.pos;
        let distance = from.dist(to).hypot(to.y - from.y);
        match (train, rider.train) {
            (None, Some(id)) => {
                assert_eq!(input.action, 'e');
                assert_eq!(transit::station(from.x), "Salt Exchange");
                assert_eq!(to, transit::train_pos(g.tick, id));
                assert!(boarding.replace(id).is_none());
            }
            (Some(id), Some(next)) => {
                assert_eq!(next, id);
                assert!(distance < 1., "train snap at {}: {from:?} → {to:?}", g.tick);
                let centre = transit::train_pos(g.tick, id);
                walked |= to.dist(centre) > 2.5;
                assert!(to.dist(centre) < 3.1);
            }
            (Some(id), None) => {
                assert_eq!(input.action, 'e');
                assert_eq!(boarding, Some(id));
                assert_eq!(transit::station(to.x), "High Lantern");
                assert!(walked);
            }
            (None, None) => {
                // E can step through the lift doors, but not skip a floor.
                let limit = if input.action == 'e' { 3.1 } else { 0.5 };
                assert!(
                    distance < limit,
                    "walk snap at {}: {from:?} → {to:?}",
                    g.tick
                );
                rain |= boarding.is_none() && env::rain_at(g.tick, to.x, to.z) && !env::covered(to);
            }
        }
        if g.tick == transit::LEG {
            // The bakery clerk and courier share the inbound Switchback run.
            let incoming = (0..transit::TRAIN_COUNT)
                .find(|&id| {
                    transit::ridge_event(g.tick, id)
                        .is_some_and(|(_, x, z, _)| x == -480. && z == 0.)
                })
                .unwrap();
            assert_eq!(crate::city::passengers(g.tick, incoming), 2);
        }
        if g.tick == DROP - 1 {
            assert_eq!(g.changes[FLOUR], 1);
            assert_eq!(g.changes[crate::places::STOCK], 4);
            assert!(!g.changes.contains_key(COURIER));
        }
        if g.tick == DROP {
            assert_eq!(g.changes[COURIER], 0);
            assert_eq!(g.changes[crate::places::STOCK], 12);
            delivery = true;
        }
        if g.tick.is_multiple_of(30) {
            for seat in 0..2 {
                assert!(!scene::blocks(&g, seat).is_empty());
            }
        }
    }
    assert!(rain && delivery && walked);
    assert_eq!(crate::hash(&g), crate::hash(&trip.game));
}
