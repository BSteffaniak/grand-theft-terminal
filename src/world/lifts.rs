//! A call log anchored to the shuttle clock. Only accepted calls write state.
use super::*;
use std::collections::VecDeque;

const LIMIT: usize = 16;

struct Route {
    start: u64,
    phase: u64,
    stops: VecDeque<i32>,
}

fn key(h: House) -> String {
    format!("service/lift/{:08x}", h.seed)
}

impl Route {
    fn load(h: House, changes: &Changes) -> Option<Self> {
        let k = key(h);
        let n = *changes.get(&k)? as usize;
        if !(1..=LIMIT).contains(&n) {
            return None;
        }
        let get = |field: &str| changes.get(&format!("{k}/{field}")).copied();
        let start = (get("hi")? as u64) << 32 | get("lo")? as u32 as u64;
        let phase = get("phase")? as u32 as u64;
        let mut stops = VecDeque::with_capacity(n);
        for i in 0..n {
            stops.push_back(get(&i.to_string()).filter(|f| (0..h.floors).contains(f))?);
        }
        Some(Self {
            start,
            phase,
            stops,
        })
    }

    fn save(self, h: House, changes: &mut Changes) {
        let k = key(h);
        let n = self.stops.len();
        let old = changes.insert(k.clone(), n as i32).unwrap_or(0);
        changes.insert(format!("{k}/hi"), (self.start >> 32) as i32);
        changes.insert(format!("{k}/lo"), self.start as i32);
        changes.insert(format!("{k}/phase"), self.phase as i32);
        for (i, f) in self.stops.into_iter().enumerate() {
            changes.insert(format!("{k}/{i}"), f);
        }
        for i in n..(old as usize).min(LIMIT) {
            changes.remove(&format!("{k}/{i}"));
        }
    }

    // Compact only at arrivals, never re-interpolate an in-flight leg on append.
    fn sample(&mut self, h: House, t: u64) -> (f32, bool) {
        while let Some(&f) = self.stops.front() {
            let (y, open) = h.cabin(self.phase);
            let dwell = STOP.saturating_sub(self.phase % LEG);
            let elapsed = t.saturating_sub(self.start);
            if elapsed <= dwell {
                return (y, open);
            }
            let dy = h.y(f) - y;
            let travel = (dy.abs() * (LEG - STOP) as f32 / STOREY).ceil() as u64;
            if elapsed - dwell < travel {
                return (y + dy * ((elapsed - dwell) as f32 / travel as f32), false);
            }
            self.start += dwell + travel;
            self.phase = f as u64 * LEG;
            self.stops.pop_front();
        }
        // The final arrival is also the start of an ordinary shuttle dwell.
        let cycle = 2 * (h.floors - 1) as u64 * LEG;
        self.phase = (self.phase + (t - self.start) % cycle) % cycle;
        self.start = t;
        h.cabin(self.phase)
    }
}

pub(super) fn cabin(h: House, t: u64, changes: &Changes) -> (f32, bool) {
    if h.floors > 1
        && !changes.is_empty()
        && let Some(mut route) = Route::load(h, changes)
    {
        return route.sample(h, t);
    }
    h.cabin(t)
}

pub(super) fn request(h: House, t: u64, changes: &mut Changes, f: i32) {
    if h.floors <= 1 || !(0..h.floors).contains(&f) || (h.modern() && h.layout().lift.is_none()) {
        return;
    }
    let mut route = Route::load(h, changes).unwrap_or_else(|| Route {
        start: t,
        phase: t % (2 * (h.floors - 1) as u64 * LEG),
        stops: VecDeque::new(),
    });
    let (y, open) = route.sample(h, t);
    if (open && y == h.y(f)) || route.stops.len() == LIMIT || route.stops.contains(&f) {
        return;
    }
    route.stops.push_back(f);
    route.save(h, changes);
}

pub(super) fn pending(h: House, t: u64, changes: &Changes, f: i32) -> bool {
    if h.floors <= 1 || !(0..h.floors).contains(&f) {
        return false;
    }
    Route::load(h, changes).is_some_and(|mut route| {
        route.sample(h, t);
        route.stops.contains(&f)
    })
}

// L cycles a private, uncommitted choice; E submits it. Walking out
// cancels the selection, but never removes an accepted shared call.
fn selector(i: usize) -> String {
    format!("lift/panel/{i}")
}
fn aboard(g: &Game, i: usize) -> Option<House> {
    let p = &g.players[i];
    if p.car.is_some() || p.train.is_some() || p.gait.airborne || p.perched {
        return None;
    }
    let h = nearby(p.pos)?;
    let (x, z, r) = h.vertical(p.pos)?;
    (h.floors > 1 && r.encloses(x, z, 0.)).then_some(h)
}
pub(crate) fn clear_panel(g: &mut Game, i: usize) {
    if !g.changes.is_empty() && g.changes.contains_key(&selector(i)) && aboard(g, i).is_none() {
        g.changes.remove(&selector(i));
    }
}
pub(crate) fn select_floor(g: &mut Game, i: usize) -> bool {
    let Some(h) = aboard(g, i) else { return false };
    let key = selector(i);
    let f = g
        .changes
        .get(&key)
        .copied()
        .filter(|&f| (0..h.floors).contains(&f))
        .map_or(0, |f| f + 1);
    if f == h.floors {
        g.changes.remove(&key);
    } else {
        g.changes.insert(key, f);
    }
    let text = panel(g, i, h, cabin(h, g.tick, &g.changes).1);
    g.players[i].say(g.tick, text);
    true
}
pub(super) fn panel(g: &Game, i: usize, h: House, open: bool) -> String {
    let level = h.floor(g.players[i].pos.y) + 1;
    if let Some(&f) = g
        .changes
        .get(&selector(i))
        .filter(|&&f| (0..h.floors).contains(&f))
    {
        return format!("Lift F{level} • L next • E select F{}", f + 1);
    }
    if open {
        format!("E Exit lift • F{level} • L floor")
    } else {
        format!("Lift F{level}/{} • moving • L floor", h.floors)
    }
}
pub(super) fn submit(g: &mut Game, i: usize, hall: bool) -> bool {
    let p = g.players[i].pos;
    let Some(h) = nearby(p) else { return false };
    let f = if hall {
        h.floor(p.y)
    } else if let Some(f) = g.changes.remove(&selector(i)) {
        f
    } else {
        return false;
    };
    request(h, g.tick, &mut g.changes, f);
    let msg = if pending(h, g.tick, &g.changes, f) {
        "Queued"
    } else if cabin(h, g.tick, &g.changes) == (h.y(f), true) {
        "Already at"
    } else {
        "Queue full • retry"
    };
    g.players[i].say(g.tick, format!("Lift • {msg} F{}", f.saturating_add(1)));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_calls_controls_collision_and_moving_checkpoint() {
        let h = house(0, 0, 0).unwrap();
        let mut g = crate::fresh(2);
        let landing = |f| h.at(9., h.y(f), -4.);
        g.players[0].pos = landing(0);
        g.players[1].pos = landing(5);
        let input = |action| crate::model::Input {
            action,
            ..Default::default()
        };
        crate::advance(&mut g, &[input('e'), input('e')]);
        assert!(pending(h, g.tick, &g.changes, 5));
        assert_eq!(g.players[1].pos, landing(5));
        assert!(prompt(&g, 1).unwrap().contains("Called"));
        for _ in 0..3 {
            crate::advance(&mut g, &[input('l')]);
        }
        assert!(prompt(&g, 0).unwrap().contains("select F3"));
        assert!(!g.changes.contains_key("places:0:pin"));
        crate::advance(&mut g, &[input('e')]);
        assert!(pending(h, g.tick, &g.changes, 2));
        let ride = |g: &mut Game| {
            g.tick += 1;
            for p in &mut g.players {
                motion_live(p, 0., 0., false, g.tick, &g.changes);
            }
            assert_eq!(g.players[0].pos.y, cabin(h, g.tick, &g.changes).0);
        };
        while g.tick < 2 * LEG {
            ride(&mut g);
        }
        let feet = g.players[0].pos;
        assert_ne!(feet.y, h.cabin(g.tick).0);
        assert!(walk_live(feet, 0., -6., g.tick, &g.changes).z > 24.);
        assert!(walk_live(landing(2), 0., 6., g.tick, &g.changes).z < 24.);
        let dir = std::env::temp_dir().join(format!(
            "gtt-lift-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        crate::store::save(&dir, &g).unwrap();
        let mut restored = crate::store::load(&dir).unwrap().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(restored.changes, g.changes);
        assert_eq!(
            relocate_live(restored.players[0].pos, restored.tick, &restored.changes),
            feet
        );
        let advanced = relocate_live(feet, restored.tick + 1, &restored.changes);
        ride(&mut restored);
        assert_eq!(advanced, restored.players[0].pos);
        for f in [5, 2] {
            while pending(h, restored.tick, &restored.changes, f) {
                assert!(restored.tick < 8 * LEG);
                ride(&mut restored);
            }
            assert_eq!(restored.players[0].pos.y, h.y(f));
            if f == 5 {
                assert!(interact(&mut restored, 1));
                assert_eq!(restored.players[0].pos, restored.players[1].pos);
            }
        }
        assert!(interact(&mut restored, 0));
        assert_eq!(restored.players[0].pos, landing(2));
    }

    #[test]
    fn tower_controls_serve_every_indoor_floor_not_the_roof() {
        let h = *sites()
            .iter()
            .find(|h| h.landmark() == Some(Landmark::Crown))
            .unwrap();
        let Rect(x, z, _, d) = h.layout().lift.unwrap();
        let mut g = crate::fresh(1);
        g.players[0].pos = h.point(x, h.c.y, z - d / 2. - 0.95);
        assert!(interact(&mut g, 0));
        for f in (0..h.floors).rev() {
            for _ in 0..=f {
                crate::places::select(&mut g, 0);
            }
            assert!(interact(&mut g, 0));
            assert!(pending(h, g.tick, &g.changes, f));
            let start = g.tick;
            while pending(h, g.tick, &g.changes, f) {
                g.tick += 1;
                assert!(g.tick - start < h.floors as u64 * LEG);
                motion_live(&mut g.players[0], 0., 0., false, g.tick, &g.changes);
                assert_eq!(g.players[0].pos.y, cabin(h, g.tick, &g.changes).0);
            }
            assert_eq!(g.players[0].pos.y, h.y(f));
            assert!(prompt(&g, 0).unwrap().starts_with("E Exit lift"));
        }
        assert!(interact(&mut g, 0));
        assert!(aboard(&g, 0).is_none());
        g.players[0].pos = h.point(x, h.y(h.floors), z);
        assert!(!select_floor(&mut g, 0));
    }

    #[test]
    fn lift_ids_are_unique_across_served_buildings() {
        let mut ids = std::collections::HashSet::new();
        for i in -62..62 {
            for j in -50..50 {
                houses(i, j, |h| {
                    if h.floors > 1 && (!h.modern() || h.layout().lift.is_some()) {
                        assert!(ids.insert(key(h)), "duplicate {h:?}");
                    }
                });
            }
        }
    }

    #[test]
    fn no_calls_follow_the_shuttle() {
        let h = house(0, 0, 0).unwrap();
        let mut changes = Changes::new();
        for f in [-1, 0, h.floors] {
            request(h, 0, &mut changes, f);
        }
        assert!(changes.is_empty());
        for t in 0..10 * LEG {
            assert_eq!(cabin(h, t, &changes), h.cabin(t));
        }
    }

    #[test]
    fn full_queue_preserves_earlier_calls() {
        let mut h = house(0, 0, 0).unwrap();
        h.floors = LIMIT as i32 + 2;
        let mut changes = Changes::new();
        for f in 1..h.floors {
            request(h, 0, &mut changes, f);
        }
        assert!(pending(h, 0, &changes, 1));
        assert!(pending(h, 0, &changes, LIMIT as i32));
        assert!(!pending(h, 0, &changes, h.floors - 1));
        request(h, LEG + 1, &mut changes, h.floors - 1);
        assert!(pending(h, LEG + 1, &changes, h.floors - 1));
    }

    #[test]
    fn midflight_calls_are_shared_direct_and_resume_on_arrival() {
        let h = house(0, 0, 0).unwrap();
        let mut changes = Changes::new();
        let t = (1u64 << 32) * (10 * LEG) + STOP + 12;
        request(h, t, &mut changes, 5);
        assert_eq!(cabin(h, t, &changes), h.cabin(t));
        let before = cabin(h, t + 20, &changes);
        request(h, t + 20, &mut changes, 2);
        assert_eq!(cabin(h, t + 20, &changes), before);
        let saved = changes.clone();
        request(h, t + 21, &mut changes, 5);
        assert_eq!(changes, saved);
        assert!(pending(h, t + 21, &saved, 5));
        assert!(pending(h, t + 21, &saved, 2));
        let mut last = before.0;
        let mut arrivals = vec![];
        let mut open = false;
        for tick in t + 21..t + 10 * LEG {
            let (y, docked) = cabin(h, tick, &saved);
            assert!((y - last).abs() < 0.09);
            if docked && !open {
                arrivals.push(h.floor(y));
                if arrivals.len() == 2 {
                    assert_eq!(arrivals, [5, 2]);
                    assert!(!pending(h, tick, &saved, 2));
                    for dt in 0..10 * LEG {
                        assert_eq!(cabin(h, tick + dt, &saved), h.cabin(2 * LEG + dt));
                    }
                    return;
                }
                assert!(!pending(h, tick, &saved, 5));
                assert!(pending(h, tick, &saved, 2));
                assert_eq!(cabin(h, tick + STOP, &saved), (h.y(5), true));
            }
            last = y;
            open = docked;
        }
        panic!("missed calls: {arrivals:?}");
    }
}
