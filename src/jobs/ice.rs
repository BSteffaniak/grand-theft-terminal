//! The ice works fills district orders. The two ledgers are public; manifests
//! and the optional second collection slip belong to individual seats.
use super::{Block, Game, HZ, Pos, cancel, crew, district, garage, leg, near, pay, stage};

pub(super) const PICKUP: &str = "Ice run";
pub(super) const DROP: &str = "Cold drop";
const DUE: u64 = 55 * HZ;
const MELT: u64 = 120 * HZ;
const VISIT: u64 = 60 * HZ;
const SHELF: i32 = 4;
const PLANT: i32 = 6;

fn key(i: usize, item: &str) -> String {
    format!("jobs:{i}:ice:{item}")
}

// One batch each minute of play, including while nobody is in the district.
// Keep a fixed number of keys; no catch-up loop after a calendar jump.
fn stock(g: &Game, point: Pos, source: bool) -> (String, i32) {
    let kind = if source { "works" } else { "market" };
    let k = format!("service/ice/{kind}/{}", district(point));
    let count = if source {
        supply(g, &k, PLANT, 3)
    } else {
        g.changes.get(&k).copied().unwrap_or(0).clamp(0, SHELF)
    };
    (k, count)
}

// Lantern and the works share a clock, not an inventory. Only transactions
// commit the batch, so drawing a prompt never changes the next refill.
pub(super) fn supply(g: &Game, k: &str, cap: i32, refill: i32) -> i32 {
    let count = g.changes.get(k).copied().unwrap_or(cap).clamp(0, cap);
    let now = batch(g);
    let last = g.changes.get(&format!("{k}/batch")).copied().unwrap_or(now);
    let cycles = now.saturating_sub(last).clamp(0, cap);
    (count + cycles * refill).min(cap)
}

pub(super) fn refill_in(g: &Game) -> u64 {
    (VISIT - g.tick % VISIT).div_ceil(HZ)
}

// The first drop establishes a public counter per district, not per runner.
// Later drops share that shelf without moving an approaching customer.
fn counter(g: &Game, k: &str) -> Option<Pos> {
    let coord = |axis| {
        g.changes
            .get(&format!("{k}/{axis}"))
            .map(|&v| f32::from_bits(v as u32))
    };
    Some(Pos::new(coord("x")?, coord("y")?, coord("z")?))
}

// Resolve before player transactions. No retroactive sales on a calendar jump;
// a missed visit (heat or empty shelf) is final even if restocked this tick.
fn arrivals(g: &mut Game) {
    if g.tick == 0 || !g.tick.is_multiple_of(VISIT) {
        return;
    }
    let now = batch(g);
    const PREFIX: &str = "service/ice/market/";
    let markets: Vec<_> = g
        .changes
        .range(PREFIX.to_owned()..)
        .take_while(|(k, _)| k.starts_with(PREFIX))
        .filter(|(k, _)| !k[PREFIX.len()..].contains('/'))
        .map(|(k, _)| k.clone())
        .collect();
    for k in markets {
        let receipt = format!("{k}/visit");
        if g.changes
            .get(&receipt)
            .is_some_and(|v| v.saturating_abs() >= now)
        {
            continue;
        }
        let scared = counter(g, &k).is_some_and(|at| {
            g.players
                .iter()
                .any(|p| p.heat > 0 && p.train.is_none() && near(p.pos, at, 16.))
        });
        let left = g.changes[&k].clamp(0, SHELF);
        let sold = !scared && left > 0;
        if sold {
            record(g, k, left - 1);
        }
        g.changes.insert(receipt, if sold { now } else { -now });
    }
}

fn customer(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    let phase = g.tick % VISIT;
    let arriving = phase >= VISIT - 4 * HZ;
    if !arriving && (phase > 4 * HZ || g.tick < VISIT) {
        return;
    }
    let k = format!("service/ice/market/{}", district(eye));
    let Some(at) = counter(g, &k).filter(|&at| near(eye, at, 60.)) else {
        return;
    };
    let visit = batch(g).saturating_add(i32::from(arriving));
    let receipt = g.changes.get(&format!("{k}/visit")).copied().unwrap_or(0);
    if !arriving && receipt.saturating_abs() != visit {
        return;
    }
    let steps = if arriving { VISIT - phase } else { phase };
    let feet = super::street(at.x, at.z - 1. - steps as f32 / HZ as f32 * 1.5);
    let yaw = if arriving { 0. } else { std::f32::consts::PI };
    let gait = (g.tick % HZ) as f32 * std::f32::consts::TAU / HZ as f32;
    crate::people::person(
        out,
        feet,
        yaw,
        370_000 + visit as u32 % 100,
        gait,
        true,
        true,
    );
    if !arriving && receipt == visit {
        out.push(Block::part(
            feet,
            Pos::new(0.34, 0.94, 0.16),
            Pos::new(0.14, 0.23, 0.14),
            0x83e8ff,
            yaw,
            0.,
            0.,
        ));
    }
}

// A cart can sell an iced drink with each tray. Both automatic customers
// and player sales draw down the same district stock.
pub(super) fn drinks(g: &Game, shop: Pos, trays: i32) -> i32 {
    stock(g, shop, false).1.min(trays)
}
pub(super) fn serve(g: &mut Game, shop: Pos, trays: i32) -> i32 {
    let (k, left) = stock(g, shop, false);
    let sold = left.min(trays);
    if sold > 0 {
        record(g, k, left - sold);
    }
    sold
}
fn batch(g: &Game) -> i32 {
    (g.tick / VISIT).min(i32::MAX as u64) as i32
}
pub(super) fn record(g: &mut Game, k: String, amount: i32) {
    let now = batch(g);
    g.changes.insert(format!("{k}/batch"), now);
    g.changes.insert(k, amount);
}
fn cargo(g: &Game, i: usize) -> i32 {
    g.changes
        .get(&key(i, "cases"))
        .copied()
        .unwrap_or(0)
        .clamp(0, 3)
}
// Derive spoilage from the original manifest so retries and reloads never
// halve an already reduced load.
fn usable(g: &Game, i: usize) -> i32 {
    let age = g.tick.saturating_sub(g.players[i].job_start);
    let loaded = cargo(g, i);
    if age >= MELT {
        0
    } else if age >= DUE {
        (loaded + 1) / 2
    } else {
        loaded
    }
}
fn capacity(g: &Game, i: usize) -> i32 {
    let p = &g.players[i];
    match p.car {
        Some(n) if p.owned.contains(&n) => 3,
        Some(_) => 2,
        None => 1,
    }
}
fn clear(g: &mut Game, i: usize) {
    for item in ["cases", "x", "y", "z", "second"] {
        g.changes.remove(&key(i, item));
    }
}
fn origin(g: &Game, i: usize) -> Option<Pos> {
    let coord = |axis| {
        g.changes
            .get(&key(i, axis))
            .map(|&v| f32::from_bits(v as u32))
    };
    Some(Pos::new(coord("x")?, coord("y")?, coord("z")?))
}

pub(super) fn abandon(g: &mut Game, i: usize) {
    if g.players[i].job == DROP {
        // An unused fresh shipment goes back to the works, never to the buyer.
        if g.tick.saturating_sub(g.players[i].job_start) < DUE
            && let Some(a) = origin(g, i)
        {
            let (k, left) = stock(g, a, true);
            let units = cargo(g, i);
            record(g, k, (left + units).min(PLANT));
        }
        clear(g, i);
    }
}
pub(super) fn advance(g: &mut Game, i: usize) {
    if i == 0 {
        arrivals(g);
    }
    let p = &g.players[i];
    if p.job != DROP {
        return;
    }
    let age = g.tick.saturating_sub(p.job_start);
    if age >= MELT || cargo(g, i) == 0 || p.goal.is_none() || p.job_start > g.tick {
        clear(g, i);
        let p = &mut g.players[i];
        cancel(p);
        p.say(
            g.tick,
            if age >= MELT {
                "Ice melted • J for a fresh order"
            } else {
                "Missing cargo • J reload"
            },
        );
    } else if age == DUE {
        g.players[i].say(g.tick, "Ice thawing • F salvage by 120s at reduced pay");
    }
}
pub(super) fn dismount(g: &mut Game, i: usize) {
    if g.players[i].job == DROP && cargo(g, i) > 1 {
        g.changes.insert(key(i, "cases"), 1);
        g.players[i].say(g.tick, "On foot • kept 1 ice case • excess spoiled");
    }
}
fn load(g: &mut Game, i: usize, a: Pos, b: Pos, start: u64, second: bool) {
    if g.players[i].heat > 0 {
        return g.players[i].say(g.tick, "Lose heat before loading ice");
    }
    let (k, left) = stock(g, a, true);
    let units = capacity(g, i).min(left);
    if units > 1 && garage::worn(g, i).is_some() {
        return g.players[i].say(g.tick, "Stop • B repair or carry one on foot");
    }
    if units == 0 {
        let next = refill_in(g);
        return g.players[i].say(g.tick, format!("Ice works empty • +3 in {next}s"));
    }
    if stock(g, b, false).1 == SHELF {
        return g.players[i].say(
            g.tick,
            "Market full • try another district or wait for sales",
        );
    }
    record(g, k, left - units);
    for (axis, v) in [("x", a.x), ("y", a.y), ("z", a.z)] {
        g.changes.insert(key(i, axis), v.to_bits() as i32);
    }
    g.changes.insert(key(i, "cases"), units);
    if second {
        g.changes.insert(key(i, "second"), 1);
    }
    // The helper joins the existing clock, never a fresh 55 seconds.
    let remaining = DUE
        .saturating_sub(g.tick.saturating_sub(start))
        .div_ceil(HZ);
    let p = &mut g.players[i];
    p.job_start = start;
    stage(p, DROP, b, g.tick);
    p.say(
        g.tick,
        format!(
            "Ice ×{units} → {} • due {remaining}s • carry 1 on foot",
            district(b)
        ),
    );
}
pub(super) fn pickup(g: &mut Game, i: usize, a: Pos, dir: f32) {
    let b = leg(a, 80. * dir);
    let t = g.tick;
    if a.dist(b) <= 16. {
        return g.players[i].say(g.tick, "Short spur • find a longer road");
    }
    load(g, i, a, b, t, false);
    if g.players[i].job == DROP
        && let Some(s) = crew::partner(g, i)
        && crew::compatible(g, i, s)
        && g.players[s].job == "Crew"
    {
        g.players[s].say(
            g.tick,
            "K at ice works for second load • or escort to gold gate",
        );
    }
}
// A single optional manifest, not another copy of the runner's freight. The
// helper must collect at the same works and inherits the original deadline.
pub(super) fn collect(g: &mut Game, i: usize) -> bool {
    let Some(s) = crew::partner(g, i) else {
        return false;
    };
    let q = &g.players[s];
    if q.job != DROP || !crew::compatible(g, i, s) || g.changes.contains_key(&key(s, "second")) {
        return false;
    }
    let (Some(a), Some(b)) = (origin(g, s), q.goal) else {
        return false;
    };
    let start = q.job_start;
    if g.tick.saturating_sub(start) >= DUE {
        return false;
    }
    if !near(g.players[i].pos, a, 8.) || g.players[i].heat > 0 {
        let p = &mut g.players[i];
        p.say(
            g.tick,
            format!(
                "K collect without heat at works • ΔX{:+.0} Z{:+.0}",
                a.x - p.pos.x,
                a.z - p.pos.z
            ),
        );
        return true;
    }
    load(g, i, a, b, start, true);
    if g.players[i].job == DROP {
        g.changes.insert(key(s, "second"), 1);
    }
    true
}

pub(super) fn deliver(g: &mut Game, i: usize, b: Pos, elapsed: u64) {
    if g.players[i].heat > 0 {
        return g.players[i].say(g.tick, "Lose heat before selling ice");
    }
    let (k, shelf) = stock(g, b, false);
    let loaded = cargo(g, i);
    let late = elapsed >= DUE / HZ;
    let accepted = usable(g, i).min(SHELF - shelf);
    if accepted == 0 {
        let exit = if late { "discard" } else { "return" };
        return g.players[i].say(g.tick, format!("Market full • wait for sales or X {exit}"));
    }
    let base = if late {
        35 * accepted
    } else {
        (if elapsed < 25 { 145 } else { 100 }) + (accepted - 1) * 70
    };
    if counter(g, &k).is_none() {
        for (axis, v) in [("x", b.x), ("y", b.y), ("z", b.z)] {
            g.changes.insert(format!("{k}/{axis}"), v.to_bits() as i32);
        }
    }
    // A new stand cannot sell to a customer who already arrived.
    if g.tick.is_multiple_of(VISIT) {
        let now = batch(g);
        g.changes.entry(format!("{k}/visit")).or_insert(-now);
    }
    record(g, k, shelf + accepted);
    if loaded > 1 {
        garage::haul(g, i);
    }
    let split = g.changes.contains_key(&key(i, "second"));
    clear(g, i);
    let before = g.players[i].cash;
    let released = !late && loaded == 1 && garage::earn_release(g, i);
    if split {
        // Both slips chose hauling instead of escort. Switching back to Crew
        // after the first sale must not earn another cut on the second.
        let p = &mut g.players[i];
        let amount = base + if p.home.is_some() { 30 } else { 0 };
        p.cash = p.cash.saturating_add(amount);
        p.score = p.score.saturating_add(1);
        cancel(p);
    } else {
        pay(g, i, base);
    }
    let p = &mut g.players[i];
    let label = if late {
        "Late salvage"
    } else if accepted < loaded {
        "Partial"
    } else {
        "Fresh"
    };
    p.say(
        g.tick,
        format!(
            "{label} {accepted}/{loaded} • stock {}/{SHELF} • +${}",
            shelf + accepted,
            p.cash - before
        ),
    );
    if released {
        p.msg.push_str(" • K free release");
    }
}
pub(super) fn prompt(g: &Game, i: usize, a: Pos) -> String {
    let p = &g.players[i];
    let age = g.tick.saturating_sub(p.job_start) / HZ;
    let task = if p.heat > 0 {
        format!("Ice • lose heat • {age}s elapsed")
    } else if p.job == PICKUP {
        let available = stock(g, a, true).1;
        format!(
            "Ice {}s • F load {}/{} • refill {}s • car 2–3",
            90u64.saturating_sub(age),
            capacity(g, i).min(available),
            available,
            refill_in(g)
        )
    } else {
        let room = SHELF - stock(g, a, false).1;
        let (label, left) = if age < 55 {
            ("due", 55 - age)
        } else {
            ("late", 120u64.saturating_sub(age))
        };
        let next = refill_in(g);
        format!(
            "Ice ×{} {label} {left}s • F sell • room {room} • buyer {next}s",
            usable(g, i)
        )
    };
    format!(
        "{task} • {:.0}m ΔX{:+.0} Z{:+.0}",
        p.pos.dist(a),
        a.x - p.pos.x,
        a.z - p.pos.z
    )
}
pub(super) fn blocks(g: &Game, i: usize, out: &mut Vec<Block>) {
    let p = &g.players[i];
    super::business::blocks(g, i, out);
    customer(g, p.pos, out);
    if p.job != DROP || p.train.is_some() {
        return;
    }
    let color = if g.tick.saturating_sub(p.job_start) < DUE {
        0x83e8ff
    } else {
        0xe6aa67
    };
    for n in 0..usable(g, i) {
        out.push(Block::part(
            p.pos,
            Pos::new(
                0.,
                if p.car.is_some() { 1.65 } else { 1.15 },
                if p.car.is_some() {
                    n as f32 * 0.55 - 0.55
                } else {
                    -0.38
                },
            ),
            Pos::new(0.44, 0.36, 0.45),
            color,
            p.yaw,
            0.,
            0.,
        ));
    }
}
