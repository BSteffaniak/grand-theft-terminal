//! Meridian pilot. Public counters travel with service snapshots. Positions of
//! guided vehicles are derived from integer progress, never from a render clock.
use super::*;
pub(crate) mod curb;
mod response;
mod rides;
pub(crate) use rides::motor_rider;
pub(super) use rides::ride_blocks;
#[cfg(test)]
mod tests;
mod traffic;
mod view;
use traffic::*;
pub(super) use traffic::{govern_fleet, incident, override_light, vehicles};
pub(super) use view::blocks;

const DAY: u64 = 1440 * 450;
const TAXI: &str = "service/street/cab";
const RIDER: &str = "service/street/hail";
const VAN: &str = "service/street/flour";
const RECEIPT: &str = "city/first-rise/flour-receipt";
const WALK: &str = "service/street/walk";
const PARK: &str = "service/street/park";
const RACKS: [(f32, f32); 3] = [(9.4, 34.), (9.4, 61.), (34., 70.6)];
const PICKUP: (f32, f32) = (6.9, 24.);
const RANK: (f32, f32) = (6.9, 40.);
// Opposite curb for westbound departures; leave the Jade bus bay clear.
const ARCADE: (f32, f32) = (40., 87.4);
const SOUTH: &str = "service/street/cab-south";
const RETURN_BAY: (f32, f32) = (-6.9, 53.);
const SOUTH_END: (f32, f32) = (-6.9, 15.);
fn south_stop(g: &Game) -> (f32, f32) {
    if get(g, SOUTH) == 2 {
        SOUTH_END
    } else {
        RETURN_BAY
    }
}
pub(crate) fn jade_reserved(g: &Game) -> bool {
    let n = get(g, TAXI);
    TURN.contains(&n) || (get(g, SOUTH) != 0 && (236..=270).contains(&n))
}
const BENCH: (f32, f32) = (9.6, 48.);
const PAPER: (f32, f32) = (9.4, 29.);
const CALL: (f32, f32) = (6.6, 72.);
const METER: (f32, f32) = (-6.7, 33.);
const FARE: i32 = 6;
fn get(g: &Game, k: &str) -> i32 {
    g.changes.get(k).copied().unwrap_or_default()
}
fn set(g: &mut Game, k: &str, n: i32) {
    if n == 0 {
        g.changes.remove(k);
    } else if let Some(value) = g.changes.get_mut(k) {
        *value = n;
    } else {
        g.changes.insert(k.into(), n);
    }
}
fn mode(i: usize) -> String {
    format!("service/street/rider/{i}")
}
fn stock(k: usize) -> String {
    format!("service/street/dock/{k}")
}
fn bikes(g: &Game, k: usize) -> i32 {
    g.changes.get(&stock(k)).copied().unwrap_or(2).clamp(0, 3)
}
fn near(p: Pos, (x, z): (f32, f32)) -> bool {
    p.dist(Pos::new(x, 0., z)) < 2.1 && (p.y - world::height(x, z)).abs() < 0.65
}
fn dock(p: Pos) -> Option<usize> {
    RACKS.iter().position(|&q| near(p, q))
}
fn available(g: &Game, i: usize) -> bool {
    g.players
        .get(i)
        .is_some_and(|p| p.car.is_none() && p.train.is_none() && !p.gait.airborne && !p.perched)
        && !g.changes.contains_key(&format!("service/ferry/{i}"))
        && !g.changes.contains_key(&format!("places:{i}:jade"))
        && get(g, "service/bus/relief/driver") != i as i32 + 1
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Use {
    Bus,
    Taxi,
    Loading,
    Accessible,
    Parking,
    Hydrant,
    Bins,
}
// Half-open time windows. Signed side and chainage on Meridian; keep the
// drop kerbs, sight triangles and through walk outside every footprint.
#[derive(Clone, Copy)]
struct Bay {
    x: f32,
    z: f32,
    from: u32,
    to: u32,
    role: Use,
}
impl Bay {
    const fn new(x: f32, z: f32, from: u32, to: u32, role: Use) -> Self {
        Self {
            x,
            z,
            from,
            to,
            role,
        }
    }
    fn accepts(self, existing: &[Self]) -> bool {
        self.from < self.to
            && self.to <= 1440
            && (14.0..=66.).contains(&self.z)
            && !existing.iter().any(|b| {
                self.x == b.x && (self.z - b.z).abs() < 7. && self.from < b.to && b.from < self.to
            })
    }
    fn active(self, m: u32) -> bool {
        (self.from..self.to).contains(&m)
    }
}
const BAYS: [Bay; 11] = [
    Bay::new(-4.7, 53., 0, 1440, Use::Taxi),
    Bay::new(-4.7, 15., 0, 1440, Use::Taxi),
    Bay::new(4.7, 24., 350, 420, Use::Loading),
    Bay::new(4.7, 24., 420, 1440, Use::Parking),
    Bay::new(4.7, 24., 0, 350, Use::Bins),
    Bay::new(4.7, 40., 0, 1440, Use::Taxi),
    Bay::new(4.7, 56., 0, 1440, Use::Hydrant),
    Bay::new(-4.7, 23., 0, 1440, Use::Accessible),
    Bay::new(-4.7, 33., 0, 1440, Use::Parking),
    Bay::new(-4.7, 46., 0, 1440, Use::Parking),
    Bay::new(-4.7, 60., 0, 1440, Use::Bins),
];
fn bays() -> &'static [Bay] {
    static PLAN: std::sync::OnceLock<Vec<Bay>> = std::sync::OnceLock::new();
    PLAN.get_or_init(|| {
        let mut v = Vec::new();
        for b in BAYS {
            assert!(b.accepts(&v));
            v.push(b);
        }
        v
    })
}
fn allocation(p: Pos, m: u32) -> Option<Use> {
    // Jade 1's front door and swept body, north curb.
    if (p.z - 84.5).abs() < 2. && (20.0..36.).contains(&p.x) {
        return Some(Use::Bus);
    }
    bays()
        .iter()
        .find(|b| b.active(m) && (p.x - b.x).abs() < 2. && (p.z - b.z).abs() < 3.5)
        .map(|b| b.role)
}
pub(super) fn reserved(p: Pos) -> bool {
    allocation(p, 350).is_some()
        || p.dist(ground(40., 84.7)) < 4.
        || p.dist(Pos::new(32., 0., 75.3)) < 4.
}

const BIKE: i32 = 1;
const SEATED: i32 = 2;
fn riding(g: &Game, i: usize) -> bool {
    get(g, RIDER) == i as i32 + 1
}
pub fn street_prompt(g: &Game, i: usize) -> Option<String> {
    interaction(g, i).or_else(|| {
        if available(g, i) {
            rides::discovery(g, i)
        } else {
            None
        }
    })
}
// Nearby directions must not capture E at another business, car or doorway.
fn interaction(g: &Game, i: usize) -> Option<String> {
    if !available(g, i) {
        return None;
    }
    if let Some(text) = rides::prompt(g, i).or_else(|| curb::travel_prompt(g, i)) {
        return Some(text);
    }
    let p = g.players[i].pos;
    Some(if riding(g, i) {
        if get(g, SOUTH) != 0 {
            let name = if get(g, SOUTH) == 2 {
                "First Rise West"
            } else {
                "Meridian West"
            };
            format!("Taxi → {name} · E cancel")
        } else if get(g, TAXI) <= -80 {
            "Taxi approaching First Rise · E cancel".into()
        } else if get(g, TAXI) == 0 {
            "Hailed · E cancel".into()
        } else {
            "Taxi → Jade Arcade · E leave at last safe curb".into()
        }
    } else if get(g, &mode(i)) == BIKE {
        if dock(p).is_some() {
            "E lock and return bike".into()
        } else {
            "Cycle · W/S pedal · E dismount and lock".into()
        }
    } else if get(g, &mode(i)) == SEATED {
        "E stand up".into()
    } else if locked(g, i).is_some_and(|q| p.dist(q) < 2. && (p.y - q.y).abs() < 0.65) {
        "E unlock your bike".into()
    } else if let Some(k) = dock(p) {
        format!("E rent bike $2 · {} available", bikes(g, k))
    } else if near(p, ARCADE) {
        format!("E Meridian West · hold W + E First Rise West · ${FARE}")
    } else if near(p, RANK) || pickup(g, p) {
        format!("E hail → Jade Arcade · ${FARE}")
    } else if let Some(text) = world::urban::plaza_prompt(g, i) {
        text
    } else if near(p, BENCH) {
        "E sit".into()
    } else if near(p, PAPER) {
        "E read the Meridian Post".into()
    } else if near(p, METER) {
        "E meter · 30 minutes $1".into()
    } else if near(p, CALL) {
        if walk_now(g) {
            "WALK · cross Jade".into()
        } else if get(g, WALK) > 0 {
            "Wait · crossing requested".into()
        } else if recovering(g) {
            "Vehicle phase · wait for crossing button".into()
        } else {
            "E request crossing".into()
        }
    } else {
        return curb::player_prompt(g, i, p);
    })
}
fn lock_key(i: usize, axis: char) -> String {
    format!("service/street/lock/{i}/{axis}")
}
fn locked(g: &Game, i: usize) -> Option<Pos> {
    let a = |c| g.changes.get(&lock_key(i, c)).map(|&v| v as f32 / 100.);
    Some(Pos::new(a('x')?, a('y')?, a('z')?))
}
fn lock(g: &mut Game, i: usize) {
    let p = g.players[i].pos;
    for (axis, n) in [('x', p.x), ('y', p.y), ('z', p.z)] {
        g.changes
            .insert(lock_key(i, axis), (n * 100.).round() as i32);
    }
    set(g, &mode(i), 0);
}
fn cycle(g: &mut Game, i: usize, input: Input) {
    let p = g.players[i].pos;
    if input.action == 'e' {
        if let Some(k) = dock(p) {
            let n = bikes(g, k);
            if n == 3 {
                g.players[i].say(g.tick, "Dock full · use another rack");
                return;
            }
            g.changes.insert(stock(k), n + 1);
            set(g, &mode(i), 0);
        } else if world::road_distance(p.x, p.z) > 6.4 && !world::inside(p) {
            lock(g, i);
        } else {
            g.players[i].say(g.tick, "Lock off the carriageway");
        }
        return;
    }
    let (s, c) = g.players[i].yaw.sin_cos();
    let step = if input.handbrake {
        0.
    } else {
        input.forward.clamp(-0.45, 1.) * 7. * DT
    };
    let q = world::walk(p, s * step, c * step, g.tick);
    if !world::inside(q)
        && (q.y - p.y).abs() < 0.32
        && !occupied(g, q, 2.6)
        && !service_obstacle(g, q)
        && !red_cycle(g, p, q)
    {
        g.players[i].pos = q;
    }
}
/// Called after bus handling, before ordinary motion or world interaction.
pub fn street_ride(g: &mut Game, i: usize, input: Input) -> bool {
    if !available(g, i) {
        return false;
    }
    if rides::ride(g, i, input) || curb::travel(g, i, input) {
        return true;
    }
    let e = input.action == 'e';
    let p = g.players[i].pos;
    if riding(g, i) {
        if e {
            end_trip(g, i, false);
        } else {
            advance_cab(g, i);
        }
        return true;
    }
    let key = mode(i);
    match get(g, &key) {
        BIKE => {
            cycle(g, i, input);
            return true;
        }
        SEATED => {
            if e {
                set(g, &key, 0);
                g.players[i].pos = ground(8.5, BENCH.1);
            }
            return true;
        }
        _ => {}
    }
    if !e {
        return false;
    }
    if rides::board(g, i) {
        return true;
    }
    if interaction(g, i).is_none() {
        return false;
    }
    g.players[i].drift = [0.; 2];
    if locked(g, i).is_some_and(|q| p.dist(q) < 2. && (p.y - q.y).abs() < 0.65) {
        for a in ['x', 'y', 'z'] {
            g.changes.remove(&lock_key(i, a));
        }
        set(g, &key, BIKE);
    } else if let Some(k) = dock(p) {
        let n = bikes(g, k);
        if locked(g, i).is_some() {
            g.players[i].say(g.tick, "Return your locked bike first");
        } else if n == 0 || g.players[i].cash < 2 {
            g.players[i].say(g.tick, "Need $2 and a free bike");
        } else {
            g.players[i].cash -= 2;
            g.changes.insert(stock(k), n - 1);
            set(g, &key, BIKE);
        }
    } else if near(p, ARCADE) {
        let long = input.forward > 0.;
        let z = if long { SOUTH_END.1 } else { RETURN_BAY.1 };
        if get(g, RIDER) != 0
            || occupied(g, ground(40., 84.7), 3.5)
            || occupied(g, ground(-4.7, z), 3.5)
            || get(g, INCIDENT) > 0
            || g.players[i].cash < FARE
        {
            g.players[i].say(g.tick, "Rank busy or fare unavailable");
        } else {
            set(g, RIDER, i as i32 + 1);
            set(g, SOUTH, if long { 2 } else { 1 });
            set(g, TAXI, 0);
            g.players[i].pos = ground(ARCADE.0, ARCADE.1);
        }
    } else if near(p, RANK) || pickup(g, p) {
        let remote = pickup(g, p);
        let stop = if remote { PICKUP } else { RANK };
        if get(g, RIDER) != 0
            || occupied(g, ground(4.7, stop.1), 3.)
            || (remote && (get(g, VAN) != 0 || occupied(g, ground(2.2, 11.), 4.)))
            || g.players[i].cash < FARE
            || get(g, INCIDENT) > 0
        {
            g.players[i].say(g.tick, "Rank busy or fare unavailable");
        } else {
            set(g, RIDER, i as i32 + 1);
            set(g, BAKERY, i32::from(remote));
            set(g, TAXI, if remote { -160 } else { 0 });
            g.players[i].pos = ground(stop.0, stop.1);
        }
    } else if world::urban::plaza_use(g, i) {
        return true;
    } else if near(p, BENCH) {
        if !(0..g.players.len()).any(|j| get(g, &mode(j)) == SEATED) {
            set(g, &key, SEATED);
            g.players[i].pos = ground(BENCH.0, BENCH.1);
            g.players[i].pos.y += 0.44;
            g.players[i].yaw = -PI / 2.;
        }
    } else if near(p, PAPER) {
        let text = if response::treating(g) {
            "Medics on scene · Meridian northbound restricted"
        } else if get(g, INCIDENT) > 0 {
            "Meridian incident · emergency access · use west sidewalk"
        } else {
            "Morning edition · flour to First Rise · Jade 1 at north curb"
        };
        g.players[i].say(g.tick, text);
    } else if near(p, METER) {
        let now = (g.tick / 450) as i32;
        if get(g, "service/street/meter") <= now
            && g.players[i].cash > 0
            && g.cars
                .iter()
                .any(|c| !c.traffic && c.pos.dist(ground(-4.7, 33.)) < 2.)
        {
            g.players[i].cash -= 1;
            set(g, "service/street/meter", now + 30);
            g.players[i].say(g.tick, "Paid · 30 minutes");
        } else {
            g.players[i].say(g.tick, "Meter paid, bay empty or need $1");
        }
    } else if near(p, CALL) {
        request(g);
    } else {
        curb::use_site(g, i);
    }
    true
}
pub(super) fn advance(g: &mut Game) {
    curb::reconcile_cab(g);
    // Boarding elsewhere takes priority; never keep a second occupied seat.
    for i in 0..g.players.len() {
        if !available(g, i) {
            if riding(g, i) {
                set(g, RIDER, 0);
                set(g, TAXI, 0);
            }
            if get(g, &mode(i)) == BIKE {
                lock(g, i);
            } else if motor_rider(g, i) {
                rides::clear(g, i);
            } else {
                set(g, &mode(i), 0);
            }
        }
    }
    if get(g, RIDER) as usize > g.players.len() {
        set(g, RIDER, 0);
        set(g, TAXI, 0);
    }
    if get(g, RIDER) == 0 {
        set(g, SOUTH, 0);
    }
    traffic::step(g);
}
