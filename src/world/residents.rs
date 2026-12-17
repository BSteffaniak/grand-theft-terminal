//! Ambient occupants. Only the short, reversible walks survive a cache miss;
//! pose is a function of city time, never the order in which seats were drawn.
use super::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const STEP: f32 = 0.5;
const MAX_PEOPLE: usize = 5;
const SEARCH: usize = 2400;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Role {
    Tenant,
    Clerk,
    Porter,
    Medic,
    Housekeeping,
    Scholar,
    Staff,
    Visitor,
}

impl Role {
    fn for_floor(family: Family, floor: i32, purpose: &str, slot: usize) -> Self {
        use Family::*;
        // Mixed-use floors can have a different tenant from the frontage.
        let family = match (floor, purpose) {
            (0, _) => family,
            (_, "Guest suites" | "Guesthouse" | "Crew quarters" | "Climbers' bunks") => Hotel,
            (
                _,
                "Merchant flat"
                | "Courtyard apartment"
                | "Garden apartment"
                | "Student rooms"
                | "Residence hall",
            ) => Flats,
            (_, "Consulting rooms") => Clinic,
            (_, "Reading room" | "Research lab" | "Seminar rooms" | "Classrooms") => Campus,
            (_, name) if name.ends_with("office") || name.ends_with("offices") => Office,
            _ => family,
        };
        match family {
            Home | Flats => Self::Tenant,
            Shop if floor > 0 => Self::Tenant,
            Industrial => Self::Porter,
            Hotel if floor > 0 && slot % 2 == 1 => Self::Tenant,
            Hotel if floor > 0 => Self::Housekeeping,
            _ if slot % 2 == 1 => Self::Visitor,
            Clinic => Self::Medic,
            Campus => Self::Scholar,
            // Keep the lobby service clerk; larger offices also have staff downstairs.
            Office if floor > 0 || slot > 0 => Self::Staff,
            _ => Self::Clerk,
        }
    }

    fn present(self, minute: u32) -> bool {
        let hour = minute / 60;
        match self {
            Self::Tenant => matches!(hour, 5..=8 | 17..=22),
            Self::Clerk => (5..22).contains(&hour),
            Self::Porter => (4..18).contains(&hour),
            Self::Medic => true,
            Self::Housekeeping => (7..16).contains(&hour),
            Self::Scholar => (8..21).contains(&hour),
            Self::Staff => matches!(hour, 7..=11 | 13..=18),
            Self::Visitor => (9..20).contains(&hour),
        }
    }

    // Third fixture top and minimum stop time. Alternate supply rounds
    // with the usual work loop, or linger at a table/seat between visits.
    fn extra_stop(self) -> (f32, u64) {
        match self {
            Self::Tenant | Self::Visitor => (0.5, 240),
            Self::Scholar | Self::Staff => (0.75, 160),
            Self::Clerk | Self::Housekeeping => (1.4, 65),
            Self::Medic | Self::Porter => (0.9, 50),
        }
    }

    // Preferred fixture tops (metres), ticks per half-metre and dwell times.
    // E.g. housekeeping goes bed to trolley, clerks counter to shelving.
    fn pattern(self) -> ([f32; 2], u64, [u64; 2]) {
        match self {
            Self::Tenant => ([0.48, 0.9], 14, [180, 120]),
            Self::Clerk => ([1., 1.5], 12, [210, 60]),
            Self::Porter => ([1.3, 0.65], 11, [50, 70]),
            Self::Medic => ([0.7, 1.1], 10, [100, 45]),
            Self::Housekeeping => ([0.5, 1.], 12, [140, 70]),
            Self::Scholar => ([0.75, 1.7], 13, [240, 80]),
            Self::Staff => ([0.75, 1.1], 11, [260, 60]),
            Self::Visitor => ([1.2, 0.45], 15, [85, 100]),
        }
    }
}

#[derive(Clone, Copy)]
struct Stop {
    cell: usize,
    fixture: usize,
    top: f32,
    facing: f32,
}

// Rasterize once, rather than re-running the full building collision query
// for every expanded neighbour. With cardinal steps shorter than the width
// of even a zero-thickness inflated wall, clear endpoints imply a clear edge.
struct Grid {
    width: usize,
    x0: f32,
    z0: f32,
    blocked: Vec<bool>,
}

impl Grid {
    fn new(Rect(x, z, w, d): Rect) -> Self {
        let width = ((w - 1.6) / STEP).floor() as usize + 1;
        let depth = ((d - 1.6) / STEP).floor() as usize + 1;
        Self {
            width,
            x0: x - (width - 1) as f32 * STEP / 2.,
            z0: z - (depth - 1) as f32 * STEP / 2.,
            blocked: vec![false; width * depth],
        }
    }

    fn point(&self, i: usize) -> (f32, f32) {
        (
            self.x0 + (i % self.width) as f32 * STEP,
            self.z0 + (i / self.width) as f32 * STEP,
        )
    }

    fn cell(&self, x: f32, z: f32) -> Option<usize> {
        let col = ((x - self.x0) / STEP).round();
        let row = ((z - self.z0) / STEP).round();
        let i = row as usize * self.width + col as usize;
        (col >= 0. && col < self.width as f32 && row >= 0. && i < self.blocked.len()).then_some(i)
    }

    fn exclude(&mut self, Rect(x, z, w, d): Rect, margin: f32) {
        let bounds = |mid: f32, size: f32, start: f32, n: usize| {
            let a = (mid - start) / STEP;
            let r = (size * 0.5 + margin) / STEP;
            ((a - r).ceil() as usize).min(n)..((a + r).floor() + 1.).min(n as f32) as usize
        };
        let cols = bounds(x, w, self.x0, self.width);
        for row in bounds(z, d, self.z0, self.blocked.len() / self.width) {
            let off = row * self.width;
            self.blocked[off + cols.start..off + cols.end].fill(true);
        }
    }

    fn flood(&self, start: usize) -> Vec<usize> {
        let mut parent = vec![usize::MAX; self.blocked.len()];
        let mut queue = VecDeque::from([start]);
        parent[start] = start;
        for _ in 0..SEARCH {
            let Some(i) = queue.pop_front() else { break };
            let col = i % self.width;
            for j in [
                i.wrapping_sub(self.width),
                i + self.width,
                i - usize::from(col > 0),
                i + usize::from(col + 1 < self.width),
            ] {
                if j < parent.len() && !self.blocked[j] && parent[j] == usize::MAX {
                    parent[j] = i;
                    queue.push_back(j);
                }
            }
        }
        parent
    }
}

struct Walk {
    id: u32,
    role: Role,
    path: Vec<Pos>,
    facing: [f32; 2],
    alternate: Option<(Vec<Pos>, f32)>,
    // Optional branch from fixture A through the actual ground-floor entry.
    errand: Vec<Pos>,
}

impl Walk {
    fn present(&self, tick: u64) -> bool {
        let minute = crate::env::minutes(tick);
        // Keep the lunch walker visible while waiting at A and rejoining the loop.
        self.role.present(minute)
            || (self.role == Role::Staff && minute / 60 == 12 && self.errand_minute(tick).is_some())
    }

    fn errand_minute(&self, tick: u64) -> Option<u64> {
        if self.errand.is_empty() {
            return None;
        }
        let weekend = crate::places::day(tick) % 7 >= 5;
        // Most shifts get two rounds: e.g. morning and evening walks,
        // deliveries or breaks. Leave room to return before shift end.
        let rounds = match self.role {
            Role::Staff | Role::Scholar if weekend => return None,
            Role::Scholar => [630, 960],
            Role::Staff => [720, 930],
            Role::Porter => [480, 830],
            Role::Clerk => [600, 1020],
            Role::Tenant => [if weekend { 500 } else { 450 }, 1140],
            Role::Visitor => [780, 1080],
            Role::Medic => [690, 1170],
            Role::Housekeeping => [690, 870],
        };
        let now = u64::from(crate::env::minutes(tick));
        rounds.into_iter().rev().find(|&m| m <= now)
    }

    fn period(&self) -> u64 {
        let (_, step, [a, b]) = self.role.pattern();
        let cycle = |path: &[Pos], dwell| a + dwell + 2 * (path.len() - 1) as u64 * step;
        cycle(&self.path, b)
            + self
                .alternate
                .as_ref()
                .map_or(0, |(path, _)| cycle(path, self.role.extra_stop().1))
    }

    fn scheduled(&self, tick: u64) -> (Pos, f32, bool) {
        let Some(minute) = self.errand_minute(tick) else {
            return self.pose(tick);
        };
        let step = self.role.pattern().1;
        let period = self.period();
        let start = (minute + u64::from(self.id % 8)) * 450;
        let now = u64::from(crate::env::minutes(tick)) * 450 + tick % 450;
        // Branch only at the next fixture-A dwell. Rejoin on the same
        // phase of a later cycle, not wherever the indoor loop moved to.
        if now < start {
            return self.pose(tick);
        }
        let elapsed = now - start;
        let phase = ((tick - elapsed) % period + u64::from(self.id)) % period;
        let Some(t) = elapsed.checked_sub((period - phase) % period) else {
            return self.pose(tick);
        };
        let leg = (self.errand.len() - 1) as u64 * step;
        let pause = match self.role {
            Role::Tenant | Role::Visitor | Role::Scholar => 1350,
            Role::Staff if minute == 720 => 1800,
            _ => 450,
        };
        let duration = (2 * leg + pause).div_ceil(period) * period;
        if t >= duration {
            return self.pose(tick);
        }
        let progress = t.min(duration - t);
        if progress >= leg {
            let last = self.errand.len() - 1;
            let (p, q) = (self.errand[last], self.errand[last - 1]);
            return (p, (q.x - p.x).atan2(q.z - p.z), false);
        }
        let i = (progress / step) as usize;
        let (p, q) = (self.errand[i], self.errand[i + 1]);
        let k = (progress % step) as f32 / step as f32;
        let (dx, dz) = (q.x - p.x, q.z - p.z);
        (
            Pos::new(p.x + dx * k, p.y + (q.y - p.y) * k, p.z + dz * k),
            dx.atan2(dz) + if t > progress { PI } else { 0. },
            true,
        )
    }

    fn pose(&self, tick: u64) -> (Pos, f32, bool) {
        let (_, step, [a, b]) = self.role.pattern();
        let period = self.period();
        let mut t = (tick % period + self.id as u64) % period;
        let primary = a + b + 2 * (self.path.len() - 1) as u64 * step;
        let (path, facing, b) = if let Some((path, facing)) = &self.alternate
            && t >= primary
        {
            t -= primary;
            (path, *facing, self.role.extra_stop().1)
        } else {
            (&self.path, self.facing[1], b)
        };
        let last = path.len() - 1;
        let leg = last as u64 * step;
        if t < a {
            return (self.path[0], self.facing[0], false);
        }
        if (a + leg..a + leg + b).contains(&t) {
            return (path[last], facing, false);
        }
        let (u, reverse) = if t < a + leg {
            (t - a, false)
        } else {
            (t - a - leg - b, true)
        };
        let i = (u / step) as usize;
        let (p, q) = if reverse {
            (path[last - i], path[last - i - 1])
        } else {
            (path[i], path[i + 1])
        };
        let k = (u % step) as f32 / step as f32;
        let (dx, dz) = (q.x - p.x, q.z - p.z);
        (
            Pos::new(p.x + dx * k, p.y, p.z + dz * k),
            dx.atan2(dz),
            true,
        )
    }
}

// Reuse the room flood rather than assuming the counter has line of sight
// to the entrance. The short last leg leaves the raster; check it against
// player collision in both directions. Reject the whole branch on failure.
fn errand(h: House, grid: &Grid, parent: &[usize], origin: usize) -> Option<Vec<Pos>> {
    let entry = h.layout().entry;
    let front = -h.d() * 0.5;
    let mut i = grid.cell(entry, grid.z0)?;
    let mut path = Vec::new();
    while i != origin {
        if parent[i] == usize::MAX || path.len() >= 80 {
            return None;
        }
        let (x, z) = grid.point(i);
        path.push(h.point(x, h.y(0), z));
        i = parent[i];
    }
    let (x, z) = grid.point(origin);
    path.push(h.point(x, h.y(0), z));
    path.reverse();
    for n in -1..=5 {
        let p = *path.last()?;
        let q = h.point(entry, h.y(0), front - STEP * n as f32);
        path.push(checked_step(p, q)?);
    }
    Some(path)
}

fn checked_step(p: Pos, q: Pos) -> Option<Pos> {
    let next = walk(p, q.x - p.x, q.z - p.z, 0);
    let back = walk(next, p.x - next.x, p.z - next.z, 0);
    (next.dist(q) <= 0.005 && back.dist(p) <= 0.005 && (back.y - p.y).abs() <= 0.05).then_some(next)
}

// Only probe the winning route, once at cache fill. Turn along the frontage
// towards the longer side, retaining the original approach if obstructed.
fn frontage(h: House, w: &mut Walk) {
    let entry = h.layout().entry;
    let side = if entry > 0. { -STEP } else { STEP };
    let steps = match w.role {
        Role::Tenant | Role::Visitor | Role::Scholar => 8,
        _ => 4,
    };
    for i in 1..=steps {
        let x = entry + side * i as f32;
        if x.abs() > h.w() * 0.5 - STEP {
            break;
        }
        let p = *w.errand.last().unwrap();
        let q = h.point(x, p.y, -h.d() * 0.5 - 5. * STEP);
        let Some(next) = checked_step(p, q) else {
            break;
        };
        if (next.y - p.y).abs() > 0.05 {
            break;
        }
        w.errand.push(next);
    }
}

fn routes(h: House, f: i32) -> Vec<Walk> {
    let plan = h.layout();
    let plate @ Rect(cx, cz, w, d) = h.plate(f);
    let mut grid = Grid::new(plate);
    for core in [plan.stair, plan.lift, plan.second, plan.court]
        .into_iter()
        .flatten()
    {
        grid.exclude(core, 0.85);
    }
    let mut stops = Vec::new();
    fitout::visit(h, f, |item| {
        let top = item.base + item.height;
        if !item.solid || item.base >= 1.95 || top <= 0. {
            return;
        }
        grid.exclude(item.rect, 0.4);
        let Rect(x, z, w, d) = item.rect;
        // Low plinths also support shelving and beds; omitting them would
        // leave some shop floors with only their checkout as a destination.
        if !(0.15..=1.95).contains(&top) || w.min(d) < 0.24 {
            return;
        }
        let fixture = stops.len();
        let dx = w * 0.5 + 0.72;
        let dz = d * 0.5 + 0.72;
        for (x, z, facing) in [
            (x - dx, z, FRAC_PI_2),
            (x + dx, z, -FRAC_PI_2),
            (x, z - dz, 0.),
            (x, z + dz, PI),
        ] {
            if let Some(cell) = grid.cell(x, z) {
                stops.push(Stop {
                    cell,
                    fixture,
                    top,
                    facing: h.yaw + facing,
                });
            }
        }
    });
    stops.retain(|s| !grid.blocked[s.cell]);
    let count = (1 + (w * d / 220.) as usize).min(MAX_PEOPLE);
    let mut walks: Vec<Walk> = Vec::new();
    let mut entry_walk: Option<usize> = None;
    let purpose = h.purpose(f);
    for slot in 0..count {
        let role = Role::for_floor(plan.family, f, purpose, slot);
        let id =
            (h.seed.wrapping_mul(2654435761) ^ (f as u32 * 997) ^ (slot as u32 * 173)) % 1_000_000;
        let [first, second] = role.pattern().0;
        let (x, z) = if slot == 0 && f == 0 && role == Role::Clerk {
            plan.service
        } else {
            (
                cx + w * ((slot as f32 + 0.5) / count as f32 - 0.5) * 0.8,
                cz + d * ((id % 101) as f32 / 100. - 0.5) * 0.55,
            )
        };
        let Some(&a) = stops.iter().min_by_key(|s| {
            let (u, v) = grid.point(s.cell);
            (100. * ((u - x).hypot(v - z) + 5. * (s.top - first).abs())) as u32
        }) else {
            break;
        };
        let parent = grid.flood(a.cell);
        let (x, z) = grid.point(a.cell);
        let Some(&b) = stops
            .iter()
            .filter(|s| {
                s.fixture != a.fixture && parent[s.cell] != usize::MAX && {
                    let (u, v) = grid.point(s.cell);
                    (u - x).abs() + (v - z).abs() >= 3. * STEP
                }
            })
            .min_by_key(|s| {
                let (u, v) = grid.point(s.cell);
                (100. * (((u - x).hypot(v - z) - 5.).abs() + 4. * (s.top - second).abs())) as u32
            })
        else {
            continue;
        };
        let trace = |mut i: usize| {
            let mut path = Vec::new();
            loop {
                let (u, v) = grid.point(i);
                path.push(h.point(u, h.y(f), v));
                if i == a.cell {
                    break;
                }
                if path.len() == 64 {
                    return None;
                }
                i = parent[i];
            }
            path.reverse();
            Some(path)
        };
        let Some(path) = trace(b.cell) else { continue };
        // Borrow a third fixture without consuming another slot's primary
        // destinations. Both excursions use the same flood and return to A.
        let (bx, bz) = grid.point(b.cell);
        let (top, _) = role.extra_stop();
        let alternate = stops
            .iter()
            .filter(|s| {
                let (u, v) = grid.point(s.cell);
                s.fixture != a.fixture
                    && s.fixture != b.fixture
                    && parent[s.cell] != usize::MAX
                    && (u - x).abs() + (v - z).abs() >= 3. * STEP
                    && (u - bx).abs() + (v - bz).abs() >= 3. * STEP
            })
            .min_by_key(|s| {
                let (u, v) = grid.point(s.cell);
                (100. * ((u - x).abs() + (v - z).abs() + 6. * (s.top - top).abs())) as u32
            })
            .and_then(|s| trace(s.cell).map(|p| (p, s.facing)));
        let mut errand_path = Vec::new();
        // Prefer a staff lunch trip, retaining the first reachable route as
        // a fallback when no staff fixture connects to the entrance.
        if f == 0
            && entry_walk.is_none_or(|i| role == Role::Staff && walks[i].role != Role::Staff)
            && let Some(branch) = errand(h, &grid, &parent, a.cell)
        {
            if let Some(i) = entry_walk.replace(walks.len()) {
                walks[i].errand.clear();
            }
            errand_path = branch;
        }
        walks.push(Walk {
            errand: errand_path,
            alternate,
            id,
            role,
            path,
            facing: [a.facing, b.facing],
        });
        stops.retain(|s| s.fixture != a.fixture && s.fixture != b.fixture);
    }
    if let Some(i) = entry_walk {
        frontage(h, &mut walks[i]);
    }
    walks
}

struct Floor {
    center: Pos,
    seed: u32,
    floor: i32,
    walks: Vec<Walk>,
}
thread_local! {
    static CACHE: RefCell<VecDeque<Floor>> = const { RefCell::new(VecDeque::new()) };
}

pub(super) fn emit(g: &Game, h: House, eye: Pos, out: &mut Vec<Block>) {
    if !h.modern() || h.distance_to_edge(eye) > 16. {
        return;
    }
    let f = h.floor(eye.y);
    if !(0..h.floors).contains(&f) || (eye.y - h.y(f)).abs() > 2.0 {
        return;
    }
    CACHE.with_borrow_mut(|cache| {
        let floor = if let Some(i) = cache
            .iter()
            .position(|r| r.center == h.c && r.seed == h.seed && r.floor == f)
        {
            cache.remove(i).unwrap()
        } else {
            if cache.len() >= 32 {
                cache.pop_back();
            }
            Floor {
                center: h.c,
                seed: h.seed,
                floor: f,
                walks: routes(h, f),
            }
        };
        let mut drawn = [Pos::default(); MAX_PEOPLE];
        let mut count = 0;
        for walk in &floor.walks {
            if !walk.present(g.tick) {
                continue;
            }
            let (p, yaw, moving) = walk.scheduled(g.tick);
            let distance = p.dist(eye);
            if !(1.5..38.).contains(&distance)
                || g.players
                    .iter()
                    .any(|player| (player.pos.y - p.y).abs() < 2. && player.pos.dist(p) < 1.5)
                || drawn[..count].iter().any(|q| q.dist(p) < 0.85)
                || (if h.contains(p, 0.) {
                    support(h, p, g.tick)
                } else {
                    contact(p, g.tick)
                })
                .is_none_or(|y| (y - p.y).abs() >= 0.05)
            {
                continue;
            }
            drawn[count] = p;
            count += 1;
            let phase = (g.tick % 30) as f32 * TAU / 30. + (walk.id % 31) as f32;
            crate::people::person(out, p, yaw, walk.id, phase, moving, distance < 18.);
        }
        cache.push_front(floor);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_turns_around_a_partition_and_respects_a_closed_room() {
        let mut grid = Grid::new(Rect(0., 0., 10., 10.));
        let a = grid.cell(-2., 0.).unwrap();
        let b = grid.cell(2., 0.).unwrap();
        grid.exclude(Rect(0., 0., 0.08, 5.), 0.4);
        let parent = grid.flood(a);
        let mut i = b;
        let mut detour = false;
        while i != a {
            assert_ne!(parent[i], usize::MAX);
            let (x, z) = grid.point(i);
            assert!(x.abs() > 0.44 || z.abs() > 2.9);
            detour |= z.abs() > 2.9;
            i = parent[i];
        }
        assert!(detour);
        grid.exclude(Rect(0., 0., 0.08, 10.), 0.4);
        assert_eq!(grid.flood(a)[b], usize::MAX);
    }

    #[test]
    fn shifts_and_dwell_differ_by_floor() {
        let lobby = Role::for_floor(Family::Hotel, 0, "Hotel lobby", 0);
        let rooms = Role::for_floor(Family::Hotel, 1, "Guest suites", 0);
        assert!(lobby.present(18 * 60));
        assert!(!rooms.present(18 * 60));
        assert_ne!(lobby.pattern(), rooms.pattern());
        assert!(Role::Tenant.present(350));
        assert!(!Role::Visitor.present(350));
    }

    #[test]
    fn office_lobby_keeps_service_and_visitor_roles() {
        let lobby = |slot| Role::for_floor(Family::Office, 0, "Lobby", slot);
        assert_eq!(lobby(0), Role::Clerk);
        assert_eq!(lobby(1), Role::Visitor);
        assert_eq!(lobby(2), Role::Staff);
        assert_eq!(
            Role::for_floor(Family::Office, 1, "Private offices", 0),
            Role::Staff
        );
        assert_eq!(Role::for_floor(Family::Shop, 0, "Shop", 2), Role::Clerk);
        assert!(!Role::Staff.present(419));
        assert!(!Role::Staff.present(1140));
        assert!(!Role::Tenant.present(720));
    }

    #[test]
    fn extra_fixture_is_reached_faced_and_left_on_the_same_floor() {
        let (h, w) = sites()
            .iter()
            .find_map(|&h| {
                routes(h, 0)
                    .into_iter()
                    .find(|w| w.alternate.is_some())
                    .map(|w| (h, w))
            })
            .expect("no third fixture on any landmark floor");
        let (path, facing) = w.alternate.as_ref().unwrap();
        assert_eq!(path[0], w.path[0]);
        assert!(path.len() <= 64);
        let stop = *path.last().unwrap();
        assert!(stop.dist(*w.path.last().unwrap()) > 1.);
        let mut paused = 0;
        let mut prev = w.pose(0).0;
        for tick in 1..=w.period() {
            let (p, yaw, moving) = w.pose(tick);
            assert!(prev.dist(p) <= STEP / w.role.pattern().1 as f32 + 0.001);
            if !moving && p == stop {
                assert_eq!(yaw, *facing);
                assert_eq!(support(h, p, tick), Some(h.y(0)));
                paused += 1;
            }
            prev = p;
        }
        assert_eq!(paused, w.role.extra_stop().1);
        assert_eq!(prev, w.pose(0).0);
    }

    #[test]
    fn frontage_walk_turns_outside_and_stays_on_supported_ground() {
        let (h, w) = sites()
            .iter()
            .find_map(|&h| {
                let entry = h.layout().entry;
                routes(h, 0)
                    .into_iter()
                    .find(|w| {
                        w.errand
                            .last()
                            .is_some_and(|&p| (h.metric(p).0 - entry).abs() > 0.4)
                    })
                    .map(|w| (h, w))
            })
            .expect("no reachable frontage");
        let end = *w.errand.last().unwrap();
        assert!(!h.contains(end, 0.));
        assert!((contact(end, 0).unwrap() - end.y).abs() < 0.05);
        let mut arrivals = 0;
        let mut waiting = false;
        for tick in (0..1440 * 450).step_by(100) {
            let (p, _, moving) = w.scheduled(tick);
            let outside = p == end && !moving;
            if outside && !waiting {
                assert!(w.present(tick));
                arrivals += 1;
            }
            waiting = outside;
        }
        assert_eq!(arrivals, 2);
    }

    #[test]
    fn staff_lunch_is_visible_and_continuous_until_rejoining() {
        let mut w = Walk {
            id: 7,
            role: Role::Staff,
            path: (0..4).map(|i| Pos::new(i as f32 * STEP, 0., 0.)).collect(),
            facing: [0.; 2],
            alternate: None,
            errand: vec![Pos::default(), Pos::new(0., 0., STEP)],
        };
        let noon = (720 - 350) * 450;
        let mut last = w.scheduled(noon - 1).0;
        let mut reached = false;
        let mut resumed = false;
        for tick in noon..noon + 15 * 450 {
            assert!(w.present(tick));
            let p = w.scheduled(tick).0;
            assert!(p.dist(last) <= STEP / 11. + 0.001, "jump at {tick}");
            reached |= p == w.errand[1];
            resumed |= reached && p.x > 0. && p == w.pose(tick).0;
            last = p;
            let saturday = tick + 5 * 1440 * 450;
            assert!(!w.present(saturday));
            assert_eq!(w.scheduled(saturday), w.pose(saturday));
        }
        assert!(reached && resumed);
        w.errand.clear();
        assert!(w.present(noon - 1));
        assert!(!w.present(noon));
        assert!(w.present(noon + 60 * 450));
    }

    #[test]
    fn scheduled_resident_leaves_a_fixture_crosses_the_entry_and_rejoins() {
        // Use real rotated address geometry and its outdoor support, not a
        // synthetic floor whose front door might be buried in a hill.
        let (h, w) = sites()
            .iter()
            .find_map(|&h| {
                routes(h, 0)
                    .into_iter()
                    .find(|w| !w.errand.is_empty())
                    .map(|w| (h, w))
            })
            .expect("no reachable landmark entrance");
        let entry = h.layout().entry;
        let front = -h.d() * 0.5;
        assert_eq!(w.errand[0], w.path[0]);
        let mut crossings = 0;
        let mut last = w.scheduled(0).0;
        for tick in 1..1440 * 450 {
            let (p, _, _) = w.scheduled(tick);
            assert!(p.dist(last) < 0.09, "jump at {tick}");
            let (x, z) = h.metric(p);
            if (z < front) != (h.metric(last).1 < front) {
                crossings += 1;
                assert!(w.present(tick));
                assert!((x - entry).abs() < 0.1);
                let arrived = walk(last, p.x - last.x, p.z - last.z, tick);
                assert!(arrived.dist(p) < 0.01);
                let rebuilt = routes(h, 0);
                let same = rebuilt.iter().find(|r| r.id == w.id).unwrap();
                assert_eq!(same.scheduled(tick).0, p);
            }
            last = p;
        }
        assert_eq!(crossings, 4);
    }

    #[test]
    fn rotated_floor_routes_are_supported_through_both_legs_and_avoid_players() {
        let h = House {
            sx: 1.3,
            sz: 1.1,
            yaw: 0.71,
            c: Pos::new(10., 3., -17.),
            floors: 1,
            seed: 57,
        };
        let walks = routes(h, 0);
        assert!(!walks.is_empty() && walks.len() <= MAX_PEOPLE);
        let mut g = Game::default();
        for w in walks {
            let step = w.role.pattern().1;
            let period = w.period();
            let mut prev = w.pose(0).0;
            for tick in 1..=period {
                let p = w.pose(tick).0;
                assert!(prev.dist(p) <= STEP / step as f32 + 0.001);
                assert_eq!(support(h, p, tick), Some(h.y(0)));
                prev = p;
            }
            assert_eq!(prev, w.pose(0).0);
            g.players.push(crate::model::Player {
                pos: prev,
                ..Default::default()
            });
        }
        let eye = h.point(0., h.y(0), 0.);
        let mut out = Vec::new();
        emit(&g, h, eye, &mut out);
        assert!(out.is_empty());
        g.players.clear();
        emit(&g, h, h.point(0., h.y(0), -h.d() / 2.), &mut out);
        assert!(!out.is_empty());
    }
}
