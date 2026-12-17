//! Lantern consignments share one daily order across seats; sightseeing is personal.
use super::{Game, HZ, Player, Pos, cancel, pay, stage};
use crate::{buses, env::minutes, ferry, places};

pub(super) const PARCEL: &str = "Noon parcel";
const LOAD: &str = "Pack parcel";
const SEALED: &str = "Sealed parcel";
const RECEIVED: &str = "service/rooftop-market/parcel";
pub(super) const MARKET: &str = "Market setup";
pub(super) const NIGHT: &str = "Night food";
pub(super) const HARBOR: &str = "Harbor post";
const MAIL: &str = "Quay mail";
const ABOARD: &str = "Mail aboard";
const SIGN: &str = "Quay receipt";
pub(super) const ROOF: &str = "Roof to quay";
const CRATES: &str = "Market crates";
const SETUP: &str = "Raise stall";
const FOOD: &str = "Hot rolls";
const PACK: &str = "Pack trays";
const BULK: &str = "Four trays";
const RETURN: &str = "Return crate";
const QUAY: &str = "Basin Steps";
const RESTOCK: &str = "service/first-rise/night-food";
const WORK: u64 = 3 * HZ;

struct Order {
    receipt: &'static str,
    open: u32,
    close: u32,
}
fn order(job: &str) -> Option<Order> {
    match job {
        MARKET | CRATES | SETUP => Some(Order {
            receipt: places::STALL,
            open: 350,
            close: 540,
        }),
        PARCEL | LOAD | SEALED => Some(Order {
            receipt: RECEIVED,
            open: 690,
            close: 750,
        }),
        NIGHT | PACK | FOOD | BULK => Some(Order {
            receipt: RESTOCK,
            open: 1200,
            close: 1360,
        }),
        _ => None,
    }
}
impl Order {
    fn available(&self, g: &Game) -> bool {
        (self.open..self.close).contains(&minutes(g.tick)) && !claimed(g, self.receipt)
    }
}
fn claimed(g: &Game, key: &str) -> bool {
    g.changes
        .get(key)
        .is_some_and(|&d| d >= places::day(g.tick))
}
fn excursion(i: usize) -> String {
    format!("jobs:{i}:quay")
}
pub(super) fn active(job: &str) -> bool {
    matches!(job, ROOF | QUAY | RETURN | HARBOR | MAIL | ABOARD | SIGN) || order(job).is_some()
}
// Only a successful ticket transition can stamp the manifest. Moving to
// the other bank by road, or pressing E on a full boat, is not a sailing.
pub(crate) fn ferry_call(g: &mut Game, i: usize, boarding: bool, gate: Pos) {
    let p = &mut g.players[i];
    if boarding && p.job == MAIL && gate == ferry::landing() {
        stage(p, ABOARD, ferry::crane_quay(), g.tick);
        p.say(g.tick, "Mail aboard • E at Crane Quay");
    } else if !boarding && p.job == ABOARD {
        if gate == ferry::crane_quay() {
            stage(p, SIGN, gate, g.tick);
            p.say(g.tick, "Crane Quay • F sign receipt");
        } else {
            stage(p, MAIL, ferry::landing(), g.tick);
            p.say(g.tick, "Wrong pier • reboard at Basin Steps");
        }
    }
}

pub(super) fn at(p: &Player, a: Pos) -> bool {
    p.car.is_none()
        && p.train.is_none()
        && !p.gait.airborne
        && !p.perched
        && p.pos.dist(a) < 1.4
        && (p.pos.y - a.y).abs() < 0.4
}

// Run even on idle ticks and aboard transit. Never let yesterday's cargo
// become eligible when the same window reopens after a save or absence.
pub(super) fn advance(g: &mut Game, i: usize) {
    let p = &g.players[i];
    // F is suppressed while perched. A controlled landing on the market's
    // front parapet can start the route hands-free, but flying past cannot.
    if p.job == ROOF
        && p.perched
        && !p.gait.airborne
        && p.hp > 0
        && p.car.is_none()
        && p.train.is_none()
        && p.goal.is_some_and(|a| {
            (p.pos.x - a.x).abs() < 6.
                && (p.pos.z - a.z).abs() < 5.
                && (p.pos.y - a.y - 1.).abs() < 0.02
        })
        && !claimed(g, &excursion(i))
    {
        return start_walk(g, i);
    }
    if !matches!(
        p.job.as_str(),
        CRATES | PACK | FOOD | BULK | SETUP | LOAD | SEALED
    ) {
        return;
    }
    let t = g.tick;
    if places::day(p.job_start) != places::day(t) || !order(&p.job).unwrap().available(g) {
        let p = &mut g.players[i];
        stage(p, RETURN, buses::lantern(), t);
        p.say(t, "Order closed • F return crate to Lantern • no pay");
    } else if p.job == PACK && !at(p, buses::lantern()) {
        // Leaving the counter forfeits the extra trays, not the single order.
        stage(&mut g.players[i], FOOD, places::bakery(), t);
    } else if p.job == LOAD && !at(p, buses::lantern()) {
        stage(&mut g.players[i], PARCEL, buses::lantern(), t);
    } else if p.job == SETUP && !at(p, places::market_roof()) {
        stage(&mut g.players[i], CRATES, places::market_roof(), t);
    }
}

pub(super) fn interact(g: &mut Game, i: usize) {
    let t = g.tick;
    let p = &g.players[i];
    if p.job == ROOF && at(p, places::market_entrance()) {
        return start_walk(g, i);
    }
    if p.job == PACK && at(p, buses::lantern()) && t.saturating_sub(p.job_start) >= WORK {
        let p = &mut g.players[i];
        stage(p, BULK, places::bakery(), t);
        return p.say(t, "4 trays • cross south for Jade → Salt • by 22:40");
    }
    if !p.goal.is_some_and(|a| at(p, a)) {
        let hint = super::prompt(g, i);
        return g.players[i].say(t, hint);
    }
    let job = p.job.as_str();
    if let Some(o) = order(job)
        && !o.available(g)
    {
        let hint = super::prompt(g, i);
        return g.players[i].say(t, hint);
    }
    if matches!(job, HARBOR | SIGN) && claimed(g, &format!("jobs:{i}:harbor")) {
        cancel(&mut g.players[i]);
        return g.players[i].say(t, "Mail run complete today");
    }
    if job == QUAY && claimed(g, &excursion(i)) {
        return cancel(&mut g.players[i]);
    }
    let day = places::day(t);
    let p = &mut g.players[i];
    match p.job.as_str() {
        HARBOR => {
            stage(p, MAIL, ferry::landing(), t);
            p.say(t, "Mail loaded • E board at Basin Steps");
        }
        SIGN => {
            g.changes.insert(format!("jobs:{i}:harbor"), day);
            pay(g, i, 145);
        }
        PARCEL => {
            p.job_start = t;
            stage(p, LOAD, buses::lantern(), t);
            p.say(t, "Stay at Lantern 3s • F seal parcel");
        }
        LOAD if t.saturating_sub(p.job_start) >= WORK => {
            stage(p, SEALED, places::market_entrance(), t);
            p.say(t, "F deliver at market street entrance before 12:30");
        }
        SEALED => {
            g.changes.insert(RECEIVED.into(), day);
            pay(g, i, 175);
        }
        MARKET | NIGHT => {
            p.job_start = t;
            if p.job == MARKET {
                stage(p, CRATES, places::market_roof(), t);
                p.say(t, "Crates loaded • Rooftop Market by 09:00 • west stairs");
            } else {
                stage(p, PACK, places::bakery(), t);
                p.say(
                    t,
                    "First Rise by 22:40 • stay 3s then F for 4 trays (+$25/extra)",
                );
            }
        }
        CRATES => {
            p.job_start = t;
            stage(p, SETUP, places::market_roof(), t);
            p.say(t, "Stay by stall 3s • F to open");
        }
        SETUP if t.saturating_sub(p.job_start) >= WORK => {
            g.changes.insert(places::STALL.into(), day);
            pay(g, i, 260);
        }
        FOOD | BULK => {
            let trays = if p.job == BULK { 4 } else { 1 };
            let stock = g.changes.entry(places::STOCK.into()).or_default();
            if *stock >= 16 {
                return p.say(t, "First Rise full • wait for a sale");
            }
            // A van or another sale may have changed shelf space en route.
            let accepted = trays.min(16_i32.saturating_sub(*stock));
            *stock += accepted;
            g.changes.insert(RESTOCK.into(), day);
            pay(g, i, 135 + 25 * (accepted - 1));
            if trays > 1 {
                g.players[i]
                    .msg
                    .push_str(&format!(" • {accepted}/4 stocked"));
            }
        }
        RETURN => {
            cancel(p);
            p.say(t, "Crate returned • J new order");
        }
        ROOF => start_walk(g, i),
        QUAY => {
            g.changes.insert(excursion(i), day);
            pay(g, i, 360);
        }
        _ => (),
    }
}
fn start_walk(g: &mut Game, i: usize) {
    let t = g.tick;
    if claimed(g, &excursion(i)) {
        return g.players[i].say(t, "Quay stamp collected today");
    }
    let p = &mut g.players[i];
    stage(p, QUAY, ferry::landing(), t);
    p.say(t, "Basin Steps • eastbound rail to X4800 • F at ferry");
}

pub(super) fn prompt(g: &Game, i: usize, a: Pos) -> String {
    let p = &g.players[i];
    let a = if p.job == ROOF && (p.pos.y - a.y).abs() > 0.5 {
        places::market_entrance()
    } else {
        a
    };
    let task = match p.job.as_str() {
        ROOF => "Market roof/street or jump to front rim",
        HARBOR => "Collect mail at Basin Steps",
        MAIL => return "E board at Basin Steps • carry mail to Crane Quay".into(),
        ABOARD => return "E leave at Crane Quay • keep mail dry".into(),
        SIGN => "Sign at Crane Quay",
        QUAY => "Basin Steps ferry",
        RETURN => "Lantern return • unpaid",
        PARCEL => "Load at Lantern",
        LOAD if g.tick.saturating_sub(p.job_start) < WORK => {
            return "Stay at Lantern 3s • F seal".into();
        }
        LOAD => "Seal parcel",
        SEALED => "Market street entrance",
        MARKET => "Lantern crates",
        NIGHT => "Lantern rolls",
        CRATES => "Market roof • west stairs",
        SETUP if g.tick.saturating_sub(p.job_start) < WORK => return "Stay by stall 3s".into(),
        SETUP => "Open stall",
        PACK if g.tick.saturating_sub(p.job_start) >= WORK => {
            return "F load 4 trays or leave with 1 • by 22:40".into();
        }
        PACK => "First Rise or stay 3s for 4 trays",
        BULK => "First Rise • 4 trays",
        _ => "First Rise",
    };
    let mut hint = format!(
        "F {task} {:.0}m ΔX{:+.0} Z{:+.0}",
        p.pos.dist(a),
        a.x - p.pos.x,
        a.z - p.pos.z
    );
    if let Some(o) = order(&p.job) {
        if claimed(g, o.receipt) {
            return "Order filled today • J next".into();
        }
        let clock = |m: u32| format!("{:02}:{:02}", m / 60, m % 60);
        if !o.available(g) {
            return format!("{} • {}–{} • J next", p.job, clock(o.open), clock(o.close));
        }
        hint = format!("By {} • {hint}", clock(o.close));
    }
    hint
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{jobs::act, world};

    fn select(g: &mut Game, i: usize, name: &str) {
        for _ in super::super::MENU {
            act(g, i, 'j');
            if g.players[i].job == name {
                return;
            }
        }
        panic!("missing {name}");
    }
    fn game(minute: u64) -> Game {
        Game {
            tick: (minute - 350) * 450,
            players: vec![
                Player {
                    hp: 100,
                    pos: buses::lantern(),
                    ..Player::default()
                };
                2
            ],
            ..Game::default()
        }
    }

    #[test]
    fn jade_home_with_four_trays() {
        use crate::model::Input;
        let mut g = game(1200);
        g.players.truncate(1);
        let press = |g: &mut Game, action| {
            crate::advance(
                g,
                &[Input {
                    action,
                    ..Input::default()
                }],
            )
        };
        for _ in 0..64 {
            press(&mut g, 'j');
            if g.players[0].job == NIGHT {
                break;
            }
        }
        press(&mut g, 'f');
        for _ in 1..WORK {
            crate::advance(&mut g, &[]);
        }
        press(&mut g, 'f');
        assert_eq!(g.players[0].job, BULK);
        // The order desk is on the westbound curb. Cross for Salt.
        for _ in 0..110 {
            if buses::prompt(&g, 0).is_some_and(|s| s.contains("Jade 1 → Salt Exchange North")) {
                break;
            }
            crate::advance(
                &mut g,
                &[Input {
                    forward: -1.,
                    run: true,
                    ..Input::default()
                }],
            );
        }
        for _ in 0..2790 {
            if buses::prompt(&g, 0)
                .is_some_and(|s| s.starts_with("E board Jade 1 → Salt Exchange North"))
            {
                break;
            }
            crate::advance(&mut g, &[]);
        }
        press(&mut g, 'e');
        assert!(
            g.changes.contains_key("places:0:jade"),
            "{:?} {:?}",
            g.players[0].pos,
            buses::prompt(&g, 0)
        );
        for _ in 0..930 {
            if buses::prompt(&g, 0).as_deref() == Some("E leave · Salt Exchange North") {
                break;
            }
            crate::advance(&mut g, &[]);
        }
        press(&mut g, 'e');
        // The coach rotates riders around bends. Face north again before
        // following the world-axis walking route from the stop.
        let yaw = g.players[0].yaw;
        crate::advance(
            &mut g,
            &[Input {
                look_yaw: -yaw.sin().atan2(yaw.cos()),
                ..Input::default()
            }],
        );
        for (x, z) in [
            (7.6, 87.6),
            (7.6, 75.),
            (7.6, 45.),
            (7.6, 15.),
            (24., 15.),
            (24., 21.),
        ] {
            for _ in 0..200 {
                let pos = g.players[0].pos;
                if (pos.x - x).hypot(pos.z - z) < 0.05 {
                    break;
                }
                crate::advance(
                    &mut g,
                    &[Input {
                        run: true,
                        strafe: (x - pos.x) * 5.,
                        forward: (z - pos.z) * 5.,
                        ..Input::default()
                    }],
                );
            }
            let pos = g.players[0].pos;
            assert!((pos.x - x).hypot(pos.z - z) < 0.05, "blocked at {pos:?}");
        }
        let before = g.changes.get(places::STOCK).copied().unwrap_or_default();
        press(&mut g, 'f');
        assert_eq!(g.players[0].cash, 210);
        assert_eq!(g.changes[places::STOCK], before + 4);
        // Same counter, now buying back a portion through the usual F action.
        g.players[0].hp = 60;
        press(&mut g, 'f');
        assert_eq!(g.players[0].cash, 205);
        assert_eq!(g.changes[places::STOCK], before + 3);
    }

    #[test]
    fn tray_loading_requires_staying_and_pays_only_for_shelf_space() {
        use crate::model::Input;
        let mut g = game(1200);
        let key = |action| Input {
            action,
            ..Input::default()
        };
        for _ in 0..64 {
            crate::advance(&mut g, &[key('j'); 2]);
            if g.players[0].job == NIGHT {
                break;
            }
        }
        crate::advance(&mut g, &[key('f'); 2]);
        for _ in 1..WORK - 1 {
            crate::advance(&mut g, &[]);
        }
        crate::advance(&mut g, &[key('f'); 2]);
        assert_eq!(g.players[0].job, PACK);
        crate::advance(&mut g, &[key('f'); 2]);
        assert!(g.players.iter().all(|p| p.job == BULK));
        let mut late = g.clone();
        late.tick = (1360 - 350) * 450 - 1;
        crate::advance(&mut late, &[]);
        assert!(late.players.iter().all(|p| p.job == RETURN && p.cash == 0));
        for p in &mut g.players {
            p.pos = places::bakery();
        }
        g.changes.insert(places::STOCK.into(), 16);
        crate::advance(&mut g, &[key('f'); 2]);
        assert!(g.players.iter().all(|p| p.job == BULK && p.cash == 0));
        for (stock, amount) in [(12, 210), (14, 160), (15, 135)] {
            let mut retry = g.clone();
            retry.changes.insert(places::STOCK.into(), stock);
            crate::advance(&mut retry, &[key('f'); 2]);
            assert_eq!(retry.changes[places::STOCK], 16);
            assert_eq!(retry.players[0].cash, amount);
            assert_eq!(retry.players[1].cash, 0);
            assert_eq!(retry.players[1].job, RETURN);
        }
    }

    #[test]
    fn noon_parcel_requires_uninterrupted_loading_and_one_shared_receipt() {
        let mut g = game(689);
        for i in 0..2 {
            select(&mut g, i, PARCEL);
            act(&mut g, i, 'f');
            assert_eq!(g.players[i].job, PARCEL);
        }
        g.tick += 450;
        act(&mut g, 0, 'f');
        g.players[0].pos.x += 4.;
        act(&mut g, 0, '\0');
        assert_eq!(g.players[0].job, PARCEL);
        g.players[0].pos = buses::lantern();
        for i in 0..2 {
            act(&mut g, i, 'f');
        }
        g.tick += WORK - 1;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, LOAD);
        g.tick += 1;
        for i in 0..2 {
            act(&mut g, i, 'f');
            assert_eq!(g.players[i].job, SEALED);
            g.players[i].pos = places::market_entrance();
        }
        let mut late = g.clone();
        late.tick = (750 - 350) * 450;
        act(&mut late, 0, 'f');
        assert_eq!(late.players[0].job, RETURN);
        assert_eq!(late.players[0].cash, 0);
        act(&mut g, 0, 'f');
        act(&mut g, 1, 'f');
        assert_eq!(g.players[0].cash, 175);
        assert_eq!(g.players[1].cash, 0);
        assert_eq!(g.players[1].job, RETURN);
        assert!(claimed(&g, RECEIVED));
    }

    #[test]
    fn setup_requires_continuous_roof_work_and_pays_once() {
        let mut g = game(350);
        select(&mut g, 0, MARKET);
        act(&mut g, 0, 'f');
        let roof = places::market_roof();
        g.players[0].pos = Pos {
            y: places::market_entrance().y,
            ..roof
        };
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, CRATES);
        g.players[0].pos = roof;
        act(&mut g, 0, 'f');
        g.tick += WORK - 1;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].cash, 0);
        g.players[0].pos.x += 3.;
        act(&mut g, 0, '\0');
        assert_eq!(g.players[0].job, CRATES);
        g.players[0].pos = roof;
        act(&mut g, 0, 'f');
        let pending = g.players[0].clone();
        g.tick += WORK;
        act(&mut g, 0, 'f');
        assert!(claimed(&g, places::STALL));
        assert_eq!(g.players[0].cash, 260);
        g.players[1] = pending;
        act(&mut g, 1, 'f');
        assert_eq!(g.players[1].cash, 0);
        assert_eq!(g.players[1].job, RETURN);
    }

    #[test]
    fn idle_expiry_and_next_day_replay_require_unpaid_return() {
        for (job, open, close) in [(MARKET, 350, 540), (NIGHT, 1200, 1360)] {
            for minute in [close, open + 1440] {
                let mut g = game(open);
                select(&mut g, 0, job);
                act(&mut g, 0, 'f');
                g.players[0].pos = g.players[0].goal.unwrap();
                g.tick = (minute - 350) * 450;
                act(&mut g, 0, '\0');
                assert_eq!(g.players[0].job, RETURN);
                assert_eq!(g.players[0].goal, Some(buses::lantern()));
                act(&mut g, 0, 'f');
                assert_eq!(g.players[0].job, RETURN);
                g.players[0].pos = buses::lantern();
                act(&mut g, 0, 'f');
                assert!(g.players[0].job.is_empty());
                assert_eq!(g.players[0].cash, 0);
                assert!(!g.changes.contains_key(places::STOCK));
            }
        }
    }

    #[test]
    fn night_order_opens_on_clock_and_restocks_once_across_seats() {
        let mut g = game(1199);
        select(&mut g, 0, NIGHT);
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, NIGHT);
        g.tick += 450;
        select(&mut g, 1, NIGHT);
        for i in 0..2 {
            act(&mut g, i, 'f');
            assert_eq!(g.players[i].job, PACK);
            g.players[i].pos.x += 3.;
            act(&mut g, i, '\0');
            assert_eq!(g.players[i].job, FOOD);
            g.players[i].pos = places::bakery();
        }
        for i in [0, 0, 1] {
            act(&mut g, i, 'f');
        }
        assert_eq!(g.players[0].cash, 135);
        assert_eq!(g.players[1].cash, 0);
        assert_eq!(g.changes[places::STOCK], 1);
        assert!(claimed(&g, RESTOCK));
    }

    #[test]
    fn rim_requires_contact_and_a_normal_jump_at_the_quay_is_safe() {
        let mut g = game(350);
        select(&mut g, 0, ROOF);
        let mut rim = places::market_roof();
        rim.z -= 3.;
        rim.y += 1.;
        g.players[0].pos = rim;
        g.players[0].gait.airborne = true;
        act(&mut g, 0, '\0');
        assert_eq!(g.players[0].job, ROOF);
        g.players[0].gait.airborne = false;
        g.players[0].perched = true;
        act(&mut g, 0, '\0');
        assert_eq!(g.players[0].job, QUAY);
        g.players[0].perched = false;
        g.players[0].pos = ferry::landing();
        for frame in 0..40 {
            g.tick += 1;
            world::motion(&mut g.players[0], 0., 0., frame == 0, g.tick);
            if !g.players[0].gait.airborne {
                assert!(frame > 0);
                break;
            }
            act(&mut g, 0, 'f');
        }
        assert!(at(&g.players[0], ferry::landing()));
        assert_eq!(g.players[0].hp, 100);
        assert_eq!(g.players[0].cash, 0);
    }

    #[test]
    fn roof_and_step_free_start_require_a_safe_ferry_landing() {
        for start in [places::market_roof(), places::market_entrance()] {
            let mut g = game(350);
            select(&mut g, 0, ROOF);
            g.players[0].pos = start;
            act(&mut g, 0, 'f');
            let gate = ferry::landing();
            assert_eq!(g.players[0].goal, Some(gate));
            let p = &mut g.players[0];
            p.pos = Pos {
                y: gate.y + 5.,
                ..gate
            };
            p.gait.airborne = true;
            act(&mut g, 0, 'f');
            assert_eq!(g.players[0].cash, 0);
            for _ in 0..40 {
                g.tick += 1;
                world::motion(&mut g.players[0], 0., 0., false, g.tick);
                act(&mut g, 0, '\0');
                if !g.players[0].gait.airborne {
                    break;
                }
            }
            assert!((1..100).contains(&g.players[0].hp));
            assert!(at(&g.players[0], gate));
            assert_eq!(g.players[0].cash, 0);
            act(&mut g, 0, 'f');
            act(&mut g, 0, 'f');
            assert_eq!(g.players[0].cash, 360);
            assert_eq!(g.players[0].score, 1);
        }
    }
}
