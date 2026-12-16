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

impl Car {
    fn key(self, h: House) -> String {
        match self {
            Self::A => key(h),
            Self::B => format!("{}/b", key(h)),
        }
    }
    fn travel(self, dy: f32) -> u64 {
        // Gearless express at 6 m/s; existing cars retain their exact clock.
        match self {
            Self::A => (dy.abs() * (LEG - STOP) as f32 / STOREY).ceil() as u64,
            Self::B => (dy.abs() * 5.).ceil() as u64,
        }
    }
    fn route(self, h: House, t: u64, changes: &Changes) -> Route {
        if !changes.is_empty()
            && let Some(route) = Route::load(h, changes, self)
        {
            return route;
        }
        let top = (h.floors - 1) as u64 * LEG;
        Route {
            start: t,
            // The second car waits at the far terminus until summoned.
            phase: if self == Self::B {
                top + t.min(STOP)
            } else {
                t % (2 * top)
            },
            stops: VecDeque::new(),
        }
    }
    pub(super) fn pose(self, h: House, t: u64, changes: &Changes) -> (f32, bool) {
        if h.floors <= 1 {
            return (h.c.y, true);
        }
        self.route(h, t, changes).sample(h, t, self)
    }
}
impl Route {
    fn load(h: House, changes: &Changes, id: Car) -> Option<Self> {
        let k = id.key(h);
        let n = *changes.get(&k)? as usize;
        if !(1..=LIMIT).contains(&n) {
            return None;
        }
        let get = |field: &str| changes.get(&format!("{k}/{field}")).copied();
        let start = (get("hi")? as u64) << 32 | get("lo")? as u32 as u64;
        let phase = get("phase")? as u32 as u64;
        let mut stops = VecDeque::with_capacity(n);
        for i in 0..n {
            stops.push_back(get(&i.to_string()).filter(|&f| id.serves(h, f))?);
        }
        Some(Self {
            start,
            phase,
            stops,
        })
    }

    fn save(self, h: House, changes: &mut Changes, id: Car) {
        let k = id.key(h);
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
    fn sample(&mut self, h: House, t: u64, id: Car) -> (f32, bool) {
        while let Some(&f) = self.stops.front() {
            let (y, open) = h.cabin(self.phase);
            let dwell = STOP.saturating_sub(self.phase % LEG);
            let elapsed = t.saturating_sub(self.start);
            if elapsed <= dwell {
                return (y, open);
            }
            let dy = h.y(f) - y;
            let travel = id.travel(dy);
            if elapsed - dwell < travel {
                return (y + dy * ((elapsed - dwell) as f32 / travel as f32), false);
            }
            self.start += dwell + travel;
            self.phase = f as u64 * LEG;
            self.stops.pop_front();
        }
        if id == Car::B {
            // Remain at the last requested landing. A continues to shuttle.
            self.phase += t
                .saturating_sub(self.start)
                .min(STOP.saturating_sub(self.phase % LEG));
            self.start = t;
            return h.cabin(self.phase);
        }
        // The final arrival is also the start of an ordinary shuttle dwell.
        let cycle = 2 * (h.floors - 1) as u64 * LEG;
        self.phase = (self.phase + t.saturating_sub(self.start) % cycle) % cycle;
        self.start = t;
        h.cabin(self.phase)
    }
}

pub(super) fn cabin(h: House, t: u64, changes: &Changes) -> (f32, bool) {
    Car::A.pose(h, t, changes)
}

// A hall station is shared. Prefer an already committed
// pickup. Otherwise compare arrival times *after* all accepted passenger
// stops, without modifying either car until a winner has been chosen.
fn dispatch(h: House, t: u64, changes: &Changes, f: i32, local: Car) -> Option<Car> {
    let mut best = None;
    for id in [Car::A, Car::B] {
        if !id.serves(h, f) {
            continue;
        }
        let mut route = id.route(h, t, changes);
        let (y, open) = route.sample(h, t, id);
        if open && y == h.y(f) {
            // A passenger beside the other door can explicitly summon
            // the local car even if the express is parked at this floor.
            if id != local {
                continue;
            }
            return Some(id);
        }
        if route.stops.contains(&f) {
            best = Some((0, id));
            continue;
        }
        if route.stops.len() == LIMIT {
            continue;
        }
        let mut arrival = route
            .start
            .saturating_add(STOP.saturating_sub(route.phase % LEG));
        let mut origin = h.cabin(route.phase).0;
        for &stop in &route.stops {
            arrival = arrival.saturating_add(id.travel(h.y(stop) - origin) + STOP);
            origin = h.y(stop);
        }
        arrival = arrival.saturating_add(id.travel(h.y(f) - origin));
        if best.is_none_or(|(eta, _)| arrival < eta) {
            best = Some((arrival, id));
        }
    }
    best.map(|(_, id)| id)
}

#[cfg(test)]
pub(super) fn request(h: House, t: u64, changes: &mut Changes, f: i32) {
    enqueue(h, t, changes, f, Car::A);
}
fn enqueue(h: House, t: u64, changes: &mut Changes, f: i32, id: Car) {
    if h.floors <= 1 || !id.serves(h, f) || (h.modern() && h.layout().lift.is_none()) {
        return;
    }
    let mut route = id.route(h, t, changes);
    let (y, open) = route.sample(h, t, id);
    if (open && y == h.y(f)) || route.stops.len() == LIMIT || route.stops.contains(&f) {
        return;
    }
    route.stops.push_back(f);
    route.save(h, changes, id);
}

impl Car {
    pub(super) fn pending(self, h: House, t: u64, changes: &Changes, f: i32) -> bool {
        self.serves(h, f)
            && Route::load(h, changes, self).is_some_and(|mut route| {
                route.sample(h, t, self);
                route.stops.contains(&f)
            })
    }
}
pub(super) fn hall_prompt(g: &Game, h: House, p: Pos) -> String {
    let f = h.floor(p.y);
    let local = current(h, p);
    let id = dispatch(h, g.tick, &g.changes, f, local).unwrap_or(local);
    let (y, _) = id.pose(h, g.tick, &g.changes);
    let call = if id.pending(h, g.tick, &g.changes, f) {
        "Called"
    } else {
        "E Call"
    };
    let label = if h.layout().second.is_some() {
        format!("Lift {id:?}")
    } else {
        "Lift".into()
    };
    format!(
        "{call} F{} • {label} F{} of {}",
        f + 1,
        h.floor(y) + 1,
        h.floors
    )
}
#[cfg(test)]
fn pending(h: House, t: u64, changes: &Changes, f: i32) -> bool {
    h.floors > 1
        && [Car::A, Car::B]
            .iter()
            .any(|id| id.pending(h, t, changes, f))
}
pub(super) fn current(h: House, p: Pos) -> Car {
    if h.modern()
        && let Some((id, _)) = h.layout().nearest(h.metric(p).0)
    {
        id
    } else {
        Car::A
    }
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
    let id = current(h, g.players[i].pos);
    if let Some(f) = (f..h.floors).find(|&f| id.serves(h, f)) {
        g.changes.insert(key, f);
    } else {
        g.changes.remove(&key);
    }
    let text = panel(g, i, h, id.pose(h, g.tick, &g.changes).1);
    g.players[i].say(g.tick, text);
    true
}
pub(super) fn panel(g: &Game, i: usize, h: House, open: bool) -> String {
    let level = h.floor(g.players[i].pos.y) + 1;
    let name = match (h.landmark(), current(h, g.players[i].pos)) {
        (Some(Landmark::Crown), Car::B) => "B express • F1/4/39–56",
        (Some(Landmark::Hotel), Car::B) => "B guest",
        _ => "Lift",
    };
    if let Some(&f) = g
        .changes
        .get(&selector(i))
        .filter(|&&f| (0..h.floors).contains(&f))
    {
        return format!("{name} F{level} • L next • E select F{}", f + 1);
    }
    if open && current(h, g.players[i].pos) == Car::B {
        format!("E Exit lift • {name} • L floor")
    } else if open {
        format!("E Exit lift • F{level} • L floor")
    } else {
        format!("{name} F{level}/{} • moving • L floor", h.floors)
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
    let local = current(h, p);
    let id = if hall && h.layout().second.is_some() {
        dispatch(h, g.tick, &g.changes, f, local).unwrap_or(local)
    } else {
        local
    };
    enqueue(h, g.tick, &mut g.changes, f, id);
    let msg = if id.pending(h, g.tick, &g.changes, f) {
        "Queued"
    } else if id.pose(h, g.tick, &g.changes) == (h.y(f), true) {
        "Already at"
    } else {
        "Queue full • retry"
    };
    let car = if let Some(other) = h.layout().second {
        let direction = if id == local {
            "here"
        } else if (other.0 > h.layout().lift.unwrap().0) == (id == Car::B) {
            "right (+X)"
        } else {
            "left (−X)"
        };
        format!("{id:?} • {direction}")
    } else {
        "Lift".into()
    };
    g.players[i].say(g.tick, format!("{car} • {msg} F{}", f.saturating_add(1)));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crown_shares_calls_but_never_redirects_a_passenger() {
        let h = *sites()
            .iter()
            .find(|h| h.landmark() == Some(Landmark::Crown))
            .unwrap();
        let l = h.layout();
        let (a, b) = (l.lift.unwrap(), l.second.unwrap());
        let door = |r: Rect, f| h.point(r.0, h.y(f), r.1 - r.3 / 2. - 0.95);
        let mut g = crate::fresh(2);
        g.players[0].pos = door(a, 0);
        g.players[1].pos = door(a, 48);
        assert!(interact(&mut g, 0));
        for _ in 0..3 {
            assert!(select_floor(&mut g, 0));
        }
        assert!(interact(&mut g, 0));
        assert!(Car::A.pending(h, 0, &g.changes, 2));
        assert!(interact(&mut g, 1));
        assert!(Car::B.pending(h, 0, &g.changes, 48));
        assert!(!Car::A.pending(h, 0, &g.changes, 48));
        assert_eq!(
            prompt(&g, 1).as_deref(),
            Some("Called F49 • Lift B F56 of 56")
        );
        let accepted = g.changes.clone();
        g.players[1].pos = door(b, 48);
        assert!(interact(&mut g, 1));
        assert_eq!(g.changes, accepted);
        assert_eq!(dispatch(h, 0, &g.changes, 12, Car::A), Some(Car::A));
        assert!(matches!(
            circulation::action_at(h, door(b, 12), 0),
            Some(Action::Light(_))
        ));
        g.tick = STOP + Car::B.travel(h.y(55) - h.y(48));
        assert!(interact(&mut g, 1));
        assert_eq!(g.players[1].pos, h.point(b.0, h.y(48), b.1));
        for f in [0, 3, 38] {
            assert!(select_floor(&mut g, 1));
            assert_eq!(g.changes[&selector(1)], f);
        }
        assert!(interact(&mut g, 1));
        g.tick += STOP + 10;
        let p = walk_live(g.players[1].pos, 0., 0., g.tick, &g.changes);
        assert!(p.y < h.y(48) && p.y > h.y(38));
        let saved: Changes =
            serde_json::from_slice(&serde_json::to_vec(&g.changes).unwrap()).unwrap();
        assert_eq!(relocate_live(p, g.tick, &saved), p);
        assert_eq!(p.y, Car::B.pose(h, g.tick, &saved).0);
        assert_ne!(p.y, cabin(h, g.tick, &saved).0);
        assert!(matches!(
            circulation::live_action(h, p, g.tick, &saved),
            Some(Action::Wait(true))
        ));
    }

    #[test]
    fn bank_landings_have_clear_cross_passages_and_old_saves_stay_on_floor() {
        let mut banks = 0;
        for &h in sites() {
            let l = h.layout();
            let Some(b) = l.second else { continue };
            banks += 1;
            let a = l.lift.unwrap();
            for f in 0..h.floors {
                let landing = |r: Rect| h.point(r.0, h.y(f), r.1 - r.3 / 2. - 0.95);
                let p = landing(a);
                let q = landing(b);
                assert!(
                    walk(p, q.x - p.x, q.z - p.z, 0).dist(q) < 0.05,
                    "{:?} {f}",
                    h.landmark()
                );
                let old = h.point(b.0, h.y(f), b.1);
                let expected = if f == h.floors - 1 { old } else { q };
                assert_eq!(relocate(old, 0), expected);
                assert_eq!(
                    matches!(
                        circulation::action_at(h, q, 0),
                        Some(Action::Lift(..) | Action::Wait(_))
                    ),
                    Car::B.serves(h, f)
                );
            }
        }
        assert_eq!(banks, 2);
    }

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
