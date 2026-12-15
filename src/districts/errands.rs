//! One public walk-up place beside (not in) each scheduled NPC party.
//! Amber claims the turn; follow the live markers for the current program.
//! Only the authority samples feet. A private receipt limits repeat payouts.
use super::*;
use life::Activity::*;
mod street;
use street::Round;

const STEP: u64 = 6;
const CLAIM: i32 = 10; // two seconds at five samples per second
const AMBER: u32 = 0xffb332;
const MINT: u32 = 0x46f2c3;

struct Turn {
    name: &'static str,
    finish: &'static str,
    seconds: i32,
    pay: i32,
    meal: bool,
}

fn turn(p: &Program) -> Option<Turn> {
    let (name, finish, seconds, pay) = match (p.site.kind, p.activity()) {
        (Rise, Dinner) => ("hot cart", "serve oven loaf", 4, 0),
        (Rise, Train) => ("late edition", "board east at Salt Exchange", 1, 8),
        (Lantern, Load) if p.stock == 0 => ("tea unloading", "shelve tea", 3, 5),
        (Campus, Practice) => ("team practice", "touch mint then sprint back", 1, 0),
        (Rise, Trade) => ("paper round", "stock rack", 3, 4),
        (Lantern, Trade) => ("tea wholesale", "stack tea", 4, 6),
        (Lantern, Lunch | Dinner) => ("tea tray", "share tea", 4, 0),
        (Marble, Lunch) => ("cafe tray", "take lunch", 5, 0),
        (Italy, Dinner) => ("family table", "share supper", 5, 0),
        (Guild, Bell) => ("bell procession", "ring response", 2, 3),
        (Guild, Fair) => ("busker fair", "play chorus", 5, 7),
        (Exchange, Shift) => ("office mail", "sort letters", 3, 5),
        (Campus, Study) => ("library book", "read", 8, 0),
        (Campus | School, Class) => ("class change", "return books", 3, 3),
        (Works, Shift) => ("gate ledger", "log handoff", 4, 6),
        (Garden | School, Pickup) => ("school crossing", "marshal line", 4, 4),
        (Campus | Garden | School, Games) => ("shuttle run", "tag goal", 1, 5),
        (Divide, Load) => ("lodge porter", "drop luggage", 3, 6),
        (Divide, Trade) => ("quarry samples", "sort stone", 4, 6),
        (Garden, Load) => ("farm delivery", "unpack produce", 3, 5),
        (Arcade, Trade) => ("market dispatch", "weigh parcels", 3, 4),
        (Exchange, Lunch) => ("lobby lunch", "share lunch", 4, 0),
        (Guild, Load) => ("fair setup", "set out stools", 3, 4),
        (Workshop, Trade) if p.indoor().is_some() => ("repair counter", "take tools inside", 4, 5),
        (_, Sweep | Clean) => ("cleanup", "bag litter", 4, 6),
        _ => return None,
    };
    Some(Turn {
        name,
        finish,
        seconds,
        pay,
        meal: matches!(p.activity(), Lunch | Dinner),
    })
}

fn mark(p: &Program, end: bool) -> Pos {
    match (p.site.kind, p.activity(), end) {
        (Rise, Train, true) => return ground(0., 6.),
        (Rise, Dinner, _) => return p.site.point(if end { -3.2 } else { 3.2 }, 3.65),
        (Lantern, Load, false) => return p.site.point(8.35, 4.),
        _ => (),
    }
    if end && p.site.kind == Workshop {
        // One metre across the tray from the mechanic, through the centre door.
        return p.site.point(0.55, -4.25);
    }
    let (x, d) = match p.activity() {
        Games | Practice => (6.9, 3.1),
        Study => (3.3, 1.85),
        Lunch | Dinner => (2.25, 4.55),
        _ => (3.2, 3.65),
    };
    // The newspaper rack is on the west half of the apron.
    p.site
        .point(if end == (p.site.kind == Rise) { -x } else { x }, d)
}

fn eligible(g: &Game, i: usize, s: Site) -> bool {
    let Some(a) = g.players.get(i) else {
        return false;
    };
    s.nearby(a.pos)
        && a.car.is_none()
        && a.train.is_none()
        && !a.perched
        && !a.gait.airborne
        && a.job.is_empty()
        && (a.pos.y - world::height(a.pos.x, a.pos.z)).abs() < 0.6
        && (s.kind == Workshop || !world::inside(a.pos))
        && !g.changes.contains_key(&format!("places:{i}:jade"))
        && !g.changes.contains_key(&format!("service/ferry/{i}"))
}

// Late bundles can cross a Ridge headway, but never midnight. Only the
// train occupied through normal boarding counts, not feet on the platform.
fn available(p: &Program) -> u32 {
    if p.activity() == Train {
        1440 * 450 - p.time.now
    } else {
        p.ticks_left()
    }
}
fn load_blocked(g: &Game, p: &Program) -> bool {
    p.site.kind == Lantern && p.activity() == Load && !life::bay_clear(g, p.site)
}
fn boarded(g: &Game, i: usize) -> bool {
    g.players
        .get(i)
        .and_then(|a| a.train)
        .and_then(|id| transit::ridge_event(g.tick, id))
        .is_some_and(|(start, from, to, _)| from == 0. && to > 0. && g.tick - start < 300)
}
fn stopped(g: &Game, i: usize, target: Pos) -> bool {
    let a = &g.players[i];
    !a.moving && a.pos.dist(target) < 0.94 && (a.pos.y - target.y).abs() < 0.65
}

fn receipt(p: &Program, i: usize) -> String {
    format!(
        "places:{i}:court:{}:{}",
        p.site.kind as u32,
        p.activity() as u32
    )
}

struct Keys {
    owner: String,
    progress: String,
    until: String,
}
impl Keys {
    fn new(s: Site) -> Self {
        let prefix = format!("service/district/court/{}", s.kind as u32);
        Self {
            owner: format!("{prefix}/seat"),
            progress: format!("{prefix}/step"),
            until: format!("{prefix}/end"),
        }
    }
    fn clear(&self, g: &mut Game) {
        g.changes.remove(&self.owner);
        g.changes.remove(&self.progress);
        g.changes.remove(&self.until);
    }
    fn owner(&self, g: &Game) -> Option<usize> {
        g.changes.get(&self.owner).map(|&n| n as usize)
    }
    fn progress(&self, g: &Game) -> i32 {
        g.changes.get(&self.progress).copied().unwrap_or(0)
    }
}

pub(super) fn advance(g: &mut Game) {
    if g.tick == 0 || !g.tick.is_multiple_of(STEP) {
        return;
    }
    static KEYS: LazyLock<Vec<Keys>> =
        LazyLock::new(|| SITES.iter().copied().map(Keys::new).collect());
    for (&s, keys) in SITES.iter().zip(KEYS.iter()) {
        let owner = keys.owner(g);
        if owner.is_none() && !g.players.iter().any(|a| s.nearby(a.pos) && !a.moving) {
            continue;
        }
        let p = Program::new(g, s);
        let Some(task) = turn(&p) else {
            if owner.is_some() {
                keys.clear(g);
            }
            continue;
        };
        // No offer spans midnight. Bound the reservation by both real time
        // and the *original* service end, even for adjacent programs.
        let now = p.time.now as i32;
        if load_blocked(g, &p) {
            if owner.is_some() {
                keys.clear(g);
            }
            continue;
        }
        let Some(i) = owner else {
            if available(&p) < ((task.seconds + 4) * 30) as u32 {
                continue;
            }
            let start = mark(&p, false);
            // The HUD prioritises transport and job controls. Show the
            // nearby walk-up instruction in the ordinary notice slot too,
            // without replacing active messages or re-announcing each tick.
            for i in 0..g.players.len() {
                let a = &g.players[i];
                if a.pos.dist(start) < 2.4
                    && !a.moving
                    && eligible(g, i, s)
                    && (a.until <= g.tick || a.msg.starts_with("PORT MERIDIAN"))
                    && !a.msg.starts_with(task.name)
                    && g.changes.get(&receipt(&p, i)) != Some(&p.time.day)
                {
                    g.players[i].say(g.tick, format!("{} · stand on amber 2s", task.name));
                }
            }
            if let Some(i) = (0..g.players.len()).find(|&i| {
                stopped(g, i, start)
                    && eligible(g, i, s)
                    && g.changes.get(&receipt(&p, i)) != Some(&p.time.day)
            }) {
                g.changes.insert(keys.owner.clone(), i as i32);
                g.changes.insert(keys.progress.clone(), 1);
                let budget = match p.activity() {
                    Practice => 360,
                    Games => 270,
                    Train => transit::LEG as u32 + 300,
                    _ => 900,
                };
                let limit = now + available(&p).min(budget) as i32;
                g.changes.insert(keys.until.clone(), limit);
            }
            continue;
        };
        let limit = g.changes.get(&keys.until).copied().unwrap_or(0);
        let papers = p.activity() == Train && keys.progress(g) >= CLAIM;
        let delivered = papers && boarded(g, i);
        let valid = if papers {
            delivered
                || g.players.get(i).is_some_and(|a| {
                    a.pos.dist(ground(14., 10.)) < 17.
                        && a.job.is_empty()
                        && a.car.is_none()
                        && a.train.is_none()
                        && !a.gait.airborne
                        && !a.perched
                        && !world::inside(a.pos)
                        && (a.pos.y - world::height(a.pos.x, a.pos.z)).abs() < 0.6
                        && !g.changes.contains_key(&format!("places:{i}:jade"))
                        && !g.changes.contains_key(&format!("service/ferry/{i}"))
                })
        } else {
            eligible(g, i, s)
        };
        if now >= limit || !valid {
            if now >= limit
                && let Some(a) = g.players.get_mut(i)
            {
                a.say(g.tick, "Turn expired · place released");
            }
            keys.clear(g);
            continue;
        }
        let progress = keys.progress(g);
        if papers && !delivered {
            continue;
        }
        let finished = match Round::active(&p, progress) {
            Some(round) => round.play(g, i, &p, keys),
            None => handoff(g, i, &p, keys, &task, delivered),
        };
        if !finished {
            continue;
        }
        keys.clear(g);
        if g.changes.insert(receipt(&p, i), p.time.day) == Some(p.time.day) {
            continue;
        }
        match (s.kind, p.activity()) {
            (Rise, Dinner) => {
                g.changes.insert(crate::places::STOCK.into(), p.stock - 1);
            }
            (Lantern, Load) => {
                g.changes.insert(life::DELIVERY.into(), p.time.day + 1);
            }
            _ => (),
        }
        let a = &mut g.players[i];
        a.cash = a.cash.saturating_add(task.pay);
        a.score = a.score.saturating_add(1);
        let reward = if task.meal {
            a.hp = (a.hp + 15).min(100);
            "+15 HP (max 100)".to_owned()
        } else if task.pay != 0 {
            format!("+${}", task.pay)
        } else {
            task.finish.to_owned()
        };
        a.say(g.tick, format!("{} · {reward} · +1 point", task.name));
    }
}

fn handoff(g: &mut Game, i: usize, p: &Program, keys: &Keys, task: &Turn, delivered: bool) -> bool {
    let progress = keys.progress(g);
    let carrying = progress >= CLAIM;
    let returning = p.activity() == Practice && progress > CLAIM;
    let target = mark(p, carrying && !returning);
    if !delivered && !stopped(g, i, target)
        || (p.site.kind == Workshop && carrying && !world::inside(g.players[i].pos))
    {
        if !carrying {
            keys.clear(g);
        } else if progress > CLAIM && !returning {
            g.changes.insert(keys.progress.clone(), CLAIM);
        }
        return false;
    }
    let next = progress + 1;
    if next == CLAIM {
        let msg = if p.activity() == Train {
            "Late edition · west to mint · E board eastbound".to_owned()
        } else if p.activity() == Fair {
            "Chorus · move on mint, wait on amber · 3 hits".to_owned()
        } else if let Some(round) = Round::active(p, next) {
            round.cue(p)
        } else {
            format!("{} · stand on mint · {}s", task.finish, task.seconds)
        };
        g.players[i].say(g.tick, msg);
    }
    if p.activity() == Practice && progress == CLAIM {
        g.changes.insert(keys.progress.clone(), CLAIM + 1);
        g.players[i].say(g.tick, "Turn! Sprint back to amber");
        return false;
    }
    if !delivered && !returning && next < CLAIM + task.seconds * 5 {
        g.changes.insert(keys.progress.clone(), next);
        return false;
    }
    true
}

pub(super) fn hint(g: &Game, i: usize, p: &Program) -> Option<String> {
    let task = turn(p)?;
    if !eligible(g, i, p.site) {
        return None;
    }
    let keys = Keys::new(p.site);
    let n = keys.progress(g);
    if p.site.kind == Workshop && world::inside(g.players[i].pos) && keys.owner(g) != Some(i) {
        return None;
    }
    if keys.owner(g) == Some(i)
        && let Some(round) = Round::active(p, n)
    {
        return Some(format!("{} · {}", task.name, round.cue(p)));
    }
    let text = match keys.owner(g) {
        Some(owner) if owner != i => "occupied".into(),
        Some(_) if n > CLAIM && p.activity() == Practice => "sprint back to amber".into(),
        Some(_) if n >= CLAIM && p.activity() == Train => format!("{} · E at mint", task.finish),
        Some(_) if n >= CLAIM => format!(
            "{} · mint {}% · {:.1}m · {}s left",
            task.finish,
            (n - CLAIM) * 20 / task.seconds,
            g.players[i].pos.dist(mark(p, true)),
            (g.changes.get(&keys.until).copied().unwrap_or(0) - p.time.now as i32 + 29).max(0) / 30
        ),
        Some(_) => format!("stay on amber {}%", n * 10),
        None if g.changes.get(&receipt(p, i)) == Some(&p.time.day) => "done today".into(),
        None if load_blocked(g, p) => "clear receiving bay".into(),
        None if available(p) < ((task.seconds + 4) * 30) as u32 => "closing".into(),
        None if p.activity() == Practice => "amber 2s → mint → amber · 12s total".into(),
        None if p.activity() == Games => format!(
            "amber 2s → run to mint · 9s total · {:.1}m",
            g.players[i].pos.dist(mark(p, false))
        ),
        None => format!(
            "stand on amber 2s · {:.1}m",
            g.players[i].pos.dist(mark(p, false))
        ),
    };
    Some(format!("{} · {text}", task.name))
}

pub(super) fn draw(g: &Game, seat: usize, p: &Program, out: &mut Vec<Block>) {
    let Some(task) = turn(p) else { return };
    let keys = Keys::new(p.site);
    let owner = keys.owner(g);
    let n = keys.progress(g);
    if load_blocked(g, p) {
        return;
    }
    let busy = owner.is_some_and(|i| i != seat);
    if owner.is_none() && g.changes.get(&receipt(p, seat)) == Some(&p.time.day) {
        return;
    }
    let end = n >= CLAIM;
    let returning = p.activity() == Practice && n > CLAIM;
    let base = mark(p, end && !returning);
    let color = if busy {
        0xb75949
    } else if end && !returning {
        MINT
    } else {
        AMBER
    };
    let mut put = |pos, y, size, tint| {
        out.push(Block::part(
            pos,
            Pos::new(0., y, 0.),
            size,
            tint,
            p.site.yaw,
            0.,
            0.,
        ));
    };
    if let Some(round) = Round::active(p, n) {
        round.draw(p, busy, put);
        return;
    }
    if end && p.site.kind == Workshop {
        // Lead the carrier around the jamb, not diagonally through the wall.
        for (x, d) in [
            (-2., 3.65),
            (-1., 3.65),
            (0., 3.65),
            (0., 2.5),
            (0., 1.25),
            (0., 0.),
            (0., -1.25),
            (0., -2.5),
        ] {
            put(p.site.point(x, d), 0.025, Pos::new(0.23, 0.03, 0.23), color);
        }
    }
    if end && p.activity() == Train {
        for n in 1..=12 {
            put(
                ground(2. * n as f32, 14.35),
                0.025,
                Pos::new(0.38, 0.03, 0.14),
                color,
            );
        }
        for z in [8., 10., 12., 14.] {
            put(ground(0., z), 0.025, Pos::new(0.14, 0.03, 0.38), color);
        }
    }
    put(base, 0.035, Pos::new(1.35, 0.05, 1.35), color);
    let fill = if end {
        (n - CLAIM) as f32 / (task.seconds * 5) as f32
    } else {
        n as f32 / CLAIM as f32
    };
    put(
        base,
        0.07,
        Pos::new(1.16 - fill, 0.03, 1.16 - fill),
        0x29373b,
    );
    // Transfer the visible goods from the stand into the carrier's hands.
    let goods = if end {
        let Some(a) = owner.and_then(|i| g.players.get(i)) else {
            return;
        };
        let (s, c) = a.yaw.sin_cos();
        Pos::new(a.pos.x + s * 0.43, a.pos.y + 0.98, a.pos.z + c * 0.43)
    } else {
        base
    };
    let (size, tint) = match p.activity() {
        Games | Practice => (Pos::new(0.26, 0.26, 0.26), 0xf58b39),
        Study | Class | Bell | Train => (Pos::new(0.36, 0.08, 0.25), 0xf1e5c9),
        Lunch | Dinner => (Pos::new(0.42, 0.08, 0.34), 0xd5aa65),
        _ => (Pos::new(0.41, 0.29, 0.32), p.site.paint),
    };
    put(goods, if end { 0. } else { 0.25 }, size, tint);
    if task.meal {
        put(
            goods,
            if end { 0.14 } else { 0.39 },
            Pos::new(0.16, 0.2, 0.16),
            0xffefe2,
        );
    }
}

#[cfg(test)]
mod boxcar {
    use super::*;
    use crate::model::Input;

    fn reload(g: &Game) -> Game {
        serde_json::from_slice(&serde_json::to_vec(g).unwrap()).unwrap()
    }

    fn occupants(p: &Program) -> Vec<life::Visit> {
        let mut party = Vec::new();
        p.visitors(|v| party.push(v));
        party
    }

    #[test]
    fn workshop_crew_turns_clear_of_each_work_face_after_reload() {
        let site = *SITES.iter().find(|s| s.kind == Workshop).unwrap();
        let mut g = crate::fresh(1);
        for (stage, lane) in [2.25, 2.94, 3.65].into_iter().enumerate() {
            g.changes
                .insert("service/district/workshop".into(), stage as i32);
            g.tick = (480 - 350) * 450;
            let mut last = occupants(&Program::new(&g, site))[0].p;
            let mut nearest = 5.5_f32;
            for t in 1..=640 {
                g.tick += 1;
                if t == 50 {
                    g = reload(&g);
                }
                let feet = occupants(&Program::new(&g, site))[0].p;
                assert!(!people::blocked(&g, last, feet), "stage {stage}, tick {t}");
                let reached = world::walk(last, feet.x - last.x, feet.z - last.z, g.tick);
                assert!(reached.dist(feet) < 0.01, "stage {stage}, tick {t}");
                nearest = nearest.min(site.door.z - feet.z);
                last = feet;
            }
            assert!((nearest - lane).abs() < 0.01);
        }
    }

    #[test]
    fn workshop_refuses_exterior_and_closed_handoffs_after_reload() {
        let site = *SITES.iter().find(|s| s.kind == Workshop).unwrap();
        let mut g = crate::fresh(1);
        g.changes.insert("service/district/workshop".into(), 3);
        g.tick = (1079 - 350) * 450;
        let p = Program::new(&g, site);
        let keys = Keys::new(site);
        let cash = g.players[0].cash;
        g.players[0].pos = mark(&p, false);
        for _ in 0..66 {
            crate::advance(&mut g, &[]);
        }
        assert_eq!(keys.progress(&g), CLAIM);
        g = reload(&g);
        // The former mint pad on the street no longer completes a repair.
        g.players[0].pos = site.point(3.2, 3.65);
        for _ in 0..132 {
            crate::advance(&mut g, &[]);
        }
        assert_eq!(keys.progress(&g), CLAIM);
        g.players[0].pos = mark(&p, true);
        g.tick = (1080 - 350) * 450 - 60;
        for _ in 0..48 {
            crate::advance(&mut g, &[]);
        }
        assert!(keys.progress(&g) > CLAIM);
        g = reload(&g);
        for _ in 0..132 {
            crate::advance(&mut g, &[]);
        }
        assert_eq!(keys.owner(&g), None);
        assert_eq!(g.players[0].cash, cash);
        assert!(!g.changes.contains_key(&receipt(&p, 0)));
    }

    #[test]
    fn workshop_route_delivery_and_tenancy_across_reloads() {
        let site = *SITES.iter().find(|s| s.kind == Workshop).unwrap();
        let mut g = crate::fresh(1);
        let use_bay = Input {
            action: 'e',
            ..Default::default()
        };
        // Sample weekday shifts, not elapsed travel between days. Only the
        // real afternoon dispatcher advances the project (rain may defer it).
        let mut expected = 0;
        let mut deliveries = 0;
        for day in (0..28_u64).filter(|d| d % 7 < 5) {
            let at = |minute: u64| (day * 1440 + minute - 350) * 450;
            let Some(tick) = (481..950)
                .map(at)
                .find(|&t| env::minutes(t) % 12 == 5 && !env::rain_at(t, site.door.x, site.door.z))
            else {
                continue;
            };
            g.tick = tick;
            let p = Program::new(&g, site);
            assert_eq!(p.stage, expected);
            let open = expected == 3;
            assert_eq!(p.activity(), if open { Trade } else { Build });
            assert_eq!(turn(&p).is_some(), open);
            let party = occupants(&p);
            assert_eq!(party.len(), if open { 4 } else { 3 });
            let ids: std::collections::BTreeSet<_> = party.iter().map(|v| v.id).collect();
            assert_eq!(ids.len(), party.len());
            g = reload(&g);
            let restored = Program::new(&g, site);
            assert_eq!(occupants(&restored), party);
            assert_eq!(p.indoor(), restored.indoor());
            assert_eq!(p.indoor().is_some(), open);
            if let Some(tenant) = restored.indoor() {
                assert!(world::inside(tenant.p));
                assert!(!ids.contains(&tenant.id));
                let mut blocks = Vec::new();
                view::actor(&restored, tenant, mark(&p, true), &mut blocks);
                assert!(blocks.iter().any(|b| b.size == Pos::new(0.49, 0.08, 0.27)));
            }

            // Identical inward input on the work face and the public aisle.
            let edge = [1.41, 1.92, 2.62, 1.37][expected as usize];
            for x in [4.85, 0.] {
                let mut walk = g.clone();
                walk.players[0].pos = site.point(x, 4.);
                walk.players[0].yaw = 0.;
                for _ in 0..28 {
                    crate::advance(
                        &mut walk,
                        &[Input {
                            forward: 1.,
                            ..Default::default()
                        }],
                    );
                }
                let d = site.door.z - walk.players[0].pos.z;
                if x == 0. {
                    assert!(d < 1.2, "stage {expected}: aisle stopped at {d}");
                } else {
                    assert!(
                        (edge - 0.001..edge + 0.11).contains(&d),
                        "stage {expected}: {d}"
                    );
                }
            }

            let cash = g.players[0].cash;
            g.players[0].pos = site.point(-4.85, 5.);
            crate::advance(&mut g, &[use_bay]);
            assert_eq!(g.players[0].cash, cash);
            let depth = [2.25, 2.94, 3.65, 3.65][expected as usize];
            g.players[0].pos = site.point(-4.85, depth);
            crate::advance(&mut g, &[use_bay]);
            let paid = cash
                + if !open && deliveries == expected {
                    deliveries += 1;
                    4
                } else {
                    0
                };
            assert_eq!(g.players[0].cash, paid);
            g = reload(&g);
            crate::advance(&mut g, &[use_bay]);
            assert_eq!(g.players[0].cash, paid);
            if open {
                let start = mark(&p, false);
                g.players[0].pos = start;
                g.players[0].yaw = 0.;
                for _ in 0..66 {
                    crate::advance(&mut g, &[]);
                }
                assert_eq!(Keys::new(site).progress(&g), CLAIM);
                g = reload(&g);
                for (strafe, forward, ticks) in [(1., 0., 31), (0., 1., 76), (1., 0., 5)] {
                    for _ in 0..ticks {
                        crate::advance(
                            &mut g,
                            &[Input {
                                strafe,
                                forward,
                                ..Default::default()
                            }],
                        );
                    }
                    g = reload(&g);
                }
                assert!(world::inside(g.players[0].pos));
                assert!(g.players[0].pos.dist(mark(&p, true)) < 0.2);
                for _ in 0..132 {
                    crate::advance(&mut g, &[]);
                }
                assert_eq!(g.players[0].cash, cash + 5);
                assert_eq!(g.changes.get(&receipt(&p, 0)), Some(&p.time.day));
                g.tick = at(1080);
                let closed = Program::new(&g, site);
                assert!(occupants(&closed).is_empty());
                assert!(closed.indoor().is_none());
                assert!(turn(&closed).is_none());
                return;
            }
            for minute in 960..1020 {
                g.tick = at(minute);
                life::dispatch(&mut g);
            }
            let next = Program::new(&g, site).stage;
            assert!(next == expected || next == expected + 1);
            expected = next;
        }
        panic!("workshop never reached tenancy");
    }
}
