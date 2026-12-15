//! Meridian services and regional incident clocks. Progress lives in the authority snapshot;
//! neither the camera nor a blocked tick advances a vehicle or earns a receipt.
use super::*;
use std::collections::BTreeMap;
use std::ops::Bound::{Included, Unbounded};

const WARNING: i32 = 90;
const CLOSED: i32 = 540;
const LIFETIME: i32 = WARNING + CLOSED;
const REGION: &str = "service/street/closure/";

// One public snapshot entry per collision, including its support layer. The
// clock is the value so dispatch can advance it without rewriting coordinates.
fn regional(changes: &BTreeMap<String, i32>) -> impl Iterator<Item = (Pos, i32)> + '_ {
    changes
        .range::<str, _>((Included(REGION), Unbounded))
        .take_while(|(k, _)| k.starts_with(REGION))
        .filter_map(|(k, &remaining)| {
            let mut coords = k[REGION.len()..].split('/');
            let mut next = || Some(coords.next()?.parse::<i32>().ok()? as f32 / 10.);
            let p = Pos::new(next()?, next()?, next()?);
            (coords.next().is_none() && (1..=LIFETIME).contains(&remaining))
                .then_some((p, remaining))
        })
}

// The bus, map and physical medic share one Meridian stop. Never retarget a
// moving unit or replace its stop with a regional coordinate. Other calls get
// their own timed cordon, even while the ambulance is leaving.
pub(super) fn incident(changes: &mut BTreeMap<String, i32>, _tick: u64, p: Pos) {
    if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
        return;
    }
    let meridian = p.x > 0.
        && p.x < 5.6
        && (22.0..58.).contains(&p.z)
        && (p.y - world::height(p.x, p.z)).abs() < 1.;
    if !meridian
        && ((p.y - world::drive_height(p.x, p.z, p.y)).abs() >= 1.
            || (world::road_distance(p.x, p.z) > 6. && nearest(p, true).is_none()))
    {
        return;
    }
    // Multiple contacts in one pileup must not restart the warning or keep
    // a road closed indefinitely.
    if meridian
        && let Some(&site) = changes.get(SITE)
        && (p.z - site as f32).abs() < 8.
        && (changes.contains_key(INCIDENT) || changes.contains_key(MEDIC))
    {
        return;
    }
    if regional(changes).any(|(q, _)| (q.y - p.y).abs() < 1.8 && q.dist(p) < 6.) {
        return;
    }
    if meridian && !changes.contains_key(INCIDENT) && !changes.contains_key(MEDIC) {
        changes.insert(SITE.into(), p.z.round() as i32);
        changes.insert(INCIDENT.into(), LIFETIME);
    } else {
        let dm = |m: f32| (m * 10.).round() as i32;
        let suffix = format!("{}/{}/{}", dm(p.x), dm(p.y), dm(p.z));
        changes.insert(format!("{REGION}{suffix}"), LIFETIME);
        // Dispatch after contact collection so both cuts influence the first route.
        changes.insert(format!("{UNIT}{suffix}"), PENDING);
    }
}

// Publish both warning and closed phases. The lingering SITE during the
// ambulance's departure is not a closure.
pub(super) fn closures(g: &Game) -> impl Iterator<Item = Pos> + '_ {
    let site = get(g, SITE);
    let primary =
        (get(g, INCIDENT) > 0 && (22..=58).contains(&site)).then(|| ground(2.9, site as f32));
    primary
        .into_iter()
        .chain(regional(&g.changes).map(|(p, _)| p))
}

// Call before view's Meridian distance cull. The warning beacon precedes
// the cordon; markers are not collision bodies that can trap a car inside.
pub(super) fn draw(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    for (p, remaining) in regional(&g.changes) {
        if eye.dist(p) > 125. {
            continue;
        }
        let light = if g.tick % 30 < 15 { 0xffbf36 } else { 0x734524 };
        out.push(Block::new(
            Pos::new(p.x, p.y + 1., p.z),
            0.3,
            0.4,
            0.3,
            light,
        ));
        if remaining <= CLOSED {
            for (dx, dz) in [(0., 2.), (0., -2.), (2., 0.), (-2., 0.)] {
                let q = Pos::new(p.x + dx, p.y + 0.25, p.z + dz);
                out.push(Block::new(q, 0.27, 0.5, 0.27, 0xf36527));
            }
        }
    }
}

pub(super) fn cordons(g: &Game) -> impl Iterator<Item = Pos> + '_ {
    regional(&g.changes).filter_map(|(p, left)| (left <= CLOSED).then_some(p))
}

const UNIT: &str = "service/street/responder/";
const REGIONAL_DONE: &str = "service/street/regional-assisted";
const PENDING: i32 = i32::MIN;
const TREATMENT: i32 = 120;

// The ordinary survey is planar; port stakes carry the actual support datum.
// Keep their handles independent so adding an ordinary road cannot renumber a deck.
struct Road {
    points: &'static [Pos],
    metres: Vec<f32>,
    layered: bool,
}

fn roads(layered: bool) -> &'static [Road] {
    use std::sync::OnceLock;
    static LAND: OnceLock<Vec<Road>> = OnceLock::new();
    static PORT: OnceLock<Vec<Road>> = OnceLock::new();
    let index = if layered { &PORT } else { &LAND };
    index.get_or_init(|| {
        let survey = if layered {
            world::port_routes().collect::<Vec<_>>()
        } else {
            world::road_routes().collect()
        };
        survey
            .into_iter()
            .map(|(_, points)| {
                let mut metres = vec![0.];
                for w in points.windows(2) {
                    metres.push(metres.last().unwrap() + w[0].dist(w[1]));
                }
                Road {
                    points,
                    metres,
                    layered,
                }
            })
            .collect()
    })
}

impl Road {
    fn at(&self, m: f32) -> Pos {
        let i = self
            .metres
            .partition_point(|&d| d < m)
            .clamp(1, self.points.len() - 1);
        let t = ((m - self.metres[i - 1]) / (self.metres[i] - self.metres[i - 1])).clamp(0., 1.);
        let (a, b) = (self.points[i - 1], self.points[i]);
        Pos::new(
            a.x + (b.x - a.x) * t,
            a.y + (b.y - a.y) * t,
            a.z + (b.z - a.z) * t,
        )
    }

    fn lane(&self, m: f32, sign: f32) -> Car {
        let (a, b) = (self.at(m - sign), self.at(m + sign));
        let p = self.at(m);
        let mut pos = drive::offset(p, a, b, 2.2, 0.);
        pos.y = if self.layered {
            world::drive_height(pos.x, pos.z, p.y)
        } else {
            world::height(pos.x, pos.z)
        };
        Car {
            pos,
            yaw: (b.x - a.x).atan2(b.z - a.z),
            color: 0xf7f1da,
            ..Default::default()
        }
    }
}

// Negative handles distinguish routed crews from positive bearings in old saves.
fn nearest(p: Pos, layered: bool) -> Option<(i32, f32)> {
    let mut best = None;
    let mut distance = 6.1;
    for (id, road) in roads(layered).iter().enumerate() {
        for (i, w) in road.points.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            if (a.x - p.x).abs() > 12. || (a.z - p.z).abs() > 12. {
                continue;
            }
            let (x, z) = (b.x - a.x, b.z - a.z);
            let t = (((p.x - a.x) * x + (p.z - a.z) * z) / (x * x + z * z)).clamp(0., 1.);
            let q = Pos::new(a.x + x * t, a.y + (b.y - a.y) * t, a.z + z * t);
            let y = if layered {
                q.y
            } else {
                world::height(q.x, q.z)
            };
            if q.dist(p) < distance && (p.y - y).abs() < 1. {
                distance = q.dist(p);
                best = Some((
                    -(2 * id as i32 + 1 + i32::from(layered)),
                    road.metres[i] + t * a.dist(b),
                ));
            }
        }
    }
    best
}

mod junction;

#[derive(Clone, Copy)]
struct Run {
    handle: i32,
    post: i32,
    travel: i32,
}

impl Run {
    fn road(self) -> Option<&'static Road> {
        let id = (self.handle.checked_neg()? - 1) as usize;
        roads(id % 2 == 1).get(id / 2)
    }

    fn load(g: &Game, key: &str) -> Option<Self> {
        let handle = get(g, key);
        match handle {
            1..=628_320 => Some(Self {
                handle,
                post: 0,
                travel: 60,
            }),
            PENDING | 0 => None,
            ..=-1 => {
                let post = get(g, &format!("{key}/post")).checked_sub(1)?;
                let travel = get(g, &format!("{key}/travel"));
                let run = Self {
                    handle,
                    post,
                    travel,
                };
                if post < 0 {
                    return junction::valid(run).then_some(run);
                }
                let end = *run.road()?.metres.last()?;
                ((1..=246).contains(&travel.unsigned_abs())
                    && [post, post.saturating_add(travel)]
                        .into_iter()
                        .all(|m| (0.0..=end).contains(&(m as f32 * 0.5))))
                .then_some(run)
            }
            _ => None,
        }
    }

    fn car(self, p: Pos, n: i32) -> Option<Car> {
        let arrival = self.travel.abs();
        if n <= 0 {
            return None;
        }
        let step = n.min(2 * arrival + TREATMENT - n).min(arrival);
        if step < 0 {
            return None;
        }
        if self.handle > 0 {
            // Complete an in-flight legacy approach without moving it on load.
            let yaw = (self.handle - 1) as f32 / 100_000.;
            let d = 6. + (arrival - step) as f32 * 0.2;
            let (x, z) = (p.x - d * yaw.sin(), p.z - d * yaw.cos());
            return Some(Car {
                pos: Pos::new(x, world::drive_height(x, z, p.y), z),
                yaw,
                color: 0xf7f1da,
                ..Default::default()
            });
        }
        let sign = self.travel.signum();
        let mut car = if self.post < 0 {
            junction::car(self, step)?
        } else {
            self.road()?
                .lane((self.post + sign * step) as f32 * 0.5, sign as f32)
        };
        car.spin = step as f32 / 0.68;
        Some(car)
    }
}

fn near(p: Pos, q: Pos) -> bool {
    p.dist(q) < 5.5 && (p.y - q.y).abs() < 1.8
}

fn clear(p: Pos) -> bool {
    !world::solid(Pos::new(p.x, p.y + 0.6, p.z)) && !crate::transit::trench(p.x, p.z)
}

// Fixed staging points every 100 survey metres, plus the far road end. Take
// the shortest uncut approach from either direction. Never join roads by
// proximity, cross the scene, or change a moving crew's post after reload.
fn route(g: &Game, p: Pos) -> Option<Run> {
    let (handle, site) = nearest(p, true).or_else(|| nearest(p, false))?;
    let mut run = Run {
        handle,
        post: 0,
        travel: 0,
    };
    let road = run.road()?;
    let end = (*road.metres.last()? * 2.).floor() as i32;
    let mut posts: Vec<_> = (0..end).step_by(200).chain([end]).collect();
    posts.sort_by_key(|&post| (post - (site * 2.).round() as i32).abs());
    let cuts: Vec<_> = closures(g).collect();
    for post in posts {
        let delta = (site * 2.).round() as i32 - post;
        if !(60..=260).contains(&delta.abs()) {
            continue;
        }
        run.post = post;
        run.travel = delta - 14 * delta.signum();
        if launchable(g, run, p) && accessible(run, p, &cuts) {
            return Some(run);
        }
    }
    if road.layered {
        return None;
    }
    junction::route(g, handle, site, p, &cuts)
}

// An occupied post cannot launch. A crew farther back may still take
// the lane once traffic moves; recheck every step, including on return.
fn launchable(g: &Game, run: Run, p: Pos) -> bool {
    run.car(p, 1)
        .is_some_and(|c| !busy(g, c.pos) && !regional_units(g).any(|other| near(c.pos, other.pos)))
}

fn busy(g: &Game, pos: Pos) -> bool {
    let occupied = |q: Pos| near(q, pos);
    g.cars.iter().any(|b| occupied(b.pos))
        || g.players.iter().any(|u| occupied(u.pos))
        || traffic::vehicles(g)
            .iter()
            .flatten()
            .any(|(b, _)| occupied(b.pos))
        || curb::dispatch::round_bodies(g)
            .iter()
            .flatten()
            .any(|(b, _)| occupied(b.pos))
}

fn accessible(run: Run, p: Pos, cuts: &[Pos]) -> bool {
    let mut prev = p;
    (1..=run.travel.abs()).rev().all(|n| {
        let Some(c) = run.car(p, n) else {
            return false;
        };
        let q = c.pos;
        let valid = (q.y - prev.y).abs() < 1.5
            && (n != run.travel.abs() || q.dist(p) < 12.)
            && clear(q)
            && !cuts.iter().any(|&cut| near(q, cut));
        prev = q;
        valid
    })
}

fn crew_key(p: Pos) -> String {
    format!("{UNIT}{:.0}/{:.0}/{:.0}", p.x * 10., p.y * 10., p.z * 10.)
}

fn crew(g: &Game, p: Pos) -> Option<Car> {
    let key = crew_key(p);
    Run::load(g, &key)?.car(p, get(g, &format!("{key}/progress")))
}

pub(super) fn regional_units(g: &Game) -> impl Iterator<Item = Car> + '_ {
    regional(&g.changes).filter_map(|(p, _)| crew(g, p))
}

fn advance_units(g: &mut Game) {
    let calls: Vec<_> = regional(&g.changes).collect();
    for &(p, left) in &calls {
        let key = crew_key(p);
        if !g.changes.contains_key(&key) {
            continue;
        }
        if get(g, &key) == PENDING
            && (LIFETIME - left).unsigned_abs().is_multiple_of(30)
            && let Some(run) = route(g, p)
        {
            set(g, &key, run.handle);
            set(g, &format!("{key}/post"), run.post + 1);
            set(g, &format!("{key}/travel"), run.travel);
            // Long trips reserve only their extra round-trip time. Keep the
            // public countdown in range and never extend the warning phase.
            let extra = (2 * run.travel.abs() + TREATMENT + 18 - left).max(0);
            if run.travel > 246 {
                set(g, &format!("{key}/extension"), extra);
            }
        }
        let progress = format!("{key}/progress");
        let previous = get(g, &progress);
        let run = Run::load(g, &key);
        if left == 1 || run.is_some_and(|r| previous >= 2 * r.travel.abs() + TREATMENT) {
            g.changes.remove(&key);
            g.changes.remove(&progress);
            g.changes.remove(&format!("{key}/post"));
            g.changes.remove(&format!("{key}/travel"));
            g.changes.remove(&format!("{key}/extension"));
            continue;
        }
        let Some(run) = run else {
            continue;
        };
        let next = previous + 1;
        let Some(c) = run.car(p, next) else {
            continue;
        };
        if !clear(c.pos)
            || busy(g, c.pos)
            || closures(g).any(|cut| near(cut, c.pos))
            || calls
                .iter()
                .any(|&(other, _)| p != other && crew(g, other).is_some_and(|b| near(b.pos, c.pos)))
        {
            continue;
        }
        set(g, &progress, next);
        if next == run.travel.abs() + TREATMENT {
            let total = get(g, REGIONAL_DONE).saturating_add(1);
            set(g, REGIONAL_DONE, total);
        }
    }
}

fn advance_regional(g: &mut Game) {
    advance_units(g);
    let mut expired = Vec::new();
    let mut extensions = Vec::new();
    for (key, remaining) in g.changes.range_mut::<str, _>((Included(REGION), Unbounded)) {
        if !key.starts_with(REGION) {
            break;
        }
        if (2..=LIFETIME).contains(remaining) {
            if *remaining == 2 {
                extensions.push(key.clone());
            }
            *remaining -= 1;
        } else {
            expired.push(key.clone());
        }
    }
    for key in extensions {
        let budget = format!("{UNIT}{}/extension", &key[REGION.len()..]);
        let left = get(g, &budget);
        if (1..=2 * junction::MAX_TRAVEL + TREATMENT + 18).contains(&left) {
            set(g, &budget, left - 1);
            set(g, &key, 2);
        }
    }
    for key in expired {
        g.changes.remove(&key);
    }
}

pub(super) const MEDIC: &str = "service/street/medic";
const CLEARED: &str = "service/street/assisted";
const COLLECTION: &str = "service/street/collection";
const EMPTIED: &str = "service/street/emptied";
const ENTRY: i32 = 68;
const EXIT: i32 = 12;
const DWELL: i32 = 150;
const LIFT: i32 = 90;
const STOP: i32 = 60;

// Five progress units per metre, including a stationary service interval.
fn vehicle(n: i32, stop: i32, dwell: i32, x: f32, color: u32) -> Option<Car> {
    if !(1..=(ENTRY - EXIT) * 5 + dwell).contains(&n) {
        return None;
    }
    let hold = (n - (ENTRY - stop) * 5).clamp(0, dwell);
    let z = ENTRY as f32 - (n - hold) as f32 / 5.;
    Some(Car {
        pos: ground(x, z),
        yaw: PI,
        spin: (n - hold) as f32 / 1.7,
        color,
        ..Default::default()
    })
}

pub(super) fn medic(g: &Game) -> Option<Car> {
    let site = get(g, SITE);
    if !(22..=58).contains(&site) {
        return None;
    }
    vehicle(get(g, MEDIC), site, DWELL, -2.2, 0xf7f1da)
}

pub(super) fn collector(g: &Game) -> Option<Car> {
    vehicle(get(g, COLLECTION), STOP, LIFT, -4.7, 0x247968)
}

pub(super) fn lifting(g: &Game) -> f32 {
    let t = (get(g, COLLECTION) - (ENTRY - STOP) * 5).clamp(0, LIFT);
    t.min(LIFT - t) as f32 / (LIFT / 2) as f32
}

pub(super) fn treating(g: &Game) -> bool {
    let t = get(g, MEDIC) - (ENTRY - get(g, SITE)) * 5;
    (0..DWELL).contains(&t) && get(g, MEDIC) > 0
}

// Lateral clearance permits a pass beside a parked car, not through the
// swept nose of a car pulling into the bay. The west curb has no eastbound
// cab or flour stops; the only competing scheduled movement is parking.
fn conflict(a: Pos, b: Pos) -> bool {
    (a.y - b.y).abs() < 1.8 && (a.x - b.x).abs() < 2.35 && (a.z - b.z).abs() < 5.6
}

pub(super) fn reserved_lane(g: &Game, p: Pos) -> bool {
    [medic(g), collector(g)]
        .into_iter()
        .flatten()
        .any(|c| conflict(p, c.pos))
}

fn blocked(g: &Game, p: Pos) -> bool {
    let n = get(g, PARK);
    (n > 0 && conflict(p, parking(g, n).pos))
        || g.cars.iter().any(|c| {
            (p.y - c.pos.y).abs() < 1.8
                && (p.x - c.pos.x).abs() < 2.2 + 2.4 * c.yaw.sin().abs()
                && (p.z - c.pos.z).abs() < 5.6
        })
}

pub(super) fn dispatch(g: &mut Game) {
    // traffic::step already decremented the legacy Meridian clock.
    advance_regional(g);
    let age = get(g, INCIDENT);
    let site = get(g, SITE);
    let n = get(g, MEDIC);
    if (n > 0 || age > 0) && !(22..=58).contains(&site) {
        set(g, MEDIC, 0);
        set(g, INCIDENT, 0);
        set(g, SITE, 0);
    } else if n > 0 || age > 0 {
        // Keep the stop while the unit drives out, even if the warning
        // timed out behind a player blockade. No second dispatch on reload.
        let next = n.saturating_add(1);
        if let Some(c) = vehicle(next, site, DWELL, -2.2, 0xf7f1da) {
            if !blocked(g, c.pos) {
                set(g, MEDIC, next);
                if next == (ENTRY - site) * 5 + DWELL {
                    let total = get(g, CLEARED).saturating_add(1);
                    set(g, CLEARED, total);
                    set(g, INCIDENT, 0);
                }
            }
        } else {
            set(g, MEDIC, 0);
            set(g, SITE, 0);
        }
    } else if site != 0 {
        set(g, SITE, 0);
    }
}

pub(super) fn collect(g: &mut Game) {
    let n = get(g, COLLECTION);
    let day = (g.tick / DAY) as i32 + 1;
    if n == 0
        && (get(g, EMPTIED) >= day
            || !(380..395).contains(&env::minutes(g.tick))
            || get(g, INCIDENT) > 0
            || get(g, PARK) > 0)
    {
        return;
    }
    let next = n.saturating_add(1);
    if let Some(c) = vehicle(next, STOP, LIFT, -4.7, 0x247968) {
        if !blocked(g, c.pos) {
            set(g, COLLECTION, next);
            if next == (ENTRY - STOP) * 5 + LIFT {
                set(g, EMPTIED, day);
            }
        }
    } else {
        set(g, COLLECTION, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn advance_calls(g: &mut Game, ticks: i32) {
        for _ in 0..ticks {
            g.tick += 1;
            let remaining = get(g, INCIDENT);
            if remaining > 0 {
                set(g, INCIDENT, remaining - 1);
            }
            dispatch(g);
        }
    }

    fn cut_meridian() -> (Game, Pos) {
        let mut g = Game::default();
        let site = ground(2.2, 108.);
        incident(&mut g.changes, 0, site);
        assert!(route(&g, site).unwrap().post >= 0);
        // Existing closure-only saves have no pending crews. Cut off the
        // ordinary posts at z=40 and 140 without blocking the Jade turn.
        for z in [60., 130.] {
            incident(&mut g.changes, 0, ground(0., z));
        }
        let site = closures(&g).find(|q| q.dist(site) < 0.1).unwrap();
        let key = crew_key(site);
        g.changes.retain(|k, _| !k.starts_with(UNIT) || k == &key);
        (g, site)
    }

    fn library_relief() -> (Game, Pos) {
        let mut g = Game::default();
        let site = ground(2.2, 100.);
        // Two old cordons cut the Meridian posts. A third closes west Jade;
        // a live car occupies east Jade's pocket, not the Library Hill post.
        for p in [ground(0., 60.), ground(0., 130.), ground(-24., 80.)] {
            incident(&mut g.changes, 0, p);
        }
        g.changes.retain(|k, _| !k.starts_with(UNIT));
        incident(&mut g.changes, 0, site);
        g.cars.push(Car {
            pos: ground(32., 82.2),
            ..Default::default()
        });
        (g, site)
    }

    #[test]
    fn library_jade_meridian_reloads_between_turns_and_returns() {
        let (mut g, site) = library_relief();
        advance_calls(&mut g, 1);
        let key = crew_key(site);
        let run = Run::load(&g, &key).unwrap();
        assert!((200..=246).contains(&run.travel));
        let first = crew(&g, site).unwrap();
        assert!(first.pos.dist(ground(84., 112.)) < 9. && first.yaw.cos() < -0.9);
        g.cars.clear();
        let mut prev = first.pos;
        for tick in 2..=run.travel {
            advance_calls(&mut g, 1);
            let c = crew(&g, site).unwrap();
            assert!((0.3..0.7).contains(&prev.dist(c.pos)), "tick {tick}");
            assert!(world::road_distance(c.pos.x, c.pos.z) < 5.5);
            if tick == 130 {
                assert!(c.pos.dist(ground(43., 82.2)) < 8. && c.yaw.sin() < -0.95);
                assert_eq!(g.changes.keys().filter(|k| k.starts_with(UNIT)).count(), 4);
                g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
                assert_eq!(crew(&g, site).unwrap().pos, c.pos);
                assert_eq!(Run::load(&g, &key).unwrap().post, run.post);
            }
            prev = c.pos;
        }
        assert!((6.5..7.5).contains(&prev.dist(site)));
        assert!(crew(&g, site).unwrap().yaw.cos() > 0.95);
        advance_calls(&mut g, TREATMENT - 1);
        assert_eq!(get(&g, REGIONAL_DONE), 0);
        advance_calls(&mut g, 1);
        assert_eq!(get(&g, REGIONAL_DONE), 1);
        advance_calls(&mut g, run.travel - 1);
        assert_eq!(crew(&g, site).unwrap().pos, first.pos);
        advance_calls(&mut g, LIFETIME);
        assert_eq!(get(&g, REGIONAL_DONE), 1);
        assert!(!g.changes.keys().any(|k| k.starts_with(UNIT)));
        assert!(closures(&g).next().is_none());
    }

    #[test]
    fn upstream_dispatch_search_reloads_waits_and_returns() {
        for required in [3, 4] {
            exercise_upstream(required);
        }
    }

    fn exercise_upstream(required: usize) {
        let (mut g, site) = library_relief();
        // Occupy the nearer posts, leaving the intervening roads open.
        let mut run = route(&g, site).unwrap();
        for _ in 0..24 {
            if junction::depth(run) >= required {
                break;
            }
            g.cars.push(run.car(site, 1).unwrap());
            run = route(&g, site).expect("upstream access");
        }
        eprintln!(
            "{} junctions, {} travel ticks, {} nearer posts occupied",
            junction::depth(run),
            run.travel,
            g.cars.len()
        );
        assert!(junction::depth(run) >= required && run.travel > 246);
        let key = crew_key(site);
        let mut blocked: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        advance_calls(&mut blocked, 1);
        blocked.cars.push(crew(&blocked, site).unwrap());
        advance_calls(&mut blocked, 2 * run.travel + TREATMENT + 18);
        assert_eq!(get(&blocked, REGIONAL_DONE), 0);
        assert!(closures(&blocked).next().is_none());
        assert!(!blocked.changes.keys().any(|k| k.starts_with(UNIT)));
        advance_calls(&mut g, 1);
        assert_eq!(Run::load(&g, &key).unwrap().post, run.post);
        g.cars.clear();
        let first = crew(&g, site).unwrap();
        let mut prev = first.pos;
        for n in 2..=run.travel {
            if n == run.travel / 2 {
                g.cars.push(run.car(site, n).unwrap());
                advance_calls(&mut g, 10);
                assert_eq!(crew(&g, site).unwrap().pos, prev);
                g.cars[0].pos.y += 8.;
                g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
            }
            advance_calls(&mut g, 1);
            let p = crew(&g, site).unwrap().pos;
            assert!((0.3..0.7).contains(&prev.dist(p)), "{n}: {prev:?} to {p:?}");
            assert!(world::road_distance(p.x, p.z) < 5.5);
            prev = p;
        }
        assert!((6.5..7.5).contains(&prev.dist(site)));
        advance_calls(&mut g, TREATMENT - 1);
        assert_eq!(get(&g, REGIONAL_DONE), 0);
        advance_calls(&mut g, 1);
        assert_eq!(get(&g, REGIONAL_DONE), 1);
        advance_calls(&mut g, run.travel - 1);
        assert_eq!(crew(&g, site).unwrap().pos, first.pos);
        advance_calls(&mut g, 30);
        assert_eq!(get(&g, REGIONAL_DONE), 1);
        assert!(closures(&g).next().is_none());
        assert!(!g.changes.keys().any(|k| k.starts_with(UNIT)));
    }

    #[test]
    fn library_relief_rejects_warning_on_connecting_lane() {
        let (mut g, site) = library_relief();
        assert!(route(&g, site).is_some());
        let cut = ground(55., 82.2);
        incident(&mut g.changes, 0, cut);
        g.changes.remove(&crew_key(cut));
        assert_eq!(closures(&g).count(), 5);
        assert_eq!(cordons(&g).count(), 0);
        assert!(route(&g, site).is_none());
        advance_calls(&mut g, WARNING);
        assert_eq!(get(&g, &crew_key(site)), PENDING);
        assert_eq!(cordons(&g).count(), 5);
        advance_calls(&mut g, CLOSED);
        assert_eq!(get(&g, REGIONAL_DONE), 0);
        assert!(closures(&g).next().is_none());
        assert!(!g.changes.keys().any(|k| k.starts_with(UNIT)));
    }

    #[test]
    fn jade_relief_turn_waits_reloads_and_returns_once() {
        let (mut g, site) = cut_meridian();
        let run = route(&g, site).unwrap();
        assert!(run.post < -1);
        advance_calls(&mut g, 1);
        let first = crew(&g, site).unwrap();
        assert!(first.pos.x.abs() > 30. && first.yaw.sin().abs() > 0.95);
        advance_calls(&mut g, 55);
        let held = crew(&g, site).unwrap();
        g.cars.push(held.clone());
        advance_calls(&mut g, 12);
        assert_eq!(crew(&g, site).unwrap().pos, held.pos);
        let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        g.cars.clear();
        let mut prev = held.pos;
        for _ in 56..run.travel {
            advance_calls(&mut g, 1);
            let q = crew(&g, site).unwrap().pos;
            assert!((0.3..0.7).contains(&prev.dist(q)));
            assert!(world::road_distance(q.x, q.z) < 5.5);
            prev = q;
        }
        assert!((6.5..7.5).contains(&site.dist(prev)));
        assert!(crew(&g, site).unwrap().yaw.cos() > 0.95);
        advance_calls(&mut g, TREATMENT - 1);
        assert_eq!(get(&g, REGIONAL_DONE), 0);
        advance_calls(&mut g, 1);
        assert_eq!(get(&g, REGIONAL_DONE), 1);
        advance_calls(&mut g, run.travel - 1);
        assert_eq!(crew(&g, site).unwrap().pos, first.pos);
        advance_calls(&mut g, LIFETIME);
        assert_eq!(get(&g, REGIONAL_DONE), 1);
        assert!(!g.changes.keys().any(|k| k.starts_with(UNIT)));
        assert!(closures(&g).next().is_none());
    }

    #[test]
    fn jade_relief_rejects_cut_merge_before_cordon() {
        let (mut g, site) = cut_meridian();
        assert!(route(&g, site).is_some());
        incident(&mut g.changes, 0, ground(2.2, 92.));
        assert!(cordons(&g).next().is_none());
        assert!(route(&g, site).is_none());
        advance_calls(&mut g, 1);
        assert_eq!(get(&g, &crew_key(site)), PENDING);
    }

    #[test]
    fn regional_warning_reload_and_staggered_reopening() {
        let mut g = Game::default();
        let mut roads = world::road_routes()
            .flat_map(|(_, points)| points)
            .filter(|p| p.x.abs() > 100.);
        let a = *roads.next().unwrap();
        let b = *roads.find(|p| p.dist(a) > 200.).unwrap();
        let a = ground(a.x, a.z);
        let b = ground(b.x, b.z);
        incident(&mut g.changes, g.tick, a);
        assert!(closures(&g).next().unwrap().dist(a) < 0.1);
        advance_calls(&mut g, WARNING - 1);
        let mut markers = Vec::new();
        draw(&g, a, &mut markers);
        assert_eq!(markers.len(), 1);
        incident(&mut g.changes, g.tick, a);
        advance_calls(&mut g, 1);
        markers.clear();
        draw(&g, a, &mut markers);
        assert_eq!(markers.len(), 5);
        incident(&mut g.changes, g.tick, b);
        let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        assert_eq!(closures(&g).count(), 2);
        assert!(!g.changes.contains_key("service/street/incident"));
        assert!(!g.changes.contains_key("service/street/site"));
        advance_calls(&mut g, CLOSED);
        assert_eq!(closures(&g).count(), 1);
        assert!(closures(&g).next().unwrap().dist(b) < 0.1);
        advance_calls(&mut g, WARNING);
        assert!(closures(&g).next().is_none());
        assert!(!g.changes.keys().any(|k| k.starts_with(REGION)));
    }

    #[test]
    fn two_regional_crews_wait_for_access_and_reopen_once() {
        let mut g = Game::default();
        for z in [105., 155.] {
            incident(&mut g.changes, 0, ground(2.2, z));
        }
        assert_eq!(closures(&g).count(), 2);
        advance_calls(&mut g, WARNING - 1);
        assert_eq!(cordons(&g).count(), 0);
        advance_calls(&mut g, 1);
        assert_eq!(cordons(&g).count(), 2);
        let bodies: Vec<_> = regional_units(&g).collect();
        assert_eq!(bodies.len(), 2);
        assert!(bodies[0].pos.dist(bodies[1].pos) > 40.);
        g.cars.push(bodies[0].clone());
        advance_calls(&mut g, 200);
        assert_eq!(get(&g, REGIONAL_DONE), 1);
        assert_eq!(regional_units(&g).next().unwrap().pos, bodies[0].pos);
        let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        g.cars.clear();
        advance_calls(&mut g, CLOSED - 201);
        assert_eq!(get(&g, REGIONAL_DONE), 2);
        assert_eq!(regional_units(&g).count(), 0);
        assert_eq!(cordons(&g).count(), 2);
        advance_calls(&mut g, 1);
        assert_eq!(closures(&g).count(), 0);
        assert_eq!(regional_units(&g).count(), 0);
        assert_eq!(get(&g, REGIONAL_DONE), 2);
    }

    #[test]
    fn quay_cut_changes_post_only_on_its_own_deck() {
        let mut g = Game::default();
        let upper = Pos::new(4680., 5.8, 100.);
        let lower = ground(4680., 100.);
        incident(&mut g.changes, 0, upper);
        let direct = route(&g, upper).unwrap();
        assert_eq!(direct.post, 200); // 100 m from the west end
        incident(&mut g.changes, 0, lower);
        assert_eq!(route(&g, upper).unwrap().post, direct.post);
        let cut = Pos::new(4640., world::drive_height(4640., 100., 6.), 100.);
        incident(&mut g.changes, 0, cut);
        assert_eq!(closures(&g).count(), 3);
        assert!(cordons(&g).next().is_none());
        advance_calls(&mut g, 1);
        let east = crew(&g, upper).unwrap();
        assert!(east.pos.x > 4790. && east.yaw.sin() < -0.99);
        assert!(crew(&g, lower).unwrap().pos.z < 60.);
        advance_calls(&mut g, WARNING - 1);
        assert_eq!(cordons(&g).count(), 3);
        let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        advance_calls(&mut g, 226 - WARNING);
        let stop = crew(&g, upper).unwrap().pos;
        assert!((stop.x - 4687.).abs() < 0.1 && stop.y > 5.);
        assert_eq!(get(&g, REGIONAL_DONE), 2);
        advance_calls(&mut g, TREATMENT - 1);
        assert_eq!(get(&g, REGIONAL_DONE), 2);
        advance_calls(&mut g, 1);
        assert_eq!(get(&g, REGIONAL_DONE), 3);
        advance_calls(&mut g, LIFETIME - 226 - TREATMENT);
        assert!(closures(&g).next().is_none());
        assert!(!g.changes.keys().any(|key| key.starts_with(UNIT)));
        assert_eq!(route(&g, upper).unwrap().post, direct.post);
        assert_eq!(get(&g, REGIONAL_DONE), 3);
    }

    #[test]
    fn basalt_pass_follows_the_bend_on_authority_ticks() {
        let mut g = Game::default();
        let (_, survey) = world::road_routes()
            .find(|(name, _)| *name == "Basalt Pass")
            .unwrap();
        // Clear of the shared Quarry Lane stake at the road origin.
        let site = ground(survey[7].x, survey[7].z);
        incident(&mut g.changes, 0, site);
        let call = closures(&g).next().unwrap();
        let arrival = route(&g, call).unwrap().travel.abs();
        assert!(arrival > 130);
        let mut first = None;
        let mut turn = 0_f32;
        for tick in 1..=LIFETIME {
            g.tick = tick as u64;
            crate::city::tick(&mut g, &[]);
            if tick <= arrival {
                let c = regional_units(&g).next().unwrap();
                let yaw = *first.get_or_insert(c.yaw);
                turn = turn.max((c.yaw - yaw).sin().abs());
                assert!(world::road_distance(c.pos.x, c.pos.z) < 2.4);
                if tick == 1 {
                    assert!(c.pos.dist(site) > 70.);
                } else if tick == arrival {
                    assert!((6.0..9.).contains(&c.pos.dist(site)));
                }
            }
            assert_eq!(
                get(&g, REGIONAL_DONE),
                i32::from(tick >= arrival + TREATMENT)
            );
        }
        assert!(turn > 0.01);
        assert!(closures(&g).next().is_none());
    }

    #[test]
    fn blocked_regional_run_times_out_without_assistance() {
        let mut g = Game::default();
        let site = Pos::new(4680., 5.8, 100.);
        incident(&mut g.changes, 0, site);
        advance_calls(&mut g, 10);
        let held = crew(&g, site).unwrap();
        assert!(held.pos.dist(site) > 70.);
        g.cars.push(held.clone());
        advance_calls(&mut g, LIFETIME - 11);
        assert_eq!(crew(&g, site).unwrap().pos, held.pos);
        assert_eq!(cordons(&g).count(), 1);
        advance_calls(&mut g, 1);
        assert!(closures(&g).next().is_none());
        assert!(regional_units(&g).next().is_none());
        assert!(!g.changes.keys().any(|key| key.starts_with(UNIT)));
        assert_eq!(get(&g, REGIONAL_DONE), 0);
    }

    #[test]
    fn concurrent_call_does_not_retarget_bus_or_double_credit_medic() {
        let mut g = Game::default();
        incident(&mut g.changes, g.tick, ground(2., 48.));
        advance_calls(&mut g, 1);
        incident(&mut g.changes, g.tick, ground(2., 28.));
        assert_eq!(closures(&g).count(), 2);
        assert_eq!(get(&g, "service/street/site"), 48);
        assert_eq!(get(&g, "service/street/incident"), 629);
        advance_calls(&mut g, (ENTRY - 48) * 5 + DWELL - 1);
        assert!(medic(&g).is_some());
        assert_eq!(get(&g, INCIDENT), 0);
        assert_eq!(closures(&g).map(|p| p.z).collect::<Vec<_>>(), [28.]);
        advance_calls(&mut g, LIFETIME);
        assert_eq!(get(&g, CLEARED), 1);
        assert_eq!(get(&g, SITE), 0);
        assert!(closures(&g).next().is_none());
    }
}
