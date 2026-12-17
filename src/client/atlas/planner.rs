//! Earliest arrival over the actual flags, platforms and ramps. Walk links
//! start as lower bounds. Survey only links used by a winning itinerary,
//! then rerun the timetable: a longer walk can change every connection.
use super::super::View;
use super::*;
use crate::transit::planner::Ride;
use std::{cmp::Reverse, collections::BinaryHeap, sync::LazyLock};

type Place = (&'static str, Pos);
#[derive(Clone, Copy)]
struct Stop {
    mode: Guide,
    index: usize,
    base: usize,
    place: Place,
}
static STOPS: LazyLock<Vec<Stop>> = LazyLock::new(|| {
    let mut all = vec![];
    for (mode, stops) in [
        (Guide::Ferry, ferry::planner::stops()),
        (Guide::Bus, buses::planner::stops()),
        (Guide::Rail, transit::planner::stops()),
    ] {
        let base = all.len();
        all.extend(stops.into_iter().enumerate().map(|(index, place)| Stop {
            mode,
            index,
            base,
            place,
        }));
    }
    all
});

pub(super) fn count() -> usize {
    STOPS.len() + regional::count(Guide::Walk)
}
fn destination(g: &Game, v: View, site: Option<Place>) -> Option<Place> {
    if v.stop == 0 {
        return site;
    }
    if let Some(stop) = STOPS.get(v.stop - 1) {
        return Some(stop.place);
    }
    regional::walk_target(g, v.stop - STOPS.len())
}

fn rides(g: &Game, id: usize, stop: Stop, aboard: bool, ready: u64) -> Vec<Ride> {
    let from = (!aboard).then_some(stop.index);
    let query = match stop.mode {
        Guide::Rail => transit::planner::rides,
        Guide::Ferry => ferry::planner::rides,
        Guide::Bus => buses::planner::rides,
        _ => unreachable!(),
    };
    query(g, id, from, ready)
}

struct Walk {
    points: Vec<Pos>,
    ticks: u64,
}
impl Walk {
    fn new(a: Pos, mut path: Vec<Pos>) -> Self {
        if path.first() != Some(&a) && !path.is_empty() {
            path.insert(0, a);
        }
        let ticks = (directions(a, &path).1 * 10.).ceil() as u64;
        Self {
            points: path,
            ticks,
        }
    }
}
#[derive(Default)]
struct Survey {
    closed: Vec<Pos>,
    changes: Vec<(Pos, char, &'static str)>,
    stairs: bool,
    walks: Vec<(Pos, Pos, Walk)>,
}
impl Survey {
    fn reset(&mut self, g: &Game, stairs: bool) {
        let closed = closures(g);
        let changes = regional::changes(g);
        if self.closed != closed || self.changes != changes || self.stairs != stairs {
            *self = Self {
                closed,
                changes,
                stairs,
                walks: vec![],
            };
        }
    }
    fn get(&self, a: Pos, b: Pos) -> Option<&Walk> {
        self.walks
            .iter()
            .rev()
            .find(|x| x.0 == a && x.1 == b)
            .map(|x| &x.2)
    }
    fn verify(&mut self, g: &Game, a: Pos, b: Pos) {
        let path = if a.dist(b) < 0.1 && (a.y - b.y).abs() < 0.002 && {
            let q = world::walk(a, b.x - a.x, b.z - a.z, g.tick);
            q.dist(b) < 0.002 && (q.y - b.y).abs() < 0.002
        } {
            vec![a, b]
        } else {
            ferry::planner::walk(a, b)
                .or_else(|| buses::access::platform(a, b))
                .and_then(|path| regional::detour(path, &self.closed))
                .unwrap_or_else(|| live_route(g, a, b, !self.stairs, &self.closed))
        };
        let mut walk = Walk::new(a, path);
        if !walk
            .points
            .last()
            .is_some_and(|p| p.dist(b) < 0.05 && (p.y - b.y).abs() < 0.05)
            || self
                .closed
                .iter()
                .any(|&c| regional::blocked(&walk.points, c))
            || walk
                .points
                .windows(2)
                .any(|p| crate::people::blocked(g, p[0], p[1]))
        {
            walk = Walk::new(a, vec![]);
        }
        self.walks.push((a, b, walk));
    }
}

#[derive(Clone)]
struct Step {
    from: usize,
    to: usize,
    ride: Option<Ride>,
}
struct Search<'a> {
    g: &'a Game,
    id: usize,
    aboard: Option<Guide>,
    goal: Place,
}
impl Search<'_> {
    fn place(&self, n: usize) -> Place {
        if n == STOPS.len() {
            ("Here", self.g.players[self.id].pos)
        } else if n > STOPS.len() {
            self.goal
        } else {
            STOPS[n].place
        }
    }
    fn search(&self, s: &Survey) -> Option<(u64, Vec<Step>)> {
        let start = STOPS.len();
        let end = start + 1;
        let mut times = vec![u64::MAX; end + 1];
        let mut prev = vec![None; end + 1];
        let mut heap = BinaryHeap::new();
        let open: Vec<_> = (0..=end)
            .map(|n| {
                !s.closed
                    .iter()
                    .any(|&c| regional::blocked(&[self.place(n).1], c))
            })
            .collect();
        if !open[end] {
            return None;
        }
        times[start] = self.g.tick;
        heap.push(Reverse((self.g.tick, start)));
        while let Some(Reverse((t, i))) = heap.pop() {
            if t != times[i] {
                continue;
            }
            if i == end {
                let mut path = Vec::new();
                let mut cursor = end;
                while let Some(step) = prev[cursor].take() {
                    let step: Step = step;
                    cursor = step.from;
                    path.push(step);
                }
                path.reverse();
                return Some((t, path));
            }
            let mut relax = |j, at, ride| {
                if open[j] && at < times[j] {
                    times[j] = at;
                    prev[j] = Some(Step {
                        from: i,
                        to: j,
                        ride,
                    });
                    heap.push(Reverse((at, j)));
                }
            };
            let aboard = i == start && self.aboard.is_some();
            if let Some(&stop) = STOPS
                .get(i)
                .or_else(|| STOPS.iter().find(|n| Some(n.mode) == self.aboard))
            {
                for r in rides(self.g, self.id, stop, aboard, t + 1) {
                    relax(stop.base + r.end, r.arrive, Some(r));
                }
            }
            if aboard {
                continue;
            }
            let a = self.place(i).1;
            for j in (0..start).chain([end]) {
                if i == j || !open[j] {
                    continue;
                }
                let b = self.place(j).1;
                let distance = a.dist(b);
                // Use short interchange walks, longer established station
                // and waterfront approaches, and local door catchments.
                // A stop selected as a destination is still a stop: don't
                // invent a second set of approaches via the goal sentinel.
                let origin = if i == start {
                    STOPS.iter().find(|n| n.place.1 == a)
                } else {
                    STOPS.get(i)
                };
                let dest = if j == end {
                    STOPS.iter().find(|n| n.place.1 == b)
                } else {
                    STOPS.get(j)
                };
                let limit = match (origin, dest) {
                    (Some(x), Some(y)) if x.mode == Guide::Ferry || y.mode == Guide::Ferry => 240.,
                    (Some(x), Some(y)) if x.mode != y.mode => 180.,
                    (Some(_), Some(_)) => 65.,
                    _ => 480.,
                };
                if distance > limit && !(i == start && j == end) {
                    continue;
                }
                if i == start && origin.is_some() && j != end && a != b {
                    continue;
                }
                if j == end && dest.is_some() && i != start && a != b {
                    continue;
                }
                let cost = match s.get(a, b) {
                    Some(w) if w.points.is_empty() => continue,
                    Some(w) => w.ticks,
                    None => (distance * 10.).floor() as u64,
                };
                relax(j, t + cost, None);
            }
        }
        None
    }
    fn plan(&self, s: &mut Survey) -> Option<(u64, Vec<Step>)> {
        loop {
            let (eta, path) = self.search(s)?;
            let next = path
                .iter()
                .filter(|p| p.ride.is_none())
                .map(|p| (self.place(p.from).1, self.place(p.to).1))
                .find(|&(a, b)| s.get(a, b).is_none());
            let Some((a, b)) = next else {
                return Some((eta, path));
            };
            s.verify(self.g, a, b);
        }
    }
}

// Only the selected destination and static geometry survive a frame. Always
// consult the replicated rider, door, load and reservation state again.
#[derive(Default)]
struct Navigator {
    survey: Survey,
    selected: Option<(usize, View, Option<Place>)>,
    approach: Vec<Pos>,
    last_tick: u64,
    walking_to: Option<Place>,
    // A diversion can invalidate a transfer even while the pavement is clear.
    relief: bool,
}
thread_local! {
    static NAV: RefCell<[Navigator; 2]> = RefCell::new(Default::default());
}

pub(super) fn clear(local: usize) {
    NAV.with_borrow_mut(|nav| nav[local].selected = None);
}

pub(super) fn map_trip(g: &Game, id: usize, local: usize, v: View, site: Option<Place>) -> Journey {
    NAV.with_borrow_mut(|nav| {
        let n = &mut nav[local];
        n.selected = Some((id, v, site));
        n.show(g, id, v, site)
    })
}

pub(super) fn rider_hint(g: &Game, id: usize) -> Option<String> {
    NAV.with_borrow_mut(|nav| {
        for n in nav {
            if let Some((seat, v, site)) = n.selected
                && seat == id
                && g.tick >= n.last_tick
            {
                return Some(n.show(g, id, v, site).hint);
            }
        }
        None
    })
}

pub(super) fn street(g: &Game, id: usize, local: usize, v: View) -> Option<String> {
    NAV.with_borrow_mut(|nav| {
        let n = &mut nav[local];
        let (seat, _, site) = n.selected?;
        if seat != id {
            return None;
        }
        let site = if v.site == 0 {
            g.players[id].goal.map(|q| ("Goal", q))
        } else {
            site
        };
        // Don't launch a fresh district search at every stride. Follow the
        // confirmed path until the next boarding decision, deviation, or
        // changed work face. Signal permission always comes from this frame.
        let player = &g.players[id];
        let goal = destination(g, v, site.or_else(|| player.home.map(|q| ("Home", q))));
        if n.walking_to == goal
            && !n.approach.is_empty()
            && n.relief == diverted(g.tick)
            && n.survey.stairs == v.stairs
            && n.survey.closed == closures(g)
            && n.survey.changes == regional::changes(g)
            && player.car.is_none()
            && !player.gait.airborne
            && !player.perched
            && g.tick >= n.last_tick
            && raw_onboard(g, id).is_none()
            && let Some((i, &q)) = n
                .approach
                .iter()
                .enumerate()
                .filter(|(_, q)| (q.y - player.pos.y).abs() < 0.05)
                .min_by(|(_, a), (_, b)| a.dist(player.pos).total_cmp(&b.dist(player.pos)))
            && player.pos.dist(q) < 0.46
            && i + 1 < n.approach.len()
            && player.pos.dist(*n.approach.last()?) > 0.15
            && !crate::people::blocked(g, player.pos, q)
            && !n
                .survey
                .closed
                .iter()
                .any(|&c| regional::blocked(&[player.pos, q], c))
        {
            let foot = world::walk(player.pos, q.x - player.pos.x, q.z - player.pos.z, g.tick);
            if foot.dist(q) < 0.002 && (foot.y - q.y).abs() < 0.002 {
                n.last_tick = g.tick;
                return Some(walking_hint(g, q, &n.approach[i + 1..], v.stairs));
            }
        }
        let trip = n.show(g, id, v, site);
        Some(super::super::seat_text(&trip.hint, v.legend(local)))
    })
}

impl Navigator {
    fn show(&mut self, g: &Game, id: usize, v: View, site: Option<Place>) -> Journey {
        let player = &g.players[id];
        let p = player.pos;
        let access = if v.stairs { "Walk" } else { "Step-free" };
        self.walking_to = None;
        self.relief = diverted(g.tick);
        let mut result = Journey {
            target: None,
            path: vec![],
            marks: vec![],
            lines: vec![format!("Plan · {access} · ← activities · → stops & doors")],
            hint: "A/D or ←/→ destination".into(),
        };
        let Some(goal) = destination(g, v, site.or_else(|| player.home.map(|q| ("Home", q))))
        else {
            return result;
        };
        result.target = Some(goal.1);
        result.lines = vec![format!(
            "Plan · {} X{:+.0} Z{:+.0} · {access}",
            goal.0, goal.1.x, goal.1.z
        )];
        if player.car.is_some()
            || player.gait.airborne
            || player.perched
            || g.changes
                .get(&format!("service/street/rider/{id}"))
                .is_some_and(|&v| v != 0)
            || ["service/street/hail", "service/bus/relief/driver"]
                .iter()
                .any(|&key| g.changes.get(key) == Some(&(id as i32 + 1)))
        {
            result.hint = "Return to foot before travelling".into();
            return result;
        }
        let aboard = raw_onboard(g, id).map(|r| r.0);
        let finder = Search {
            g,
            id,
            aboard,
            goal,
        };
        let s = &mut self.survey;
        s.reset(g, v.stairs);
        if s.walks.is_empty() || aboard.is_some() || g.tick < self.last_tick {
            self.approach.clear();
        }
        self.last_tick = g.tick;
        // Keep the verified pavement behind a moving camera rather than
        // snapping to a different road. Never cut a corner across levels.
        if aboard.is_none()
            && let Some(&b) = self.approach.last()
            && p != b
            && s.get(p, b).is_none()
            && let Some((i, _)) = self
                .approach
                .iter()
                .enumerate()
                .filter(|(_, a)| a.dist(p) < 0.46 && (a.y - p.y).abs() < 0.05)
                .min_by(|(_, a), (_, b)| a.dist(p).total_cmp(&b.dist(p)))
        {
            let a = self.approach[i];
            let q = world::walk(p, a.x - p.x, a.z - p.z, g.tick);
            if q.dist(a) < 0.002
                && (q.y - a.y).abs() < 0.002
                && !crate::people::blocked(g, p, a)
                && !s.closed.iter().any(|&c| regional::blocked(&[p, a], c))
            {
                s.walks
                    .push((p, b, Walk::new(p, self.approach[i..].to_vec())));
            }
        }
        if s.walks.len() > 512 {
            s.walks.drain(..256);
        }
        let Some((eta, path)) = finder.plan(s) else {
            result.hint = format!("No {access} connection · check closures");
            return result;
        };
        let mut text = format!(
            "Plan {} ~{}s · {access}",
            goal.0,
            (eta - g.tick).div_ceil(30)
        );
        let mut first = true;
        let mut next_leg = None;
        let mut cue = None;
        for step in path {
            let (name, a) = finder.place(step.from);
            let (end, b) = finder.place(step.to);
            if let Some(r) = step.ride {
                let mode = STOPS[step.to].mode;
                let ch = match mode {
                    Guide::Bus => 'B',
                    Guide::Ferry => 'F',
                    _ => 'T',
                };
                if step.from < STOPS.len() {
                    result.marks.push((a, ch));
                }
                result.marks.push((b, '↓'));
                if first {
                    let prompt = if mode == Guide::Bus && aboard.is_some() {
                        r.cue.clone()
                    } else if aboard.is_some() {
                        format!("{} · exit {end}", r.cue)
                    } else {
                        format!("{} · {} → {end}", r.cue, r.line)
                    };
                    next_leg = Some(format!("{} → {end}", r.line));
                    cue = Some(prompt);
                    result.target = Some(if aboard.is_some() { b } else { a });
                    first = false;
                }
                let board = if step.from < STOPS.len() {
                    format!(" at {name} +{}s", (r.board - g.tick).div_ceil(30))
                } else {
                    String::new()
                };
                text += &format!(
                    " | {}{board} → {end} +{}s",
                    r.line,
                    (r.arrive - g.tick).div_ceil(30)
                );
            } else {
                let w = s.get(a, b).unwrap();
                if w.ticks > 1 && a != b {
                    if first {
                        result.path.extend(w.points.iter().copied());
                        result.target = Some(b);
                    }
                    text += &format!(" | Walk {:.0}m → {end}", w.ticks as f32 / 10.);
                }
            }
        }
        result.marks.push((goal.1, '*'));
        // On pocket maps the full chronology may wrap off the board.
        // Keep the destination and next service before any later transfers.
        if let Some(leg) = next_leg {
            result.lines = vec![format!("{} | {leg}", goal.0), text];
        } else {
            result.lines = vec![text];
        }
        self.walking_to = Some(goal);
        self.approach = result.path.clone();
        result.hint = if !result.path.is_empty() {
            walking_hint(g, p, &result.path, v.stairs)
        } else {
            cue.unwrap_or_else(|| "At destination".into())
        };
        result
    }
}

fn walking_hint(g: &Game, p: Pos, path: &[Pos], stairs: bool) -> String {
    if path
        .iter()
        .take(30)
        .any(|q| q.x.abs() < 6. && (q.z - 71.).abs() < 2.)
        && !crossing_open(g)
    {
        return "Jade WAIT · check crossing".into();
    }
    let (next, d) = directions(p, path);
    let access = if stairs { "Walk" } else { "Step-free" };
    format!("{access} {} · {d:.0}m", bearing(p, next))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Input;
    fn view(to: Pos) -> View {
        View {
            panel: crate::client::Panel::Map,
            guide: Guide::Plan,
            stop: 1 + STOPS.iter().position(|p| p.place.1 == to).unwrap(),
            ..Default::default()
        }
    }
    fn interact(g: &mut Game) {
        crate::advance(
            g,
            &[Input {
                action: 'e',
                ..Default::default()
            }],
        );
    }
    #[test]
    fn ferry_to_rail_map_and_street() {
        let mut g = crate::fresh(2);
        g.players[0].pos = ferry::landing();
        let goal = transit::planner::stops()[38].1;
        let v = view(goal);
        let trip = journey(&g, 0, 0, v, None, 80, 24).unwrap();
        assert!(trip.lines.join(" ").contains("Ridge W"));
        assert!(street_hint(&g, 0, 0, v).unwrap().contains("E board"));
        interact(&mut g);
        let hint = onboard(&g, 0).unwrap().1;
        assert!(hint.contains("exit Crane Quay"), "{hint}");
        g.tick = ferry::LEG - 1;
        assert!(onboard(&g, 0).unwrap().1.starts_with("E exit"));
        interact(&mut g);
        assert_eq!(g.players[0].pos, ferry::crane_quay());
        // No map refresh is needed to begin the next leg on the street.
        assert!(street_hint(&g, 0, 0, v).unwrap().starts_with("Step-free"));
        let trip = journey(&g, 0, 0, v, None, 40, 12).unwrap();
        assert!(trip.path.len() > 300);
        for q in trip.path {
            let p = g.players[0].pos;
            g.players[0].pos = world::walk(p, q.x - p.x, q.z - p.z, g.tick);
            assert!(g.players[0].pos.dist(q) < 0.002);
            g.tick += (p.dist(q) * 10.).ceil() as u64;
            if q == Pos::new(4824., 0., 120.) {
                assert!(street_hint(&g, 0, 0, v).unwrap().starts_with("Step-free"));
            }
        }
        g.tick = (g.tick / transit::LEG + 1) * transit::LEG + 320;
        let after = street_hint(&g, 0, 0, v).unwrap();
        assert!(
            after.contains("Missed") && after.contains("Wait"),
            "{after}"
        );
        g.tick = (g.tick / transit::LEG + 1) * transit::LEG - 1;
        assert!(street_hint(&g, 0, 0, v).unwrap().starts_with("E board"));
        interact(&mut g);
        assert!(g.players[0].train.is_some());
        g.tick += transit::LEG - 1;
        assert!(onboard(&g, 0).unwrap().1.starts_with("E exit"));
        interact(&mut g);
        assert_eq!(g.players[0].pos, goal);
        assert_eq!(street_hint(&g, 0, 0, v).unwrap(), "At destination");
    }

    #[test]
    fn quay_to_basin_split_and_closure() {
        let mut g = crate::fresh(2);
        let yard = buses::planner::stops()
            .into_iter()
            .find(|s| s.0 == "Freight Yard")
            .unwrap()
            .1;
        g.players[0].pos = yard;
        g.players[1].pos = ferry::landing();
        let v = view(ferry::landing());
        let v2 = view(ferry::crane_quay());
        let trip = journey(&g, 0, 0, v, None, 80, 24).unwrap();
        let text = trip.lines.join(" ");
        assert!(text.contains("Quay 6") && text.contains("Ferry"), "{text}");
        let other = journey(&g, 1, 1, v2, None, 40, 12).unwrap();
        assert!(other.hint.starts_with("Enter board"), "{}", other.hint);
        let key = "service/street/closure/47800/0/2630";
        g.changes.insert(key.into(), 90);
        let closed = journey(&g, 0, 0, v, None, 40, 12).unwrap();
        assert!(closed.hint.starts_with("No Step-free") && closed.marks.is_empty());
        g.changes.remove(key);
        assert_eq!(
            trip.lines,
            journey(&g, 0, 0, v, None, 80, 24).unwrap().lines
        );
        let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        let over = Pos { y: 8., ..yard };
        g.players[0].pos = over;
        let trip = journey(&g, 0, 0, v, None, 80, 24).unwrap();
        assert!(trip.hint.starts_with("No Step-free"), "{}", trip.hint);
    }
    #[test]
    fn activity_shortcuts_share_walk_and_plan_gates() {
        let g = crate::fresh(1);
        assert!(regional::activities().len() >= 10);
        for (index, &(name, gate)) in regional::activities().iter().enumerate() {
            let v = View {
                stop: count() - index,
                guide: Guide::Plan,
                ..Default::default()
            };
            let walk = regional::walk_target(&g, Guide::Walk.destinations() - index);
            assert_eq!(destination(&g, v, None), walk);
            if name != "Boxcar Row" {
                assert_eq!(walk, Some((name, gate)));
            }
        }
    }
    #[test]
    fn ride_from_salt_to_the_basin() {
        let mut g = crate::fresh(1);
        g.players[0].pos = Pos::new(0., 0., 6.);
        let v = view(ferry::landing());
        let trip = journey(&g, 0, 0, v, None, 80, 24).unwrap();
        assert!(trip.lines.join(" ").contains("Ridge E"));
        assert!(trip.lines.join(" ").contains("Ferry"));
        // Concurrent street warning and stacked closure must neither
        // suppress this interchange nor mask a closure at the actual gate.
        g.changes
            .insert("service/street/closure/47800/70/2630".into(), 600);
        g.changes
            .insert("service/street/closure/40/0/400".into(), 90);
        let tiny = journey(&g, 0, 0, v, None, 24, 8).unwrap();
        assert!(tiny.lines.join(" ").contains("Ridge E"), "{:?}", tiny.lines);
        let gate = "service/street/closure/47800/0/2630";
        g.changes.insert(gate.into(), 600);
        assert!(
            street_hint(&g, 0, 0, v)
                .unwrap()
                .starts_with("No Step-free")
        );
        g.changes.remove(gate);
        assert_eq!(
            trip.lines,
            journey(&g, 0, 0, v, None, 80, 24).unwrap().lines
        );
    }

    #[test]
    fn garden_bus_rail_ferry_in_the_rendered_map() {
        use bmux_tui::{buffer::Buffer, frame::Frame, geometry::Point};
        let mut g = crate::fresh(1);
        g.players[0].pos = buses::planner::stops()
            .into_iter()
            .find(|s| s.0 == "Garden Belt")
            .unwrap()
            .1;
        let yard = STOPS
            .iter()
            .position(|p| p.place.1 == g.players[0].pos)
            .unwrap();
        let departure = rides(&g, 0, STOPS[yard], false, 1)[0].board;
        g.tick = departure - 1;
        let mut v = view(ferry::landing());
        v.atlas_zoom = 7;
        let rect = Rect::new(0, 0, 80, 24);
        let mut buf = Buffer::empty(rect);
        let mut frame = Frame::new(&mut buf);
        crate::client::draw(&mut PaintCx::new(&mut frame), rect, &g, 0, 0, v, true);
        let mut capture = String::new();
        for y in 0..rect.height {
            for x in 0..rect.width {
                capture.push_str(&buf.get(Point::new(x, y)).unwrap().symbol);
            }
            capture.push('\n');
        }
        eprintln!("{capture}");
        let flat = capture.split_whitespace().collect::<Vec<_>>().join(" ");
        for word in [
            "Garden 3",
            "Ridge East",
            "Ferry",
            "Step-free",
            "Basin Steps",
        ] {
            assert!(flat.contains(word), "missing {word}");
        }

        // Replay each boarding through the host, advancing across long
        // cruise intervals but never setting a ticket or train id.
        let mut modes = vec![];
        for _ in 0..8 {
            let aboard = raw_onboard(&g, 0).map(|r| r.0);
            let finder = Search {
                g: &g,
                id: 0,
                aboard,
                goal: ("Basin Steps", ferry::landing()),
            };
            let (_, steps) = NAV
                .with_borrow_mut(|nav| finder.plan(&mut nav[0].survey))
                .expect("onward journey");
            let trip = journey(&g, 0, 0, v, None, 80, 24).unwrap();
            if trip.hint == "At destination" {
                break;
            }
            if !trip.path.is_empty() {
                for q in trip.path {
                    let p = g.players[0].pos;
                    let feet = world::walk(p, q.x - p.x, q.z - p.z, g.tick);
                    assert!(feet.dist(q) < 0.002 && (feet.y - q.y).abs() < 0.002);
                    g.players[0].pos = feet;
                    g.tick += (p.dist(q) * 10.).ceil() as u64;
                }
                continue;
            }
            let r = steps.iter().find_map(|s| s.ride.as_ref()).unwrap();
            g.tick = if aboard.is_some() { r.arrive } else { r.board } - 1;
            if aboard.is_none() {
                let hint = street_hint(&g, 0, 0, v).unwrap();
                assert!(hint.contains("E board"), "{hint}");
                interact(&mut g);
                modes.push(raw_onboard(&g, 0).unwrap().0);
            } else {
                let hint = onboard(&g, 0).unwrap().1;
                assert!(hint.starts_with("E exit"), "{hint}");
                interact(&mut g);
                assert!(raw_onboard(&g, 0).is_none());
            }
        }
        assert_eq!(modes, [Guide::Bus, Guide::Rail, Guide::Ferry]);
        assert_eq!(g.players[0].pos, ferry::landing());
    }
}
