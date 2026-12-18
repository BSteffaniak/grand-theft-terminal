//! A trip is made of surveyed legs, never of lines between map labels.
use super::*;
use std::sync::LazyLock;

type Place = (&'static str, Pos);

// Order is independent of player position: walking past a nearer bay or
// crossing a district boundary must not change the selected destination.
static DOORS: LazyLock<Vec<Place>> = LazyLock::new(|| {
    let mut doors = Vec::new();
    world::buildings(-4800., 25., 4800., 30., |center, _, purpose| {
        if let Some(f) = super::super::Floor::at(center) {
            let door = f.entry();
            if door.z == 18. {
                let name = match door.x {
                    24. => "First Rise",
                    504. => "Market arcade",
                    584. => "School Row",
                    -2856. => "Boxcar Row",
                    _ => purpose,
                };
                doors.push((name, door));
            }
        }
    });
    doors.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    let start = doors.partition_point(|(_, p)| p.x < 24.);
    doors.rotate_left(start);
    // Preserve existing Ridge shortcuts, then expose every surveyed landing.
    let ridge = doors.len();
    for (_, p) in urban::door_inventory() {
        if !doors[..ridge].iter().any(|&(_, q)| p == q) {
            doors.push((
                world::purpose(p).unwrap_or_else(|| world::neighborhood(p)),
                p,
            ));
        }
    }
    doors
});

pub(super) fn activities() -> &'static [Place] {
    static PLACES: LazyLock<Vec<Place>> = LazyLock::new(world::atlas_activities);
    &PLACES
}

pub(super) fn door(n: usize) -> Option<Place> {
    DOORS.get(n.checked_sub(1)?).copied().or_else(|| {
        // Reverse the tail: left from zero goes straight to activities,
        // leaving every existing forward door and transit index intact.
        activities()
            .get(count(Guide::Walk).checked_sub(n)?)
            .copied()
    })
}

pub(super) fn walk_target(g: &Game, n: usize) -> Option<Place> {
    let (name, door) = door(n)?;
    if name == "Boxcar Row"
        && let Some(bay) = crate::people::receiving_bay(g)
    {
        return Some(("Boxcar Row · receiving bay", bay));
    }
    Some((name, door))
}

pub(super) fn count(mode: Guide) -> usize {
    match mode {
        Guide::Roads => world::ATLAS_CITIES.len(),
        Guide::Walk => DOORS.len() + activities().len(),
        Guide::Plan => planner::count(),
        Guide::Bus => buses::atlas::stops(0).count(),
        Guide::Rail => transit::stations().count() * 2,
        Guide::Ferry => piers(0).len(),
        _ => 0,
    }
}

pub(super) fn changes(g: &Game) -> Vec<(Pos, char, &'static str)> {
    // The district receipt encodes day and phase, not elapsed building time.
    let mut marks = Vec::new();
    let phase = g
        .changes
        .get("service/district/workshop")
        .copied()
        .unwrap_or(0)
        .rem_euclid(4);
    if let Some(&(_, p)) = DOORS.iter().find(|(name, _)| *name == "Boxcar Row") {
        let text = [
            "Boxcar fenced",
            "Boxcar scaffold",
            "Boxcar fit-out",
            "Boxcar open",
        ][phase as usize];
        marks.push((p, if phase == 3 { '+' } else { 'C' }, text));
    }
    // Same permit window as districts::life::Calendar; include setup and
    // teardown, not just the performance. Only the service lane is closed.
    if crate::places::day(g.tick) % 7 >= 5 {
        let text = match crate::env::minutes(g.tick) {
            570..600 => "Guild fair setup",
            600..960 => "Guild busker fair",
            960..990 => "Guild fair cleanup",
            _ => return marks,
        };
        if let Some((_, center, ..)) = world::landmarks().iter().find(|s| s.0 == "Tide Guildhall")
            && let Some(f) = super::super::Floor::at(*center)
        {
            marks.push((f.entry(), '♪', text));
        }
    }
    marks
}

// Test whole segments: a closure can graze the path between samples.
pub(super) fn blocked(path: &[Pos], c: Pos) -> bool {
    path.first()
        .is_some_and(|p| p.dist(c) < 4. && (p.y - c.y).abs() < 1.8)
        || path.windows(2).any(|w| {
            let (a, b) = (w[0], w[1]);
            let (x, z) = (b.x - a.x, b.z - a.z);
            let t = (((c.x - a.x) * x + (c.z - a.z) * z) / (x * x + z * z).max(1e-9)).clamp(0., 1.);
            (a.y + t * (b.y - a.y) - c.y).abs() < 1.8
                && (a.x + t * x - c.x).hypot(a.z + t * z - c.z) < 4.
        })
}

// Switchback's Ridge platforms overlap the road survey. Walk the platform
// to its west crossing before asking the public footway router for a path.
fn switchback_exit(p: Pos) -> Option<Vec<Pos>> {
    if !(-487.6..=-477.5).contains(&p.x) || !(6.0..=8.0).contains(&p.z.abs()) || p.y.abs() > 0.002 {
        return None;
    }
    // The marked crossing meets the two sides at different offsets.
    let z = if p.z < 0. { -8. } else { 6. };
    let mut path = vec![p];
    for end in [Pos::new(p.x, 0., z), Pos::new(-487.6, 0., z)] {
        append_level(&mut path, end)?;
    }
    Some(path)
}

// Re-use the audited door leads in both directions. The collector at the
// far end of a cut may not be reachable on the origin's search lattice.
fn onward(a: Pos, b: Pos) -> Option<Vec<Pos>> {
    let lead = |p| {
        urban::street_exit(p)
            .or_else(|| world::platform_walk::street_exit(p))
            .or_else(|| switchback_exit(p))
            .unwrap_or_else(|| vec![p])
    };
    let mut start = lead(a);
    let end = lead(b);
    // Include the lower service road: it isn't an urban parcel and cannot
    // be connected by a straight projected line across the freight deck.
    for (from, to, reverse) in [(a, b, false), (b, a, true)] {
        if let Some(mut path) = buses::atlas::street(from) {
            if path.last() == Some(&to) {
                if reverse {
                    path.reverse();
                }
                return Some(path);
            }
            if let Some(tail) = urban::accessible_walk(*path.last()?, to) {
                path.extend(tail.into_iter().skip(1));
                if reverse {
                    path.reverse();
                }
                return Some(path);
            }
        }
    }
    if start.len() == 1 && end.len() == 1 {
        return None;
    }
    let middle = urban::accessible_walk(*start.last()?, *end.last()?)?;
    start.extend(middle.into_iter().skip(1));
    start.extend(end.into_iter().rev().skip(1));
    Some(start)
}

// Merge overlapping approaches along the route, not by snapshot key. A
// splice between adjacent cordons could otherwise start inside the next
// one. Only the parts between the surveyed anchors may change.
pub(super) fn detour(path: Vec<Pos>, closed: &[Pos]) -> Option<Vec<Pos>> {
    let clear = |leg: &[Pos]| !closed.iter().any(|&c| blocked(leg, c));
    if clear(&path) {
        return Some(path);
    }
    if !clear(&path[..1]) || !clear(&path[path.len() - 1..]) {
        return None;
    }
    let mut spans = Vec::new();
    for &c in closed {
        if !blocked(&path, c) {
            continue;
        }
        let near = |p: &Pos| p.dist(c) < 8. && (p.y - c.y).abs() < 1.8;
        let first = path.iter().position(near)?;
        let last = path.iter().rposition(near)?;
        spans.push((first, last, c));
    }
    spans.sort_by(|a, b| {
        (a.0, a.1)
            .cmp(&(b.0, b.1))
            .then_with(|| a.2.x.total_cmp(&b.2.x))
            .then_with(|| a.2.z.total_cmp(&b.2.z))
            .then_with(|| a.2.y.total_cmp(&b.2.y))
    });
    let mut spans = spans.into_iter().peekable();
    let mut out = Vec::new();
    let mut cursor = 0;
    while let Some((first, mut last, enter)) = spans.next() {
        let mut leave = enter;
        while let Some(&(_, end, c)) = spans.peek().filter(|s| s.0 <= last) {
            if end > last {
                last = end;
                leave = c;
            }
            spans.next();
        }
        let (a, b) = (path[first], path[last]);
        let (s, k) = (b.x - a.x).atan2(b.z - a.z).sin_cos();
        out.extend_from_slice(&path[cursor..=first]);
        let anchor = out.len();
        let mut joined = false;
        for d in [-5., 5., -11., 11.] {
            out.truncate(anchor);
            for (c, along) in [(enter, -4.), (leave, 4.)] {
                let x = c.x + d * k + along * s;
                let z = c.z - d * s + along * k;
                let q = Pos::new(x, world::height(x, z), z);
                if !clear(&[q]) {
                    break;
                }
                let Some(leg) = urban::accessible_walk(*out.last()?, q).filter(|leg| clear(leg))
                else {
                    break;
                };
                out.extend(leg.into_iter().skip(1));
                if let Some(tail) = urban::accessible_walk(q, b).filter(|leg| clear(leg)) {
                    out.extend(tail.into_iter().skip(1));
                    joined = true;
                    break;
                }
            }
            if joined {
                break;
            }
        }
        if !joined {
            return None;
        }
        cursor = last + 1;
    }
    out.extend_from_slice(&path[cursor..]);
    clear(&out).then_some(out)
}

// Service aprons aren't sidewalk parcels. Keep the special links narrow:
// Jade's south curb, the garage through aisle and Mill's dry south bank.
// The towpath passes UNDER the mill arch, not through the approach fill.
fn activity_lead(p: Pos) -> Option<&'static [Pos]> {
    static LEADS: [std::sync::OnceLock<Option<Vec<Pos>>>; world::ATLAS_STARTS.len()] =
        [const { std::sync::OnceLock::new() }; world::ATLAS_STARTS.len()];
    let index = world::ATLAS_STARTS
        .iter()
        .position(|&(_, x, z)| p.x == x && p.z == z && p.y == world::height(x, z))?;
    LEADS[index]
        .get_or_init(|| survey_start(world::ATLAS_STARTS[index], p))
        .as_deref()
}

fn survey_start(start: (&str, f32, f32), p: Pos) -> Option<Vec<Pos>> {
    let mut path = vec![p];
    if start == world::JADE_START {
        append_level(&mut path, Pos::new(p.x, 0., 72.3))?;
    } else if start == world::GARAGE_START {
        // Street furniture can pinch one wheel track just outside the
        // north opening. Shift within the through aisle, then rejoin the
        // Station Row pavement. Sweep every turn before accepting a flank.
        return [0., 1.5, -1.5, 2.5, -2.5].into_iter().find_map(|dx| {
            let mut trial = vec![p];
            for (x, z) in [(p.x, -27.), (p.x + dx, -27.), (p.x + dx, -20.), (p.x, -20.)] {
                append_level(&mut trial, Pos::new(x, 0., z))?;
            }
            Some(trial)
        });
    } else if start == world::MILL_START {
        for q in [
            Pos::new(p.x, 0., 225.),
            Pos::new(4600., 0., 225.),
            Pos::new(4600., 0., 199.),
            ferry::crane_quay(),
        ] {
            append_level(&mut path, q)?;
        }
    } else {
        return None;
    }
    Some(path)
}

// Sweep both wheel tracks and the actual feet in both directions. No
// recovery teleport, wading or attachment to another slab at equal X/Z.
fn append_level(path: &mut Vec<Pos>, end: Pos) -> Option<()> {
    let start = *path.last()?;
    if start.y.abs() > 0.002 || end.y.abs() > 0.002 || (start.x != end.x && start.z != end.z) {
        return None;
    }
    let n = (start.dist(end) / 0.45).ceil() as usize;
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let q = if i == n {
            end
        } else {
            Pos::new(
                start.x + (end.x - start.x) * t,
                0.,
                start.z + (end.z - start.z) * t,
            )
        };
        let prev = *path.last()?;
        for side in [0., -0.6, 0.6] {
            let shift = |p: Pos| {
                if start.x == end.x {
                    Pos { x: p.x + side, ..p }
                } else {
                    Pos { z: p.z + side, ..p }
                }
            };
            let (a, b) = (shift(prev), shift(q));
            for (from, to) in [(a, b), (b, a)] {
                let feet = world::walk(from, to.x - from.x, to.z - from.z, 0);
                if feet.dist(to) > 0.002 || feet.y.abs() > 0.002 {
                    return None;
                }
            }
        }
        path.push(q);
    }
    Some(())
}

// Join at the actual pavement, or resume part-way down a surveyed aisle.
fn activity_walk(a: Pos, b: Pos) -> Option<Vec<Pos>> {
    for (gate, from, reverse) in [(b, a, true), (a, b, false)] {
        // The south entrance reaches the booth without using the north
        // exit. Do not condition this trip on the Station Row survey.
        if gate.x == world::GARAGE_START.1
            && gate.z == world::GARAGE_START.2
            && gate.y == 0.
            && (from.x - gate.x).abs() <= 2.
            && (-68. ..=gate.z).contains(&from.z)
        {
            let mut aisle = vec![gate];
            append_level(&mut aisle, Pos { z: from.z, ..gate })?;
            append_level(&mut aisle, from)?;
            if reverse {
                aisle.reverse();
            }
            return Some(aisle);
        }
        let Some(lead) = activity_lead(gate) else {
            continue;
        };
        // Real player strides almost never land exactly on a survey sample.
        let nearest = lead
            .iter()
            .enumerate()
            .min_by(|(_, u), (_, v)| u.dist(from).total_cmp(&v.dist(from)))?;
        let mut path = if nearest.1.dist(from) <= 0.5 && from.y == 0. {
            let mut partial = lead[..=nearest.0].to_vec();
            let last = *partial.last()?;
            if last != from {
                append_level(&mut partial, Pos { x: from.x, ..last })?;
                append_level(&mut partial, from)?;
            }
            partial
        } else {
            let join = *lead.last()?;
            let tail = if join == ferry::crane_quay() {
                ferry::planner::walk(join, from)
            } else if let Some(other) = activity_lead(from) {
                let mut link = urban::accessible_walk(join, *other.last()?)?;
                link.extend(other.iter().rev().copied().skip(1));
                Some(link)
            } else {
                urban::accessible_walk(join, from).or_else(|| onward(join, from))
            }?;
            let mut full = lead.to_vec();
            full.extend(tail.into_iter().skip(1));
            full
        };
        if reverse {
            path.reverse();
        }
        return Some(path);
    }
    None
}

pub(super) fn regional(a: Pos, b: Pos, closed: &[Pos]) -> Vec<Pos> {
    // Bound split-seat memory. Both a closure and its removal change the
    // key; no timetable, bell or permission to cross is cached here.
    struct Trip {
        key: (Pos, Pos, Vec<Pos>),
        points: Vec<Pos>,
    }
    thread_local! {
        static TRIPS: RefCell<Vec<Trip>> = const { RefCell::new(Vec::new()) };
    }
    TRIPS.with_borrow_mut(|trips| {
        let key = (a, b, closed.to_vec());
        if let Some(trip) = trips.iter().find(|t| t.key == key) {
            return trip.points.clone();
        }
        let points = activity_walk(a, b)
            .or_else(|| {
                if a.dist(b) > 150. {
                    onward(a, b).or_else(|| urban::accessible_walk(a, b))
                } else {
                    urban::accessible_walk(a, b).or_else(|| onward(a, b))
                }
            })
            .or_else(|| {
                // The search budget is directional, but each accepted edge is
                // swept in both directions. Reuse the reverse survey first.
                if !buses::near_stop(a) || !buses::near_stop(b) {
                    return None;
                }
                let mut path = urban::accessible_walk(b, a)?;
                path.reverse();
                Some(path)
            })
            .or_else(|| buses::access::between(a, b))
            .or_else(|| {
                buses::access::between(b, a).map(|mut path| {
                    path.reverse();
                    path
                })
            })
            .and_then(|points| detour(points, closed))
            .unwrap_or_default();
        if trips.len() >= 6 {
            trips.remove(0);
        }
        trips.push(Trip {
            key,
            points: points.clone(),
        });
        points
    })
}

// Follow a confirmed map plan on foot without starting a regional search
// from every moving camera position. Never snap across a wall or a floor.
struct Follow {
    seat: usize,
    choice: (Guide, usize, usize, bool),
    points: Vec<Pos>,
    closed: Vec<Pos>,
    goal: Pos,
}
thread_local! {
    static FOLLOW: RefCell<[Option<Follow>;2]> = const {RefCell::new([None,None])};
}
fn choice(v: super::super::View) -> (Guide, usize, usize, bool) {
    (v.guide, v.stop, v.site, v.stairs)
}
pub(super) fn remember(
    local: usize,
    seat: usize,
    v: super::super::View,
    path: &[Pos],
    target: Option<Pos>,
    closed: &[Pos],
) {
    FOLLOW.with_borrow_mut(|plans| {
        plans[local] = target
            .filter(|q| {
                path.last()
                    .is_some_and(|p| p.dist(*q) < 0.05 && (p.y - q.y).abs() < 0.15)
            })
            .map(|goal| Follow {
                seat,
                choice: choice(v),
                points: path.to_vec(),
                closed: closed.to_vec(),
                goal,
            });
    });
}
pub(in crate::client) fn street_hint(
    g: &Game,
    seat: usize,
    local: usize,
    v: super::super::View,
) -> Option<String> {
    let player = &g.players[seat];
    let p = player.pos;
    if player.car.is_some()
        || player.train.is_some()
        || v.guide == Guide::Off
        || g.changes.contains_key(&format!("places:{seat}:jade"))
        || g.changes.contains_key(&format!("service/ferry/{seat}"))
    {
        return None;
    }
    FOLLOW
        .with_borrow(|plans| {
            let plan = plans[local]
                .as_ref()
                .filter(|t| t.seat == seat && t.choice == choice(v))?;
            let current = closures(g);
            // An unrelated overpass closure must not erase street guidance.
            // Transit also depends on conditions beyond the walking leg.
            if (plan.closed != current
                && (v.guide != Guide::Walk || current.iter().any(|&c| blocked(&plan.points, c))))
                || plan
                    .points
                    .windows(2)
                    .any(|w| crate::people::blocked(g, w[0], w[1]))
                || (v.guide == Guide::Walk
                    && v.stop != 0
                    && walk_target(g, v.stop).is_some_and(|(_, q)| q != plan.goal))
                || (v.guide == Guide::Ferry && !piers(g.tick).iter().any(|s| s.1 == plan.goal))
                || (v.guide == Guide::Walk
                    && v.stop == 0
                    && v.site == 0
                    && player.goal != Some(plan.goal))
            {
                return Some("Trip changed · M replan".into());
            }
            let Some((i, foot)) = plan
                .points
                .iter()
                .enumerate()
                .filter(|(_, q)| (q.y - p.y).abs() < 0.15)
                .min_by(|(_, a), (_, b)| a.dist(p).total_cmp(&b.dist(p)))
            else {
                return Some(format!("{} · M replan", level_name(p)));
            };
            if foot.dist(p) > 0.45 {
                return Some("Off route · M replan".into());
            }
            let path = &plan.points[i + 1..];
            if path.is_empty() {
                return Some("At destination".into());
            }
            if path
                .iter()
                .take(30)
                .any(|q| q.x.abs() < 6. && (q.z - 71.).abs() < 2.)
                && !crossing_open(g)
            {
                return Some("Jade WAIT · check crossing".into());
            }
            let (next, metres) = directions(*foot, path);
            Some(format!("{} · {metres:.0}m left", bearing(p, next)))
        })
        .map(|text| super::super::seat_text(&text, v.legend(local)))
}

#[cfg(test)]
mod tests {
    use super::super::super::View;
    use super::*;

    // The outside map has one more overview step than the indoor selector.
    fn zooms() -> impl Iterator<Item = u16> {
        SCALES.into_iter().chain([240])
    }

    // Render through the same first-person path as the client. Keep the
    // camera fixed while the atlas changes scale; never use a map glyph as
    // evidence that an underpass and its upper deck have different views.
    fn camera(p: Pos) -> Vec<String> {
        use bmux_tui::{buffer::Buffer, frame::Frame, geometry::Point};
        let mut game = crate::fresh(1);
        game.tick = 170_100;
        game.players[0].pos = p;
        let rect = Rect::new(0, 0, 64, 24);
        let mut buffer = Buffer::empty(rect);
        let mut frame = Frame::new(&mut buffer);
        crate::render::draw(&mut PaintCx::new(&mut frame), rect, &game, 0, true, true);
        let mut rows = Vec::new();
        for y in 0..rect.height {
            let mut row = String::new();
            for x in 0..rect.width {
                row.push_str(buffer.get(Point::new(x, y)).unwrap().symbol.as_str());
            }
            rows.push(row);
        }
        assert!(rows.iter().any(|row| !row.trim().is_empty()), "{p:?}");
        rows
    }

    #[test]
    fn parcel_and_water_classes_at_every_zoom() {
        use Use::*;
        // Independent street legend. No survey fallback on any level.
        let legend = [
            (RailCut, "rail cut", Some('═')),
            (ChannelBed, "≈ canal", Some('≈')),
            (Quay, "# quay", Some('#')),
            (Road, "road", Some('▪')),
            (Crossing, "░ crossing", Some('░')),
            (Gutter, "g gutter", Some('g')),
            (Curb, "▴ curb", Some('▴')),
            (Drop, "▽ curb cut", Some('▽')),
            (Sidewalk, "· paving", Some('·')),
            (Cycle, "= cycle lane", Some('=')),
            (Shoulder, "shoulder", Some('·')),
            (Ditch, "~ ditch", Some('~')),
            (TreePit, "♠ tree pit", Some('♠')),
            (Building, "building", Some('■')),
            (Threshold, "· paving", Some('·')),
            (Approach, "· paving", Some('·')),
            (Forecourt, "· paving", Some('·')),
            (Passage, "· paving", Some('·')),
            (Service, "s service lane", Some('s')),
            (BackCourt, "× private yard", Some('×')),
            (Parking, "p parking", Some('p')),
            (Works, "! works", Some('!')),
            (Garden, "× private yard", Some('×')),
            (Park, "♣ park", Some('♣')),
            (Campus, "· paving", Some('·')),
            (Field, "field", Some(' ')),
            (Vacant, "vacant lot", Some('▫')),
        ];
        let mut sites = std::collections::BTreeMap::new();
        // Start with narrow strips and the two known voids. Fill the rest
        // from the actual street and parcel surveys, never synthetic tiles.
        let fixed = [
            (0., 71.),
            (5.8, 40.),
            (6.2, 40.),
            (6.8, 71.),
            (7.7, 40.),
            (11., 40.),
            (24., 17.),
            (24., 27.),
            (-80., 400.),
            (4750., 196.),
            (4750., 240.),
            (-360., 0.),
            (3000., 1200.),
        ];
        let streets = world::road_routes().flat_map(|(_, road)| {
            road.windows(2).step_by(11).flat_map(|w| {
                let (a, b) = (w[0], w[1]);
                let len = a.dist(b).max(0.001);
                [7.5, 9., 9.5, 11., 15., 22., 32.]
                    .map(|d| (a.x + (b.z - a.z) * d / len, a.z - (b.x - a.x) * d / len))
            })
        });
        let blocks = (-850..850)
            .step_by(4)
            .flat_map(|x| (-350..450).step_by(4).map(move |z| (x as f32, z as f32)));
        for (x, z) in fixed.into_iter().chain(blocks).chain(streets) {
            let usage = urban::ground(x, z).usage;
            if sites.contains_key(&usage)
                || Column::at(x, z).garage
                || Column::at(x, z).upper.is_some()
            {
                continue;
            }
            sites.insert(usage, Pos::new(x, world::height(x, z), z));
            if sites.len() == legend.len() {
                break;
            }
        }
        for (usage, label, glyph) in legend {
            let p = *sites
                .get(&usage)
                .unwrap_or_else(|| panic!("missing {usage:?}"));
            let view = camera(p);
            eprintln!("I01 {usage:?} {p:?} camera rows={}", view.len());
            for scale in zooms() {
                let text = layer_readout(p, scale);
                assert!(text.starts_with(label), "{usage:?} {p:?} {text}");
                for layer in [Layer::Ground, Layer::Deck, Layer::Below] {
                    let expected = match layer {
                        Layer::Ground => glyph,
                        Layer::Below if usage == RailCut => Some('░'),
                        _ => None,
                    };
                    assert_eq!(surface(p.x, p.z, layer).map(|i| i.ch), expected, "{p:?}");
                    check_tile(p, scale, layer);
                }
            }
        }
        eprintln!(
            "I01 {} ground classes × {} zooms × three layers",
            sites.len(),
            zooms().count()
        );
    }

    fn check_tile(p: Pos, scale: u16, layer: Layer) {
        // The cell samples its centre, not necessarily the player's feet.
        // In particular a 40 m overview must not inherit a 2 m curb glyph.
        let s = i32::from(scale);
        let (x, y) = project(p, s);
        let mut plate = Plate::for_layer(x, y, 1, 1, s, layer);
        let at = plate.xy(p);
        assert!(plate.labels.is_empty());
        let tile = *plate.at(at).unwrap();
        if tile.fixed && layer == Layer::Below {
            assert_eq!(tile.ink.ch, '◇');
        } else if tile.fixed {
            assert!(world::port_routes().any(|(_, points)| {
                points
                    .iter()
                    .any(|&q| project(q, s) == (x, y) && layer.shows(q))
            }));
            assert_eq!(tile.ink.ch == '╬', layer == Layer::Deck);
        } else {
            let expected = surface((x * s) as f32, (-y * 2 * s) as f32, layer);
            assert_eq!(
                tile.ink.ch,
                expected.map_or(' ', |i| i.ch),
                "{layer:?} {scale}m {p:?}"
            );
            assert_eq!(tile.ink.bg, expected.map_or(INK, |i| i.bg));
            assert_eq!(tile.ink.fg, expected.map_or(INK, |i| i.fg));
        }
    }

    #[test]
    fn street_and_deck_feet_distinguish_piers_water_and_underpasses() {
        for (x, z, glyph) in [
            (4736., 263., '#'),
            (4780., 263., '#'),
            (4940., 265., '#'),
            (4500., 240., '≈'),
            (4660., 240., '≈'),
            (4750., 240., '≈'),
            (4910., 240., '≈'),
        ] {
            let p = Pos::new(x, 0., z);
            let _view = camera(p);
            let feet = world::walk(p, 0., 0., 0);
            assert_eq!(feet.dist(p) < 0.01 && feet.y.abs() < 0.01, glyph == '#');
            assert_eq!(surface(x, z, Layer::Ground).unwrap().ch, glyph);
            for scale in zooms() {
                check_tile(p, scale, Layer::Ground);
                check_tile(p, scale, Layer::Deck);
            }
        }
        for (x, glyph) in [(-306., '∩'), (-360., '═')] {
            let p = Pos::new(x, world::height(x, 0.), 0.);
            assert_eq!(urban::ground(x, 0.).usage, Use::RailCut);
            assert_eq!(surface(x, 0., Layer::Ground).unwrap().ch, glyph);
            for scale in zooms() {
                check_tile(p, scale, Layer::Ground);
                check_tile(p, scale, Layer::Deck);
            }
        }
        for (x, z) in [
            (0., 120.),
            (4544., 240.),
            (4680., 100.),
            (4880., 240.),
            (4708., 390.),
        ] {
            let low = Pos::new(x, world::height(x, z), z);
            let high = Pos::new(x, world::drive_height(x, z, f32::MAX), z);
            assert!(high.y - low.y > 1.8);
            assert_ne!(
                camera(low),
                camera(high),
                "same view at {low:?} and {high:?}"
            );
            assert_eq!(surface(x, z, Layer::Deck).unwrap().ch, '╬');
            assert_ne!(surface(x, z, Layer::Ground).map(|i| i.ch), Some('╬'));
            for scale in zooms() {
                for (p, layer, label) in [
                    (low, Layer::Ground, "Below deck"),
                    (high, Layer::Deck, "On deck"),
                ] {
                    assert!(layer_readout(p, scale).starts_with(label));
                    check_tile(p, scale, layer);
                }
            }
        }
    }

    #[test]
    fn wrong_level_marks_disappear_when_switching_cached_layers() {
        use bmux_tui::{buffer::Buffer, frame::Frame, geometry::Point};

        let low = Pos::new(0., world::height(0., 120.), 120.);
        let high = Pos {
            y: world::drive_height(low.x, low.z, f32::MAX),
            ..low
        };
        assert!(high.y - low.y > 1.8);
        let mut g = crate::fresh(1);
        let rect = Rect::new(0, 0, 32, 12);
        let mut leaks = Vec::new();
        for scale in zooms() {
            // Keep the camera arrow off the measured cell at every zoom.
            let x = -2. * f32::from(scale);
            g.players[0].pos = Pos::new(x, world::height(x, low.z), low.z);
            let render = |g: &Game, layer| {
                let mut buffer = Buffer::empty(rect);
                let mut frame = Frame::new(&mut buffer);
                map(
                    &mut PaintCx::new(&mut frame),
                    rect,
                    g,
                    0,
                    0,
                    scale,
                    None,
                    layer,
                    None,
                );
                buffer
                    .get(Point::new(18, 6))
                    .unwrap()
                    .symbol
                    .as_str()
                    .to_owned()
            };
            for (layer, same, other) in [
                (Layer::Ground, low, high),
                (Layer::Deck, high, low),
                (Layer::Ground, low, high),
            ] {
                let base = render(&g, layer);
                assert_ne!(base, "H");
                g.players[0].home = Some(same);
                assert_eq!(render(&g, layer), "H");
                g.players[0].home = Some(other);
                if render(&g, layer) != base {
                    leaks.push((scale, layer, "home"));
                }
                g.players[0].home = None;
                assert_eq!(render(&g, layer), base);
                if scale > 10 {
                    continue; // closures are only painted on detailed maps
                }
                let key = |p: Pos| format!("service/street/closure/0/{:.0}/1200", p.y * 10.);
                g.changes.insert(key(same), 90);
                assert!(blocked(&[same], closures(&g)[0]));
                assert_eq!(render(&g, layer), "!");
                g.changes.remove(&key(same));
                g.changes.insert(key(other), 90);
                assert!(!blocked(&[same], closures(&g)[0]));
                if render(&g, layer) != base {
                    leaks.push((scale, layer, "closure"));
                }
                g.changes.remove(&key(other));
                assert_eq!(render(&g, layer), base);
            }
        }
        assert!(leaks.is_empty(), "wrong-level marks: {leaks:?}");
    }

    #[test]
    fn clipped_goals_use_destination_level_not_edge_height() {
        use bmux_tui::{buffer::Buffer, frame::Frame, geometry::Point};
        let mut g = crate::fresh(1);
        let rect = Rect::new(0, 0, 24, 10);
        let low = Pos::new(4680., 0., 100.);
        let high = Pos {
            y: world::drive_height(low.x, low.z, f32::MAX),
            ..low
        };
        assert!(high.y > 5.);
        for scale in zooms() {
            g.players[0].pos = Pos::new(0., 0., low.z);
            for (layer, same, wrong) in [(Layer::Deck, high, low), (Layer::Ground, low, high)] {
                for (goal, visible) in [(same, true), (wrong, false), (same, true)] {
                    let mut buffer = Buffer::empty(rect);
                    let mut frame = Frame::new(&mut buffer);
                    map(
                        &mut PaintCx::new(&mut frame),
                        rect,
                        &g,
                        0,
                        0,
                        scale,
                        Some(("Quay", goal)),
                        layer,
                        None,
                    );
                    let edge = buffer.get(Point::new(23, 5)).unwrap().symbol.as_str();
                    assert_eq!(edge == "*", visible, "{layer:?} {goal:?} {scale}m");
                }
            }
        }
    }

    #[test]
    fn split_guides_keep_three_garage_slabs_and_live_overlays_separate() {
        use bmux_tui::{buffer::Buffer, frame::Frame, geometry::Point};
        let levels = [(Layer::Below, -4.), (Layer::Ground, 0.), (Layer::Deck, 4.)];
        let rect = Rect::new(0, 0, 20, 8);
        let mut g = crate::fresh(2);
        for (layer, y) in levels {
            let p = Pos::new(-84., y, -36.);
            assert_eq!(world::walk(p, 0., 0., 0), p);
            assert_eq!(world::drive_height(p.x, p.z, y), y);
            assert!(layer_readout(p, 2).starts_with("Garage"));
            for scale in zooms() {
                for (other, mark_y) in levels {
                    let marker = Pos { y: mark_y, ..p };
                    assert_eq!(layer.shows(marker), layer == other);
                    let guide = Journey {
                        lines: vec![],
                        hint: String::new(),
                        marks: vec![(marker, '?')],
                        target: None,
                        path: vec![marker],
                    };
                    for seat in 0..2 {
                        g.players[seat].pos = Pos {
                            x: p.x - 2. * f32::from(scale),
                            ..p
                        };
                        g.players[seat].home = None;
                        g.players[seat].goal = None;
                        let render = |g: &Game, guide: Option<&Journey>| {
                            let mut buffer = Buffer::empty(rect);
                            let mut frame = Frame::new(&mut buffer);
                            map(
                                &mut PaintCx::new(&mut frame),
                                rect,
                                g,
                                seat,
                                seat,
                                scale,
                                None,
                                layer,
                                guide,
                            );
                            buffer
                                .get(Point::new(12, 4))
                                .unwrap()
                                .symbol
                                .as_str()
                                .to_owned()
                        };
                        g.players[1 - seat].pos = g.players[seat].pos;
                        let empty = Journey {
                            lines: vec![],
                            hint: String::new(),
                            marks: vec![],
                            target: None,
                            path: vec![],
                        };
                        let base = render(&g, Some(&empty));
                        let expected = if layer == other { "?" } else { base.as_str() };
                        assert_eq!(
                            render(&g, Some(&guide)),
                            expected,
                            "guide {seat} {scale}m {layer:?} {marker:?}"
                        );
                        g.players[1 - seat].pos = marker;
                        let expected = if layer == other { "+" } else { base.as_str() };
                        assert_eq!(
                            render(&g, Some(&guide)),
                            expected,
                            "player {seat} {scale}m {layer:?} {marker:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn underground_rail_uses_real_cabin_height_and_rejects_street_marks() {
        let q = (0..transit::TRAIN_COUNT)
            .map(|id| transit::train_pos(1020, id))
            .find(|p| p.z.abs() < 30. && p.y < -4. && !transit::trench(p.x, p.z))
            .expect("covered Ridge run");
        assert!(Layer::Below.shows(q));
        assert!(!Layer::Ground.shows(q));
        let street = Pos {
            y: world::height(q.x, q.z),
            ..q
        };
        assert!(Layer::Ground.shows(street));
        assert!(!Layer::Below.shows(street));
        for scale in zooms() {
            let s = i32::from(scale);
            let (x, y) = project(q, s);
            let mut plate = Plate::for_layer(x, y, 1, 1, s, Layer::Below);
            let at = plate.xy(q);
            assert_eq!(plate.at(at).unwrap().ink.ch, '◇');
        }
    }

    #[test]
    fn unsupported_and_water_marks_do_not_float_onto_decks() {
        for p in [
            ferry::landing(),
            Pos::new(4880., 0.12, 240.),
            Pos::new(0., 0., 72.),
        ] {
            assert!(Layer::Ground.shows(p));
            assert!(!Layer::Deck.shows(p));
            assert!(!Layer::Below.shows(p));
        }
        let crossing = Pos::new(2568., 0.8, 0.);
        assert_eq!(world::walk(crossing, 0., 0., 0), crossing);
        assert!(Layer::Deck.shows(crossing));
        assert!(!Layer::Ground.shows(crossing));
        assert_eq!(
            surface(crossing.x, crossing.z, Layer::Deck).unwrap().ch,
            '╬'
        );
        for p in [
            Pos::new(0., 2., 120.),
            Pos::new(0., 4., 72.),
            Pos::new(0., -4., 72.),
            Pos::new(-84., -2., -36.),
        ] {
            assert!(Layer::Survey.shows(p));
            assert!(
                ![Layer::Ground, Layer::Deck, Layer::Below]
                    .into_iter()
                    .any(|layer| layer.shows(p))
            );
        }
    }

    fn replay(points: &[Pos]) {
        let mut feet = points[0];
        for &p in &points[1..] {
            assert!(p.dist(feet) <= 0.72 && (p.y - feet.y).abs() <= p.dist(feet) / 12. + 0.001);
            feet = world::walk(feet, p.x - feet.x, p.z - feet.z, 0);
            assert!(
                feet.dist(p) < 0.002 && (feet.y - p.y).abs() < 0.002,
                "{feet:?} != {p:?}"
            );
        }
    }

    #[test]
    fn selected_jade_trip_survives_reload_and_rejects_a_closed_bay() {
        let mut g = crate::fresh(1);
        g.tick = 0;
        let start = buses::atlas::stops(0).next().unwrap().0;
        let end = buses::lantern();
        g.players[0].pos = start;
        let v = View {
            panel: crate::client::Panel::Map,
            guide: Guide::Bus,
            stop: 2,
            stairs: false,
            ..Default::default()
        };
        let map = |g: &Game| journey(g, 0, 0, v, None, 40, 12).unwrap();
        let cordon = format!(
            "service/street/closure/{:.0}/{:.0}/{:.0}",
            end.x * 10.,
            end.y * 10.,
            end.z * 10.
        );
        g.changes.insert(cordon.clone(), 300);
        let j = map(&g);
        assert!(j.path.is_empty() && j.hint.contains("closed"));
        g.changes.remove(&cordon);
        assert_eq!(map(&g).target, Some(start));
        assert!(map(&g).lines.join(" ").contains("E board"));
        let e = crate::model::Input {
            action: 'e',
            ..Default::default()
        };
        assert!(buses::ride(&mut g, 0, e));
        g.tick = 410;
        assert!(buses::ride(&mut g, 0, e));
        g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        let j = map(&g);
        assert!(j.hint.contains("Requested") && j.hint.contains("Lantern Court"));
        assert!(street_hint(&g, 0, 0, v).is_none());
        g.tick = 930;
        assert!(map(&g).hint.contains("E leave now"));
        assert!(buses::ride(&mut g, 0, e));
        let j = map(&g);
        assert_eq!(j.path.first(), Some(&end));
        assert!(j.target.unwrap().dist(end) >= 6.);
        replay(&j.path);
        g.changes.insert(cordon, 300);
        assert!(street_hint(&g, 0, 0, v).unwrap().contains("replan"));
        assert!(map(&g).path.is_empty());
    }

    #[test]
    fn works_lock_approach_walk() {
        let mut g = crate::fresh(1);
        let bays: Vec<_> = buses::atlas::stops(0)
            .enumerate()
            .filter(|(_, (p, _))| {
                let board = buses::board(0, *p);
                board.starts_with("Lock Approach ") && board.contains("Works 5")
            })
            .collect();
        assert_eq!(bays.len(), 2);
        let mut trips = 0;
        for (index, (bay, _)) in bays {
            for stop in 1..=count(Guide::Rail) {
                let (name, gate, station) = platform(bay, stop);
                if name != "Switchback" {
                    continue;
                }
                let alight = Pos::new(station.x, 0., 6. * gate.z.signum());
                for (from, to, guide, selection) in [
                    (alight, bay, Guide::Bus, index + 1),
                    (bay, gate, Guide::Rail, stop),
                ] {
                    g.players[0].pos = from;
                    let v = View {
                        panel: crate::client::Panel::Map,
                        guide,
                        stop: selection,
                        stairs: false,
                        ..Default::default()
                    };
                    let trip = journey(&g, 0, 0, v, None, 40, 12).unwrap();
                    assert_eq!(trip.target, Some(to));
                    assert_eq!(
                        trip.path.first(),
                        Some(&from),
                        "{from:?} -> {to:?} {}",
                        trip.hint
                    );
                    assert_eq!(trip.path.last(), Some(&to));
                    replay(&trip.path);
                    trips += 1;
                    g.players[0].pos = to;
                    assert!(street_hint(&g, 0, 0, v).unwrap().contains("At destination"));
                }
            }
        }
        assert_eq!(trips, 8);
    }

    #[test]
    fn phone_shortcuts_replay_to_live_rides_and_collection() {
        use crate::client::{Legend, Panel, guide::Page};
        use crate::model::{Input, Player};
        for (name, start, page, row, action) in [
            (
                "Jade motorcycle",
                Pos::new(52., 0., 72.3),
                Page::Rides,
                1,
                'e',
            ),
            (
                "Mill Creek motorboat",
                ferry::crane_quay(),
                Page::Rides,
                3,
                'e',
            ),
            (
                "Copper Quay garage",
                Pos::new(-84., 0., -68.),
                Page::Garage,
                1,
                'k',
            ),
        ] {
            let mut g = Game {
                players: vec![Player {
                    pos: start,
                    hp: 100,
                    ..Default::default()
                }],
                ..Default::default()
            };
            let index = activities().iter().position(|s| s.0 == name).unwrap();
            let goal = activities()[index].1;
            for scale in [2, 5] {
                let (x, y) = project(goal, scale);
                let mut plate = Plate::new(x - 12, y - 4, 24, 8, scale);
                let at = plate.xy(goal);
                assert_eq!(plate.at(at).unwrap().ink.ch, 'X', "{name} {scale}m");
                assert!(plate.labels.iter().any(|l| l.text == name && l.at == at));
            }
            let card = |page: Page, g: &Game| page.rows(g, 0, Legend::Primary, View::default());
            let coords = format!("X{} Z{}", goal.x, goal.z);
            assert_eq!(
                card(page, &g)[row],
                format!("{} · {coords}", crate::client::bearing(start, goal))
            );
            let mut feet = start;
            for guide in [Guide::Walk, Guide::Plan] {
                let v = View {
                    panel: Panel::Map,
                    guide,
                    stop: guide.destinations() - index,
                    ..Default::default()
                };
                let j = journey(&g, 0, 0, v, None, 80, 24).unwrap();
                assert_eq!(j.target, Some(goal), "{name} {guide:?} {}", j.hint);
                assert_eq!(j.path.last(), Some(&goal), "{name} {guide:?} {}", j.hint);
                assert!(j.lines.join(" ").contains(name));
                if guide == Guide::Walk {
                    assert!(j.lines.join(" ").contains(&coordinates(goal)));
                    assert_eq!(j.path.first(), Some(&start));
                    replay(&j.path);
                    for &q in &j.path {
                        feet = world::walk(feet, q.x - feet.x, q.z - feet.z, 0);
                    }
                    let mut back = j.path.clone();
                    back.reverse();
                    replay(&back);
                }
            }
            g.players[0].pos = feet;
            assert_eq!(card(page, &g)[row], format!("Here · {coords}"));
            let nearby = card(Page::Nearby, &g);
            assert!(
                nearby[1].starts_with(name) && nearby[1].ends_with(&format!("A x{}", index + 1)),
                "{nearby:?}"
            );
            crate::advance(
                &mut g,
                &[Input {
                    action,
                    ..Default::default()
                }],
            );
            if action == 'e' {
                assert!(crate::city::motor_rider(&g, 0), "{name}");
                for guide in [Guide::Walk, Guide::Plan] {
                    let v = View {
                        guide,
                        stop: guide.destinations() - index,
                        ..Default::default()
                    };
                    assert!(super::super::street_hint(&g, 0, 0, v).is_none());
                    assert!(journey(&g, 0, 0, v, None, 40, 12).unwrap().path.is_empty());
                }
            } else {
                assert_eq!(g.changes.get("jobs:0:shop"), Some(&0));
            }
        }
    }

    #[test]
    fn activity_approaches_reject_wrong_decks_and_blocked_landings() {
        let [jade, mill, garage] = world::ATLAS_STARTS.map(|(_, x, z)| Pos::new(x, 0., z));
        for y in [-4., 4.] {
            assert!(regional(Pos { y, ..garage }, garage, &[]).is_empty());
        }
        let north = activity_lead(garage).expect("full-width Station Row exit");
        assert_eq!(north.last(), Some(&Pos::new(-84., 0., -20.)));
        replay(north);
        for (a, b) in [
            (Pos::new(-84., 0., -68.), garage),
            (Pos::new(52., 0., 72.3), jade),
            (ferry::crane_quay(), mill),
            (Pos::new(-84., 0., -20.), garage),
        ] {
            let path = regional(a, b, &[]);
            assert_eq!(path.last(), Some(&b));
            replay(&path);
            assert!(regional(a, b, &[b]).is_empty());
            assert_eq!(regional(a, b, &[Pos { y: 4., ..b }]), path);
        }
    }

    #[test]
    fn all_surveyed_doors_are_selectable() {
        // Infill changes the census. Keep the original coverage floor and
        // compare every selectable landing, including elevation, one for one.
        let key = |p: Pos| [p.x, p.y, p.z].map(f32::to_bits);
        let mut surveyed: Vec<_> = urban::door_inventory().map(|(_, p)| key(p)).collect();
        // Cross-check the parcel index against the whole settlement survey.
        // Comparing only Walk with LAND would miss a shared old-region cutoff.
        // The compact frontage survey retains the legacy and numbered
        // address floors. A city surplus must not hide a missing village.
        let mut villages = [0usize; world::ATLAS_SETTLEMENTS.len() - 2];
        let mut buildings = Vec::new();
        world::buildings(-10_000., -9000., 10_000., 9000., |center, _, _| {
            let floor = world::AtlasFloor::at(center).expect("surveyed building");
            buildings.push(key(floor.entry()));
            let district = world::district(center);
            if let Some(i) = world::ATLAS_SETTLEMENTS[2..]
                .iter()
                .position(|site| site.0 == district)
            {
                villages[i] += 1;
            }
        });
        assert!(
            buildings.len() >= 1601 + 12_000,
            "only {} doors",
            buildings.len()
        );
        for (&(name, ..), n) in world::ATLAS_SETTLEMENTS[2..].iter().zip(villages) {
            assert!(n >= 250, "{name}: only {n} doors");
        }
        buildings.sort_unstable();
        surveyed.sort_unstable();
        assert_eq!(buildings, surveyed);
        let n = count(Guide::Walk) - activities().len();
        assert_eq!(n, surveyed.len());
        let mut selected: Vec<_> = (1..=n).map(|i| key(door(i).unwrap().1)).collect();
        selected.sort_unstable();
        assert_eq!(selected, surveyed);
    }

    #[test]
    fn ridge_destination_includes_both_frontages_and_replays_in_reverse() {
        let mut g = crate::fresh(1);
        let a = door(1).unwrap().1;
        let b = Pos::new(184., 0., 18.);
        g.players[0].pos = a;
        let stop = (1..=count(Guide::Walk))
            .find(|&n| door(n).unwrap().1 == b)
            .unwrap();
        let v = View {
            guide: Guide::Walk,
            stop,
            ..Default::default()
        };
        let mut j = journey(&g, 0, 0, v, None, 40, 12).unwrap();
        assert_eq!(j.target, Some(b));
        assert!(j.path.starts_with(&urban::street_exit(a).unwrap()));
        assert!(
            j.path
                .iter()
                .rev()
                .zip(urban::street_exit(b).unwrap())
                .all(|(p, q)| *p == q)
        );
        replay(&j.path);
        j.path.reverse();
        replay(&j.path);
    }

    #[test]
    fn workshop_and_permit_marks_follow_the_district_program_on_reload() {
        let mut g = crate::fresh(1);
        for (minute, event) in [
            (569, false),
            (570, true),
            (600, true),
            (960, true),
            (990, false),
        ] {
            g.tick = (5 * 1440 + minute - 350) * 450;
            let marks = changes(&g);
            assert_eq!(marks.iter().any(|m| m.1 == '♪'), event);
            if event {
                let p = marks.iter().find(|m| m.1 == '♪').unwrap().0;
                let (_, _, yaw, ..) = world::landmarks()
                    .into_iter()
                    .find(|m| m.0 == "Tide Guildhall")
                    .unwrap();
                g.players[0].pos = Pos::new(p.x - yaw.sin() * 2., p.y, p.z - yaw.cos() * 2.);
                let cue = crate::districts::prompt(&g, 0).unwrap();
                assert!(
                    cue.contains(if minute == 960 { "sweeper" } else { "fair" }),
                    "{cue}"
                );
            }
        }
        for (phase, desc) in ["fenced", "scaffold", "fit-out", "open"].iter().enumerate() {
            g.changes
                .insert("service/district/workshop".into(), 24 + phase as i32);
            let loaded: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
            let (p, ch, label) = changes(&loaded)[0];
            assert_eq!(p, Pos::new(-2856., 0., 18.));
            assert_eq!(ch == 'C', phase < 3);
            assert!(label.contains(desc));
            let v = View {
                guide: Guide::Changes,
                ..Default::default()
            };
            assert!(
                journey(&loaded, 0, 0, v, None, 60, 16)
                    .unwrap()
                    .lines
                    .join(" ")
                    .contains(label)
            );
        }
    }

    #[test]
    fn boxcar_walk_follows_receiving_then_entrance() {
        let mut g = crate::fresh(1);
        let stop = (1..=DOORS.len())
            .find(|&n| door(n).unwrap().0 == "Boxcar Row")
            .unwrap();
        let v = View {
            guide: Guide::Walk,
            stop,
            ..Default::default()
        };
        let mut last = None;
        for phase in 0..=3 {
            g.changes
                .insert("service/district/workshop".into(), 24 + phase);
            let (_, q) = walk_target(&g, stop).unwrap();
            assert_eq!(q == door(stop).unwrap().1, phase == 3);
            if let Some(prev) = last {
                assert_ne!(q, prev);
                assert!(street_hint(&g, 0, 0, v).unwrap().contains("replan"));
            }
            let start = Pos::new(-2856., 0., 12.);
            g.players[0].pos = start;
            let path = super::super::live_route(&g, start, q, true, &[]);
            assert_eq!(path.last(), Some(&q), "{phase}: {q:?}");
            assert!(
                path.windows(2)
                    .all(|w| !crate::people::blocked(&g, w[0], w[1]))
            );
            remember(0, 0, v, &path, Some(q), &[]);
            last = Some(q);
        }
    }

    #[test]
    fn regional_cordon_avoids_only_its_deck_then_restores_after_reload() {
        let mut g = crate::fresh(2);
        // The former eastbound fixture at Z=3 now climbs the Ridge rails.
        // Use the level street beside Jade for both the walk and its bypass.
        let p = Pos::new(2.9, 0., 32.);
        let q = Pos::new(2.9, 0., 48.);
        let cordon = Pos::new(2.9, 0., 40.);
        let plan = |g: &Game| route(p, q, g.tick, false, &closures(g));
        let normal = plan(&g);
        assert!(blocked(&normal, cordon));
        g.players[1].pos = p;
        g.players[1].goal = Some(q);
        let view = View {
            guide: Guide::Walk,
            ..Default::default()
        };
        let mut points = vec![p];
        points.extend_from_slice(&normal);
        replay(&points);
        remember(1, 1, view, &points, Some(q), &[]);
        let cue = |g: &Game| street_hint(g, 1, 1, view).unwrap();
        let north = cue(&g);
        assert!(north.starts_with("N "), "{north}");
        g.changes
            .insert("service/street/closure/29/70/400".into(), 70);
        assert_eq!(normal, plan(&g));
        assert_eq!(cue(&g), north);
        let k = "service/street/closure/29/0/400";
        g.changes.insert(k.into(), 90);
        let mut loaded: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        let alternate = plan(&loaded);
        assert_eq!(closures(&loaded).len(), 2);
        assert!(alternate.last().is_some_and(|end| end.dist(q) < 0.05));
        let mut bypass = vec![p];
        bypass.extend_from_slice(&alternate);
        assert!(!blocked(&bypass, cordon));
        replay(&bypass);
        assert_ne!(normal, alternate);
        assert!(cue(&loaded).contains("replan"));
        loaded.changes.remove(k);
        assert_eq!(normal, plan(&loaded));
        assert_eq!(cue(&loaded), north);
        loaded.players[1].pos.y = 7.;
        assert!(cue(&loaded).contains("replan"));
    }

    #[test]
    fn incomplete_exit_never_becomes_street_guidance() {
        let mut g = crate::fresh(1);
        let door = door(1).unwrap().1;
        g.players[0].pos = door;
        let upstairs = Pos {
            y: door.y + 4.,
            ..door
        };
        g.players[0].goal = Some(upstairs);
        let v = View {
            panel: crate::client::Panel::Map,
            guide: Guide::Walk,
            ..Default::default()
        };
        let j = journey(&g, 0, 0, v, Some(("Upstairs", upstairs)), 40, 12).unwrap();
        assert!(j.hint.starts_with("Exit only"));
        assert_ne!(j.path.last(), Some(&upstairs));
        assert!(street_hint(&g, 0, 0, v).is_none());
        g.players[0].pos = Pos::new(7.7, 0., 40.);
        let j = journey(&g, 0, 0, v, Some(("Upstairs", upstairs)), 40, 12).unwrap();
        assert!(j.path.is_empty() && j.hint.contains("bearing only"));
    }

    #[test]
    fn crossing_signal_is_live_on_map_and_street_without_replanning() {
        let mut g = crate::fresh(2);
        g.players[0].pos = Pos::new(7.7, 0., 71.);
        g.players[0].goal = Some(Pos::new(-7.7, 0., 71.));
        let v = View {
            panel: crate::client::Panel::Map,
            guide: Guide::Walk,
            ..Default::default()
        };
        let site = Some(("West", g.players[0].goal.unwrap()));
        let trip = journey(&g, 0, 0, v, site, 40, 12).unwrap();
        assert!(trip.hint.starts_with("Jade WAIT"), "{}", trip.hint);
        assert!(street_hint(&g, 0, 0, v).unwrap().contains("WAIT"));
        assert!(street_hint(&g, 1, 0, v).is_none());
        g.changes.insert("service/street/walk".into(), 100);
        assert!(street_hint(&g, 0, 0, v).unwrap().contains("left"));
        assert!(
            journey(&g, 0, 0, v, site, 40, 12)
                .unwrap()
                .hint
                .starts_with("Jade WALK")
        );
        g.changes
            .insert("service/street/closure/0/0/710".into(), 100);
        assert!(street_hint(&g, 0, 0, v).unwrap().contains("replan"));
    }

    #[test]
    fn overlapping_warnings_bypass_together_and_restore() {
        let a = Pos::new(7.7, 0., 32.);
        let b = Pos::new(7.7, 0., 48.);
        let normal = regional(a, b, &[]);
        let west = Pos::new(4., 0., 39.);
        let east = Pos::new(4., 0., 41.);
        let overpass = Pos { y: 7., ..a };
        assert!(blocked(&normal, west) && blocked(&normal, east));
        let path = regional(a, b, &[east, west, overpass]);
        assert_eq!(path.first(), Some(&a));
        assert_eq!(path.last(), Some(&b));
        assert!(!blocked(&path, west) && !blocked(&path, east));
        replay(&path);
        assert_eq!(path, regional(a, b, &[west, east]));
        assert!(regional(a, b, &[a, west, east]).is_empty());
        assert_eq!(normal, regional(a, b, &[overpass]));
    }

    #[test]
    fn step_free_detour_replays_and_restores_after_reload() {
        let mut g = crate::fresh(1);
        let a = Pos::new(7.7, 0., 32.);
        let b = Pos::new(7.7, 0., 48.);
        let normal = regional(a, b, &[]);
        let c = Pos::new(4., 0., 40.);
        assert!(blocked(&normal, c));
        let key = "service/street/closure/40/0/400";
        g.changes.insert(key.into(), 80);
        let mut loaded: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        let detour = regional(a, b, &closures(&loaded));
        assert_eq!(detour.last(), Some(&b));
        assert!(!blocked(&detour, c));
        replay(&detour);
        loaded.changes.remove(key);
        assert_eq!(normal, regional(a, b, &closures(&loaded)));
    }

    #[test]
    fn first_rise_to_real_boarding_window_and_back() {
        let mut g = crate::fresh(1);
        g.tick = 0;
        let p = Pos::new(24., 0., 18.);
        g.players[0].pos = p;
        let v = View {
            guide: Guide::Rail,
            ..Default::default()
        };
        let mut j = journey(&g, 0, 0, v, None, 60, 14).unwrap();
        let gate = j.target.unwrap();
        assert_eq!(j.path.last(), Some(&gate), "{} {gate:?}", j.hint);
        replay(&j.path);
        g.players[0].pos = gate;
        assert!(transit::prompt(&g, 0).unwrap().contains("E board"));
        j.path.reverse();
        replay(&j.path);
    }
}
