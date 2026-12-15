//! Bench-end co-ops. A shift supplies one kit for a public food stand.
//! All fittings stay on the existing bench, never in the bay or walking line.
use super::*;

// A single local cab on the straight, surveyed Lookout lane. Persist metre
// addresses rather than indices into a changing curb or dispatch inventory.
const OWNER: &str = "service/lookout/rider";
const FROM: &str = "service/lookout/from";
const TO: &str = "service/lookout/to";
const PROGRESS: &str = "service/lookout/step";
const STOPS: [i32; 7] = [4600, 4640, 4680, 4720, 4760, 4800, 4840];

fn rank(p: Pos) -> Option<i32> {
    STOPS.into_iter().find(|&x| near(p, (x as f32, 443.)))
}

fn selection(i: usize, x: i32) -> String {
    format!("service/lookout/select/{i}/{x}")
}

fn choice(g: &Game, i: usize, x: i32, delta: i32) -> i32 {
    let available: Vec<_> = STOPS.into_iter().filter(|&n| n != x).collect();
    let selected = get(g, &selection(i, x));
    let index = available
        .iter()
        .position(|&n| n == selected)
        .unwrap_or_else(|| {
            let dir = if g.players[i].yaw.sin() < 0. { -1 } else { 1 };
            available
                .iter()
                .position(|&n| n == x + dir * 40)
                .unwrap_or(0)
        });
    available[(index as i32 + delta).rem_euclid(available.len() as i32) as usize]
}

pub(super) fn aboard(g: &Game, i: usize) -> bool {
    get(g, OWNER) == i as i32 + 1
}

pub(super) fn cab_prompt(g: &Game, i: usize) -> Option<String> {
    if aboard(g, i) {
        return Some(format!("Lookout {} · E cancel", get(g, TO)));
    }
    if g.players[i].pos.x < 4480. || get(g, &mode(i)) != 0 {
        return None;
    }
    let x = rank(g.players[i].pos)?;
    Some(format!(
        "Lookout {} · A/D+E address · E hail ${FARE}",
        choice(g, i, x, 0)
    ))
}

fn bay(x: i32) -> Pos {
    ground(x as f32, 440.7)
}

fn blocked(g: &Game, i: usize, p: Pos) -> bool {
    occupied(g, p, 3.5) || service_obstacle(g, p) || crowded(g, i, p)
}

fn body(from: i32, to: i32, step: i32) -> Car {
    let direction = (to - from).signum() as f32;
    let length = (to - from).abs() as f32;
    let d = (step as f32 * 0.2).min(length);
    let merge = (d.min(length - d) / 10.).min(1.);
    let z = 440.7 - merge * (4.7 + direction * 2.2);
    Car {
        pos: ground(from as f32 + d * direction, z),
        yaw: direction * PI / 2.,
        color: 0xffbc39,
        ..Default::default()
    }
}

fn clear(g: &mut Game) {
    for key in [OWNER, FROM, TO, PROGRESS] {
        set(g, key, 0);
    }
}

// Just like the central rank, release a lost seat without moving or
// charging its former occupant. A different service now owns their pose.
pub(in crate::city::life) fn reconcile_cab(g: &mut Game) {
    let owner = get(g, OWNER);
    if owner != 0 {
        let i = owner as usize - 1;
        if !available(g, i) || riding(g, i) || get(g, &mode(i)) != 0 {
            clear(g);
        }
    }
}

pub(super) fn cab_input(g: &mut Game, i: usize, input: Input) -> bool {
    let owner = get(g, OWNER);
    let e = input.action == 'e';
    if owner == i as i32 + 1 {
        let (from, to) = (get(g, FROM), get(g, TO));
        let step = get(g, PROGRESS);
        let cancel = e || g.players[i].cash < FARE || blocked(g, i, bay(to));
        if cancel {
            clear(g);
            g.players[i].pos = ground(from as f32, 443.);
            g.players[i].say(g.tick, "Lookout cancelled · no fare");
            return true;
        }
        let car = body(from, to, step + 1);
        if blocked(g, i, car.pos) {
            return true;
        }
        if step + 1 >= (to - from).abs() * 5 {
            let landing = ground(to as f32, 443.);
            if crowded(g, i, landing) {
                return true;
            }
            clear(g);
            g.players[i].pos = landing;
            g.players[i].cash -= FARE;
            g.players[i].say(g.tick, "Lookout arrival · $6");
        } else {
            set(g, PROGRESS, step + 1);
            g.players[i].pos = car.pos;
            g.players[i].pos.y += 0.55;
        }
        return true;
    }
    if !e || get(g, &mode(i)) != 0 {
        return false;
    }
    let Some(from) = rank(g.players[i].pos) else {
        return false;
    };
    if input.strafe.abs() > 0.5 {
        let to = choice(g, i, from, input.strafe.signum() as i32);
        set(g, &selection(i, from), to);
        return true;
    }
    let to = choice(g, i, from, 0);
    if owner != 0 || g.players[i].cash < FARE || blocked(g, i, bay(from)) || blocked(g, i, bay(to))
    {
        g.players[i].say(g.tick, "Lookout busy or need $6");
        return true;
    }
    set(g, OWNER, i as i32 + 1);
    set(g, FROM, from);
    set(g, TO, to);
    set(g, PROGRESS, 0);
    g.players[i].drift = [0.; 2];
    true
}

pub(super) fn travel_draw(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    if eye.x < 4480. {
        return;
    }
    if get(g, OWNER) != 0 {
        let car = body(get(g, FROM), get(g, TO), get(g, PROGRESS));
        if eye.dist(car.pos) < 100. {
            drive::vehicle(out, &car, 0, eye.dist(car.pos) < 55.);
        }
    }
    for x in STOPS {
        let p = ground(x as f32, 443.);
        if eye.dist(p) < 90. {
            out.push(Block::new(
                Pos::new(p.x, p.y + 1., p.z),
                0.1,
                2.,
                0.1,
                0x344851,
            ));
            out.push(Block::new(
                Pos::new(p.x, p.y + 2., p.z),
                1.,
                0.4,
                0.2,
                0xffbc39,
            ));
        }
    }
    for (j, (x, z)) in HARBOR.into_iter().enumerate() {
        if eye.dist(ground(x, z)) > 80. {
            continue;
        }
        for slot in 0..3 {
            let p = ground(x + 1., z + (slot - 1) as f32);
            let color = if slot < bikes(g, RACKS.len() + j) {
                0x198974
            } else {
                0x344851
            };
            out.push(Block::new(
                Pos::new(p.x, p.y + 0.45, p.z),
                0.35,
                0.9,
                0.55,
                color,
            ));
        }
    }
}

pub(super) fn at_bench(s: Site, p: Pos) -> bool {
    let (sin, cos) = s.yaw.sin_cos();
    !s.garage() && (p.x - s.kiosk.x) * sin + (p.z - s.kiosk.z) * cos > 0.7
}

// Addresses, not dispatch indices. The survey keeps sites many metres apart.
fn address(s: Site) -> String {
    format!("service/bench/{:.0}/{:.0}", s.kiosk.x, s.kiosk.z)
}

// A stove opens with a full pot, including stands built in older saves.
// Count portions served so refilling removes the snapshot entry.
const PORTIONS: i32 = 3;
fn served(s: Site) -> String {
    format!("{}/served", address(s))
}
fn empty(g: &Game, s: Site) -> bool {
    get(g, &served(s)) >= PORTIONS
}

pub(super) fn supplies(s: Site) -> String {
    format!("{}/supplies", address(s))
}

struct Shift {
    task: &'static str,
    color: u32,
    period: u64,
}

fn shift(area: &str, minute: u32) -> Shift {
    let (task, color, period) = match area {
        "Chinatown" if (360..1020).contains(&minute) => ("weigh tea", 0x82b354, 120),
        "Chinatown" => ("steam buns", 0xe75e36, 150),
        "Old Town" => ("ring guild bell", 0xd5a348, 180),
        "University" if (480..1080).contains(&minute) => ("return volley", 0x55c2ec, 75),
        "University" => ("stamp books", 0x8579dc, 90),
        "Docklands" => ("flag crate lift", 0xf79435, 150),
        "Exchange" if (420..1020).contains(&minute) => ("sort mail", 0x53a6db, 90),
        "Exchange" => ("bundle papers", 0xc0c8da, 120),
        _ => ("pot seedlings", 0x60bc72, 105),
    };
    Shift {
        task,
        color,
        period,
    }
}

impl Shift {
    fn wait(&self, tick: u64) -> u64 {
        let phase = tick % self.period;
        if phase < 30 { 0 } else { self.period - phase }
    }
}

pub(super) fn label(s: Site, tick: u64) -> &'static str {
    if s.kind == 0 {
        "food stand"
    } else {
        shift(world::neighborhood(s.kiosk), env::minutes(tick)).task
    }
}

pub(super) fn prompt(s: Site, g: &Game, i: usize) -> String {
    let tick = g.tick;
    let state = get(g, &address(s));
    if s.kind == 0 {
        return match state {
            0 => "E raise frame · bring shift kit",
            1 => "E fit roof · bring shift kit",
            2 => "E install stove · bring shift kit",
            _ if empty(g, s) => "E refill pot · bring stand kit",
            _ => {
                return format!(
                    "E hot meal · once daily · {} left",
                    PORTIONS - get(g, &served(s))
                );
            }
        }
        .into();
    }
    if s.kind == 1 && get(g, &format!("jobs:{i}:stand-kit")) == 0 && get(g, &supplies(s)) > 0 {
        return "E unpack delivery · food stand kit".into();
    }
    if state > crate::places::day(tick) {
        return "Shift covered · returns tomorrow".into();
    }
    let job = shift(world::neighborhood(s.kiosk), env::minutes(tick));
    match job.wait(tick) {
        0 => format!("E NOW · {} · $3 + kit", job.task),
        n => format!("{} · E on green in {}s", job.task, n.div_ceil(30)),
    }
}

pub(super) fn work(g: &mut Game, i: usize, s: Site) {
    let key = address(s);
    let kit = format!("jobs:{i}:stand-kit");
    let today = crate::places::day(g.tick) + 1;
    let state = get(g, &key);
    let text = if s.kind == 0 {
        // Refill and service are distinct actions. The kit goes into the
        // shared pot; the daily meal entitlement stays with each visitor.
        if state >= 3 && empty(g, s) {
            if get(g, &kit) > 0 {
                set(g, &kit, 0);
                set(g, &served(s), 0);
                "Pot refilled · three hot meals"
            } else {
                "Sold out · bring kit from delivery or bench shift"
            }
        } else if state >= 3 {
            let meal = format!("jobs:{i}:meal");
            if get(g, &meal) >= today {
                "Already ate at a co-op today"
            } else if g.players[i].hp >= 100 {
                "Stand open · free daily meal when hurt"
            } else {
                let used = get(g, &served(s)) + 1;
                set(g, &served(s), used);
                set(g, &meal, today);
                g.players[i].hp = (g.players[i].hp + 20).min(100);
                "Hot lunch · refreshed"
            }
        } else if get(g, &kit) == 0 {
            [
                "Need frame kit · work another bench",
                "Need roof kit · work another bench",
                "Need stove kit · work another bench",
            ][state.max(0) as usize]
        } else {
            set(g, &kit, 0);
            let stage = state.max(0) + 1;
            set(g, &key, stage);
            [
                "Frame raised · next: roof",
                "Roof fitted · next: stove",
                "Stand open · daily hot meals",
            ][stage as usize - 1]
        }
    } else if s.kind == 1 && get(g, &kit) == 0 && get(g, &supplies(s)) > 0 {
        let stock = supplies(s);
        let left = get(g, &stock) - 1;
        set(g, &stock, left);
        set(g, &kit, 1);
        "Unpacked delivery · kit for striped food stand"
    } else if state >= today {
        "Shift covered · try another bench"
    } else if shift(world::neighborhood(s.kiosk), env::minutes(g.tick)).wait(g.tick) != 0 {
        "Missed cue · press E on green"
    } else {
        set(g, &key, today);
        g.players[i].cash = g.players[i].cash.saturating_add(3);
        let target = SITES
            .values()
            .flatten()
            .filter(|t| t.kind == 0 && (get(g, &address(**t)) < 3 || empty(g, **t)))
            .map(|t| t.kiosk)
            .min_by(|a, b| s.kiosk.dist(*a).total_cmp(&s.kiosk.dist(*b)));
        if let Some(q) = target {
            let p = s.kiosk;
            let yaw = (q.x - p.x).atan2(q.z - p.z);
            let dir = (yaw / std::f32::consts::FRAC_PI_4).round() as i32;
            let compass = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][dir.rem_euclid(8) as usize];
            let reward = if get(g, &kit) == 0 {
                "$3 + kit"
            } else {
                "$3 · kit held"
            };
            set(g, &kit, 1);
            g.players[i].say(
                g.tick,
                format!("{reward} · striped stand {compass} {:.0}m", p.dist(q)),
            );
            return;
        }
        "$3 · all stands open"
    };
    g.players[i].say(g.tick, text);
}

pub(super) fn draw(g: &Game, s: Site, out: &mut Vec<Block>) {
    let state = get(g, &address(s));
    let mut part = |y, z, w, h, d, color| {
        out.push(Block::part(
            s.kiosk,
            Pos::new(0., y, z),
            Pos::new(w, h, d),
            color,
            s.yaw,
            0.,
            0.,
        ));
    };
    if s.kind != 0 {
        if s.kind == 1 && get(g, &supplies(s)) > 0 {
            part(0.75, 1., 0.42, 0.42, 0.42, 0xd4ad72);
        }
        if state <= crate::places::day(g.tick) {
            let job = shift(world::neighborhood(s.kiosk), env::minutes(g.tick));
            part(0.71, 1.6, 0.44, 0.36, 0.78, job.color);
            let light = if job.wait(g.tick) == 0 {
                0x49ff77
            } else {
                0xcc4433
            };
            part(1., 1.6, 0.29, 0.22, 0.29, light);
        }
        return;
    }
    for z in [1., 2.2] {
        part(0.68, z, 0.46, 0.3, 0.22, 0xef6338);
        part(0.69, z, 0.48, 0.09, 0.24, 0xfff2cd);
        if state >= 1 {
            part(1.46, z, 0.1, 1.3, 0.1, 0x715346);
        }
    }
    if state >= 2 {
        part(2.15, 1.6, 0.52, 0.12, 1.5, 0xef6338);
    }
    if state >= 3 {
        part(0.79, 1.6, 0.5, 0.52, 0.94, 0x294b53);
        if !empty(g, s) {
            part(1.15, 1.6, 0.34, 0.2, 0.38, 0xffd76a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(g: &mut Game, i: usize, s: Site) {
        let (sin, cos) = s.yaw.sin_cos();
        g.players[i].pos = Pos::new(s.kiosk.x + sin, s.kiosk.y, s.kiosk.z + cos);
        assert!(street_ride(
            g,
            i,
            Input {
                action: 'e',
                ..Default::default()
            }
        ));
    }

    #[test]
    fn district_windows_and_signal_edges() {
        assert_eq!(shift("Chinatown", 1019).task, "weigh tea");
        assert_eq!(shift("Chinatown", 1020).task, "steam buns");
        let sport = shift("University", 540);
        assert_eq!(sport.wait(29), 0);
        assert_eq!(sport.wait(30), 45);
        assert_eq!(sport.wait(75), 0);
        assert_ne!(shift("Docklands", 540).wait(75), 0);
    }

    #[test]
    fn only_one_builder_can_take_the_delivered_kit() {
        let mut g = crate::fresh(2);
        let s = *SITES.values().flatten().find(|s| s.kind == 1).unwrap();
        set(&mut g, &address(s), 1);
        set(&mut g, &supplies(s), 1);
        press(&mut g, 0, s);
        press(&mut g, 1, s);
        assert_eq!(get(&g, &supplies(s)), 0);
        assert_eq!(get(&g, "jobs:0:stand-kit"), 1);
        assert_eq!(get(&g, "jobs:1:stand-kit"), 0);
    }

    #[test]
    fn last_portion_and_delivery_refill_survive_reload() {
        let mut g = crate::fresh(2);
        let stand = *SITES.values().flatten().find(|s| s.kind == 0).unwrap();
        let dock = *SITES.values().flatten().find(|s| s.kind == 1).unwrap();
        set(&mut g, &address(stand), 3);
        set(&mut g, &supplies(dock), 1);
        for p in &mut g.players {
            p.hp = 30;
        }
        for _ in 0..PORTIONS {
            g.tick += DAY;
            press(&mut g, 0, stand);
            press(&mut g, 0, stand);
        }
        assert_eq!(g.players[0].hp, 90);
        assert!(empty(&g, stand));
        let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        press(&mut g, 1, stand);
        assert_eq!(g.players[1].hp, 30);
        assert_eq!(get(&g, "jobs:1:meal"), 0);
        press(&mut g, 0, dock);
        press(&mut g, 0, stand);
        assert_eq!(get(&g, &supplies(dock)), 0);
        assert_eq!(get(&g, "jobs:0:stand-kit"), 0);
        press(&mut g, 0, stand);
        assert_eq!(get(&g, &served(stand)), 0);
        press(&mut g, 1, stand);
        assert_eq!(g.players[1].hp, 50);
        assert_eq!(get(&g, &served(stand)), 1);
    }

    #[test]
    fn bench_shifts_build_shared_stand_and_feed_visitors() {
        let mut g = crate::fresh(2);
        let mut sites = SITES.values().flatten().copied();
        let stand = sites.clone().find(|s| s.kind == 0).unwrap();
        let mut jobs = sites.by_ref().filter(|s| !s.garage() && s.kind != 0);
        let cash = g.players[0].cash;
        let other = g.players[1].cash;
        let pieces = |g: &Game| {
            let mut out = Vec::new();
            draw(g, stand, &mut out);
            out.len()
        };
        let mut count = pieces(&g);
        press(&mut g, 0, stand);
        assert_eq!(get(&g, &address(stand)), 0);
        for stage in 1..=3 {
            let job = jobs.next().unwrap();
            let period = shift(world::neighborhood(job.kiosk), env::minutes(g.tick)).period;
            g.tick = g.tick.div_ceil(period) * period + 30;
            press(&mut g, 0, job);
            assert_eq!(get(&g, &address(job)), 0);
            g.tick += shift(world::neighborhood(job.kiosk), env::minutes(g.tick)).wait(g.tick);
            press(&mut g, 0, job);
            press(&mut g, 1, job);
            assert_eq!(g.players[1].cash, other);
            assert_eq!(g.players[0].cash, cash + stage * 3);
            press(&mut g, 0, stand);
            press(&mut g, 0, stand);
            assert_eq!(get(&g, &address(stand)), stage);
            assert!(pieces(&g) > count);
            count = pieces(&g);
        }
        g.players[1].hp = 40;
        press(&mut g, 1, stand);
        press(&mut g, 1, stand);
        assert_eq!(g.players[1].hp, 60);
        g.tick += DAY;
        press(&mut g, 1, stand);
        assert_eq!(g.players[1].hp, 80);
    }
}
