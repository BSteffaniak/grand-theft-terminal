//! Authoritative street rules. Player.job is also the persisted contract stage.
use crate::model::{Block, Car, Game, Player, Pos};
use crate::world::{district, height, spawn};

const HZ: u64 = 30;
const PRICE: i32 = 350;
const DEED: i32 = 750;
const MENU: &[&str] = &[
    "Ice run",
    "Taxi",
    "Circuit",
    "Boost",
    "Rail mail",
    "Crew",
    "Pixel Pop",
    "Relay",
    "Duel",
];

fn street(x: f32, z: f32) -> Pos {
    Pos::new(x, height(x, z), z)
}
fn near(a: Pos, b: Pos, r: f32) -> bool {
    a.dist(b) <= r && (a.y - b.y).abs() < 4.0
}
fn junction(p: Pos) -> Pos {
    street((p.x / 80.).round() * 80., (p.z / 80.).round() * 80.)
}
fn curb(p: Pos) -> Pos {
    let j = junction(p);
    if (p.x - j.x).abs() < (p.z - j.z).abs() {
        street(j.x + 3., p.z)
    } else {
        street(p.x, j.z + 3.)
    }
}
fn nearest(g: &Game, i: usize) -> Option<usize> {
    let p = g.players[i].pos;
    g.cars
        .iter()
        .enumerate()
        .filter(|(_, c)| near(p, c.pos, 5.5))
        .min_by(|(_, a), (_, b)| p.dist(a.pos).total_cmp(&p.dist(b.pos)))
        .map(|(n, _)| n)
}
fn reserved(g: &Game, i: usize, n: usize) -> bool {
    g.players
        .iter()
        .enumerate()
        .any(|(s, p)| s != i && (p.car == Some(n) || p.owned.contains(&n)))
}
fn park(c: &mut Car, pos: Pos) {
    c.pos = pos;
    c.speed = 0.;
    c.traffic = false;
}
fn enter_exit(g: &mut Game, i: usize) {
    let t = g.tick;
    if let Some(n) = g.players[i].car {
        let c = &mut g.cars[n];
        if c.speed.abs() > 4. {
            return g.players[i].say(t, "Slow down to exit");
        }
        c.speed = 0.;
        let p = &mut g.players[i];
        p.car = None;
        p.pos = street(c.pos.x + 2. * c.yaw.cos(), c.pos.z - 2. * c.yaw.sin());
        if matches!(
            p.job.as_str(),
            "Fare" | "Gate 1" | "Gate 2" | "Finish" | "Getaway"
        ) {
            cancel(p);
            p.say(t, "Ride abandoned • J for another shift");
        }
        return;
    }
    let Some(n) = nearest(g, i) else {
        return g.players[i].say(t, "Move closer to a car");
    };
    if reserved(g, i, n) {
        return g.players[i].say(t, "Private or occupied");
    }
    let c = &mut g.cars[n];
    let p = &mut g.players[i];
    let stolen = c.traffic && !p.owned.contains(&n);
    c.traffic = false;
    c.speed = 0.;
    p.car = Some(n);
    p.pos = c.pos;
    p.yaw = c.yaw;
    if stolen {
        wanted(g, i, 2);
        g.players[i].say(t, "Hot ride! Lose the patrol • F pulse")
    } else {
        p.say(
            t,
            if p.owned.contains(&n) {
                "Your ride"
            } else {
                "Loaner • B to keep it"
            },
        )
    }
}
fn garage(g: &mut Game, i: usize, buy: bool) {
    let t = g.tick;
    let p = &g.players[i];
    if p.heat > 0 {
        return g.players[i].say(t, "Lose heat first");
    }
    if buy {
        let target = p.car.or_else(|| nearest(g, i));
        if let Some(n) = target
            && (reserved(g, i, n) || p.owned.contains(&n))
        {
            return g.players[i].say(t, "Already claimed");
        }
        if target.is_none() && !near(p.pos, curb(p.pos), 6.) {
            return g.players[i].say(t, "Find a street to receive your ride");
        }
        if p.cash < PRICE {
            return g.players[i].say(t, format!("Need ${PRICE} • J for work"));
        }
        let n = target.unwrap_or_else(|| {
            g.cars.push(Car {
                pos: curb(p.pos),
                color: 0xffac35,
                ..Car::default()
            });
            g.cars.len() - 1
        });
        let c = &mut g.cars[n];
        c.traffic = false;
        if p.car.is_none() {
            c.speed = 0.;
        }
        let p = &mut g.players[i];
        p.cash -= PRICE;
        p.owned.push(n);
        p.say(t, format!("Ride #{} • -${PRICE} • K recall", n + 1));
    } else {
        if p.car.is_some() {
            return g.players[i].say(t, "Exit to call garage");
        }
        let Some(&n) = p.owned.first() else {
            return g.players[i].say(t, format!("Garage empty • B buy ${PRICE}"));
        };
        if n >= g.cars.len() || reserved(g, i, n) {
            return g.players[i].say(t, "Ride unavailable");
        }
        let pos = curb(p.pos);
        if !near(p.pos, pos, 6.) {
            return g.players[i].say(t, "Find a street for garage delivery");
        }
        if g.cars
            .iter()
            .enumerate()
            .any(|(id, c)| id != n && near(c.pos, pos, 4.))
        {
            return g.players[i].say(t, "Curb blocked • move along street");
        }
        park(&mut g.cars[n], pos);
        let p = &mut g.players[i];
        p.owned.rotate_left(1);
        p.say(
            t,
            format!(
                "Ride #{} at curb • {:.0}m • K cycle",
                n + 1,
                p.pos.dist(pos)
            ),
        );
    }
}
fn property(g: &mut Game, i: usize) {
    let t = g.tick;
    let p = &g.players[i];
    if p.heat > 0 || p.car.is_some() {
        return g.players[i].say(t, "Home • on foot without heat");
    }
    if let Some(h) = p.home {
        let p = &mut g.players[i];
        if near(p.pos, h, 8.) {
            p.hp = 100;
            p.say(t, "Home • fully rested")
        } else {
            p.say(
                t,
                format!(
                    "Home • {} • {:.0}m • ΔX {:+.0} ΔZ {:+.0}",
                    district(h),
                    p.pos.dist(h),
                    h.x - p.pos.x,
                    h.z - p.pos.z
                ),
            )
        }
    } else {
        let h = curb(p.pos);
        if !near(p.pos, h, 8.) {
            return g.players[i].say(t, "Find a street to buy a flat");
        }
        if g.players
            .iter()
            .any(|q| q.home.is_some_and(|a| near(a, h, 12.)))
        {
            return g.players[i].say(t, "Lot taken");
        }
        let p = &mut g.players[i];
        if p.cash < DEED {
            return p.say(t, format!("Flat ${DEED} • earn $30 rent per job"));
        }
        p.cash -= DEED;
        p.home = Some(h);
        p.say(t, "Flat bought • H rest here • +$30/job");
    }
}

fn cancel(p: &mut Player) {
    p.job.clear();
    p.goal = None;
    p.job_start = 0;
}
fn cycle(g: &mut Game, i: usize) {
    let p = &mut g.players[i];
    let count = MENU.len() - usize::from(!g.pvp);
    let next = MENU
        .iter()
        .position(|&j| j == p.job)
        .map_or(0, |k| (k + 1) % count);
    cancel(p);
    p.job = MENU[next].into();
    p.job_start = g.tick;
    let a = junction(p.pos);
    p.goal = match p.job.as_str() {
        "Rail mail" => Some(street((a.x / 480.).round() * 480., 8.)),
        "Crew" | "Duel" | "Boost" => None,
        "Pixel Pop" => Some(street(a.x + 10., a.z)),
        _ => Some(a),
    };
    p.say(g.tick, format!("{} • J next • X cancel", p.job));
}
fn stage(p: &mut Player, name: &str, goal: Pos, t: u64) {
    p.job = name.into();
    p.goal = Some(goal);
    p.say(t, format!("{name} → {}", district(goal)));
}
fn limit(job: &str) -> u64 {
    match job {
        "Ice run" | "Taxi" | "Circuit" | "Rail mail" => 90,
        "Cold drop" => 55,
        "Fare" => 45,
        "Gate 1" | "Gate 2" | "Finish" => 40,
        "Getaway" => 30,
        "Express" => 150,
        "Pixel Pop" | "Pop 2" | "Pop 3" => 35,
        "Relay" | "Exchange" | "Anchor" => 90,
        _ => 0,
    }
}
fn pay(g: &mut Game, i: usize, base: i32) {
    let t = g.tick;
    let pos = g.players[i].pos;
    let mut crew = false;
    for (s, q) in g.players.iter_mut().enumerate() {
        if s != i && q.job == "Crew" && q.train.is_none() && near(q.pos, pos, 12.) {
            crew = true;
            let cut = base / 2;
            q.cash = q.cash.saturating_add(cut);
            q.score = q.score.saturating_add(1);
            q.say(t, format!("Crew assist +${cut}"));
        }
    }
    let p = &mut g.players[i];
    let amount = base + if crew { 40 } else { 0 } + if p.home.is_some() { 30 } else { 0 };
    p.cash = p.cash.saturating_add(amount);
    p.score = p.score.saturating_add(1);
    let label = if crew { "Crew bonus!" } else { "Complete!" };
    p.say(t, format!("{} • {label} +${amount} • J more", p.job));
    cancel(p);
}
fn gate(job: &str) -> bool {
    matches!(job, "Gate 1" | "Gate 2" | "Finish")
}
fn checkpoint(g: &mut Game, i: usize) {
    let t = g.tick;
    let p = &mut g.players[i];
    let Some(a) = p.goal else { return };
    let dir = if p.score.is_multiple_of(2) { 1. } else { -1. };
    let elapsed = t.saturating_sub(p.job_start) / HZ;
    if p.car.is_none()
        && (matches!(p.job.as_str(), "Taxi" | "Circuit" | "Fare" | "Getaway") || gate(&p.job))
    {
        return p.say(t, "Bring a car");
    }
    if MENU.contains(&p.job.as_str()) {
        p.job_start = t;
    }
    match p.job.as_str() {
        "Relay" => stage(p, "Exchange", street(a.x, a.z + 80. * dir), t),
        "Exchange" => {
            let partner = g
                .players
                .iter()
                .enumerate()
                .find(|(s, q)| {
                    *s != i && q.job == "Crew" && q.train.is_none() && near(q.pos, a, 8.)
                })
                .map(|(s, _)| s);
            if let Some(s) = partner {
                let finish = street(a.x + 80. * dir, a.z);
                // Transfer, don't clone, the last leg. The original runner can escort.
                let runner = &mut g.players[i];
                runner.goal = None;
                runner.job = "Crew".into();
                runner.say(t, "Baton passed! Escort for half pay");
                let anchor = &mut g.players[s];
                anchor.job_start = t;
                stage(anchor, "Anchor", finish, t);
            } else {
                g.players[i].say(t, "Bring a Crew partner to this gate");
            }
        }
        "Anchor" => pay(g, i, 360),
        "Ice run" => stage(p, "Cold drop", street(a.x + 80. * dir, a.z), t),
        "Rail mail" => stage(p, "Express", street(a.x + 480. * dir, a.z), t),
        "Taxi" => stage(p, "Fare", street(a.x + 160. * dir, a.z + 80.), t),
        "Circuit" => stage(p, "Gate 1", street(a.x + 160. * dir, a.z), t),
        "Gate 1" => stage(p, "Gate 2", street(a.x, a.z + 80.), t),
        "Gate 2" => stage(p, "Finish", street(a.x - 160. * dir, a.z), t),
        "Cold drop" => pay(g, i, if elapsed < 25 { 145 } else { 100 }),
        "Express" => pay(g, i, 315),
        "Fare" => pay(g, i, 180 + 2 * (45 - elapsed as i32)),
        "Finish" => pay(g, i, if elapsed < 25 { 320 } else { 235 }),
        "Getaway" => pay(g, i, 380),
        _ => (),
    }
}

// Patrol positions and the remaining ticks per star survive snapshots in changes.
fn patrol(g: &Game, i: usize) -> Pos {
    let p = g.players[i].pos;
    let coord = |axis: &str, default: f32| {
        g.changes
            .get(&format!("jobs:{i}:{axis}"))
            .map_or(default, |v| f32::from_bits(*v as u32))
    };
    street(coord("x", p.x), coord("z", p.z - 22.))
}
fn store(g: &mut Game, i: usize, a: Pos) {
    for (axis, value) in [("x", a.x), ("z", a.z)] {
        g.changes
            .insert(format!("jobs:{i}:{axis}"), value.to_bits() as i32);
    }
}
fn wanted(g: &mut Game, i: usize, stars: u32) {
    let p = &mut g.players[i];
    p.heat = (p.heat + stars).min(5);
    let a = p.pos;
    store(g, i, street(a.x, a.z - 22.));
    g.changes.insert(format!("jobs:{i}:clock"), 300);
}
fn recover(g: &mut Game, i: usize) {
    let p = &mut g.players[i];
    let fine = (p.heat as i32 * 35).min(p.cash.max(0));
    p.cash -= fine;
    if let Some(n) = p.car.take() {
        park(&mut g.cars[n], curb(p.pos));
    }
    let busted = p.heat > 0;
    let duel = p.job == "Duel";
    p.cooldown = 0;
    p.train = None;
    p.pos = p.home.unwrap_or_else(spawn);
    p.hp = 100;
    p.heat = 0;
    cancel(p);
    p.say(
        g.tick,
        if busted {
            format!("Busted • -${fine} • K recall owned ride")
        } else if duel {
            "Round over • restored to 100 HP • J rematch".into()
        } else {
            "Clinic • restored to 100 HP • no charge".into()
        },
    );
}
fn chase(g: &mut Game, i: usize) {
    let t = g.tick;
    let a = patrol(g, i);
    let p = &mut g.players[i];
    let d = a.dist(p.pos);
    let step = ((5. + p.heat as f32) / HZ as f32 / d.max(0.01)).min(1.);
    let b = street(a.x + (p.pos.x - a.x) * step, a.z + (p.pos.z - a.z) * step);
    if p.train.is_none() && near(b, p.pos, 3.) && t.is_multiple_of(HZ) {
        p.hp -= 10 + p.heat as i32 * 2;
        p.say(t, "Patrol tag! F pulse or keep moving");
    }
    let clock = g.changes.entry(format!("jobs:{i}:clock")).or_insert(300);
    *clock -= if d > 35. { 2 } else { 1 };
    if *clock <= 0 {
        p.heat -= 1;
        *clock = 300;
        if p.heat == 0 {
            p.say(t, "Patrol lost • all clear");
        }
    }
    store(g, i, b);
}
fn duelist(p: &Player) -> bool {
    p.job == "Duel"
        && p.heat == 0
        && p.car.is_none()
        && p.train.is_none()
        && p.pos.dist(spawn()) > 35.
}
fn action(g: &mut Game, i: usize) {
    let t = g.tick;
    let p = &g.players[i];
    if let Some(a) = p.goal.filter(|_| pop(&p.job) && p.heat == 0) {
        if t < p.cooldown || !near(p.pos, a, 16.) {
            return g.players[i].say(t, "Prism • recharge or get within 16m");
        }
        flash(g, i, a, 0xff55da);
        let p = &mut g.players[i];
        p.cooldown = t + 15;
        return match p.job.as_str() {
            "Pixel Pop" => stage(p, "Pop 2", street(a.x - 10., a.z + 24.), t),
            "Pop 2" => stage(p, "Pop 3", street(a.x, a.z + 28.), t),
            _ => pay(g, i, 120),
        };
    }
    if !pop(&p.job) && p.goal.is_some_and(|a| near(p.pos, a, 8.)) {
        return checkpoint(g, i);
    }
    if p.job == "Boost" {
        if p.car.is_none_or(|n| p.owned.contains(&n)) {
            return g.players[i].say(t, "Find a non-owned ride • E then F");
        }
        let a = junction(p.pos);
        let p = &mut g.players[i];
        p.job_start = t;
        stage(p, "Getaway", street(a.x + 160., a.z - 80.), t);
        wanted(g, i, 3);
        return;
    }
    if t < p.cooldown {
        return;
    }
    if p.heat > 0 {
        let a = patrol(g, i);
        if !near(a, p.pos, 15.) {
            return g.players[i].say(t, "Patrol outside pulse range");
        }
        let b = p.pos;
        let d = a.dist(b).max(0.1);
        store(
            g,
            i,
            street(
                a.x + (a.x - b.x) * 18. / d,
                a.z + if d <= 0.1 { 18. } else { (a.z - b.z) * 18. / d },
            ),
        );
        flash(g, i, a, 0x48efff);
        let p = &mut g.players[i];
        p.cooldown = t + 90;
        p.say(t, "Prism burst! Patrol repelled • 3s recharge");
        return;
    }
    if p.job == "Crew" {
        let ally = g
            .players
            .iter()
            .enumerate()
            .filter(|(s, q)| {
                *s != i
                    && q.job != "Duel"
                    && q.hp > 0
                    && q.hp < 100
                    && q.train.is_none()
                    && near(p.pos, q.pos, 8.)
            })
            .min_by_key(|(_, q)| q.hp)
            .map(|(s, _)| s);
        let Some(s) = ally else {
            return g.players[i].say(t, "No injured teammate within 8m");
        };
        let pos = g.players[s].pos;
        flash(g, i, pos, 0x45ff97);
        let q = &mut g.players[s];
        let gain = 30.min(100 - q.hp);
        q.hp += gain;
        q.say(t, format!("Crew restore +{gain} HP"));
        let p = &mut g.players[i];
        p.cooldown = t + 5 * HZ;
        return p.say(t, format!("Mint Pixel +{gain} HP • recharge 5s"));
    }
    if g.pvp && duelist(p) {
        let target = g
            .players
            .iter()
            .enumerate()
            .filter(|(s, q)| *s != i && duelist(q) && near(q.pos, p.pos, 14.))
            .min_by(|(_, a), (_, b)| p.pos.dist(a.pos).total_cmp(&p.pos.dist(b.pos)))
            .map(|(s, _)| s);
        let Some(s) = target else {
            return g.players[i].say(t, "No consenting player nearby");
        };
        let pos = g.players[s].pos;
        flash(g, i, pos, 0xff55da);
        let q = &mut g.players[s];
        q.hp -= 25;
        q.say(t, "Duel tag -25 • X leave");
        let win = q.hp <= 0;
        if win {
            recover(g, s);
        }
        let p = &mut g.players[i];
        p.cooldown = t + 24;
        if win {
            p.score = p.score.saturating_add(1);
            p.say(t, "Duel won • +1")
        } else {
            p.say(t, "Prism • -25 HP")
        }
    } else {
        let hint = prompt(g, i);
        g.players[i].say(t, hint);
    }
}

pub fn act(g: &mut Game, i: usize, action_key: char) {
    let Some(p) = g.players.get_mut(i) else {
        return;
    };
    let t = g.tick;
    if let Some(life) = g.changes.get_mut(&format!("jobs:{i}:burst")) {
        *life = (*life - 1).max(0);
    }
    let seconds = limit(&p.job);
    if seconds > 0 && t.saturating_sub(p.job_start) >= seconds * HZ {
        cancel(p);
        p.say(t, "Window missed • J retry");
    }
    if p.job == "Duel" && !g.pvp {
        cancel(p);
    }
    if p.heat > 0 {
        chase(g, i);
    }
    let p = &mut g.players[i];
    if p.hp <= 0 {
        return recover(g, i);
    }
    if p.heat == 0 && p.job != "Duel" && t.is_multiple_of(HZ) {
        p.hp = (p.hp + 2).min(100);
    }
    if action_key == 'x' {
        cancel(p);
        return p.say(t, "Free roam");
    }
    if action_key == 'j' {
        return cycle(g, i);
    }
    if p.train.is_some() {
        return;
    }
    if gate(&p.job) && p.goal.is_some_and(|a| near(p.pos, a, 8.)) {
        return checkpoint(g, i);
    }
    match action_key {
        'e' => enter_exit(g, i),
        'f' => action(g, i),
        'b' => garage(g, i, true),
        'k' => garage(g, i, false),
        'h' => property(g, i),
        _ => (),
    }
}

pub fn prompt(g: &Game, i: usize) -> String {
    let Some(p) = g.players.get(i) else {
        return String::new();
    };
    if let Some(a) = p.goal {
        let left = limit(&p.job).saturating_sub(g.tick.saturating_sub(p.job_start) / HZ);
        let instruction = match p.job.as_str() {
            "Taxi" | "Circuit" if p.car.is_none() => "Need car",
            j if pop(j) => "F Prism ≤16m",
            "Exchange" => "F + Crew",
            j if gate(j) => "Drive through",
            _ if p.train.is_some() => "Exit at stop",
            _ => "F",
        };
        return format!(
            "{} {left}s • {instruction} {:.0}m ΔX{:+.0} Z{:+.0}",
            p.job,
            p.pos.dist(a),
            a.x - p.pos.x,
            a.z - p.pos.z
        );
    }
    if p.job == "Boost" {
        return "Boost • E borrow/steal • F start $380".into();
    }
    if p.heat > 0 {
        return format!(
            "Patrol {:.0}m • F pulse <15m • flee",
            patrol(g, i).dist(p.pos)
        );
    }
    if p.job == "Crew" {
        return "Crew • F heal 8m • escort 12m for half pay".into();
    }
    if p.job == "Duel" {
        return if duelist(p) {
            format!("Prism • F tag 14m • {} HP • X leave", p.hp)
        } else {
            "Duel • on foot 35m from spawn • X leave".into()
        };
    }
    if p.train.is_some() {
        return "J jobs • X cancel".into();
    }
    if p.car.is_some() {
        return "E exit • J shifts • B buy".into();
    }
    if let Some(n) = nearest(g, i) {
        return if reserved(g, i, n) {
            "Private ride"
        } else if g.cars[n].traffic {
            "E steal (+heat) • B buy $350"
        } else {
            "E drive • B buy $350"
        }
        .into();
    }
    "J jobs • B car $350 • K garage • H flat $750".into()
}

fn pop(job: &str) -> bool {
    matches!(job, "Pixel Pop" | "Pop 2" | "Pop 3")
}

// A fixed-size snapshot per seat keeps bursts visible after a target moves or resets.
fn flash(g: &mut Game, i: usize, end: Pos, color: i32) {
    let a = g.players[i].pos;
    for (k, v) in [a.x, a.y, a.z, end.x, end.y, end.z].into_iter().enumerate() {
        g.changes
            .insert(format!("jobs:{i}:fx{k}"), v.to_bits() as i32);
    }
    g.changes.insert(format!("jobs:{i}:tint"), color);
    g.changes.insert(format!("jobs:{i}:burst"), 12);
}
fn pixels(g: &Game, i: usize, out: &mut Vec<Block>) {
    let Some(&life) = g.changes.get(&format!("jobs:{i}:burst")) else {
        return;
    };
    if life <= 0 {
        return;
    }
    let read = |k| {
        f32::from_bits(
            g.changes
                .get(&format!("jobs:{i}:fx{k}"))
                .copied()
                .unwrap_or_default() as u32,
        )
    };
    let color = g.changes[&format!("jobs:{i}:tint")] as u32;
    let a = Pos::new(read(0), read(1) + 1.35, read(2));
    let b = Pos::new(read(3), read(4) + 1.35, read(5));
    let radius = 0.25 + (12 - life) as f32 * 0.085;
    for k in 0..8 {
        let theta = k as f32 * std::f32::consts::FRAC_PI_4;
        let (s, c) = theta.sin_cos();
        out.push(Block::new(
            Pos::new(b.x + c * radius, b.y + s * radius, b.z + c * radius),
            0.2,
            0.2,
            0.2,
            color,
        ));
        if life > 5 {
            let f = (k + 1) as f32 / 9.;
            out.push(Block::new(
                Pos::new(
                    a.x + (b.x - a.x) * f,
                    a.y + (b.y - a.y) * f,
                    a.z + (b.z - a.z) * f,
                ),
                0.18,
                0.18,
                0.18,
                if k % 2 == 0 { color } else { 0xffffff },
            ));
        }
    }
}
fn cruiser(a: Pos, target: Pos, t: u64, out: &mut Vec<Block>) {
    let yaw = (target.x - a.x).atan2(target.z - a.z);
    let (s, c) = yaw.sin_cos();
    let mut part = |x: f32, y: f32, z: f32, w, h, d, color| {
        let mut b = Block::new(
            Pos::new(a.x + c * x + s * z, a.y + y, a.z + c * z - s * x),
            w,
            h,
            d,
            color,
        );
        b.yaw = yaw;
        out.push(b);
    };
    part(0., 0.62, 0., 2., 0.7, 4.2, 0x182449);
    part(0., 1.22, -0.16, 1.72, 0.64, 2.18, 0x50789a);
    part(0., 1.56, -0.16, 1.8, 0.12, 2.28, 0xe1edff);
    for side in [-1., 1.] {
        part(side * 1.01, 0.8, 0., 0.05, 0.23, 3.9, 0xe1edff);
        part(side * 0.68, 0.72, 2.12, 0.46, 0.26, 0.1, 0xfff3a0);
        part(side * 0.68, 0.72, -2.12, 0.46, 0.26, 0.1, 0xff364f);
        for axle in [-1.32, 1.32] {
            part(side, 0.36, axle, 0.26, 0.72, 0.72, 0x121224);
        }
        part(
            side * 0.42,
            1.75,
            0.,
            0.78,
            0.24,
            0.46,
            if (side > 0.) == (t % 12 < 6) {
                0xff3855
            } else {
                0x449aff
            },
        );
    }
}

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let Some(p) = g.players.get(seat) else { return };
    for (marker, color) in [(p.goal, 0xffdd45), (p.home, 0x55ffbf)] {
        if let Some(a) = marker {
            for dx in [-4., 4.] {
                out.push(Block::new(
                    Pos::new(a.x + dx, a.y + 2.5, a.z),
                    0.2,
                    5.,
                    0.2,
                    color,
                ));
            }
            out.push(Block::new(
                Pos::new(a.x, a.y + 5.1, a.z),
                8.2,
                0.3,
                0.3,
                color,
            ));
        }
    }
    if let Some(a) = p.goal.filter(|_| pop(&p.job)) {
        let y = a.y + 1.35 + (g.tick as f32 * 0.12).sin() * 0.22;
        out.push(Block::new(Pos::new(a.x, y, a.z), 1.1, 1.1, 1.1, 0xff55da));
        out.push(Block::new(Pos::new(a.x, y, a.z), 1.55, 0.3, 1.55, 0xffed93));
    }
    for (i, q) in g.players.iter().enumerate() {
        pixels(g, i, out);
        // A hovering pixel familiar changes colour while its charge refills.
        if q.train.is_none()
            && q.pos.dist(p.pos) < 45.
            && (pop(&q.job) || q.job == "Crew" || q.heat > 0 || (g.pvp && duelist(q)))
        {
            let (s, c) = q.yaw.sin_cos();
            let lift = if q.car.is_some() { 2.1 } else { 1.42 };
            let tint = if g.tick < q.cooldown {
                0x716288
            } else if q.heat > 0 {
                0x48efff
            } else if q.job == "Crew" {
                0x45ff97
            } else {
                0xff55da
            };
            for (offset, width, color) in [
                (0., 0.38, tint),
                (0.23, 0.16, 0xffef99),
                (-0.23, 0.16, 0xffffff),
            ] {
                let mut pixel = Block::new(
                    Pos::new(
                        q.pos.x + c * 0.52 + s * 0.26,
                        q.pos.y + lift + offset,
                        q.pos.z - s * 0.52 + c * 0.26,
                    ),
                    width,
                    width,
                    width,
                    color,
                );
                pixel.yaw = q.yaw;
                out.push(pixel);
            }
        }
        if g.pvp && duelist(q) && duelist(p) && q.pos.dist(p.pos) < 18. {
            let width = q.hp as f32 / 100.;
            out.push(Block::new(
                Pos::new(q.pos.x, q.pos.y + 2.25, q.pos.z),
                width,
                0.13,
                0.18,
                if q.hp > 25 { 0x45ff97 } else { 0xff3855 },
            ));
        }
        if q.heat > 0 {
            cruiser(patrol(g, i), q.pos, g.tick, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        let pos = street(160., 0.);
        Game {
            players: vec![
                Player {
                    pos,
                    hp: 100,
                    ..Player::default()
                };
                2
            ],
            cars: vec![Car {
                pos,
                ..Car::default()
            }],
            ..Game::default()
        }
    }

    #[test]
    fn exclusive_purchase_and_recall() {
        let mut g = game();
        for p in &mut g.players {
            p.cash = PRICE;
        }
        act(&mut g, 0, 'b');
        act(&mut g, 1, 'b');
        act(&mut g, 1, 'e');
        assert_eq!(g.players[0].cash, 0);
        assert_eq!(g.players[1].cash, PRICE);
        assert_eq!(g.players[1].car, None);
        assert!(g.players[1].owned.is_empty());
        g.players[0].pos = street(320., 0.);
        act(&mut g, 0, 'k');
        act(&mut g, 0, 'e');
        assert_eq!(g.players[0].car, Some(0));
        assert_eq!(g.players[0].heat, 0);
    }

    #[test]
    fn delivery_can_change_modes_and_pays_once() {
        for mode in 0..3 {
            let mut g = game();
            act(&mut g, 0, 'j');
            act(&mut g, 0, 'f');
            if mode == 1 {
                act(&mut g, 0, 'e');
            }
            if mode == 2 {
                g.players[0].train = Some(0);
            }
            let end = g.players[0].goal.unwrap();
            g.players[0].pos = end;
            if mode == 2 {
                act(&mut g, 0, 'f');
                assert_eq!(g.players[0].cash, 0);
                g.players[0].train = None;
            }
            g.players[1].pos = end;
            g.players[1].job = "Crew".into();
            act(&mut g, 0, 'f');
            act(&mut g, 0, 'f');
            assert_eq!(g.players[0].cash, 185);
            assert_eq!(g.players[1].cash, 72);
            assert!(g.players[0].goal.is_none());
        }
    }

    #[test]
    fn pickup_expires_even_on_idle_tick() {
        let mut g = game();
        act(&mut g, 0, 'j');
        g.tick = 90 * HZ;
        act(&mut g, 0, '\0');
        assert!(g.players[0].job.is_empty());
        assert_eq!(g.players[0].cash, 0);
    }

    #[test]
    fn race_requires_car_and_all_gates() {
        let mut g = game();
        for _ in 0..3 {
            act(&mut g, 0, 'j');
        }
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, "Circuit");
        act(&mut g, 0, 'e');
        act(&mut g, 0, 'f');
        for expected in ["Gate 1", "Gate 2", "Finish"] {
            assert_eq!(g.players[0].job, expected);
            assert_eq!(g.players[0].cash, 0);
            let a = g.players[0].goal.unwrap();
            g.players[0].pos = a;
            g.cars[0].pos = a;
            g.tick += 5 * HZ;
            act(&mut g, 0, '\0');
        }
        assert_eq!(g.players[0].cash, 320);
    }

    #[test]
    fn theft_then_broke_recovery_or_escape() {
        let mut g = game();
        g.cars[0].traffic = true;
        act(&mut g, 0, 'e');
        assert_eq!(g.players[0].heat, 2);
        assert!(!g.cars[0].traffic);
        let mut escaped = g.clone();
        escaped.players[0].pos = street(480., 0.);
        for tick in 1..=300 {
            escaped.tick = tick;
            act(&mut escaped, 0, '\0');
        }
        assert_eq!(escaped.players[0].heat, 0);
        assert_eq!(escaped.players[0].car, Some(0));
        for tick in 1..=450 {
            g.tick = tick;
            act(&mut g, 0, '\0');
        }
        let p = &g.players[0];
        assert_eq!((p.hp, p.heat, p.cash, p.car), (100, 0, 0, None));
        assert_eq!(p.pos, spawn());
    }

    #[test]
    fn duel_needs_policy_and_two_consents() {
        let mut g = game();
        for p in &mut g.players {
            p.job = "Duel".into();
        }
        act(&mut g, 0, 'f');
        assert_eq!(g.players[1].hp, 100);
        g.pvp = true;
        g.players[0].job = "Duel".into();
        act(&mut g, 0, 'f');
        assert_eq!(g.players[1].hp, 75);
        act(&mut g, 1, 'x');
        g.tick = 30;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[1].hp, 75);
    }

    #[test]
    fn prism_stages_and_fades() {
        let mut g = game();
        for _ in 0..7 {
            act(&mut g, 0, 'j');
        }
        assert_eq!(g.players[0].job, "Pixel Pop");
        act(&mut g, 0, 'f');
        let mut v = vec![];
        pixels(&g, 0, &mut v);
        assert!(!v.is_empty());
        for tick in 1..=15 {
            g.tick = tick;
            act(&mut g, 0, '\0');
        }
        v.clear();
        pixels(&g, 0, &mut v);
        assert!(v.is_empty());
        for _ in 0..2 {
            let a = g.players[0].goal.unwrap();
            g.players[0].pos = a;
            act(&mut g, 0, 'f');
            g.tick += 15;
        }
        assert_eq!(g.players[0].cash, 120);
        assert_eq!(g.players[1].hp, 100);
    }
    #[test]
    fn relay_transfers_only_once() {
        let mut g = game();
        for _ in 0..8 {
            act(&mut g, 0, 'j');
        }
        act(&mut g, 0, 'f');
        let a = g.players[0].goal.unwrap();
        g.players[0].pos = a;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, "Exchange");
        g.players[1].job = "Crew".into();
        g.players[1].pos = a;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, "Crew");
        assert!(g.players[0].goal.is_none());
        let b = g.players[1].goal.unwrap();
        for p in &mut g.players {
            p.pos = b;
        }
        act(&mut g, 1, 'f');
        act(&mut g, 1, 'f');
        assert_eq!((g.players[0].cash, g.players[1].cash), (180, 400));
    }
    #[test]
    fn crew_restore_respects_cooldown_and_duels() {
        let mut g = game();
        g.players[0].job = "Crew".into();
        g.players[1].hp = 45;
        act(&mut g, 0, 'f');
        act(&mut g, 0, 'f');
        assert_eq!(g.players[1].hp, 75);
        g.tick = 151;
        g.players[1].job = "Duel".into();
        act(&mut g, 0, 'f');
        assert_eq!(g.players[1].hp, 75);
    }
    #[test]
    fn flat_is_exclusive_and_pays_rent() {
        let mut g = game();
        for p in &mut g.players {
            p.cash = DEED;
        }
        act(&mut g, 0, 'h');
        act(&mut g, 1, 'h');
        assert!(g.players[0].home.is_some());
        assert_eq!(g.players[1].cash, DEED);
        act(&mut g, 0, 'j');
        act(&mut g, 0, 'f');
        let end = g.players[0].goal.unwrap();
        g.players[0].pos = end;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].cash, 175);
    }
}
