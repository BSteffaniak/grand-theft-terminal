//! Building-local atlas. Survey the occupied storey, not a slice of a camera's
//! (culled and detail-dependent) scene. All plan dimensions are metres.
use super::*;
use std::{cell::RefCell, collections::VecDeque};

pub(crate) use settlement::CENTERS as ATLAS_SETTLEMENTS;
// Preserve the guide's east/west cycling order independently of zoning.
pub(crate) const ATLAS_CITIES: [(&str, f32, f32); 2] = [ATLAS_SETTLEMENTS[1], ATLAS_SETTLEMENTS[0]];

pub(crate) fn on_sheet(x: f32, z: f32) -> bool {
    x.abs() <= 10_000. && z.abs() <= 9_000.
}

// The seaward survey reports seabed elevations, not water level. Include
// shallow surf, but neither inland cuttings nor the historical port channel.
pub(crate) fn atlas_sea(x: f32, z: f32, bed: f32) -> bool {
    (x >= 5140. || z <= -8240.) && bed < 0.
}

// Query only sectors touching the sheet, even outside the original city.
pub(crate) fn atlas_buildings(
    x0: f32,
    z0: f32,
    x1: f32,
    z1: f32,
    mut visit: impl FnMut(Pos, &'static str),
) {
    for i in cell(x0.max(-10_000.))..=cell(x1.min(10_000.)) {
        for j in cell(z0.max(-9000.))..=cell(z1.min(9000.)) {
            houses(i, j, |h| {
                if (x0..=x1).contains(&h.c.x)
                    && (z0..=z1).contains(&h.c.z)
                    && on_sheet(h.c.x, h.c.z)
                {
                    visit(h.c, h.purpose(0));
                }
            });
        }
    }
}

/// Activity shortcuts for both Walk and Plan. Extend with (name, public
/// approach) pairs, not indoor objectives or building centres. The client
/// caches this catalogue, so resolve moving gates separately at selection.
/// First entry is one left press from the default selection.
pub(crate) fn atlas_activities() -> Vec<(&'static str, Pos)> {
    let mut places = Vec::new();
    // The stamp tour and the four outlying stops. Use the actual building's
    // frontage (including yaw), never a straight bearing through its walls.
    for (x, z) in [
        (24., 27.),
        (504., 27.),
        (-456., 27.),
        (-936., 27.),
        (-2856., 27.),
        (1464., 27.),
        (-1896., -933.),
        (-456., -933.),
        (984., -933.),
        (1944., -933.),
        (-4487., 3371.),
        (2301., 3325.),
        (-3852., -3102.),
        (-44., -3510.),
    ] {
        if let Some(f) = AtlasFloor::at(Pos::new(x, height(x, z), z)) {
            let name = if x == 504. {
                "Rooftop Market"
            } else {
                f.h.purpose(0)
            };
            places.push((name, f.entry()));
        }
    }
    // Preserve the phone's existing A x1 / A x2 shortcuts. These are
    // interaction points, not the first race gate, hull or garage ramp.
    places.extend(ATLAS_STARTS.map(|(name, x, z)| (name, Pos::new(x, height(x, z), z))));
    places.extend(ATLAS_CITIES.map(|(name, x, z)| (name, Pos::new(x, height(x, z), z))));
    places
}

pub(crate) const JADE_START: (&str, f32, f32) = ("Jade motorcycle", 52., 74.8);
pub(crate) const MILL_START: (&str, f32, f32) = ("Mill Creek motorboat", 4479., 240.);
pub(crate) const GARAGE_START: (&str, f32, f32) = ("Copper Quay garage", -84., -36.);
pub(crate) const ATLAS_STARTS: [(&str, f32, f32); 3] = [JADE_START, MILL_START, GARAGE_START];

type Point = (f32, f32);
#[derive(Clone, Copy)]
pub struct AtlasFloor {
    h: House,
    pub level: i32,
    pub roof: bool,
    pub yaw: f32,
    pub center: Pos,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    Wall,
    Furnishing,
    Void,
    Court,
    Stair,
    Lift,
    Exit,
    Service,
    Locked,
}

impl AtlasFloor {
    pub fn at(p: Pos) -> Option<Self> {
        let h = nearby(p).filter(|h| h.contains(p, 0.))?;
        let roof = h.on_roof(p);
        let f = if roof { h.floors } else { h.floor(p.y) };
        let mut center = h.c;
        center.y = h.y(f);
        Some(Self {
            h,
            level: f + 1,
            roof,
            yaw: h.yaw,
            center,
        })
    }
    pub fn modern(self) -> bool {
        self.h.modern()
    }
    pub fn has_choice(self) -> bool {
        !self.modern() || self.h.layout().lift.is_some()
    }
    pub fn point(self, x: f32, z: f32) -> Pos {
        self.h.point(x, self.center.y, z)
    }
    pub fn local(self, p: Pos) -> Pos {
        let (x, z) = self.h.metric(p);
        Pos::new(x, p.y - self.center.y, z)
    }
    fn slab(self) -> Rect {
        self.h.plate((self.level - 1).min(self.h.floors - 1))
    }
    pub fn size(self) -> Point {
        let Rect(_, _, w, d) = self.slab();
        (w, d)
    }
    pub fn entry(self) -> Pos {
        self.h.point(
            if self.modern() {
                self.h.layout().entry
            } else {
                0.
            },
            self.h.y(0),
            -self.h.d() * 0.5,
        )
    }
    // Approach the street-facing door around the outside, rather than
    // steering through the rear wall when arriving from the opposite street.
    pub fn approach(self, p: Pos) -> Pos {
        let (x, z) = self.h.metric(p);
        let (w, d) = self.size();
        let (side, front) = (w / 2. + 1.5, -d / 2. - 1.5);
        let entry = self.h.layout().entry;
        if z < -d / 2. + 0.1 && (x - entry).abs() < 0.6 {
            return self.point(entry, -d / 2. + 1.);
        }
        if z > front + 0.4 && (z > -d / 2. || x.abs() >= w / 2.) {
            let flank = if x < 0. { -side } else { side };
            if z > d / 2. && x.abs() < side - 0.4 {
                return self.point(flank, d / 2. + 1.5);
            }
            return self.point(flank, front);
        }
        self.point(entry, front)
    }
    /// Roof materials and successive setbacks for the outdoor survey. Keep
    /// the visible terraces in local metres, independent of camera detail.
    pub(crate) fn skyline_plan(self) -> (u32, Vec<(i32, f32, f32)>) {
        let mut tiers = Vec::new();
        for f in (0..self.h.floors).rev() {
            let Rect(_, _, w, d) = self.h.plate(f);
            if tiers
                .last()
                .is_none_or(|&(_, a, b)| (a, b) != (w / 2., d / 2.))
            {
                tiers.push((f + 1, w / 2., d / 2.));
            }
        }
        let stock = self.h.style();
        let tint = ((stock.wall & 0xfefefe) >> 1) + ((stock.accent & 0xfefefe) >> 1);
        (tint, tiers)
    }
    pub fn court(self) -> Option<(f32, f32, f32, f32)> {
        self.h.layout().court.map(|Rect(x, z, w, d)| (x, z, w, d))
    }
    pub fn locked(self, g: &Game) -> bool {
        g.changes.get(&self.h.lock(self.level - 1)) != Some(&1)
    }
    pub fn same_level(self, p: Pos) -> bool {
        let (x, z) = self.h.metric(p);
        let Rect(cx, cz, w, d) = self.slab();
        (x - cx).abs() <= w * 0.5
            && (z - cz).abs() <= d * 0.5
            && self.roof == self.h.on_roof(p)
            && (self.roof || self.h.floor(p.y) == self.level - 1)
    }
    // Structural rectangles also drive routing. Keep symbols separate from
    // footprints so narrow doors remain readable on a split-screen map.
    fn geometry(self, mut emit: impl FnMut(Rect, Feature)) {
        use Feature::*;
        let h = self.h;
        let f = self.level - 1;
        if !self.modern() {
            if self.roof {
                emit(ROOF_PLANT, Furnishing);
            } else {
                rooms(h, f, |r, y, _| {
                    emit(r, if y >= 2. { Wall } else { Furnishing })
                });
                if h.service(f) {
                    emit(SERVICE_DOOR, Locked);
                }
                emit(Rect(9., -1., 4., 4.), Lift);
            }
            emit(Rect(-10., 0., 4., 10.), Stair);
            return;
        }
        let l = h.layout();
        if let Some(r @ Rect(cx, cz, w, d)) = l.court {
            emit(r, if f > 0 { Void } else { Court });
            if f == 0 {
                if h.landmark() != Some(Landmark::Court) {
                    emit(Rect(cx, cz + d / 2., w, 0.2), Wall);
                }
                for sign in [-1., 1.] {
                    if h.landmark() == Some(Landmark::Court) {
                        emit(
                            Rect(cx + sign * (w / 4. + 0.6), cz + d / 2., w / 2. - 1.2, 0.2),
                            Wall,
                        );
                    }
                    emit(Rect(cx + sign * w / 2., cz, 0.2, d), Wall);
                    emit(
                        Rect(cx + sign * (w / 4. + 0.6), cz - d / 2., w / 2. - 1.2, 0.2),
                        Wall,
                    );
                }
            }
        }
        if !self.roof {
            if let Some(r) = h.overlook(f) {
                emit(r, Void);
            }
            if h.landmark() == Some(Landmark::Works) {
                emit(dispatch::FLIGHT, Stair);
            }
            fitout::visit(h, f, |item| {
                if item.solid && item.base < 1.85 && item.base + item.height > 0.06 {
                    emit(
                        item.rect,
                        if item.height >= h.rise(f) - 0.5 {
                            Wall
                        } else {
                            Furnishing
                        },
                    );
                }
            });
            for (id, r) in l.shafts() {
                emit(r, if id.serves(h, f) { Lift } else { Wall });
            }
        }
        if let Some(r) = l.stair {
            emit(r, Stair);
        }
    }
    pub fn survey(self, mut emit: impl FnMut(f32, f32, f32, f32, Feature)) {
        let Rect(x, z, w, d) = self.slab();
        for sign in [-1., 1.] {
            emit(x + sign * w * 0.5, z, 0., d, Feature::Wall);
            emit(x, z + sign * d * 0.5, w, 0., Feature::Wall);
        }
        self.geometry(|Rect(x, z, w, d), kind| emit(x, z, w, d, kind));
        if self.level == 1 {
            let e = self.local(self.entry());
            emit(
                e.x,
                e.z,
                if self.modern() { 2.4 } else { 3. },
                0.,
                Feature::Exit,
            );
            if self.modern() {
                if let Some((gate, width)) = self.h.rear_gate() {
                    emit(gate, z + d / 2., width, 0., Feature::Exit);
                }
                let (x, z) = self.h.layout().service;
                emit(x, z, 0., 0., Feature::Service);
            }
        }
    }
}

// One reverse flood per destination, not per frame. The lattice is anchored
// on the destination itself; expand obstacles by the same radius as walking.
const STEP: f32 = 0.32;
const UNSEEN: usize = usize::MAX;
const BLOCKED: usize = usize::MAX - 1;
struct Route {
    floor: AtlasFloor,
    goal: Point,
    origin: Point,
    stride: usize,
    next: Vec<usize>,
    solids: Vec<Rect>,
}
thread_local! {
    static ROUTES: RefCell<VecDeque<Route>> = const {RefCell::new(VecDeque::new())};
}
impl Route {
    fn new(floor: AtlasFloor, goal: Point) -> Self {
        let Rect(x, z, w, d) = floor.slab();
        let origin = (
            goal.0 - ((goal.0 - x + w / 2.) / STEP).ceil() * STEP,
            goal.1 - ((goal.1 - z + d / 2.) / STEP).ceil() * STEP,
        );
        let stride = (w / STEP).ceil() as usize + 3;
        let rows = (d / STEP).ceil() as usize + 3;
        let mut route = Self {
            floor,
            goal,
            origin,
            stride,
            next: vec![UNSEEN; stride * rows],
            solids: Vec::new(),
        };
        floor.geometry(|r, k| match k {
            Feature::Court => (),
            // The flight is open at its ends. Flat-land routing excludes
            // it, but the player may start right against the stair nose.
            Feature::Stair => route.solids.push(Rect(r.0, r.1, r.2 + 0.2, r.3 - 2. * R)),
            Feature::Lift | Feature::Void => {
                route.solids.push(Rect(r.0, r.1, r.2 + 0.2, r.3 + 0.2))
            }
            _ => route.solids.push(r),
        });
        for &Rect(cx, cz, rw, rd) in &route.solids {
            let a = route.cell((cx - rw / 2. - R, cz - rd / 2. - R));
            let b = route.cell((cx + rw / 2. + R, cz + rd / 2. + R));
            for j in a / stride..=b / stride {
                route.next[j * stride + a % stride..=j * stride + b % stride].fill(BLOCKED);
            }
        }
        for i in 0..route.next.len() {
            let (u, v) = route.point(i);
            if (u - x).abs() > w / 2. - R - 0.15 || (v - z).abs() > d / 2. - R - 0.15 {
                route.next[i] = BLOCKED;
            }
        }
        let end = route.cell(goal);
        if route.next[end] == UNSEEN {
            let mut queue = VecDeque::from([end]);
            route.next[end] = end;
            while let Some(i) = queue.pop_front() {
                for j in [i + stride, i - stride, i - 1, i + 1] {
                    if route.next[j] == UNSEEN {
                        route.next[j] = i;
                        queue.push_back(j);
                    }
                }
            }
        }
        route
    }
    fn cell(&self, (x, z): Point) -> usize {
        let i = ((x - self.origin.0) / STEP).round() as usize;
        let j = ((z - self.origin.1) / STEP).round() as usize;
        j.min(self.next.len() / self.stride - 1) * self.stride + i.min(self.stride - 1)
    }
    fn point(&self, i: usize) -> Point {
        (
            self.origin.0 + (i % self.stride) as f32 * STEP,
            self.origin.1 + (i / self.stride) as f32 * STEP,
        )
    }
    // Separating axes of an axis-aligned rectangle and a line segment.
    fn clear(&self, (x, z): Point, (u, v): Point) -> bool {
        let (dx, dz) = (u - x, v - z);
        !self.solids.iter().any(|&Rect(a, b, w, d)| {
            let (rx, rz) = (w / 2. + R, d / 2. + R);
            (a - x - dx / 2.).abs() < rx + dx.abs() / 2.
                && (b - z - dz / 2.).abs() < rz + dz.abs() / 2.
                && ((a - x) * dz - (b - z) * dx).abs() < rx * dz.abs() + rz * dx.abs()
        })
    }
    fn waypoint(&self, p: Point) -> Option<Point> {
        if self.clear(p, self.goal) {
            return Some(self.goal);
        }
        let mut i = self.cell(p);
        // A walker hugging a wall can start in its inflated edge cell.
        if self.next[i] >= BLOCKED {
            i = (i.saturating_sub(self.stride * 2 + 2)
                ..(i + self.stride * 2 + 3).min(self.next.len()))
                .filter(|&j| {
                    self.next[j] < BLOCKED
                        && (j % self.stride).abs_diff(i % self.stride) <= 2
                        && self.clear(p, self.point(j))
                })
                .min_by_key(|&j| {
                    let (x, z) = self.point(j);
                    (x - p.0).hypot(z - p.1).to_bits()
                })?;
        }
        // Pull the path taut, without cutting a corner through a partition.
        while i != self.next[i] && self.clear(p, self.point(self.next[i])) {
            i = self.next[i];
        }
        Some(self.point(i))
    }
}
impl AtlasFloor {
    fn route(self, p: Point, goal: Point) -> Option<Point> {
        ROUTES.with_borrow_mut(|routes| {
            if let Some(i) = routes
                .iter()
                .position(|r| r.floor.center == self.center && r.goal == goal)
            {
                routes.swap(0, i);
            } else {
                routes.truncate(1);
                routes.push_front(Route::new(self, goal));
            }
            routes[0].waypoint(p)
        })
    }
}

impl AtlasFloor {
    pub fn site(self) -> Option<&'static str> {
        self.h.landmark().map(|site| site.name())
    }
    #[cfg(test)]
    pub fn navigate(
        self,
        p: Pos,
        tick: u64,
        stairs: bool,
        goal: Option<Pos>,
        visiting: bool,
    ) -> Option<(&'static str, Option<Pos>)> {
        let g = Game {
            tick,
            ..Game::default()
        };
        self.navigate_live(p, &g, stairs, goal, visiting)
    }
    pub fn navigate_live(
        self,
        p: Pos,
        g: &Game,
        stairs: bool,
        goal: Option<Pos>,
        visiting: bool,
    ) -> Option<(&'static str, Option<Pos>)> {
        let h = self.h;
        let l = h.layout();
        let (x, z) = h.metric(p);
        let go = |label, (u, v)| Some((label, Some(self.point(u, v))));
        let toward = |label, target| {
            let next = self.route((x, z), target)?;
            go(label, next)
        };
        let here = goal.filter(|&q| h.contains(q, 0.));
        let target = here.map_or(0, |q| if h.on_roof(q) { h.floors } else { h.floor(q.y) });
        let f = self.level - 1;
        if let Some(r) = l.stair {
            let (front, rear) = (r.1 - r.3 / 2., r.1 + r.3 / 2.);
            // At mid-flight the nearest slab changes, but we must continue
            // in the same direction until we have cleared the landing.
            if (x - r.0).abs() < r.2 / 2. && (front..rear).contains(&z) {
                return if h.y(target) > p.y {
                    go("Up", (r.0, rear + 0.9))
                } else {
                    go("Down", (r.0, front - 0.9))
                };
            }
        }
        if !self.roof
            && let Some((id, r)) = l
                .shafts()
                .find(|(_, r)| r.encloses(x, z, 0.))
                .or_else(|| {
                    l.shafts().find(|(id, r)| {
                        id.serves(h, target)
                            && id.serves(h, f)
                            && (id.pending(h, g.tick, &g.changes, f)
                                || (l.second.is_some()
                                    && id.pose(h, g.tick, &g.changes) == (h.y(f), true)
                                    && (x - r.0).abs() < 1.15
                                    && (z - r.1 + r.3 / 2. + 1.).abs() < 1.))
                    })
                })
                .or_else(|| l.lift.map(|r| (Car::A, r)))
        {
            let edge = r.1 - r.3 / 2.;
            let (y, open) = id.pose(h, g.tick, &g.changes);
            let docked = open && (y - p.y).abs() < 0.15;
            if r.encloses(x, z, 0.) {
                return Some((
                    if docked && (target == f || target == h.floors && f == h.floors - 1) {
                        "E exit lift"
                    } else if docked && !id.serves(h, target) {
                        "E exit • transfer to A"
                    } else if docked && id == Car::B {
                        "L floor • E select"
                    } else if target == 0 {
                        "Ride to F1"
                    } else {
                        "Ride lift"
                    },
                    None,
                ));
            }
            if !stairs && f != target && target < h.floors {
                if (x - r.0).abs() < 1.15 && (edge - 1.8..=edge).contains(&z) {
                    return Some((
                        if docked {
                            "E board lift"
                        } else {
                            "Wait for lift"
                        },
                        None,
                    ));
                }
                return toward("Lift", (r.0, edge - 1.));
            }
        }
        if target != f {
            let Rect(sx, sz, _, d) = l.stair?;
            let sign = if target < f { 1. } else { -1. };
            let landing = (sx, sz + sign * (d / 2. + 0.9));
            if (x - sx).abs() < 0.4 && (z - landing.1).abs() < 0.95 {
                return go(
                    if target < f { "Down" } else { "Up" },
                    (sx, sz - sign * (d / 2. + 0.9)),
                );
            }
            return toward("Stairs", landing);
        }
        if let Some(q) = here {
            return toward("Goal", h.metric(q));
        }
        if visiting {
            if (x - l.service.0).hypot(z - l.service.1) < 1.4 {
                return Some(("At service", None));
            }
            return toward("Service", l.service);
        }
        let front = -h.d() / 2.;
        if (x - l.entry).abs() < 0.6 && z <= front + 1.6 {
            return go("Exit", (l.entry, front - 1.5));
        }
        toward("Exit", (l.entry, front + 1.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skyline_uses_the_last_occupied_level_of_each_tier() {
        let h = sites()
            .iter()
            .find(|h| h.landmark() == Some(Landmark::Crown))
            .unwrap();
        let (_, tiers) = AtlasFloor::at(h.c).unwrap().skyline_plan();
        assert_eq!(tiers, [(56, 20.5, 16.), (38, 27.5, 21.5), (3, 42.5, 32.5)]);
    }

    #[test]
    fn landmark_sections_match_occupied_plates() {
        assert_eq!(sites().len(), 6);
        for &h in sites() {
            let l = h.layout();
            for f in 0..=h.floors {
                let Rect(_, _, w, d) = h.plate(f.min(h.floors - 1));
                let p = h.point(l.entry, h.y(f), -d / 2. + 2.);
                let plan = AtlasFloor::at(p).unwrap();
                assert_eq!(plan.level, f + 1);
                assert_eq!(plan.roof, f == h.floors);
                assert_eq!(plan.size(), (w, d));
                assert!(plan.same_level(p));
                let mut features = Vec::new();
                plan.survey(|_, _, _, _, kind| features.push(kind));
                assert_eq!(
                    features.contains(&Feature::Stair),
                    l.stair.is_some() || (!plan.roof && h.landmark() == Some(Landmark::Works))
                );
                assert_eq!(
                    features.contains(&Feature::Lift),
                    l.lift.is_some() && !plan.roof
                );
                assert_eq!(
                    features.contains(&Feature::Void),
                    l.court.is_some() && f > 0
                );
                assert_eq!(features.contains(&Feature::Exit), f == 0);
                assert_eq!(features.contains(&Feature::Service), f == 0);
            }
        }
    }

    #[test]
    fn follow_landmark_cues_through_actual_contacts() {
        let mut game = crate::fresh(1);
        for &h in sites() {
            let l = h.layout();
            for stairs in [true, false] {
                if !stairs && l.lift.is_none() {
                    continue;
                }
                let level = (h.floors - 1).min(3);
                let d = h.plate(level).3;
                let mut p = h.point(l.entry, h.y(level), -d / 2. + 2.);
                let mut boarded = false;
                // A lift trip can include a full round trip on the tower.
                for tick in 0..5000 + 2 * h.floors as u64 * LEG {
                    let Some(plan) = AtlasFloor::at(p) else { break };
                    let (name, next) =
                        plan.navigate(p, tick, stairs, None, false)
                            .unwrap_or_else(|| {
                                panic!("no route {:?} {:?} {}", h.landmark(), h.metric(p), p.y)
                            });
                    if let Some(q) = next {
                        let step = (0.1 / p.dist(q)).min(1.);
                        p = walk(p, (q.x - p.x) * step, (q.z - p.z) * step, tick);
                    } else if name.starts_with("E ") {
                        game.tick = tick;
                        game.players[0].pos = p;
                        assert!(interact(&mut game, 0));
                        p = game.players[0].pos;
                        boarded = true;
                    } else {
                        p = walk(p, 0., 0., tick);
                    }
                }
                assert!(
                    AtlasFloor::at(p).is_none(),
                    "{:?} stairs={stairs} {:?} y={}",
                    h.landmark(),
                    h.metric(p),
                    p.y
                );
                assert_eq!(boarded, !stairs);
                assert!((h.metric(p).0 - l.entry).abs() < 1.);
            }
        }
    }
}
