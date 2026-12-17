use super::*;
mod procession;
mod rounds;
pub(super) const BAKER: u32 = 315_000;

const MINUTE: u64 = 450;
const COMMUTE: u32 = 1808; // 90.4 m at 20 ticks/metre
const LUNCH: u32 = 184; // 9.2 m from vestibule to kiosk
pub(super) const REPAIRER: u32 = 315_001;
const PROJECT: &str = "service/district/workshop";
const COLLECTION: &str = "service/district/collection";
pub(super) const DELIVERY: &str = "service/district/tea";
use crate::places::{self, STOCK};
#[derive(Clone, Copy)]
pub(super) struct Calendar {
    pub day: i32,
    pub minute: u32,
    pub now: u32,
}
impl Calendar {
    pub fn at(tick: u64) -> Self {
        let minute = env::minutes(tick);
        let day = places::day(tick).clamp(0, i32::MAX / 4 - 1);
        Self {
            day,
            minute,
            now: minute * 450 + (tick % MINUTE) as u32,
        }
    }
    fn weekend(self) -> bool {
        self.day % 7 >= 5
    }
    fn permit(self) -> bool {
        self.weekend() && (570..990).contains(&self.minute)
    }
}
// Day receipts are public and bounded. Collection waits for the guild
// service lane to reopen after the fair. Rain
// suspends steelwork; no catch-up for work never performed on an old save.
pub(super) fn dispatch(g: &mut Game) {
    if !g.tick.is_multiple_of(MINUTE) {
        return;
    }
    let c = Calendar::at(g.tick);
    let key = match c.minute {
        365..=374 => DELIVERY,
        600..=609 if !c.permit() => COLLECTION,
        990..=999 if c.weekend() => COLLECTION,
        960..=1019 if !c.weekend() => {
            if g.changes
                .get(PROJECT)
                .is_some_and(|&v| v / 4 > c.day || v % 4 == 3)
            {
                return;
            }
            let p = SITES.iter().find(|s| s.kind == Workshop).unwrap().door;
            if env::rain_at(g.tick, p.x, p.z) {
                return;
            }
            let stage = g.changes.get(PROJECT).copied().unwrap_or(0).rem_euclid(4);
            let stamp = (c.day + 1).saturating_mul(4).saturating_add(stage + 1);
            g.changes.insert(PROJECT.into(), stamp);
            return;
        }
        _ => return,
    };
    if g.changes.get(key).copied().unwrap_or(0) > c.day {
        return;
    }
    // A parked car can prevent a drop or leave today's bins behind. The
    // crew retries for ten city minutes; an upstairs car cannot block it.
    let kind = if key == DELIVERY { Lantern } else { Guild };
    let site = SITES.iter().find(|s| s.kind == kind).unwrap();
    if bay_clear(g, *site) {
        g.changes.insert(key.into(), c.day + 1);
    }
}
pub(super) fn bay_clear(g: &Game, site: Site) -> bool {
    let bay = site.point(8.35, 4.);
    !g.cars
        .iter()
        .any(|car| car.pos.dist(bay) < 3. && (car.pos.y - bay.y).abs() < 2.)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Activity {
    Closed,
    Trade,
    Lunch,
    Dinner,
    Shift,
    Bell,
    Fair,
    Sweep,
    Games,
    Class,
    Study,
    Load,
    Pickup,
    Clean,
    Build,
    Train,
    Practice, // append to preserve errand receipt keys
}
use Activity::*;
#[derive(Clone, Copy)]
struct Window {
    activity: Activity,
    start: u32,
    end: u32,
    capacity: u32,
}
fn schedule(kind: Kind, c: Calendar, stage: i32, stock: i32) -> Window {
    let m = c.minute;
    let weekday = !c.weekend();
    let hour = m / 60 * 60;
    let (activity, start, end, capacity) = match (kind, m) {
        (Rise, 360..=599) if stock > 0 => (Trade, 360, 600, 3),
        (Arcade, 350..=1199) if stock > 0 => (Trade, 350, 1200, 7),
        (Rise, 1080..=1359) if stock > 0 => (Dinner, 1080, 1360, 5),
        (Rise, 1426..=1439) => (Train, 1426, 1440, 6),
        (Lantern, 350..=364) => (Load, 350, 365, 3),
        (Lantern, 365..=659) if stock > 0 => (Trade, 365, 660, 4),
        (Lantern, 660..=839) if stock > 0 => (Lunch, 660, 840, 8),
        (Lantern, 1020..=1359) if stock > 0 => (Dinner, 1020, 1360, 10),
        (Lantern, 1360..=1374) => (Sweep, 1360, 1375, 2),
        (Guild, 570..=599) if c.permit() => (Load, 570, 600, 3),
        (Guild, 600..=959) if c.permit() => (Fair, 600, 960, 10),
        (Guild, 960..=989) if c.permit() => (Sweep, 960, 990, 3),
        (Guild, 590..=599) if weekday => (Sweep, 590, 600, 2),
        (Guild, 480..=1199) if m % 60 < 6 => (Bell, hour, hour + 6, 8),
        (Marble, 690..=869) => (Lunch, 690, 870, 8),
        (Italy, 1030..=1329) => (Dinner, 1030, 1330, 9),
        (Italy, 1330..=1344) => (Sweep, 1330, 1345, 2),
        (Marble, 870..=884) => (Sweep, 870, 885, 2),
        (Exchange, 495..=519) if weekday => (Shift, 495, 520, 10),
        (Exchange, 720..=764) if weekday => (Lunch, 720, 765, 7),
        (Exchange, 1020..=1039) if weekday => (Shift, 1020, 1040, 10),
        (Exchange, 1220..=1239) if weekday => (Clean, 1220, 1240, 2),
        (Campus, 480..=1019) if weekday && m % 60 < 8 => (Class, hour, hour + 8, 9),
        (Campus, 1128..=1139) if weekday => (Practice, 1128, 1140, 3),
        (Campus, 1140..=1289) => (Study, 1140, 1290, 3),
        (Works, 350..=369 | 830..=849 | 1310..=1329) => {
            (Shift, m / 480 * 480 + 350, m / 480 * 480 + 370, 8)
        }
        (School | Garden, 900..=924) if weekday => (Pickup, 900, 925, 9),
        (School, 470..=484) if weekday => (Class, 470, 485, 8),
        (Campus | Garden | School, 840..=1019) if !weekday => (Games, 840, 1020, 8),
        (Garden, 420..=444) => (Load, 420, 445, 2),
        (Divide, 540..=599) => (Load, 540, 600, 2),
        (Divide, 960..=1019) => (Trade, 960, 1020, 3),
        (Workshop, 480..=959) if weekday && stage < 3 => (Build, 480, 960, 3),
        (Workshop, 480..=1079) if stage == 3 => (Trade, 480, 1080, 4),
        _ => (Closed, 0, 0, 0),
    };
    Window {
        activity,
        start: start * 450,
        end: end * 450,
        capacity,
    }
}

pub(super) struct Program {
    pub site: Site,
    pub tick: u64,
    pub time: Calendar,
    pub stock: i32,
    pub stage: i32,
    pub collected: bool,
    pub watch: i32,
    window: Window,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Visit {
    pub id: u32,
    pub p: Pos,
    pub yaw: f32,
    pub moving: bool,
    pub goods: bool,
    pub performs: bool,
    pub sweeping: bool,
    pub sheltered: bool,
    pub seated: bool,
}
impl Program {
    pub fn new(g: &Game, site: Site) -> Self {
        let time = Calendar::at(g.tick);
        let done = |key: &str| g.changes.get(key).copied() == Some(time.day + 1);
        let stage = g.changes.get(PROJECT).copied().unwrap_or(0).rem_euclid(4);
        let stock = match site.kind {
            Rise => g.changes.get(STOCK).copied().unwrap_or(0).clamp(0, 16),
            Arcade if g.changes.get(places::STALL) == Some(&time.day) => 1,
            // Crates from this morning's unloading, one emptied per trading hour.
            Lantern if done(DELIVERY) => 18 - (time.minute.saturating_sub(365) / 60) as i32,
            _ => 0,
        };
        let mut window = schedule(site.kind, time, stage, stock);
        if window.activity == Train {
            // Ridge runs through midnight. Count the last calls of the civil
            // day rather than inventing a system shutdown or extra riders.
            let calls = (0..transit::TRAIN_COUNT)
                .filter(|&id| {
                    transit::ridge_event(g.tick, id).is_some_and(|(_, from, _, _)| from == 0.)
                })
                .count();
            window.capacity = (calls as u32 * 3).min(10);
            window.start = time
                .minute
                .saturating_sub(((g.tick % transit::LEG) / MINUTE) as u32)
                * 450;
            window.end = (window.start + transit::LEG as u32).min(1440 * 450);
        }
        Self {
            site,
            time,
            tick: g.tick,
            stage,
            stock,
            watch: reaction::watch(g, site),
            collected: done(COLLECTION),
            window,
        }
    }
    pub fn activity(&self) -> Activity {
        self.window.activity
    }
    pub fn ticks_left(&self) -> u32 {
        self.window.end.saturating_sub(self.time.now)
    }
    pub fn raining(&self) -> bool {
        let p = self.site.door;
        env::rain_at(self.tick, p.x, p.z)
    }
    pub fn cue(&self) -> String {
        let a = self.activity();
        let text = match (self.site.kind, a) {
            (Arcade, Trade) => "rooftop market · west stairs",
            (Rise, Trade | Dinner) => return format!("oven counter · {} left", self.stock),
            (Rise, Closed) if self.stock == 0 => "waiting for flour",
            (Rise, Train) => "late Ridge departures",
            (Lantern, Trade | Dinner | Lunch) => {
                return format!(
                    "{} · {} crates",
                    if a == Dinner {
                        "night tea market"
                    } else if a == Lunch {
                        "dumpling lunch"
                    } else {
                        "wholesale"
                    },
                    self.stock
                );
            }
            (Guild, Fair) => "busker fair · service lane closed until 16:30",
            (Guild, Load) => "fair setup · collection deferred",
            (Guild, Sweep) => "sweeper · keep lane clear",
            (Guild, Bell) => "guild bells · riverside procession",
            (Guild, Closed) if self.collected => "lane open · recycling collected",
            (Works, Shift) => "shift handoff · stay outside crane arc",
            (Works, _) => {
                if self.tick % 900 < 450 {
                    "hoist rising"
                } else {
                    "hoist lowering"
                }
            }
            (Workshop, Trade) => "workshop open · repairer inside",
            (Workshop, _) if self.stage == 3 => "workshop closed · 08:00–18:00",
            (Workshop, _) => ["fenced plot", "scaffold", "fit-out"][self.stage as usize],
            (Italy, Dinner) => "family bakery · courtyard supper",
            (Marble, Lunch) => "shaded terrace · cafe lunch",
            (Campus, Practice) => "team practice · library opens 19:00",
            (Campus, Study) => "library · reading room open",
            (Divide, Load) => "mountain lodge · luggage drop",
            (Garden, Load) => "garden market · produce delivery",
            (Divide, Trade) => "quarry turnout · afternoon sorting",
            (_, Pickup) => "school release · follow the pairs",
            (_, Games) => "weekend game",
            (_, Class) => "class change",
            (_, Clean) => "cleaning crew",
            (_, Shift) => "office change",
            (_, Lunch) => "lunch tables",
            (_, Dinner) => "supper",
            (_, Load) => "unloading",
            (_, Sweep) => "washdown",
            (_, Trade) => "open",
            _ => "closed",
        };
        text.into()
    }
    // Long services have successive parties rather than permanent extras. A
    // seat is held through both walks, even when its occupant takes shelter.
    fn batch(&self) -> (u32, u32) {
        let w = self.window;
        // Two release groups, not a third one-minute rush that would turn
        // the line back before the last pair cleared the doorway.
        if w.activity == Pickup && self.time.now >= w.start + 12 * 450 {
            return (w.start + 12 * 450, w.end);
        }
        let start = w.start + (self.time.now - w.start) / (12 * 450) * (12 * 450);
        (start, (start + 12 * 450).min(w.end))
    }
    fn slots(&self) -> std::ops::Range<u32> {
        if self.window.capacity == 0 {
            return 0..0;
        }
        let (start, end) = self.batch();
        let elapsed = self.time.now - start;
        let enter = (elapsed / 22 + 1).min(self.window.capacity);
        let left = (self.time.now + self.window.capacity * 22).saturating_sub(end) / 22;
        if self.exodus() {
            // First through the lobby is first out at the side bay.
            return left..enter;
        }
        if self.activity() == Practice {
            return 0..enter;
        }
        if self.first_readers(start) {
            return 0..self.window.capacity.min((end - self.time.now).div_ceil(22));
        }
        // Spacing is reserved both ways: early arrivals take the far seats,
        // and the closest seats yield the centre aisle first on departure.
        0..enter.min(self.window.capacity.saturating_sub(left))
    }
    pub fn count(&self) -> usize {
        self.slots().len() + usize::from(self.worker().is_some())
    }
    pub fn visitors(&self, mut emit: impl FnMut(Visit)) {
        let slots = self.slots();
        // Each doorway is single file. A new party waits offstage while the
        // preceding party returns. No per-view spawn or independent indoor ID.
        for slot in slots {
            emit(self.guest(slot));
        }
        if let Some(worker) = self.worker() {
            emit(worker);
        }
    }
    fn guest(&self, slot: u32) -> Visit {
        let a = self.activity();
        let (start, end) = self.batch();
        let elapsed = (self.time.now - start).saturating_sub(slot * 22);
        let remaining = end.saturating_sub(self.time.now + slot * 22);
        let side = if slot.is_multiple_of(2) { 1. } else { -1. };
        let eating =
            matches!(a, Dinner | Lunch) && matches!(self.site.kind, Lantern | Marble | Italy);
        // Two places per cafe table. Family benches and the tea bar instead
        // use the full length of each board, including the fifth place.
        let x = side
            * if eating && self.site.kind == Marble {
                6.45 - (slot / 4) as f32 * 1.6 + if slot % 4 < 2 { 0.36 } else { -0.36 }
            } else {
                6.8 - (slot / 2) as f32 * 1.05
            };
        // At a front boundary interpolate toward the newly reserved dry spot
        // rather than jumping the whole party when the first raindrop falls.
        let p = self.site.door;
        let rain = |t| f32::from(u8::from(env::rain_at(t, p.x, p.z)));
        let edge = self.tick / 90 * 90;
        let old = rain(edge.saturating_sub(90));
        let wet = old + (rain(edge) - old) * (self.tick % 90) as f32 / 90.;
        let wet = wet.max(reaction::shelter(self.watch));
        let cohort = if self.site.kind == School && a == Pickup && slot < 8 {
            // Both morning classes return in order, with one escort each.
            470 + (start - self.window.start) / 450
        } else if a == Practice || self.first_readers(start) {
            960
        } else {
            start / 450
        };
        let id = 400_000 + self.site.kind as u32 * 15_000 + cohort * 10 + slot;
        if matches!(a, Trade | Games) {
            return self.frontage_round(slot, id, elapsed, remaining, wet);
        }
        if let Some(v) = self.procession(slot, id, elapsed, remaining, wet) {
            return v;
        }
        let busker = a == Fair && slot == 1;
        // The same reserved lane serves the cleaners' repeated passes
        // and a longer study/meal stop. Keep
        // the cross-aisle clear until this party has filed in, and restore
        // the departure pose before anyone needs it on the return walk.
        let dwell = elapsed.min(remaining).saturating_sub(500);
        let cycle = match a {
            Sweep | Clean => 150,
            Load | Build => 240,
            _ => 0,
        };
        let pass = if cycle > 0 {
            1. - (2. * (dwell % cycle) as f32 / cycle as f32 - 1.).abs()
        } else {
            0.
        };
        let d = if a == Study {
            1.84
        } else {
            4.6 - (2.65 * wet + (1. - wet) * 2.5 * pass)
        };
        let start_d = if matches!(self.site.kind, Marble | Italy | Garden) {
            5.8
        } else {
            -2.5
        };
        // During building work the delivery enters along the outer edge;
        // occupants take the clear central entrance once the shop opens.
        let route = if a == Build {
            // Keep both the turn and the wet-weather destination outside
            // the growing scaffold/pallet exclusion, level with receiving.
            let lane = [2.25, 2.94, 3.65][self.stage as usize];
            [
                (side * 8., 5.5),
                (side * 8., lane),
                (x, lane),
                (x, d.max(lane)),
            ]
        } else {
            [(0., start_d), (0., 3.), (x, 3.), (x, d)]
        };
        let progress = elapsed.min(remaining) as f32 / 20.;
        let (u, v, yaw, mut moving) = path(&route, progress, remaining < elapsed);
        let mut pos = self.site.point(u, v);
        let mut yaw = self.site.yaw + yaw;
        if pass > 0. && wet == 0. {
            let inward = (dwell % cycle < cycle / 2) == (elapsed < remaining);
            yaw = self.site.yaw + if inward { 0. } else { PI };
            moving = true;
        }
        if !moving {
            yaw = if a == Study {
                self.site.yaw
            } else if eating {
                self.site.yaw + PI
            } else {
                self.site.yaw - side * FRAC_PI_2
            };
            if busker {
                yaw = self.site.yaw + FRAC_PI_2;
            }
            if matches!(a, Shift | Class) {
                // Outbound and inbound lines trade sides on separate paths.
                // Meet back at the reserved spot before filing through the door.
                let period = 600;
                let t = (dwell % period) as f32 * TAU / period as f32;
                let reach = 3.5;
                let dx = -side * reach * (1. - t.cos()) * 0.5;
                let lane = side * 0.72 * t.sin();
                let dry = 1. - wet;
                pos = self.site.point(u + dx * dry, v + lane * dry);
                if dry > 0. && dwell > 0 {
                    let reverse = if remaining < elapsed { PI } else { 0. };
                    yaw = self.site.yaw
                        + (-side * reach * t.sin()).atan2(-side * 1.44 * t.cos())
                        + reverse;
                    moving = true;
                }
            }
        }
        moving |= a != Study && wet > 0. && wet < 1.;
        Visit {
            id,
            p: pos,
            yaw,
            moving,
            goods: !busker
                && match a {
                    Load | Build => pass > 0.5,
                    Dinner | Fair => remaining < elapsed,
                    _ => false,
                },
            performs: busker && !moving,
            sweeping: matches!(a, Sweep | Clean) && dwell > 0,
            sheltered: v <= 2.5 && u.abs() > 2.,
            seated: !moving && (a == Study || (eating && wet == 0.)),
        }
    }
    // The indoor half is not part of the public forecourt count. Continue
    // from the exact end of each trip, then leave the aisle for the counter
    // or the desk. Sample backwards before the next departure, even on load.
    pub fn indoor(&self) -> Option<Visit> {
        if self.site.kind == Workshop && self.activity() == Trade {
            // Staff the west face of the long motor bench. Leave the
            // centre aisle free for customers entering from the apron.
            let (d, yaw, moving) = self.bench_round();
            return Some(Visit {
                id: REPAIRER,
                p: self.site.point(1.55, d),
                yaw,
                moving,
                goods: false,
                performs: false,
                sweeping: false,
                sheltered: true,
                seated: false,
            });
        }
        if self.site.kind != Rise || self.time.weekend() || self.worker().is_some() {
            return None;
        }
        let now = self.time.now;
        let (arrive, leave, x) = match self.time.minute {
            0..=369 => (0, 370 * 450, 80.),
            370..=719 => (370 * 450 + COMMUTE, 720 * 450, 0.),
            750..=929 => (750 * 450 + LUNCH, 930 * 450, 0.),
            930.. => (930 * 450 + COMMUTE, 1440 * 450, 80.),
            _ => return None,
        };
        let since = if arrive == 0 { u32::MAX } else { now - arrive };
        let until = if leave == 1440 * 450 {
            u32::MAX
        } else {
            leave - now
        };
        if x == 0. && since.min(until) >= 100 {
            return Some(self.bread_round(since, until));
        }
        let route = [(x, -1.2), (x, -4.25), (x + 1.8, -4.25)];
        let (u, d, yaw, moving) = path(&route, since.min(until) as f32 / 20., since > until);
        Some(Visit {
            id: BAKER,
            p: self.site.point(u, d),
            yaw: if moving { yaw } else { PI },
            moving,
            goods: moving && since < until && self.stock > 0 && arrive >= 750 * 450,
            performs: false,
            sweeping: false,
            sheltered: true,
            seated: false,
        })
    }
    // Alley Flats -> First Rise -> lunch on the apron -> First Rise -> home.
    // The street roster owns the exact handoff tick at each end.
    fn worker(&self) -> Option<Visit> {
        if self.site.kind != Rise || self.time.weekend() {
            return None;
        }
        let (start, back, lunch) = match self.time.minute {
            370..=374 => (370, false, false),
            720..=749 => (720, false, true),
            750..=751 => (750, true, true),
            930..=934 => (930, true, false),
            _ => return None,
        };
        // Stay on the building side of the Ridge viaduct (its north edge
        // reaches z=14.35). Step out to the original apron at world x=54,
        // west of the climb. Splitting the outward leg keeps both threshold
        // times and the 90.4 m round-trip leg unchanged in old snapshots.
        let travel = [
            (80., -1.2),
            (80., 2.5),
            (30., 2.5),
            (30., 4.),
            (0., 4.),
            (0., -1.2),
        ];
        let break_path = [(0., -1.2), (0., 3.), (-5., 3.)];
        let route: &[(f32, f32)] = if lunch { &break_path } else { &travel };
        let length = if lunch { LUNCH } else { COMMUTE };
        let ticks = self.time.now - start * 450;
        if ticks > length && (!lunch || back) {
            return None;
        }
        if lunch && !back && ticks > LUNCH {
            return Some(self.paper_break(ticks - LUNCH));
        }
        let distance = if back { length - ticks } else { ticks };
        let (x, d, yaw, moving) = path(route, distance as f32 / 20., back);
        Some(Visit {
            id: BAKER,
            p: self.site.point(x, d),
            yaw,
            moving,
            goods: back && self.stock > 0,
            performs: false,
            sweeping: false,
            sheltered: false,
            seated: false,
        })
    }
}
fn path(points: &[(f32, f32)], mut meters: f32, back: bool) -> (f32, f32, f32, bool) {
    for pair in points.windows(2) {
        let (x, d) = pair[0];
        let (dx, dd) = (pair[1].0 - x, pair[1].1 - d);
        let length = dx.hypot(dd);
        if meters < length {
            return (
                x + dx * meters / length,
                d + dd * meters / length,
                dx.atan2(-dd) + if back { PI } else { 0. },
                true,
            );
        }
        meters -= length;
    }
    let &(x, d) = points.last().unwrap();
    (x, d, 0., false)
}

#[cfg(test)]
mod transitions;

#[cfg(test)]
mod resident_ledger {
    use super::*;
    use std::collections::BTreeSet;

    fn at(day: u64, minute: u64) -> u64 {
        (day * 1440 + minute - 350) * MINUTE
    }

    fn roster(program: &Program) -> BTreeSet<u32> {
        let mut ids = BTreeSet::new();
        let mut seats = BTreeSet::new();
        program.visitors(|v| {
            assert!(ids.insert(v.id));
            if v.seated {
                assert!(seats.insert((v.p.x.to_bits(), v.p.z.to_bits())));
            }
        });
        assert_eq!(ids.len(), program.count());
        assert!(seats.len() <= program.window.capacity as usize);
        if let Some(v) = program.indoor() {
            assert!(ids.insert(v.id));
        }
        ids
    }

    #[test]
    fn weekday_weekend_release_receipts_and_teardown() {
        let site = |kind| *SITES.iter().find(|s| s.kind == kind).unwrap();
        for day in [0, 5] {
            let mut g = Game {
                tick: at(day, 365),
                ..Default::default()
            };
            dispatch(&mut g);
            let receipt = g.changes.clone();
            dispatch(&mut g);
            assert_eq!(g.changes, receipt);
            for (m, expected) in [(472, Class), (732, Lunch), (902, Pickup), (1034, Shift)] {
                g.tick = at(day, m);
                let mut ids = BTreeSet::new();
                let mut doors = 0;
                for &s in SITES.iter() {
                    let p = Program::new(&g, s);
                    let group = roster(&p);
                    for id in group {
                        assert!(ids.insert(id), "duplicate {id} at {}", s.name);
                    }
                    p.visitors(|v| doors += usize::from(v.p.dist(s.door) < 1.));
                }
                let kind = if matches!(m, 472 | 902) {
                    School
                } else {
                    Exchange
                };
                let pulse = Program::new(&g, site(kind));
                assert_eq!(pulse.activity() == expected, day == 0);
                assert_eq!(
                    Program::new(&g, site(Lantern)).stock,
                    18 - ((m - 365) / 60) as i32
                );
                assert_eq!(g.changes, receipt);
                eprintln!(
                    "day={day} minute={m} distinct={} at doors={doors}",
                    ids.len()
                );
            }
            for (m, state) in [(1358, Dinner), (1362, Sweep), (1375, Closed)] {
                g.tick = at(day, m);
                let p = Program::new(&g, site(Lantern));
                assert_eq!(p.activity(), state);
                assert_eq!(roster(&p).is_empty(), state == Closed);
            }
            if day == 5 {
                for (m, state) in [(950, Fair), (962, Sweep), (990, Closed)] {
                    g.tick = at(day, m);
                    dispatch(&mut g);
                    let p = Program::new(&g, site(Guild));
                    assert_eq!(p.activity(), state);
                    assert_eq!(p.collected, state == Closed);
                    assert_eq!(roster(&p).is_empty(), state == Closed);
                    if p.collected {
                        assert!(p.cue().contains("lane open"));
                    }
                }
            }
        }
    }

    #[test]
    fn full_shelter_keeps_the_same_party_and_seats() {
        let site = *SITES.iter().find(|s| s.kind == Lantern).unwrap();
        let mut g = Game {
            tick: at(0, 365),
            ..Default::default()
        };
        dispatch(&mut g);
        // Hold the same batch, slots and dwell time. Change only the local
        // weather clock to compare both extremes of the shelter transition.
        g.tick = at(0, 1024);
        let mut p = Program::new(&g, site);
        let mut snapshots = [None, None];
        for dt in (0..=24_300).step_by(90) {
            p.tick = g.tick + dt;
            let mut group = Vec::new();
            p.visitors(|v| group.push(v));
            if group.len() == 10
                && group
                    .iter()
                    .all(|v| !v.moving && v.sheltered == p.raining())
            {
                snapshots[usize::from(p.raining())] = Some(group);
            }
            if snapshots.iter().all(Option::is_some) {
                break;
            }
        }
        let [dry, wet] = snapshots.map(Option::unwrap);
        assert_eq!(dry.iter().filter(|v| v.seated).count(), 10);
        assert_eq!(wet.iter().filter(|v| v.sheltered).count(), 10);
        for (i, v) in wet.iter().enumerate() {
            assert_eq!(dry[i].id, v.id);
            assert!(v.p.dist(dry[i].p) > 2.);
            assert!(wet[..i].iter().all(|other| v.p.dist(other.p) > 0.9));
        }
        assert_eq!(roster(&p).len(), 10);
    }

    #[test]
    fn party_enters_and_leaves_each_reserved_place_once() {
        let site = *SITES.iter().find(|s| s.kind == Lantern).unwrap();
        let mut g = Game {
            tick: at(0, 365),
            ..Default::default()
        };
        dispatch(&mut g);
        let start = at(0, 1020);
        let mut entered = BTreeSet::new();
        let mut left = BTreeSet::new();
        let mut previous = BTreeSet::new();
        let mut crossings = std::collections::BTreeMap::<u32, (bool, usize)>::new();
        let mut capacity = 0;
        // The last slot leaves on the first tick of the next batch.
        for dt in 0..=12 * MINUTE {
            g.tick = start + dt;
            let p = Program::new(&g, site);
            let active = if dt == 12 * MINUTE {
                let next = roster(&p);
                assert!(next.is_disjoint(&entered));
                BTreeSet::new()
            } else {
                p.visitors(|v| {
                    let (s, c) = site.yaw.sin_cos();
                    let outside = (v.p.x - site.door.x) * s + (v.p.z - site.door.z) * c < 0.;
                    let state = crossings.entry(v.id).or_insert((false, 0));
                    if outside != state.0 {
                        assert!(v.p.dist(site.door) < 0.06);
                        state.0 = outside;
                        state.1 += 1;
                    }
                });
                roster(&p)
            };
            for &id in active.difference(&previous) {
                assert!(entered.insert(id));
            }
            for &id in previous.difference(&active) {
                assert!(left.insert(id));
            }
            capacity = capacity.max(active.len());
            previous = active;
        }
        assert_eq!((capacity, entered.len()), (10, 10));
        assert_eq!(entered, left);
        assert_eq!(crossings.len(), 10);
        assert!(crossings.values().all(|&v| v == (false, 2)));
    }
}
