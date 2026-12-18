//! Fill gaps left by the pre-seat Jade writer (943974a) and the pre-slot
//! rail transfer writer (031adbd). Both can also turn up in v6 after resaving.
use super::*;
use std::collections::{HashMap, HashSet};

// Frozen layout of a scheduled coach in buses::ride, not a relief shift.
const SEATS: i32 = 12;
// Checkpoint v6: seven routes (in persistence order) and three launches.
const COACHES: i32 = 2 + 4 + 4 + 2 + 1 + 1 + 3;
const FERRY_SEATS: i32 = 3 * 6;

struct LegacyRiders {
    missing: Vec<(usize, i32, String)>,
    transfers: Vec<(i32, String)>,
    taken: HashSet<(i32, i32)>,
    loads: HashMap<i32, i32>,
}

pub(super) fn validate(game: &Game) -> io::Result<()> {
    assignments(game).map(drop)
}

fn assignments(game: &Game) -> io::Result<LegacyRiders> {
    let mut taken = HashSet::new();
    let mut loads = HashMap::<i32, i32>::new();
    let mut missing = Vec::new();
    let mut ferry = HashSet::new();
    for (i, p) in game.players.iter().enumerate() {
        let boat = game.changes.get(&format!("service/ferry/{i}"));
        let bus = game.changes.get(&format!("places:{i}:jade"));
        if (bus.is_some() && boat.is_some())
            || ((bus.is_some() || boat.is_some()) && (p.car.is_some() || p.train.is_some()))
        {
            return Err(invalid("conflicting passenger attachments"));
        }
        if let Some(&ticket) = boat
            && (!(0..FERRY_SEATS).contains(&ticket) || !ferry.insert(ticket))
        {
            return Err(invalid("invalid or duplicate ferry seat"));
        }
        if let Some(&id) = bus {
            if !(0..COACHES).contains(&id) {
                return Err(invalid("invalid scheduled bus"));
            }
            let key = format!("places:{i}:bus:seat");
            if let Some(&seat) = game.changes.get(&key) {
                if !(0..SEATS).contains(&seat) || !taken.insert((id, seat)) {
                    return Err(invalid("invalid or duplicate bus seat"));
                }
                *loads.entry(id).or_default() += 1;
            } else {
                missing.push((i, id, key));
            }
        }
    }
    // Reserve all existing assignments first. Never move a current passenger
    // (who may already have walked away from their seat into the aisle).
    let mut unseated = Vec::new();
    for (key, &id) in changes_with_prefix(game, "service/bus/rail/") {
        if id >= 0
            && let Some(start) = key
                .strip_prefix("service/bus/rail/")
                .and_then(|s| s.parse::<u64>().ok())
        {
            if id >= 2 {
                return Err(invalid("invalid Jade transfer vehicle"));
            }
            let slot = format!("service/bus/slot/{start}");
            if let Some(&seat) = game.changes.get(&slot) {
                if !(0..SEATS).contains(&seat) || !taken.insert((id, seat)) {
                    return Err(invalid("invalid or duplicate transfer seat"));
                }
            } else {
                unseated.push((id, slot));
            }
        }
    }
    let mut transfers = Vec::with_capacity(unseated.len());
    for (id, slot) in unseated {
        let seat = (0..SEATS)
            .rev()
            .find(|&n| taken.insert((id, n)))
            .ok_or_else(|| invalid("overfull rail transfer"))?;
        transfers.push((seat, slot));
    }
    Ok(LegacyRiders {
        missing,
        transfers,
        taken,
        loads,
    })
}

pub(super) fn restore(game: &mut Game) -> io::Result<()> {
    let LegacyRiders {
        missing,
        transfers,
        mut taken,
        mut loads,
    } = assignments(game)?;
    // A job recovery can drop the last ticket after the host's occupancy pass.
    // Discard cached counts before ride() can decrement them on a terminal stop;
    // rebuild only from surviving player tickets, not rail transfers.
    for id in 0..COACHES {
        game.changes.remove(&format!("service/bus/{id}/load"));
    }
    for (seat, slot) in transfers {
        game.changes.insert(slot, seat);
    }
    for (i, id, key) in missing {
        // The original two Jade vehicles had no capacity limit. Keep the
        // first twelve; return overflow to a safe anchor without paying it.
        if let Some(seat) = (0..SEATS).find(|&n| taken.insert((id, n))) {
            game.changes.insert(key, seat);
            game.changes.insert(
                format!("places:{i}:bus:x"),
                if seat % 2 == 0 { -52 } else { 52 },
            );
            game.changes
                .insert(format!("places:{i}:bus:z"), 310 - seat / 2 * 130);
            if !crate::buses::ride(game, i, Default::default()) {
                return Err(invalid("invalid legacy bus ticket"));
            }
            if game.changes.contains_key(&format!("places:{i}:jade")) {
                *loads.entry(id).or_default() += 1;
            }
        } else {
            game.changes.remove(&format!("places:{i}:jade"));
            let p = &mut game.players[i];
            p.pos = world::relocate(p.home.unwrap_or_else(world::spawn), game.tick);
        }
    }
    for (id, load) in loads {
        game.changes.insert(format!("service/bus/{id}/load"), load);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Input;

    const JADE: &[u8] = include_bytes!("fixtures/943974a.gtt");
    const MULTI: &[u8] = include_bytes!("fixtures/031adbd.gtt");

    #[test]
    fn legacy_jade_overflow_returns_home_without_a_reward() -> io::Result<()> {
        let mut g = decode(JADE)?;
        for i in 2..13 {
            g.players.push(g.players[1].clone());
            g.changes.insert(format!("places:{i}:jade"), 0);
        }
        let g = decode(&encode(&g)?)?;
        assert_eq!(g.changes["service/bus/0/load"], 12);
        assert!(!g.changes.contains_key("places:12:jade"));
        let p = &g.players[12];
        assert_eq!(p.pos, world::spawn());
        assert_eq!((p.cash, p.score), (970, 2));
        Ok(())
    }

    #[test]
    fn recovered_last_passenger_leaves_no_phantom_load() -> io::Result<()> {
        let mut g = decode(MULTI)?;
        g.changes.remove("places:0:jade");
        assert_eq!(g.changes["service/bus/0/load"], 1);
        let resumed = decode(&encode(&g)?)?;
        assert!(!resumed.changes.contains_key("service/bus/0/load"));
        assert_eq!(resumed.changes["service/bus/slot/0"], 11);
        assert_eq!(resumed.changes["service/bus/slot/30"], 10);
        assert_eq!(resumed.tick, g.tick);
        Ok(())
    }

    #[test]
    fn refuse_ambiguous_passenger_claims() -> io::Result<()> {
        for (key, value) in [
            ("service/ferry/1", 18),
            ("places:0:jade", -1),
            ("places:1:jade", 0),
            ("service/bus/slot/30", 0),
        ] {
            let mut g = decode(MULTI)?;
            g.changes.insert(key.into(), value);
            assert!(encode(&g).is_err(), "{key}");
        }
        let mut g = decode(MULTI)?;
        g.players.push(g.players[1].clone());
        g.changes.insert("service/ferry/2".into(), 0);
        assert!(encode(&g).is_err());
        Ok(())
    }

    #[test]
    fn old_passengers_keep_distinct_seats_until_the_doors_open() -> io::Result<()> {
        let mut jade = decode(JADE)?;
        assert_eq!(jade.changes["service/bus/0/load"], 2);
        assert_ne!(
            jade.changes["places:0:bus:seat"],
            jade.changes["places:1:bus:seat"]
        );
        crate::advance(&mut jade, &[]);
        assert_ne!(jade.players[0].pos, jade.players[1].pos);
        let mut g = decode(MULTI)?;
        let slots = [
            "places:0:bus:seat",
            "service/bus/slot/0",
            "service/bus/slot/30",
        ]
        .map(|k| g.changes[k]);
        assert_eq!(slots, [0, 11, 10]);
        let e = Input {
            action: 'e',
            ..Default::default()
        };
        crate::advance(&mut g, &[e, e]);
        assert_eq!(g.changes["service/ferry/1"], 0);
        assert_eq!(g.changes["places:0:jade"], 0);
        while g.tick < crate::ferry::LEG {
            let mut inputs = [Input::default(); 2];
            if g.changes.contains_key("places:0:jade") {
                inputs[0] = e;
            }
            if g.tick + 1 == crate::ferry::LEG {
                inputs[1] = e;
            }
            crate::advance(&mut g, &inputs);
        }
        assert_eq!(g.players[1].pos, crate::ferry::crane_quay());
        assert_eq!(g.players[0].pos, crate::buses::lantern());
        for key in [
            "service/ferry/1",
            "places:0:jade",
            "places:0:bus:seat",
            "service/bus/0/load",
        ] {
            assert!(!g.changes.contains_key(key), "{key}");
        }
        for p in &g.players {
            assert_eq!((p.cash, p.score), (970, 2));
        }
        Ok(())
    }
}
