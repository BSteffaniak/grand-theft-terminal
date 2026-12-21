//! District jobs use the same surveyed kerbs as player recall and parking.
//! One active reservation per round, independent of the nearest camera.
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Round {
    Court,
    Parcel,
    Sweep,
    Recycle,
    Maintain,
}
use Round::*;
const ROUNDS: [Round; 5] = [Court, Parcel, Sweep, Recycle, Maintain];
const PENDING: &str = "service/street/parcel-pending";
const IN: i32 = 144;
const OUT: i32 = 384;
const FINISH: i32 = OUT + IN;

impl Round {
    fn keys(self) -> [&'static str; 4] {
        match self {
            Court => [
                "service/street/court",
                "service/street/court-site",
                "service/street/court-wait",
                "service/street/court-done",
            ],
            Parcel => [
                "service/street/parcel",
                "service/street/parcel-site",
                "service/street/parcel-wait",
                "service/street/parcel-done",
            ],
            Recycle => [
                "service/street/recycle",
                "service/street/recycle-site",
                "service/street/recycle-wait",
                "service/street/recycle-done",
            ],
            Maintain => [
                "service/street/maintain",
                "service/street/maintain-site",
                "service/street/maintain-wait",
                "service/street/maintain-done",
            ],
            Sweep => [
                "service/street/sweep",
                "service/street/sweep-site",
                "service/street/sweep-wait",
                "service/street/sweep-done",
            ],
        }
    }
    // Search twice more while the slot is young. Even an uninterrupted
    // trip takes longer than this retry window, so it cannot run twice.
    fn slot(self, tick: u64) -> Option<u64> {
        let age = tick % 900;
        if !matches!(age, 0 | 150 | 300) {
            return None;
        }
        let start = tick - age;
        let m = env::minutes(start);
        let weekday = crate::places::day(start) % 7 < 5;
        let headway = match self {
            Court => traffic::parking_headway(start, 3600),
            Parcel if (300..539).contains(&m) && !weekday => 3600,
            Parcel if (300..539).contains(&m) => 1800,
            Recycle if m == 60 => 900,
            Maintain if m == 150 => 900,
            Sweep if (210..300).contains(&m) => 900,
            _ => return None,
        };
        start.is_multiple_of(headway).then_some(start)
    }

    // Relative requests per surveyed bay, not absolute population counts.
    fn demand(self, area: &str, m: u32, weekday: bool) -> u32 {
        match (self, area, m) {
            (Court, "Exchange" | "University", 420..=539) if weekday => 5,
            (Court, "Garden Belt" | "Old Town", 960..=1110) if weekday => 5,
            (Court, "Chinatown" | "Old Town", 600..=959) if !weekday => 4,
            (Parcel, "Docklands" | "Chinatown", 300..=419) => 4,
            (Parcel, "Exchange" | "University", 420..=539) => 4,
            (Sweep, "Old Town" | "Chinatown", _) => 2,
            _ => 1,
        }
    }

    fn destination(self, g: &Game, slot: u64) -> Option<usize> {
        let m = env::minutes(slot);
        let weekday = crate::places::day(slot) % 7 < 5;
        if self == Parcel && get(g, PENDING) > 0 {
            let id = get(g, PENDING) as usize - 1;
            if STOPS.get(id).is_some_and(|&s| self.accepts(s, m)) {
                return Some(id);
            }
        }
        let serviced = |s: Site| get(g, &self.receipt(s)) == crate::places::day(slot) + 1;
        let weight = |s: Site| self.demand(world::neighborhood(s.bay), m, weekday);
        let eligible = STOPS.iter().copied().enumerate().filter(|&(k, s)| {
            self.accepts(s, m)
                && (!matches!(self, Parcel | Recycle | Maintain) || ACCESS[k])
                // One shelf per loading bench. Claiming its kit reopens
                // demand; do not pile up crates at an unattended address.
                && (self != Parcel || get(g, &activity::supplies(s)) == 0)
                && (!matches!(self, Recycle | Maintain) || !serviced(s))
        });
        let total: u32 = eligible.clone().map(|(_, s)| weight(s)).sum();
        // Spread successive slots across the whole map even for headways
        // that share factors with the bay count. Retries keep the same goal.
        let phase = (slot / 900) as u32;
        let mut ticket = (u64::from(phase.wrapping_mul(0x9e37_79b9)) * u64::from(total)) >> 32;
        let (target, goal) = eligible.clone().find(|&(_, s)| {
            let count = u64::from(weight(s));
            if ticket < count {
                return true;
            }
            ticket -= count;
            false
        })?;
        let available = |s: Site| {
            !blocked(g, s.bay)
                && !blocked(g, self.body(s, 1).pos)
                // A free stall behind a blocked turn or merge is not usable.
                // Try the next closest court before committing the vehicle.
                && (self != Court
                    || [36, 72, 97, 122, FINISH - 48, FINISH - 24, FINISH]
                        .into_iter()
                        .all(|n| !blocked(g, self.body(s, n).pos)))
                && !ROUNDS
                    .iter()
                    .any(|r| r.site(g).is_some_and(|a| a.bay.dist(s.bay) < 36.))
        };
        // A parcel is a consignment, not a fungible parking request.
        if self == Parcel || available(goal) {
            return Some(target);
        }
        // Search outwards from the requested address, not in map key order.
        eligible
            .filter(|&(k, s)| k != target && available(s))
            .min_by(|(_, a), (_, b)| a.bay.dist(goal.bay).total_cmp(&b.bay.dist(goal.bay)))
            .map(|(k, _)| k)
    }
    fn receipt(self, s: Site) -> String {
        format!("{}/{:.0}/{:.0}", self.keys()[3], s.kiosk.x, s.kiosk.z)
    }

    fn accepts(self, s: Site, m: u32) -> bool {
        match self {
            Court => s.garage(),
            Parcel => s.role(m) == Use::Loading,
            Recycle | Maintain => s.role(m) == Use::Bins,
            Sweep => !s.garage() && s.role(m) == Use::Parking,
        }
    }
    fn site(self, g: &Game) -> Option<Site> {
        let id = get(g, self.keys()[1]);
        if id <= 0 {
            return None;
        }
        STOPS.get(id as usize - 1).copied()
    }
    fn body(self, s: Site, n: i32) -> Car {
        // Enter from the signed approach. Back out of the covered stall
        // before merging forward; never turn across opposing lanes.
        let reverse = self == Court && n > OUT;
        let t = if reverse { FINISH - n } else { n };
        let (r, d, angle) = match self {
            Sweep => (4.4, -12. + n as f32 * 24. / FINISH as f32, 0.),
            Court if t > 72 => {
                let a = (t - 72).min(50) as f32 / 50. * PI * 0.5;
                (
                    2.2 + 6. * (1. - a.cos()) + (t - 122).clamp(0, 22) as f32 * 5.3 / 22.,
                    -7.55 + 6. * a.sin(),
                    a,
                )
            }
            Court if reverse => (2.2, -7.55 + (72 - t) as f32 * 0.22, 0.),
            Court => (2.2, -15. + t as f32 * 7.45 / 72., 0.),
            Parcel | Recycle | Maintain => {
                let u = (n.min(IN) + (n - OUT).max(0)) as f32 / IN as f32 - 1.;
                let a = u * PI;
                (
                    2.2 + 1.225 * (1. + a.cos()),
                    u * 13.,
                    (-1.225 * PI * a.sin()).atan2(13.),
                )
            }
        };
        Car {
            pos: s.point(r, d),
            yaw: s.yaw + angle,
            color: match self {
                Court => 0x6596aa,
                Parcel => 0xb44531,
                Sweep => 0xf19724,
                Recycle => 0x248275,
                Maintain => 0xe6b040,
            },
            ..Default::default()
        }
    }
    fn advance(self, g: &mut Game) {
        let [progress, id, wait, done] = self.keys();
        let n = get(g, progress);
        let m = env::minutes(g.tick);
        if n == 0 {
            let Some(slot) = self.slot(g.tick) else {
                return;
            };
            let Some(k) = self.destination(g, slot) else {
                return;
            };
            if self == Parcel {
                let s = STOPS[k];
                set(g, PENDING, k as i32 + 1);
                if blocked(g, s.bay)
                    || blocked(g, self.body(s, 1).pos)
                    || ROUNDS
                        .iter()
                        .any(|r| r.site(g).is_some_and(|a| a.bay.dist(s.bay) < 36.))
                {
                    return;
                }
            }
            set(g, id, k as i32 + 1);
            set(g, progress, 1);
            return;
        }
        let Some(s) = self.site(g) else {
            for key in [progress, id, wait] {
                set(g, key, 0);
            }
            return;
        };
        let delay = get(g, wait);
        if n >= FINISH || delay >= 600 || (n <= OUT && !self.accepts(s, m)) {
            if n == FINISH {
                let total = get(g, done).saturating_add(1);
                set(g, done, total);
            }
            for key in [progress, id, wait] {
                set(g, key, 0);
            }
        } else if blocked(g, self.body(s, n + 1).pos)
            || (matches!(self, Parcel | Recycle | Maintain)
                && (IN..OUT).contains(&n)
                && (blocked(g, s.courier(n + 1)) || !s.traversable(n, g.tick)))
            || (n <= IN && blocked(g, s.bay))
            || (self == Court && n == OUT && blocked(g, s.point(2.2, -8.)))
        {
            set(g, wait, delay + 1);
        } else {
            set(g, wait, 0);
            // At the doorstep the courier turns back empty-handed. Credit
            // exactly on this persisted transition, never while waiting.
            if self == Parcel && n + 1 == IN + 120 {
                let key = activity::supplies(s);
                let count = get(g, &key).saturating_add(1);
                set(g, &key, count);
                set(g, PENDING, 0);
            }
            // Maintenance finishes at the serviced stand; recycling only
            // counts once the bin reaches the truck, not at pickup.
            if (self == Maintain && n + 1 == IN + 120) || (self == Recycle && n + 1 == OUT) {
                let today = crate::places::day(g.tick) + 1;
                set(g, &self.receipt(s), today);
            }
            set(g, progress, n + 1);
        }
    }
}
impl Site {
    // Unload behind the truck, clear the kerb, then turn along the service
    // side of the kiosk to the actual bench. Retrace the same route empty.
    fn courier(self, n: i32) -> Pos {
        self.courier_on(n, self.service_side())
    }

    fn courier_on(self, n: i32, side: f32) -> Pos {
        let t = (120 - (n - IN - 120).abs()).clamp(0, 120) as f32;
        // Pass behind the kiosk, not through the stand. Keep its public
        // face free for visitors throughout the unloading window.
        if t <= 60. {
            self.point(6.65 + (side - 6.65) * t / 60., -1.)
        } else if t <= 100. {
            self.point(side, -1. + (t - 60.) / 20.)
        } else {
            self.point(side + (9.65 - side) * (t - 100.) / 20., 1.)
        }
    }

    fn service_side(self) -> f32 {
        for r in [12., 11.5, 11., 10.5] {
            let p = self.point(r, 0.);
            if matches!(urban::ground(p.x, p.z).usage, Land::Service | Land::Passage)
                && [-1., 0., 1.]
                    .into_iter()
                    .all(|d| !world::solid(self.point(r, d)))
            {
                return r;
            }
        }
        8.85 // street-facing handoff where no rear service strip exists
    }

    fn traversable(self, n: i32, tick: u64) -> bool {
        let side = self.service_side();
        Self::can_walk(self.courier_on(n, side), self.courier_on(n + 1, side), tick)
    }

    // The survey is static, but walk is directional: retain both legs and
    // use the exact planned point (not the walk result) for each new step.
    fn accessible(self) -> bool {
        if !matches!(self.kind, 1 | 2) {
            return false;
        }
        let side = self.service_side();
        let mut a = self.courier_on(IN, side);
        for n in IN + 1..=OUT {
            let b = self.courier_on(n, side);
            if !Self::can_walk(a, b, 0) {
                return false;
            }
            a = b;
        }
        true
    }

    fn can_walk(a: Pos, b: Pos, tick: u64) -> bool {
        let q = world::walk(a, b.x - a.x, b.z - a.z, tick);
        q.dist(b) < 0.002 && (q.y - b.y).abs() < 0.05
    }

    fn point(self, r: f32, d: f32) -> Pos {
        let (sin, cos) = self.yaw.sin_cos();
        ground(
            self.kiosk.x + cos * (r - 9.65) + sin * d,
            self.kiosk.z - sin * (r - 9.65) + cos * d,
        )
    }
}
static STOPS: LazyLock<Vec<Site>> = LazyLock::new(|| {
    SITES
        .values()
        .flatten()
        .copied()
        .filter(|s| {
            !streets()
                .crossings
                .iter()
                .any(|j| s.kiosk.dist(j.center) < 25.)
                && (-15..=13).all(|d| {
                    [2.2, 4.4].into_iter().all(|r| {
                        let p = s.point(r, d as f32);
                        !world::solid(p)
                            && world::road_distance(p.x, p.z) < 5.8
                            && (p.y - s.bay.y).abs() < 1.
                    })
                })
        })
        .collect()
});
// Do not compact STOPS: active snapshots refer to its stable site indices.
static ACCESS: LazyLock<Vec<bool>> =
    LazyLock::new(|| STOPS.iter().copied().map(Site::accessible).collect());

pub(super) fn reserved(g: &Game, p: Pos) -> bool {
    ROUNDS
        .into_iter()
        .filter_map(|round| round.site(g))
        .any(|s| s.bay.dist(p) < 5.5 && (s.bay.y - p.y).abs() < 2.)
}
fn blocked(g: &Game, p: Pos) -> bool {
    occupied(g, p, 4.8)
        || response::regional_units(g).any(|c| (c.pos.y - p.y).abs() < 1.8 && c.pos.dist(p) < 5.5)
        || response::closures(g).any(|q| (q.y - p.y).abs() < 1.5 && q.dist(p) < 5.5)
        || g.players
            .iter()
            .any(|q| q.pos.dist(p) < 2.6 && (q.pos.y - p.y).abs() < 2.)
}
pub(in crate::city) fn step(g: &mut Game) {
    // Overlap the immutable survey with play. If spawning fails or a loaded
    // world immediately needs dispatch, ACCESS still initializes synchronously.
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("curb-survey".into())
            .spawn(|| {
                LazyLock::force(&ACCESS);
            });
    });
    for r in ROUNDS {
        r.advance(g);
    }
}
pub(in crate::city) fn round_bodies(g: &Game) -> [Option<(Car, usize)>; 5] {
    ROUNDS.map(|r| {
        r.site(g)
            .map(|s| (r.body(s, get(g, r.keys()[0])), usize::from(r != Court)))
    })
}

pub(in crate::city::life) fn vehicles(g: &Game) -> impl Iterator<Item = Option<(Car, usize)>> + '_ {
    round_bodies(g).into_iter().chain(responders(g))
}

pub(in crate::city) fn responders(g: &Game) -> impl Iterator<Item = Option<(Car, usize)>> + '_ {
    response::regional_units(g).map(|c| Some((c, 1)))
}
pub(super) fn draw(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    for c in response::regional_units(g) {
        if eye.dist(c.pos) < 105. {
            drive::vehicle(out, &c, 1, true);
            out.push(Block::new(
                Pos::new(c.pos.x, c.pos.y + 2.35, c.pos.z),
                0.9,
                0.18,
                0.3,
                if g.tick % 30 < 15 { 0xff4422 } else { 0x2255ff },
            ));
        }
    }
    for (r, body) in ROUNDS.into_iter().zip(round_bodies(g)) {
        let Some((c, class)) = body else {
            continue;
        };
        if eye.dist(c.pos) > 105. {
            continue;
        }
        drive::vehicle(out, &c, class, eye.dist(c.pos) < 55.);
        if r == Sweep {
            for x in [-0.94, 0.94] {
                out.push(Block::part(
                    c.pos,
                    Pos::new(x, 0.15, 1.75),
                    Pos::new(0.86, 0.23, 0.86),
                    0x344851,
                    c.yaw + (g.tick % 32) as f32 * PI / 16.,
                    0.,
                    0.,
                ));
            }
        }
        let n = get(g, r.keys()[0]);
        if matches!(r, Parcel | Recycle | Maintain) && (IN..OUT).contains(&n) {
            let s = r.site(g).unwrap();
            let p = s.courier(n);
            let q = s.courier(n + 1);
            let w = Walker {
                x: p.x,
                z: p.z,
                yaw: (q.x - p.x).atan2(q.z - p.z),
                walking: get(g, r.keys()[2]) == 0,
            };
            draw_person(out, p, w, 98, g.tick, true, true);
            if r == Recycle || r == Maintain {
                let bin = if r == Recycle && n >= IN + 120 {
                    p
                } else {
                    s.courier(IN + 120)
                };
                let color = if r == Recycle {
                    0x248275
                } else if get(g, &r.receipt(s)) == crate::places::day(g.tick) + 1 {
                    0x41b778
                } else {
                    0xe6b040
                };
                out.push(Block::new(
                    Pos::new(bin.x, bin.y + 0.45, bin.z),
                    0.55,
                    0.9,
                    0.55,
                    color,
                ));
            } else if n < IN + 120 {
                out.push(Block::part(
                    p,
                    Pos::new(0., 1., 0.4),
                    Pos::new(0.54, 0.42, 0.42),
                    0xd4ad72,
                    w.yaw,
                    0.,
                    0.,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survey_matches_independent_steps_at_every_stop() {
        for (i, &s) in STOPS.iter().enumerate() {
            let expected = matches!(s.kind, 1 | 2)
                && (IN..OUT).all(|n| {
                    let a = s.courier(n);
                    let b = s.courier(n + 1);
                    let q = world::walk(a, b.x - a.x, b.z - a.z, 0);
                    q.dist(b) < 0.002 && (q.y - b.y).abs() < 0.05
                });
            assert_eq!(ACCESS[i], expected, "stop {i}");
        }
    }

    #[test]
    fn commute_reverses_and_weekends_move_the_peak() {
        let morning = 70 * 450; // 07:00, outside the base headway
        let weekend = 5 * DAY;
        assert_eq!(Court.slot(morning), Some(morning));
        assert_eq!(Court.slot(weekend + morning), None);
        let lunch = 252 * 450;
        assert_eq!(Court.slot(lunch), None);
        assert_eq!(Court.slot(weekend + lunch), Some(weekend + lunch));
        let office = |m| Court.demand("Exchange", m, true);
        let home = |m| Court.demand("Garden Belt", m, true);
        assert!(office(480) > home(480));
        assert!(office(1020) < home(1020));
        assert!(Parcel.demand("Docklands", 360, true) > Parcel.demand("Exchange", 360, true));
        assert!(Parcel.demand("Docklands", 480, true) < Parcel.demand("Exchange", 480, true));
    }

    #[test]
    fn blocked_delivery_retries_its_address_and_finishes_once() {
        let mut g = Game {
            tick: 188 * 450, // final weekday slot at 08:58
            ..Default::default()
        };
        let target = Parcel.destination(&g, g.tick).unwrap();
        g.cars.push(Car {
            pos: STOPS[target].bay,
            ..Default::default()
        });
        Parcel.advance(&mut g);
        assert!(Parcel.site(&g).is_none());
        assert_eq!(get(&g, Parcel.keys()[3]), 0);
        g.cars.clear();
        g.tick += 150;
        Parcel.advance(&mut g);
        assert_eq!(get(&g, Parcel.keys()[1]), target as i32 + 1);
        let address = activity::supplies(STOPS[target]);
        assert_eq!(get(&g, &address), 0);
        for _ in 0..750 {
            g.tick += 1;
            Parcel.advance(&mut g);
        }
        assert_eq!(env::minutes(g.tick), 540);
        assert!(Parcel.site(&g).is_none());
        assert_eq!(get(&g, Parcel.keys()[3]), 1);
        assert_eq!(get(&g, &address), 1);
        assert_eq!(Parcel.slot(g.tick), None);
    }

    #[test]
    fn service_alley_handoff_replays_to_the_bench() {
        let (index, &s) = STOPS
            .iter()
            .enumerate()
            .find(|&(i, s)| s.kind == 1 && ACCESS[i] && s.service_side() > 10.)
            .expect("connected service alley");
        let mut g = Game {
            tick: 1800,
            ..Default::default()
        };
        set(&mut g, PENDING, index as i32 + 1);
        let stock = activity::supplies(s);
        let mut alley = false;
        for n in 1..=FINISH {
            Parcel.advance(&mut g);
            assert_eq!(get(&g, Parcel.keys()[0]), n);
            if (IN..OUT).contains(&n) {
                let p = s.courier(n);
                alley |= matches!(urban::ground(p.x, p.z).usage, Land::Service | Land::Passage);
            }
            assert_eq!(get(&g, &stock), i32::from(n >= IN + 120));
            g.tick += 1;
        }
        assert!(alley && activity::at_bench(s, s.courier(IN + 120)));
    }

    #[test]
    fn cutoff_keeps_address_until_legal_unload_then_one_builder() {
        let mut g = Game {
            tick: 188 * 450,
            ..Default::default()
        };
        let target = Parcel.destination(&g, g.tick).unwrap();
        let s = STOPS[target];
        let stock = activity::supplies(s);
        g.cars.push(Car {
            pos: s.bay,
            ..Default::default()
        });
        for _ in 0..=900 {
            Parcel.advance(&mut g);
            assert!(Parcel.site(&g).is_none());
            g.tick += 1;
        }
        assert_eq!(get(&g, &stock), 0);
        g.cars.clear();
        g.tick = DAY;
        Parcel.advance(&mut g);
        assert_eq!(get(&g, Parcel.keys()[1]), target as i32 + 1);
        for _ in 1..IN + 119 {
            g.tick += 1;
            Parcel.advance(&mut g);
        }
        assert_eq!(get(&g, &stock), 0);
        g.players.push(crate::model::Player {
            pos: s.point(9.65, 1.),
            ..Default::default()
        });
        Parcel.advance(&mut g);
        assert_eq!(get(&g, &stock), 0);
        g.players[0].pos = Pos::default();
        g.tick += 1;
        Parcel.advance(&mut g);
        assert_eq!(get(&g, &stock), 1);
        let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        g.players[0].pos = s.point(9.65, 1.);
        super::super::use_site(&mut g, 0);
        assert_eq!(get(&g, "jobs:0:stand-kit"), 1);
        g.players.clear();
        for _ in 0..FINISH {
            g.tick += 1;
            Parcel.advance(&mut g);
        }
        assert_eq!(get(&g, &stock), 0);
        assert_eq!(get(&g, Parcel.keys()[3]), 1);
    }

    #[test]
    fn full_shelves_hold_dispatch_until_a_kit_is_collected() {
        let mut g = Game::default();
        let target = Parcel.destination(&g, 0).unwrap();
        for &s in STOPS.iter().filter(|s| s.kind == 1) {
            set(&mut g, &activity::supplies(s), 1);
        }
        assert_eq!(Parcel.destination(&g, 0), None);
        let s = STOPS[target];
        g.players.push(crate::model::Player {
            pos: s.point(9.65, 1.),
            ..Default::default()
        });
        super::super::use_site(&mut g, 0);
        g.players.clear();
        assert_eq!(Parcel.destination(&g, 0), Some(target));
        for _ in 0..=FINISH {
            Parcel.advance(&mut g);
            g.tick += 1;
        }
        assert_eq!(get(&g, &activity::supplies(s)), 1);
        assert_eq!(Parcel.destination(&g, 1800), None);
    }

    #[test]
    fn municipal_rounds_release_and_roll_over() {
        for (round, minute) in [(Recycle, 60), (Maintain, 150)] {
            let mut g = Game::default();
            for day in 0..2 {
                g.tick = day * DAY + (1440 + minute - 350) * 450;
                round.advance(&mut g);
                let site = round.site(&g).expect("scheduled crew");
                assert!(reserved(&g, site.bay));
                let [progress, _, _, done] = round.keys();
                g.cars.push(Car {
                    pos: site.bay,
                    ..Default::default()
                });
                round.advance(&mut g);
                assert_eq!(get(&g, progress), 1);
                g.cars.clear();
                let receipt = round.receipt(site);
                let due = if round == Maintain { IN + 120 } else { OUT };
                let today = crate::places::day(g.tick) + 1;
                for n in 2..=FINISH + 1 {
                    g.tick += 1;
                    round.advance(&mut g);
                    assert_eq!(get(&g, &receipt) == today, n >= due);
                }
                assert!(!reserved(&g, site.bay));
                assert_eq!(get(&g, done), day as i32 + 1);
            }
        }
    }

    #[test]
    fn full_courts_retry_without_counting_failed_searches() {
        let mut g = Game {
            cars: STOPS
                .iter()
                .filter(|s| s.garage())
                .map(|s| Car {
                    pos: s.bay,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        assert!(!g.cars.is_empty(), "no connected court approach");
        Court.advance(&mut g);
        assert!(Court.site(&g).is_none());
        assert_eq!(get(&g, Court.keys()[3]), 0);
        g.cars.clear();
        g.tick = 150;
        let goal = STOPS[Court.destination(&g, 0).unwrap()];
        g.cars.push(Car {
            pos: Court.body(goal, FINISH).pos,
            ..Default::default()
        });
        assert!(!blocked(&g, goal.bay));
        let next = Court
            .destination(&g, 0)
            .expect("another court has a clear exit");
        assert!(STOPS[next].bay.dist(goal.bay) > 0.);
        assert_eq!(get(&g, Court.keys()[3]), 0);
        g.cars.clear();
        g.tick = 300; // last retry, well before the next off-peak slot
        Court.advance(&mut g);
        let s = Court.site(&g).unwrap();
        assert!(Court.body(s, IN).pos.dist(s.bay) < 1.6);
        assert!(Court.body(s, FINISH).pos.dist(s.point(2.2, 8.29)) < 0.1);
        for _ in 0..FINISH {
            g.tick += 1;
            Court.advance(&mut g);
        }
        assert_eq!(get(&g, Court.keys()[3]), 1);
        assert!(Court.site(&g).is_none());
    }

    #[test]
    fn rounds_hold_for_wheels_then_resume_on_the_same_deck() {
        for (round, tick) in [(Parcel, 1800), (Sweep, 1300 * 450)] {
            let mut g = Game {
                tick,
                ..Default::default()
            };
            round.advance(&mut g);
            let s = round.site(&g).expect("scheduled district round");
            let [progress, _, wait, done] = round.keys();
            g.cars.push(Car {
                pos: s.bay,
                ..Default::default()
            });
            round.advance(&mut g);
            assert_eq!(get(&g, progress), 1);
            assert_eq!(get(&g, wait), 1);
            g.cars[0].pos.y += 8.;
            for _ in 0..FINISH {
                g.tick += 1;
                round.advance(&mut g);
            }
            assert_eq!(get(&g, wait), 0);
            assert_eq!(get(&g, done), 1);
            assert!(round.site(&g).is_none());
        }
    }
}
