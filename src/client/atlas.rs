//! North-up survey. Static plates include a panning margin; live marks never enter the cache.
mod geography;
mod illustration;
mod levels;
use levels::{Column, surface};
mod highways;
mod planner;
mod regional;
use super::{GOLD, Game, INK, MINT, PAPER, PaintCx, Pos, ROSE, Rect, compass, style};
use crate::{buses, ferry, transit, world};
use bmux_tui::style::Color::{self, Rgb};
pub(super) fn street_hint(g: &Game, id: usize, local: usize, v: super::View) -> Option<String> {
    if v.guide == Guide::Roads {
        return (v.stop > 0)
            .then(|| highways::trip(g.players[id].pos, local, v.stop, &closures(g), false).hint);
    }
    if crate::city::motor_rider(g, id) {
        return None;
    }
    if v.guide == Guide::Plan {
        planner::street(g, id, local, v)
    } else {
        regional::street_hint(g, id, local, v)
    }
}
use std::cell::RefCell;
use world::urban::{self, Use};

pub(super) const SCALES: [u16; 7] = [2, 5, 10, 20, 40, 80, 160];
const ROAD: Color = Rgb(255, 207, 130);
const RIDGE: Color = Rgb(114, 219, 255);
const COAST: Color = Rgb(253, 143, 189);
const ROOF: Color = Rgb(238, 179, 142);
const LINES: [char; 16] = [
    '·', '│', '─', '└', '│', '│', '┌', '├', '─', '┘', '─', '┴', '┐', '┤', '┬', '┼',
];
const ARROWS: [char; 8] = ['↑', '↗', '→', '↘', '↓', '↙', '←', '↖'];
type XY = (i32, i32);
#[derive(Clone, Copy, PartialEq, Debug)]
struct Ink {
    ch: char,
    fg: Color,
    bg: Color,
}
impl Ink {
    fn paint(self, cx: &mut PaintCx<'_, '_>, x: u16, y: u16) {
        cx.replace_cell(
            x.into(),
            y.into(),
            self.ch.encode_utf8(&mut [0; 4]),
            style(self.fg, self.bg),
        );
    }
}
#[derive(Clone, Copy)]
struct Tile {
    ink: Ink,
    links: u8,
    fixed: bool,
}
struct Label {
    at: XY,
    text: &'static str,
    color: Color,
    rank: u8,
}
// Retain immutable chunk bounds once, not a second copy of the road network.
struct Chunk {
    points: &'static [Pos],
    bounds: Bounds,
}
struct Bounds {
    x0: f32,
    z0: f32,
    x1: f32,
    z1: f32,
}
impl Bounds {
    fn of(points: &[Pos]) -> Self {
        let p = points[0];
        let mut c = Self {
            x0: p.x,
            x1: p.x,
            z0: p.z,
            z1: p.z,
        };
        for p in points {
            c.x0 = c.x0.min(p.x);
            c.x1 = c.x1.max(p.x);
            c.z0 = c.z0.min(p.z);
            c.z1 = c.z1.max(p.z);
        }
        c
    }
    fn overlaps(&self, x0: f32, z0: f32, x1: f32, z1: f32) -> bool {
        self.x1 >= x0 && self.x0 <= x1 && self.z1 >= z0 && self.z0 <= z1
    }
}
struct RailRun {
    samples: Vec<Pos>,
    bounds: Bounds,
    color: Color,
    symbol: char,
}
fn rail_color(station: Pos) -> Color {
    if station.z == 0. {
        RIDGE
    } else if station.z == -960. {
        COAST
    } else {
        MINT
    }
}
// Both directions of the scheduled fleet cover every track in one slot.
// Sampling every three ticks keeps spacing below even the 2m street zoom.
static RAIL: std::sync::LazyLock<Vec<RailRun>> = std::sync::LazyLock::new(|| {
    (0..transit::TRAIN_COUNT)
        .map(|id| {
            let mut samples = Vec::new();
            for tick in (0..transit::LEG).step_by(3) {
                let p = transit::train_pos(tick, id);
                if samples.last().is_none_or(|q: &Pos| q.dist(p) > 0.4) {
                    samples.push(p);
                }
            }
            let start = samples[0];
            let (station, _) = transit::stations()
                .min_by(|a, b| start.dist(a.0).total_cmp(&start.dist(b.0)))
                .unwrap();
            let bounds = Bounds::of(&samples);
            let symbol = if bounds.x1 - bounds.x0 > bounds.z1 - bounds.z0 {
                '═'
            } else {
                '║'
            };
            RailRun {
                samples,
                bounds,
                color: rail_color(station),
                symbol,
            }
        })
        .collect()
});
struct Route {
    name: &'static str,
    parts: Vec<Chunk>,
}
static ROUTES: std::sync::LazyLock<Vec<Route>> = std::sync::LazyLock::new(|| {
    world::road_routes()
        .chain(world::port_routes())
        .map(|(name, points)| {
            let parts = (0..points.len())
                .step_by(128)
                .map(|i| {
                    let points = &points[i..points.len().min(i + 129)];
                    Chunk {
                        points,
                        bounds: Bounds::of(points),
                    }
                })
                .collect();
            Route { name, parts }
        })
        .collect()
});
struct Plate {
    left: i32,
    top: i32,
    w: i32,
    h: i32,
    scale: i32,
    layer: Layer,
    // Raw samples only. Repaint labels, roofs and route overlays after scrolling.
    base: Vec<(f32, Ink)>,
    tiles: Vec<Tile>,
    labels: Vec<Label>,
}
// Only the active plate may satisfy a pan by containment. On a miss the
// original renderer recentres, which changes road anchors and label order.
// Reuse a previous or split-seat sheet only for that exact rebuild.
#[derive(Default)]
struct Sheets {
    active: [Option<std::rc::Rc<Plate>>; 2],
    previous: [Option<std::rc::Rc<Plate>>; 2],
}
thread_local! {
    static CACHE: RefCell<Sheets> = RefCell::new(Sheets::default());
}

impl Sheets {
    fn select(&mut self, local: usize, origin: XY, size: XY, scale: i32, layer: Layer) -> &Plate {
        let (left, top) = origin;
        let (w, h) = size;
        let current = self.active[local].as_deref();
        if !current.is_some_and(|p| p.layer == layer && p.contains(left, top, w, h, scale)) {
            let bounds = Plate::bounds(left, top, w, h);
            let next = self
                .active
                .iter()
                .chain(&self.previous)
                .flatten()
                .find(|p| {
                    p.layer == layer && p.scale == scale && (p.left, p.top, p.w, p.h) == bounds
                })
                .cloned()
                .unwrap_or_else(|| {
                    std::rc::Rc::new(Plate::stream(left, top, w, h, scale, layer, current))
                });
            self.previous[local] = self.active[local].replace(next);
        }
        self.active[local].as_deref().unwrap()
    }
}

fn project(p: Pos, s: i32) -> XY {
    (
        (p.x / s as f32).round() as i32,
        (-p.z / (2 * s) as f32).round() as i32,
    )
}
const PARKS: &[(f32, f32, f32, f32)] = &include!("../../data/terrain-parks.in");
const PARK_NAMES: [&str; PARKS.len()] = [
    "Switchback Common",
    "Lantern Saddle",
    "Winter Gardens",
    "Lower Orchard",
    "Salt Meadow",
    "Heron Fields",
    "Breakwater Dunes",
    "West Bluff",
    "Fern Woods",
    "Reservoir Approach",
    "Overlook",
    "Circuit Infield",
];
impl Plate {
    fn at(&mut self, (x, y): XY) -> Option<&mut Tile> {
        if !(0..self.w).contains(&x) || !(0..self.h).contains(&y) {
            return None;
        }
        self.tiles.get_mut((y * self.w + x) as usize)
    }
    fn xy(&self, p: Pos) -> XY {
        let (x, y) = project(p, self.scale);
        (x - self.left, y - self.top)
    }
    fn contains(&self, left: i32, top: i32, w: i32, h: i32, s: i32) -> bool {
        self.scale == s
            && left >= self.left
            && top >= self.top
            && left + w <= self.left + self.w
            && top + h <= self.top + self.h
            && self.w <= w + 48
            && self.h <= h + 24
    }
    #[cfg(test)]
    fn new(left: i32, top: i32, w: i32, h: i32, scale: i32) -> Self {
        Self::for_layer(left, top, w, h, scale, Layer::Survey)
    }
    #[cfg(test)]
    fn for_layer(left: i32, top: i32, w: i32, h: i32, scale: i32, layer: Layer) -> Self {
        Self::stream(left, top, w, h, scale, layer, None)
    }
    fn sample(&self, x: i32, y: i32) -> Option<(f32, Ink)> {
        let (i, j) = (x - self.left, y - self.top);
        if !(0..self.w).contains(&i) || !(0..self.h).contains(&j) {
            return None;
        }
        Some(self.base[(j * self.w + i) as usize])
    }
    fn bounds(left: i32, top: i32, w: i32, h: i32) -> (i32, i32, i32, i32) {
        (left - 8, top - 4, w + 16, h + 8)
    }
    fn stream(
        left: i32,
        top: i32,
        w: i32,
        h: i32,
        scale: i32,
        layer: Layer,
        previous: Option<&Self>,
    ) -> Self {
        let (left, top, w, h) = Self::bounds(left, top, w, h);
        let previous = previous.filter(|p| p.scale == scale && p.layer == layer);
        let mut plate = Self {
            left,
            top,
            w,
            h,
            scale,
            layer,
            base: Vec::with_capacity((w * h) as usize),
            tiles: Vec::with_capacity((w * h) as usize),
            labels: Vec::new(),
        };
        let s = scale as f32;
        // Reuse the overlap in absolute sheet coordinates, including the
        // heights needed by the first freshly exposed row and column.
        let elevation =
            |x: f32, z: f32| world::height(x.clamp(-10_000., 10_000.), z.clamp(-9000., 9000.));
        for j in top..top + h {
            let z = (-j * 2 * scale) as f32;
            for i in left..left + w {
                let x = (i * scale) as f32;
                let (height, ink) = previous.and_then(|p| p.sample(i, j)).unwrap_or_else(|| {
                    if !world::on_sheet(x, z) {
                        return (0., levels::EMPTY);
                    }
                    if layer != Layer::Survey {
                        let mut ink = surface(x, z, layer).unwrap_or(levels::EMPTY);
                        if layer == Layer::Ground
                            && ink != geography::WATER
                            && geography::wet_cell(x, z, s)
                        {
                            ink = geography::WATER;
                        }
                        return (0., ink);
                    }
                    let height = world::height(x, z);
                    let west = if i > left && world::on_sheet(x - s, z) {
                        plate.base.last().unwrap().0
                    } else {
                        elevation(x - s, z)
                    };
                    let north = if j > top && world::on_sheet(x, z + 2. * s) {
                        plate.base[plate.base.len() - w as usize].0
                    } else {
                        elevation(x, z + 2. * s)
                    };
                    (
                        height,
                        illustration::relief(
                            x,
                            z,
                            height,
                            (height - west) / s,
                            (height - north) / (2. * s),
                            s,
                        ),
                    )
                });
                plate.base.push((height, ink));
                plate.tiles.push(Tile {
                    ink,
                    links: 0,
                    fixed: false,
                });
            }
        }
        if layer != Layer::Survey {
            plate.levels();
            if layer != Layer::Below {
                plate.spans();
            }
            return plate;
        }
        let x0 = (left * scale) as f32;
        let z1 = -(top * 2 * scale) as f32;
        let x1 = x0 + w as f32 * s;
        let z0 = z1 - h as f32 * s * 2.;
        let sites = world::landmarks();
        // Query even if only a wing enters the panning margin.
        if scale <= 20 {
            world::atlas_buildings(x0 - 84., z0 - 84., x1 + 84., z1 + 84., |p, purpose| {
                if let Some(floor) = world::AtlasFloor::at(p) {
                    plate.footprint(floor, purpose);
                }
            });
        }
        if scale >= 5 {
            for (&(w, s, e, n), text) in PARKS.iter().zip(PARK_NAMES) {
                let at = plate.xy(Pos::new((w + e) / 2., 0., (s + n) / 2.));
                if plate.at(at).is_some() {
                    plate.labels.push(Label {
                        at,
                        text,
                        color: MINT,
                        rank: 3,
                    });
                }
            }
        }
        if scale <= 40 {
            for &(text, q) in regional::activities() {
                let at = plate.xy(q);
                if let Some(t) = plate.at(at) {
                    // Keep the public approach visible when its name won't fit.
                    if scale <= 5 {
                        t.ink = Ink {
                            ch: 'X',
                            fg: GOLD,
                            bg: INK,
                        };
                        t.fixed = true;
                    }
                    plate.labels.push(Label {
                        at,
                        text,
                        color: GOLD,
                        rank: 1,
                    });
                }
            }
        }
        for (name, center, ..) in sites {
            let at = plate.xy(center);
            if plate.at(at).is_some() {
                plate.labels.push(Label {
                    at,
                    text: name,
                    color: GOLD,
                    rank: 1,
                });
            }
            if scale <= 5
                && let Some(f) = world::AtlasFloor::at(center)
            {
                let door = plate.xy(f.entry());
                if let Some(t) = plate.at(door) {
                    t.ink = Ink {
                        ch: 'X',
                        fg: INK,
                        bg: MINT,
                    };
                    t.fixed = true;
                }
            }
        }
        for &(name, x, z) in world::ATLAS_SETTLEMENTS
            .iter()
            .chain(world::quarter_centers())
        {
            let at = plate.xy(Pos::new(x, 0., z));
            if plate.at(at).is_some() {
                plate.labels.push(Label {
                    at,
                    text: name,
                    color: PAPER,
                    rank: 0,
                });
            }
        }
        plate.quarters();
        // Only project chunks whose bounds overlap this plate. The short
        // overlap at a chunk boundary preserves the connecting segment.
        for route in ROUTES.iter() {
            let name = route.name;
            let mut anchor = None;
            let mut best = i32::MAX;
            for part in &route.parts {
                if !part
                    .bounds
                    .overlaps(x0 - s, z0 - 2. * s, x1 + s, z1 + 2. * s)
                {
                    continue;
                }
                let mut last = None;
                for &p in part.points {
                    let pt = plate.xy(p);
                    if last == Some(pt) {
                        continue;
                    }
                    if let Some(a) = last {
                        plate.segment(a, pt);
                    }
                    last = Some(pt);
                    let d = (pt.0 - w / 2).abs() + 2 * (pt.1 - h / 2).abs();
                    if d < best && plate.at(pt).is_some() {
                        anchor = Some(pt);
                        best = d;
                    }
                }
            }
            if let Some(at) = anchor {
                plate.labels.push(Label {
                    at,
                    text: name,
                    color: ROAD,
                    rank: 2,
                });
            }
        }
        plate.spans();
        // Each dispatch leg is a separate polyline, including its own
        // platform tangent. Never draw a chord between station labels.
        for run in RAIL.iter() {
            if !run
                .bounds
                .overlaps(x0 - s, z0 - 2. * s, x1 + s, z1 + 2. * s)
            {
                continue;
            }
            for &p in &run.samples {
                let at = plate.xy(p);
                if let Some(tile) = plate.at(at)
                    && tile.ink.ch != 'X'
                {
                    tile.ink = Ink {
                        ch: run.symbol,
                        fg: run.color,
                        bg: INK,
                    };
                    tile.fixed = true;
                }
            }
        }
        for (p, name) in transit::stations() {
            let at = plate.xy(p);
            let color = rail_color(p);
            if let Some(t) = plate.at(at) {
                t.ink = Ink {
                    ch: 'T',
                    fg: INK,
                    bg: color,
                };
                t.fixed = true;
                plate.labels.push(Label {
                    at,
                    text: name,
                    color,
                    rank: 1,
                });
            }
        }
        plate.labels.sort_by_key(|l| {
            (
                !world::ATLAS_CITIES.iter().any(|c| c.0 == l.text),
                l.rank,
                (l.at.0 - w / 2).abs() + 2 * (l.at.1 - h / 2).abs(),
            )
        });
        plate
    }
    // Walk projected chords with a four-connected supercover. Joining only
    // projected samples would miss cells on diagonal and sub-3m zooms.
    fn segment(&mut self, mut a: XY, b: XY) {
        if a.0.max(b.0) < 0 || a.1.max(b.1) < 0 || a.0.min(b.0) >= self.w || a.1.min(b.1) >= self.h
        {
            return;
        }
        let (dx, dy) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
        let mut error = dx - dy;
        while a != b {
            let horizontal = a.1 == b.1 || (a.0 != b.0 && error >= 0);
            let (next, out, back) = if horizontal {
                error -= dy;
                if b.0 > a.0 {
                    ((a.0 + 1, a.1), 2, 8)
                } else {
                    ((a.0 - 1, a.1), 8, 2)
                }
            } else {
                error += dx;
                if b.1 > a.1 {
                    ((a.0, a.1 + 1), 4, 1)
                } else {
                    ((a.0, a.1 - 1), 1, 4)
                }
            };
            for (pt, bit) in [(a, out), (next, back)] {
                let overview = self.scale >= 40;
                if let Some(t) = self.at(pt) {
                    t.links |= bit;
                    t.fixed = true;
                    // A coarse street cell can also hold a curb pickup. Keep
                    // the surveyed links, but don't erase the entrance pin.
                    if t.ink.ch == 'X' {
                        continue;
                    }
                    // Let the terrain show through regional centrelines.
                    t.ink = Ink {
                        ch: LINES[t.links as usize],
                        fg: if overview { Rgb(240, 199, 128) } else { ROAD },
                        bg: if overview { t.ink.bg } else { Rgb(95, 66, 48) },
                    };
                }
            }
            a = next;
        }
    }
}

pub(super) fn draw(
    cx: &mut PaintCx<'_, '_>,
    r: Rect,
    g: &Game,
    id: usize,
    local: usize,
    scale: u16,
    site: Option<(&'static str, Pos)>,
) {
    map(cx, r, g, id, local, scale, site, Layer::Survey, None);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn map(
    cx: &mut PaintCx<'_, '_>,
    r: Rect,
    g: &Game,
    id: usize,
    local: usize,
    scale: u16,
    site: Option<(&'static str, Pos)>,
    layer: Layer,
    guide: Option<&Journey>,
) {
    let p = &g.players[id];
    // Bound both the active and last displaced sheet even on large displays.
    let r = if r.width > 320 || r.height > 128 {
        cx.fill(
            bmux_tui::paint::LocalRect::new(r.x.into(), r.y.into(), r.width, r.height),
            " ",
            style(PAPER, INK),
        );
        let (w, h) = (r.width.min(320), r.height.min(128));
        Rect::new(r.x + (r.width - w) / 2, r.y + (r.height - h) / 2, w, h)
    } else {
        r
    };
    let (w, h, s) = (i32::from(r.width), i32::from(r.height), i32::from(scale));
    let (x, y) = project(p.pos, s);
    let (left, top) = (x - w / 2, y - h / 2);
    let mut marks = Vec::new();
    let mut occupied = vec![false; (w * h) as usize];
    // Test the source column, never the clipped edge or rounded cell centre.
    let mut mark = |q: Pos, ch: char, color: Color| {
        let (qx, qy) = project(q, s);
        let (mut i, mut j) = (qx - left, qy - top);
        if ch == '*' && w >= 2 && h >= 2 && (!(0..w).contains(&i) || !(0..h).contains(&j)) {
            let (dx, dy) = ((qx - x) as f32, (qy - y) as f32);
            let factor = (((w - 1) / 2) as f32 / dx.abs())
                .min(((h - 1) / 2) as f32 / dy.abs())
                .min(1.);
            i = w / 2 + (dx * factor).round() as i32;
            j = h / 2 + (dy * factor).round() as i32;
        }
        if (0..w).contains(&i) && (0..h).contains(&j) && layer.shows(q) {
            let cell = (j * w + i) as usize;
            if !occupied[cell] || ch != '·' {
                marks.push((
                    (i, j),
                    Ink {
                        ch,
                        fg: INK,
                        bg: color,
                    },
                ));
                occupied[cell] = true;
            }
        }
    };
    if layer == Layer::Below && s <= 10 {
        for train in 0..transit::TRAIN_COUNT {
            let q = transit::train_pos(g.tick, train);
            if q.y < world::height(q.x, q.z) - 0.3 {
                mark(q, '◆', RIDGE);
            }
        }
    }
    if let Some(a) = guide {
        for &q in &a.path {
            mark(q, '·', MINT);
        }
    }
    if s <= 10 && w >= 24 || guide.is_some() {
        for (q, space) in buses::atlas::live_stops(g) {
            match space {
                Some(true) => mark(q, 'b', MINT),
                Some(false) => mark(q, 'b', ROSE),
                None => mark(q, 'b', ROAD),
            }
        }
        for q in buses::atlas::vehicles(g) {
            mark(q, 'B', GOLD);
        }
        for (name, gate) in piers(g.tick) {
            mark(gate, if name == "West Pier" { 'R' } else { 'P' }, COAST);
        }
        if diverted(g.tick) {
            mark(ferry::landing(), '!', ROSE);
        }
        for q in ferry::fleet(g.tick) {
            mark(q, 'F', RIDGE);
        }
        for (q, glyph, _) in regional::changes(g) {
            mark(q, glyph, if glyph == 'C' { GOLD } else { MINT });
        }
        for q in closures(g) {
            mark(q, '!', ROSE);
        }
        if guide.is_some() {
            let walk = crossing_open(g);
            mark(
                Pos::new(6.6, 0., 72.),
                if walk { 'W' } else { '!' },
                if walk { MINT } else { ROSE },
            );
        }
    }
    if let Some(a) = guide {
        for &(q, ch) in &a.marks {
            // The clipped edge always belongs to the current instruction,
            // not to the final destination beyond a transfer.
            let (u, v) = project(q, s);
            if ch != '*' || ((left..left + w).contains(&u) && (top..top + h).contains(&v)) {
                mark(q, ch, GOLD);
            }
        }
    }
    for (i, q) in g.players.iter().enumerate() {
        if i != id {
            mark(q.pos, '+', ROSE);
        }
    }
    if let Some(q) = p.home {
        mark(q, 'H', MINT);
    }
    if let Some(q) = guide
        .and_then(|a| a.target)
        .or_else(|| site.map(|(_, q)| q))
        .or(p.goal)
    {
        mark(q, '*', GOLD);
    }
    mark(p.pos, ARROWS[compass(p.yaw)], PAPER);
    CACHE.with_borrow_mut(|cache| {
        let plate = cache.select(local, (left, top), (w, h), s, layer);
        let (ox, oy) = (left - plate.left, top - plate.top);
        for j in 0..h {
            for i in 0..w {
                plate.tiles[((j + oy) * plate.w + i + ox) as usize]
                    .ink
                    .paint(cx, r.x + i as u16, r.y + j as u16);
            }
        }
        // At region scale the rail markers would crowd the labels. At street
        // scale restrict live rolling stock to the existing rail ink.
        if layer == Layer::Survey && s <= 10 && w >= 32 {
            for train in 0..transit::TRAIN_COUNT {
                let q = transit::train_pos(g.tick, train);
                let (u, v) = project(q, s);
                let (i, j) = (u - left, v - top);
                if !(0..w).contains(&i) || !(0..h).contains(&j) {
                    continue;
                }
                // Never overwrite a station or its name with a platform-side train.
                let track = plate.tiles[((j + oy) * plate.w + i + ox) as usize].ink;
                if matches!(track.ch, '═' | '║') {
                    Ink {
                        ch: '◆',
                        fg: INK,
                        bg: track.fg,
                    }
                    .paint(cx, r.x + i as u16, r.y + j as u16);
                }
            }
        }
        if w >= 12 && h >= 3 {
            let mut taken = Vec::<(i32, i32, i32)>::new();
            let budget = ((w * h) / 100).clamp(1, 48) as usize;
            let mut printed = Vec::new();
            for l in &plate.labels {
                let (x, y) = (l.at.0 - ox, l.at.1 - oy);
                if x < 0 || x >= w || y < 0 || y >= h {
                    continue;
                }
                if printed.contains(&l.text) {
                    continue;
                }
                let n = l.text.chars().count() as i32;
                for (start, row) in [
                    (x - n / 2, y - 1),
                    (x - n / 2, y + 1),
                    (x + 2, y),
                    (x - n - 1, y),
                    ((x - n / 2).clamp(1, (w - n - 1).max(1)), y - 1),
                    ((x - n / 2).clamp(1, (w - n - 1).max(1)), y + 1),
                ]
                .into_iter()
                .chain((2..=if l.rank == 0 { 5 } else { 2 }).flat_map(|d| {
                    [y - d, y + d]
                        .into_iter()
                        .flat_map(move |row| [(x - n / 2, row), (x - n, row), (x, row)])
                })) {
                    let end = start + n;
                    if start < 1
                        || end >= w
                        || row < 0
                        || row >= h
                        || (row == h / 2 && start <= w / 2 && end >= w / 2)
                        || taken.iter().any(|&(a, b, j)| {
                            (j - row).abs() <= 1 && start <= b + 2 && end >= a - 2
                        })
                    {
                        continue;
                    }
                    if occupied[(row * w + start) as usize..(row * w + end) as usize]
                        .contains(&true)
                    {
                        continue;
                    }
                    let offset = ((row + oy) * plate.w + ox) as usize;
                    // Local streets coalesce at regional scale. Allow city names
                    // over their road ink, never over a station or live mark.
                    let city = s >= 20 && l.rank == 0 && geography::local_label(l.text);
                    if plate.tiles[offset + start as usize..offset + end as usize]
                        .iter()
                        .any(|t| {
                            t.fixed
                                && !(city && t.links != 0 && t.ink.ch == LINES[t.links as usize])
                        })
                    {
                        continue;
                    }
                    for (i, ch) in l.text.chars().enumerate() {
                        Ink {
                            ch,
                            fg: l.color,
                            bg: INK,
                        }
                        .paint(
                            cx,
                            r.x + start as u16 + i as u16,
                            r.y + row as u16,
                        );
                    }
                    printed.push(l.text);
                    taken.push((start, end, row));
                    break;
                }
                if taken.len() >= budget {
                    break;
                }
            }
        }
    });
    for ((i, j), ink) in marks {
        ink.paint(cx, r.x + i as u16, r.y + j as u16);
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layer {
    #[default]
    Survey,
    Ground,
    Deck,
    Below,
}
impl Layer {
    pub(super) fn next(self) -> Self {
        match self {
            Self::Survey => Self::Ground,
            Self::Ground => Self::Deck,
            Self::Deck => Self::Below,
            Self::Below => Self::Survey,
        }
    }
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Survey => "N↑ Transit",
            Self::Ground => "Ground",
            Self::Deck => "Deck ╬",
            Self::Below => "Below ◇",
        }
    }
}

// Seat legends translate a standalone E into the interaction key (Enter on
// keyboard two). A compass direction is never a command.
fn bearing(p: Pos, q: Pos) -> String {
    let text = super::bearing(p, q);
    match text.strip_prefix("E ") {
        Some(distance) => format!("East {distance}"),
        None => text,
    }
}

fn level_name(p: Pos) -> String {
    if let Some(f) = super::Floor::at(p)
        && (p.y - f.center.y).abs() < 0.3
    {
        return f.label();
    }
    if Layer::Deck.shows(p) {
        "Deck".into()
    } else if Layer::Ground.shows(p) {
        "Ground".into()
    } else if Layer::Below.shows(p) {
        "Below".into()
    } else {
        format!("{:+.1}m", p.y)
    }
}

pub(super) fn layer_readout(p: Pos, scale: u16) -> String {
    let column = Column::at(p.x, p.z);
    let ground = column.ground;
    let water = world::water_level(p.x, p.z);
    if let Some(y) = water
        && column.upper.is_none()
        && urban::ground(p.x, p.z).usage != Use::ChannelBed
    {
        let kind = if world::atlas_sea(p.x, p.z, ground) {
            "ocean"
        } else {
            "water"
        };
        return format!("≈ {kind} · surface {y:+.1}m · bed {ground:+.1}m");
    }
    if column.upper.is_none() && world::atlas_sea(p.x, p.z, ground) {
        return format!("≈ ocean · surface 0m · bed {ground:+.1}m");
    }
    if column.garage {
        let level = level_name(p);
        let low = world::drive_height(p.x, p.z, f32::MIN);
        let high = world::drive_height(p.x, p.z, f32::MAX);
        return if low == high {
            format!("Garage {level} · feet {:+.1}m · aisle {low:+.1}m", p.y)
        } else {
            format!(
                "Garage {level} · feet {:+.1}m · p below {low:+.1}m · ground {ground:+.1}m · ╬ deck {high:+.1}m",
                p.y
            )
        };
    }
    if let Some(f) = super::Floor::at(p)
        && (f.roof || f.level > 1)
        && (p.y - f.center.y).abs() < 0.3
    {
        return format!("{} plan: Transit/Off · zoom in", f.label());
    }
    if let Some(deck) = column.upper {
        let position = if Layer::Deck.shows(p) {
            "On deck"
        } else if p.y < deck {
            "Below deck"
        } else {
            "Above deck"
        };
        if let Some(y) = water {
            return format!(
                "{position} · ╬ {deck:+.1}m · ≈ water {y:+.1}m · bed {ground:+.1}m · feet {:+.1}m",
                p.y
            );
        }
        format!(
            "{position} · feet {:+.1}m · ╬ deck {deck:+.1}m · ground {ground:+.1}m",
            p.y
        )
    } else {
        let use_name = match urban::ground(p.x, p.z).usage {
            Use::BackCourt | Use::Garden => "× private yard",
            Use::Park => "♣ park",
            Use::Quay => "# quay",
            Use::Works => "! works",
            Use::ChannelBed if surface(p.x, p.z, Layer::Ground).is_some_and(|i| i.ch == '#') => {
                "# pier"
            }
            Use::ChannelBed => "≈ canal",
            Use::RailCut if surface(p.x, p.z, Layer::Ground).is_some_and(|i| i.ch == '∩') => {
                "∩ tunnel mouth"
            }
            Use::RailCut => "rail cut",
            Use::Cycle => "= cycle lane",
            Use::Curb => "▴ curb",
            Use::Drop => "▽ curb cut",
            Use::TreePit => "♠ tree pit",
            Use::Service => "s service lane",
            Use::Parking => "p parking",
            Use::Ditch => "~ ditch",
            Use::Gutter => "g gutter",
            Use::Field => "field",
            Use::Building => "building",
            Use::Vacant => "vacant lot",
            Use::Shoulder => "shoulder",
            Use::Road => "road",
            Use::Crossing => "░ crossing",
            Use::Sidewalk
            | Use::Forecourt
            | Use::Passage
            | Use::Approach
            | Use::Threshold
            | Use::Campus => "· paving",
        };
        format!(
            "{use_name} · feet {:+.1}m · ground {ground:+.1}m · {scale}m/col · × yard ♣ park ≈ canal # pier ! works ∩ mouth",
            p.y
        )
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Guide {
    #[default]
    Off,
    Bus,
    Rail,
    Ferry,
    Walk,
    Changes,
    Plan,
    Roads,
}
impl Guide {
    pub(super) fn destinations(self) -> usize {
        regional::count(self)
    }

    pub(super) fn next(self) -> Self {
        match self {
            Self::Off => Self::Bus,
            Self::Bus => Self::Rail,
            Self::Rail => Self::Ferry,
            Self::Ferry => Self::Walk,
            Self::Walk => Self::Plan,
            Self::Plan => Self::Changes,
            Self::Changes => Self::Roads,
            Self::Roads => Self::Off,
        }
    }
}
pub(super) struct Journey {
    pub lines: Vec<String>,
    pub hint: String,
    marks: Vec<(Pos, char)>,
    target: Option<Pos>,
    path: Vec<Pos>,
}

// The Jade call button publishes its countdown in the replicated street state.
fn crossing_open(g: &Game) -> bool {
    g.changes
        .get("service/street/walk")
        .is_some_and(|t| (46..=255).contains(t))
        && !crate::city::jade_reserved(g)
}

// Read the published berth from the fleet at the call boundary, not from a
// moving boat. Like ferry::prompt, switch to the upcoming call at ramp close.
fn diverted(tick: u64) -> bool {
    let start = tick - tick % ferry::LEG;
    let call = if tick - start < 8 * 30 {
        start
    } else {
        start + ferry::LEG
    };
    !ferry::fleet(call).any(|p| (p.x - ferry::landing().x).abs() < 0.1)
}

fn piers(tick: u64) -> [(&'static str, Pos); 3] {
    [
        if diverted(tick) {
            ("West Pier", Pos::new(4736., 0., 263.))
        } else {
            ("Basin Steps", ferry::landing())
        },
        ("Crane Quay", ferry::crane_quay()),
        ("Estuary", Pos::new(4940., 0., 265.)),
    ]
}

// At a leg boundary every launch is moored. Follow the same launch one
// leg ahead for its destination, including advertised relief sailings.
fn ferry_board(g: &Game, id: usize, selection: usize) -> (Option<Pos>, String) {
    let p = g.players[id].pos;
    let gates = piers(g.tick);
    let (name, gate) = gates
        .get(selection.wrapping_sub(1))
        .copied()
        .unwrap_or_else(|| {
            gates
                .into_iter()
                .min_by(|a, b| a.1.dist(p).total_cmp(&b.1.dist(p)))
                .unwrap()
        });
    let mut board = (selection == 0)
        .then(|| ferry::prompt(g, id))
        .flatten()
        .unwrap_or_else(|| format!("Ferry · {name}"));
    let next = g.tick - g.tick % ferry::LEG + ferry::LEG;
    for t in [next, next + ferry::LEG] {
        let (pier, stop) = piers(t)
            .into_iter()
            .min_by(|a, b| a.1.dist(gate).total_cmp(&b.1.dist(gate)))
            .unwrap();
        let Some(boat) = ferry::fleet(t).position(|q| (q.x - stop.x).abs() < 0.1) else {
            continue;
        };
        let arrival = t + ferry::LEG;
        let Some(dest) = ferry::fleet(arrival).nth(boat) else {
            continue;
        };
        if let Some((to, _)) = piers(arrival)
            .into_iter()
            .find(|(_, q)| (q.x - dest.x).abs() < 0.1)
        {
            board += &format!(" · {pier} {}s → {to}", (t - g.tick).div_ceil(30));
        }
    }
    (Some(gate), board)
}

pub(super) fn onboard(g: &Game, id: usize) -> Option<(Guide, String)> {
    let (mode, board) = raw_onboard(g, id)?;
    Some((
        mode,
        planner::rider_hint(g, id)
            .map_or_else(|| board.clone(), |hint| format!("{hint} | {board}")),
    ))
}
fn raw_onboard(g: &Game, id: usize) -> Option<(Guide, String)> {
    if let Some(board) = buses::atlas::onboard(g, id) {
        Some((Guide::Bus, board))
    } else if g.players[id].train.is_some() {
        Some((Guide::Rail, transit::prompt(g, id)?))
    } else if g.changes.contains_key(&format!("service/ferry/{id}")) {
        Some((Guide::Ferry, ferry::prompt(g, id)?))
    } else {
        None
    }
}

fn incident(g: &Game) -> Option<Pos> {
    if *g.changes.get("service/street/incident")? <= 0 {
        return None;
    }
    let z = *g.changes.get("service/street/site")? as f32;
    if !(22.0..=58.0).contains(&z) {
        return None;
    }
    Some(Pos::new(2.9, world::height(2.9, z), z))
}

// The public street snapshot encodes all three coordinates in decimetres.
// Avoid warning sites too, not just cordons that are already in place.
fn closures(g: &Game) -> Vec<Pos> {
    incident(g)
        .into_iter()
        .chain(buses::regional_closures(g).map(|(p, _)| p))
        .collect()
}

// Use the outer edge of the actual 2.5 m × 8 m boarding window,
// clear of the centreline pinch at the Ridge crossing. Infer
// orientation from adjacent stations, including the two lines at Switchback.
fn platform(p: Pos, selection: usize) -> (&'static str, Pos, Pos) {
    let stations: Vec<_> = transit::stations().collect();
    let mut gates = stations.iter().enumerate().flat_map(|(i, &(q, name))| {
        let vertical = [i.wrapping_sub(1), i + 1]
            .into_iter()
            .filter_map(|j| stations.get(j))
            .any(|(a, _)| a.x == q.x && (a.z - q.z).abs() == 480.);
        [-1., 1.].map(move |side| {
            let mut exit = q;
            if vertical {
                exit.x += side * 8.;
                exit.z += 2.;
            } else {
                exit.z += side * 8.;
                exit.x += 2.;
            }
            exit.y = world::height(exit.x, exit.z);
            (name, exit, q)
        })
    });
    if selection > 0 {
        return gates.nth(selection - 1).expect("selected platform");
    }
    gates
        .min_by(|a, b| a.1.dist(p).total_cmp(&b.1.dist(p)))
        .expect("rail stations")
}

// Ask the fleet for actual calls at the next two slot boundaries. The
// direction comes from the next station, not the train's yaw on a curve.
fn rail_board(g: &Game, id: usize, selection: usize) -> (Option<Pos>, String) {
    let (name, gate, station) = platform(g.players[id].pos, selection);
    let mut board = (selection == 0)
        .then(|| transit::prompt(g, id))
        .flatten()
        .unwrap_or_else(|| format!("Rail · {name}"));
    let first = g.tick - g.tick % transit::LEG + transit::LEG;
    let vertical = (gate.x - station.x).abs() > 4.;
    let mut announced = false;
    for t in [first, first + transit::LEG] {
        for train in 0..transit::TRAIN_COUNT {
            let here = transit::train_pos(t, train);
            if here.dist(station) > 8. {
                continue;
            }
            let next = transit::train_pos(t + transit::LEG, train);
            let along = if vertical {
                next.z - here.z
            } else {
                next.x - here.x
            };
            let side = if vertical {
                station.x - gate.x
            } else {
                gate.z - station.z
            };
            if along.abs() < 100. || (here.dist(station) > 0.5 && along * side < 0.) {
                continue;
            }
            let dir = match (vertical, along > 0.) {
                (true, true) => "North",
                (true, false) => "South",
                (false, true) => "East",
                (false, false) => "West",
            };
            if !announced {
                board += &format!(" · {dir} arrivals");
                announced = true;
            }
            board += &format!(" {}s", (t - g.tick).div_ceil(30));
            break;
        }
    }
    (Some(gate), board)
}

// Replay short segments with the same support and obstruction tests as input.
// Never advertise a straight-line bearing as a verified accessible transfer.
fn leg(mut p: Pos, end: Pos, tick: u64, closed: &[Pos], path: &mut Vec<Pos>) -> bool {
    let n = (p.dist(end) / 0.45).ceil().max(1.) as usize;
    let dx = (end.x - p.x) / n as f32;
    let dz = (end.z - p.z) / n as f32;
    for _ in 0..n {
        let q = world::walk(p, dx, dz, tick);
        if (q.x - p.x - dx).abs() > 0.01
            || (q.z - p.z - dz).abs() > 0.01
            || closed.iter().any(|&c| regional::blocked(&[p, q], c))
        {
            return false;
        }
        if matches!(
            urban::ground(q.x, q.z).usage,
            Use::Works | Use::BackCourt | Use::Garden | Use::Building | Use::RailCut
        ) {
            return false;
        }
        path.push(q);
        p = q;
    }
    true
}

// Check dynamic work fences outside the geometry cache. The outer apron
// stays usable when a scaffold grows across the direct approach.
fn live_route(g: &Game, p: Pos, q: Pos, step_free: bool, closed: &[Pos]) -> Vec<Pos> {
    let clear = |from: Pos, path: &[Pos]| {
        !path.is_empty()
            && std::iter::once(from)
                .chain(path.iter().copied())
                .zip(path.iter().copied())
                .all(|(a, b)| !crate::people::blocked(g, a, b))
    };
    let direct = route(p, q, g.tick, step_free, closed);
    if clear(p, &direct) {
        return direct;
    }
    if let Some(bay) = crate::people::receiving_bay(g)
        && q == bay
    {
        let turn = Pos::new(q.x, q.y, q.z.min(13.));
        let mut first = route(p, turn, g.tick, step_free, closed);
        let tail = route(turn, q, g.tick, step_free, closed);
        if clear(p, &first) && clear(turn, &tail) {
            first.extend(tail);
            return first;
        }
    }
    vec![]
}

fn route(p: Pos, q: Pos, tick: u64, step_free: bool, closed: &[Pos]) -> Vec<Pos> {
    if step_free || p.dist(q) > 150. {
        return regional::regional(p, q, closed);
    }
    let mut path = Vec::new();
    let mut bends = vec![
        vec![],
        vec![Pos::new(p.x, p.y, q.z)],
        vec![Pos::new(q.x, p.y, p.z)],
    ];
    // An incident can bisect an otherwise straight walk. Try both flanks
    // before falling back to an unverified bearing.
    for c in closed
        .iter()
        .filter(|c| c.dist(p) + c.dist(q) < p.dist(q) + 32.)
    {
        for offset in [-7., 7.] {
            bends.push(vec![
                Pos::new(c.x + offset, p.y, p.z),
                Pos::new(c.x + offset, p.y, q.z),
            ]);
            bends.push(vec![
                Pos::new(p.x, p.y, c.z + offset),
                Pos::new(q.x, p.y, c.z + offset),
            ]);
        }
    }
    for via in bends {
        path.clear();
        if via
            .into_iter()
            .chain([q])
            .all(|end| leg(*path.last().unwrap_or(&p), end, tick, closed, &mut path))
            && path
                .last()
                .is_some_and(|a| a.dist(q) < 0.05 && (a.y - q.y).abs() < 0.15)
        {
            return path;
        }
    }
    regional::regional(p, q, closed)
}

// The route may contain densely sampled approaches or longer straight
// links. Give a physical lookahead without pointing past the next corner.
fn directions(mut p: Pos, path: &[Pos]) -> (Pos, f32) {
    let mut next = p;
    let mut total = 0.;
    let mut heading = None;
    let mut turn = false;
    for &q in path {
        let d = p.dist(q);
        if d > 0.01 && !turn && total < 8. {
            let (x, z) = ((q.x - p.x) / d, (q.z - p.z) / d);
            let (dx, dz) = *heading.get_or_insert((x, z));
            turn = total > 0.5 && x * dx + z * dz < 0.7;
            if !turn {
                next = q;
            }
        }
        total += d;
        p = q;
    }
    (next, total)
}

// At minimum split size only two board rows and a 23-cell footer survive.
// Put live changes ahead of background status; never translate map glyphs as keys.
fn changes_board(
    g: &Game,
    id: usize,
    local: usize,
    v: super::View,
    count: usize,
) -> (Option<Pos>, String, String) {
    let p = g.players[id].pos;
    let primary = incident(g);
    let calls = primary
        .map(|q| (q, g.changes["service/street/incident"]))
        .into_iter()
        .chain(buses::regional_closures(g));
    // Prefer the inspected layer. On Transit, break overlapping calls by height.
    let nearest = calls.min_by(|(a, _), (b, _)| {
        v.layer.shows(*b).cmp(&v.layer.shows(*a)).then_with(|| {
            p.dist(*a)
                .hypot(p.y - a.y)
                .total_cmp(&p.dist(*b).hypot(p.y - b.y))
        })
    });
    let mut updates = Vec::new();
    let jade = if crossing_open(g) {
        "Jade WALK"
    } else {
        "Jade WAIT"
    };
    let relief = diverted(g.tick);
    if relief {
        updates.push("Basin shut → West Pier".to_string());
    }
    let marks = regional::changes(g);
    if marks.iter().any(|m| m.1 == '♪') {
        updates.push("♪ Guild lane shut to 16:30".into());
    }
    updates.push(jade.into());
    if primary.is_some() {
        updates.push("Meridian: use west side".into());
    }
    for (_, glyph, label) in marks {
        updates.push(format!("{glyph} {label}"));
    }
    if nearest.is_some() {
        updates.push(format!("{count} incident(s)"));
    }
    if primary.is_none() {
        updates.push("Meridian clear".into());
    }
    for cue in [
        crate::city::street_prompt(g, id),
        crate::districts::prompt(g, id),
        ferry::prompt(g, id),
    ]
    .into_iter()
    .flatten()
    {
        updates.push(super::seat_text(&cue, v.legend(local)));
    }
    let (target, hint) = if let Some((q, left)) = nearest {
        // The first 90 of the 630 replicated ticks warn before the cordon.
        let phase = if left > 540 { "Warn" } else { "Closed" };
        let location = if p.dist(q) < 0.5 {
            if (p.y - q.y).abs() < 0.3 {
                "here".into()
            } else if q.y > p.y {
                "above".into()
            } else {
                "below".into()
            }
        } else {
            bearing(p, q)
        };
        (Some(q), format!("{phase} {} {location}", level_name(q)))
    } else if relief {
        let west = piers(g.tick)[0].1;
        let cue = if p.dist(west) < 0.5 && (p.y - west.y).abs() < 0.3 {
            "At West Pier".into()
        } else {
            format!("West Pier {}", bearing(p, west))
        };
        (Some(west), cue)
    } else {
        (None, format!("{jade} · 0 incidents"))
    };
    (target, updates.join(" · "), hint)
}

fn coordinates(q: Pos) -> String {
    let axis = |v: f32| {
        if v.fract() == 0. {
            format!("{v:+.0}")
        } else {
            format!("{v:+.1}")
        }
    };
    format!("X{} Z{}", axis(q.x), axis(q.z))
}

pub(super) fn journey(
    g: &Game,
    id: usize,
    local: usize,
    v: super::View,
    site: Option<(&'static str, Pos)>,
    w: u16,
    h: u16,
) -> Option<Journey> {
    let p = g.players[id].pos;
    let closed = closures(g);
    if v.guide == Guide::Roads {
        planner::clear(local);
        let mut trip = highways::trip(p, local, v.stop, &closed, true);
        trip.lines = wrap(&trip.lines[0], w, h);
        return Some(trip);
    }
    if v.guide == Guide::Plan {
        let mut trip = planner::map_trip(g, id, local, v, site);
        let board = if w < 36 || h <= 9 {
            trip.lines.first()
        } else {
            trip.lines.last()
        };
        trip.lines = wrap(
            &super::seat_text(board.map_or("", String::as_str), v.legend(local)),
            w,
            h,
        );
        trip.hint = super::seat_text(&trip.hint, v.legend(local));
        return Some(trip);
    }
    planner::clear(local);
    let riding = raw_onboard(g, id);
    let ride_panel = riding
        .as_ref()
        .filter(|(mode, _)| v.guide == Guide::Off || (v.guide == *mode && v.stop == 0));
    let mut ride_hint = None;
    let mut planned = None;
    let (target, mut board) = if let Some((_, text)) = ride_panel {
        (None, text.clone())
    } else {
        match v.guide {
            Guide::Off | Guide::Plan | Guide::Roads => return None,
            Guide::Bus => {
                let (q, board) = buses::atlas::live_board(g, p, v.stop.checked_sub(1));
                if let Some(index) = v.stop.checked_sub(1) {
                    use buses::atlas::itinerary;
                    let blocked = closed.iter().any(|&c| regional::blocked(&[q], c));
                    if blocked {
                        ride_hint = Some("Bay closed · choose another stop".to_string());
                        (Some(q), format!("Cordon · {board}"))
                    } else if let Some(cue) = itinerary::riding(g, id, index) {
                        ride_hint = Some(cue.clone());
                        (Some(q), cue)
                    } else if riding.is_none()
                        && g.players[id].car.is_none()
                        && let Some(origin) = itinerary::approach(p, index)
                        && let walk =
                            if p == origin && !closed.iter().any(|&c| regional::blocked(&[p], c)) {
                                vec![p]
                            } else {
                                live_route(g, p, origin, true, &closed)
                            }
                        && walk.last() == Some(&origin)
                        && let Some(text) =
                            itinerary::departure(g, id, index, origin, directions(p, &walk).1)
                    {
                        planned = Some(walk);
                        (Some(origin), text)
                    } else if p == q
                        && let Some(path) = buses::atlas::street(q)
                        && !closed.iter().any(|&c| regional::blocked(&path, c))
                        && path
                            .windows(2)
                            .all(|w| !crate::people::blocked(g, w[0], w[1]))
                    {
                        let target = path.last().copied();
                        planned = Some(path);
                        (target, format!("Street exit · {board}"))
                    } else {
                        (Some(q), board)
                    }
                } else {
                    (Some(q), board)
                }
            }
            Guide::Rail => rail_board(g, id, v.stop),
            Guide::Ferry => ferry_board(g, id, v.stop),
            Guide::Walk if let Some((name, q)) = regional::walk_target(g, v.stop) => {
                (Some(q), format!("{name} · {}", coordinates(q)))
            }
            Guide::Walk => (
                site.map(|s| s.1),
                site.map_or("← activities · → street entrances", |s| s.0)
                    .into(),
            ),
            Guide::Changes => {
                let (target, board, hint) = changes_board(g, id, local, v, closed.len());
                ride_hint = Some(hint);
                (target, board)
            }
        }
    };
    let mut path = vec![];
    let mode = if v.stairs { "Walk" } else { "Step-free" };
    let hint = if let Some(text) = ride_hint {
        text
    } else if let Some((mode, _)) = ride_panel {
        match mode {
            Guide::Bus => buses::prompt(g, id).unwrap_or_default(),
            Guide::Ferry => "Leave at an open ramp · stay aboard for the next pier".into(),
            _ => "Exit at open doors · R / ] for transfers".into(),
        }
    } else if let Some(q) = target {
        let direct = bearing(p, q);
        if riding.is_some() || g.players[id].car.is_some() || crate::city::motor_rider(g, id) {
            "Alight before walking".into()
        } else {
            path = planned.unwrap_or_else(|| live_route(g, p, q, !v.stairs, &closed));
            if path.is_empty()
                && let Some(exit) = urban::street_exit(p)
                    .or_else(|| world::platform_walk::street_exit(p))
                    .or_else(|| buses::atlas::street(p))
                && exit
                    .windows(2)
                    .all(|w| !crate::people::blocked(g, w[0], w[1]))
                && !closed.iter().any(|&c| regional::blocked(&exit, c))
            {
                path = exit;
                let (next, metres) = directions(p, &path);
                format!(
                    "Exit only {} · {:.0}m · no onward route",
                    bearing(p, next),
                    metres
                )
            } else if path.is_empty() && p.dist(q) < 0.15 && (p.y - q.y).abs() >= 0.15 {
                format!("{} → {} · no route", level_name(p), level_name(q))
            } else if path.is_empty() {
                if let Some(f) = super::Floor::at(p)
                    && (f.level > 1 || f.roof)
                {
                    format!(
                        "{} plan: Transit/Off · zoom in · No {mode} route",
                        f.label()
                    )
                } else {
                    format!("No {mode} route · bearing only {direct}")
                }
            } else if p.dist(q) < 0.15 && (p.y - q.y).abs() < 0.15 {
                "At destination".into()
            } else {
                let (next, metres) = directions(p, &path);
                let signal = if path
                    .iter()
                    .take(30)
                    .any(|a| a.x.abs() < 6. && (a.z - 71.).abs() < 2.)
                {
                    if crossing_open(g) {
                        "Jade WALK · "
                    } else {
                        "Jade WAIT · "
                    }
                } else {
                    ""
                };
                format!(
                    "{signal}{mode} {} · {:.0}m via route · target {direct}",
                    bearing(p, next),
                    metres
                )
            }
        }
    } else {
        "R / ] next trip".into()
    };
    if ride_panel.is_none()
        && v.guide == Guide::Bus
        && riding.is_none()
        && v.stop == 0
        && target == Some(buses::atlas::stop(p))
        && let Some(status) = buses::atlas::queue_board(g, id)
    {
        board = status;
    }
    if v.panel == super::Panel::Map {
        regional::remember(local, id, v, &path, target, &closed);
    }
    if v.guide == Guide::Walk
        && let Some(q) = target
        && (p.y - q.y).abs() >= 0.15
    {
        let here = level_name(p);
        let there = level_name(q);
        if here != there {
            board = format!("{here} → {there} · {board}");
        }
    }
    if v.guide != Guide::Changes {
        board = super::seat_text(&board, v.legend(local));
    }
    let lines = wrap(&board, w, h);
    Some(Journey {
        marks: vec![],
        target,
        path,
        hint: super::seat_text(&hint, v.legend(local)),
        lines,
    })
}
fn wrap(board: &str, w: u16, h: u16) -> Vec<String> {
    let width = usize::from(w.saturating_sub(1));
    if width == 0 {
        return Vec::new();
    }
    let mut lines = vec![String::new()];
    for word in board.split_whitespace() {
        let used = lines.last().unwrap().chars().count();
        if used > 0 && used + word.chars().count() + 1 > width {
            lines.push(String::new());
        }
        let line = lines.last_mut().unwrap();
        if !line.is_empty() {
            line.push(' ');
        }
        if word.chars().count() > width {
            line.extend(word.chars().take(width - 1));
            line.push('…');
        } else {
            line.push_str(word);
        }
    }
    lines.truncate(usize::from(h.saturating_sub(6)));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use bmux_tui::{buffer::Buffer, frame::Frame, geometry::Point};

    // Exercise the actual viewport, child clipping, header and footer bars,
    // not just unbounded Journey strings. Both orientations give 24x8 seats.
    fn split_maps(g: &Game, area: Rect, views: [super::super::View; 2]) -> [Vec<String>; 2] {
        use super::super::{LocalRect, draw, viewport};
        let mut buffer = Buffer::empty(area);
        let mut frame = Frame::new(&mut buffer);
        let mut cx = PaintCx::new(&mut frame);
        for (seat, view) in views.into_iter().enumerate() {
            let r = viewport(area, 2, seat);
            assert_eq!((r.width, r.height), (24, 8));
            cx.with_child(r.x.into(), r.y.into(), LocalRect::new(0, 0, 24, 8), |cx| {
                draw(cx, Rect::new(0, 0, 24, 8), g, seat, seat, view, true);
            });
        }
        std::array::from_fn(|seat| {
            let r = viewport(area, 2, seat);
            (0..8)
                .map(|y| {
                    let mut row = String::new();
                    for x in 0..24 {
                        row.push_str(
                            buffer
                                .get(Point::new(r.x + x, r.y + y))
                                .unwrap()
                                .symbol
                                .as_str(),
                        );
                    }
                    row.trim().to_owned()
                })
                .collect()
        })
    }

    fn detail(layer: Layer, guide: Guide) -> super::super::View {
        super::super::View {
            panel: super::super::Panel::Map,
            layer,
            guide,
            ..Default::default()
        }
    }

    #[test]
    fn minimum_split_explains_blank_layers_and_stacked_floors() {
        let mut g = crate::fresh(2);
        let p = g.players[1].pos;
        g.players[1].pos.y = world::roof(p).unwrap();
        let views = [
            detail(Layer::Below, Guide::Off),
            detail(Layer::Deck, Guide::Off),
        ];
        for area in [Rect::new(0, 0, 48, 8), Rect::new(0, 0, 24, 16)] {
            let [a, b] = split_maps(&g, area, views);
            assert!(a[6].contains("Q layer R trip"));
            assert!(b[6].contains("[ layer ] trip"));
            assert!(a[7].starts_with("F6 plan: Transit/Off"), "{a:?}");
            assert!(b[7].starts_with("ROOF plan: Transit/Off"), "{b:?}");
        }
        let start = g.players[0].pos;
        g.players[0].goal = Some(Pos { y: 0., ..start });
        let [a, _] = split_maps(
            &g,
            Rect::new(0, 0, 48, 8),
            [detail(Layer::Survey, Guide::Walk), views[1]],
        );
        assert!(a[4..6].join(" ").contains("F6 → F1"), "{a:?}");
        assert!(
            !a[7].contains("At destination") && !a[7].contains("N 0m"),
            "{a:?}"
        );
    }

    #[test]
    fn minimum_split_tracks_warning_cordon_and_reopening_on_each_slab() {
        let mut g = crate::fresh(2);
        let area = Rect::new(0, 0, 48, 8);
        let views = [
            detail(Layer::Below, Guide::Changes),
            detail(Layer::Deck, Guide::Changes),
        ];
        for (player, y) in g.players.iter_mut().zip([-4., 4.]) {
            player.pos = Pos::new(-88., y, -36.);
        }
        let below = "service/street/closure/-840/-40/-360";
        let deck = "service/street/closure/-840/40/-360";
        g.changes.insert(below.into(), 1);
        g.changes.insert(deck.into(), 541);
        let [a, b] = split_maps(&g, area, views);
        assert_eq!(a[7], "Closed Below East 4m");
        assert_eq!(b[7], "Warn Deck East 4m");
        assert!(b[4..6].join(" ").contains("C Boxcar fenced"), "{b:?}");
        g.changes.remove(below);
        g.changes.insert(deck.into(), 540);
        let saved: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        let [a, b] = split_maps(&saved, area, views);
        assert_eq!(b[7], "Closed Deck East 4m");
        assert!(!a[1..4].join("").contains('*'));
        assert!(b[1..4].join("").contains('*'));
        g.changes.remove(deck);
        let [a, b] = split_maps(&g, area, views);
        assert_eq!(a[7], "Jade WAIT · 0 incidents");
        assert_eq!(a[7], b[7]);
    }

    #[test]
    fn minimum_split_keeps_relief_and_north_edge_target_visible() {
        let mut g = crate::fresh(2);
        g.tick = 6 * ferry::LEG + 240;
        g.players[0].pos = ferry::landing();
        g.players[1].pos = Pos::new(4736., 0., 163.);
        let views = [detail(Layer::Survey, Guide::Changes); 2];
        let [a, b] = split_maps(&g, Rect::new(0, 0, 24, 16), views);
        assert_eq!(a[4], "Basin shut → West Pier");
        assert_eq!(a[7], "West Pier W 44m");
        assert!(b[1].contains('*'), "{b:?}");
        g.tick = 8 * ferry::LEG;
        let [a, _] = split_maps(&g, Rect::new(0, 0, 24, 16), views);
        assert!(!a.join(" ").contains("West Pier"));
    }

    #[test]
    fn sampled_layers_match_ground_and_deck_at_each_detail_zoom() {
        for scale in [2, 5, 10] {
            for layer in [Layer::Ground, Layer::Deck] {
                for (x, z) in [(0, 80), (4540, 240), (4780, 260), (0, 360)] {
                    let plate =
                        Plate::for_layer(x / scale - 8, -z / (2 * scale) - 4, 16, 8, scale, layer);
                    for (n, tile) in plate.tiles.iter().enumerate() {
                        let x = ((plate.left + n as i32 % plate.w) * scale) as f32;
                        let z = (-(plate.top + n as i32 / plate.w) * 2 * scale) as f32;
                        if tile.fixed {
                            assert!(matches!(tile.ink.ch, '▪' | '∩' | '╬'));
                        } else if let Some(ink) = surface(x, z, layer) {
                            assert_eq!(tile.ink.ch, ink.ch, "{layer:?} {scale}m {x},{z}");
                        }
                    }
                }
            }
        }
        assert_eq!(surface(0., 71., Layer::Ground).unwrap().ch, '░');
        assert_eq!(surface(4780., 263., Layer::Ground).unwrap().ch, '#');
        assert_eq!(surface(4750., 240., Layer::Ground).unwrap().ch, '≈');
    }

    #[test]
    fn upper_deck_and_canal_are_different_plates() {
        assert_eq!(surface(4544., 240., Layer::Deck).unwrap().ch, '╬');
        assert_ne!(surface(4544., 240., Layer::Ground).map(|i| i.ch), Some('╬'));
    }

    #[test]
    fn feet_distinguish_both_sides_of_the_same_span() {
        let mut p = Pos::new(4544., 0., 240.);
        p.y = world::height(p.x, p.z);
        assert!(layer_readout(p, 2).starts_with("Below deck"));
        p.y = world::drive_height(p.x, p.z, f32::MAX);
        assert!(layer_readout(p, 2).starts_with("On deck"));
        assert!(layer_readout(p, 240).starts_with("On deck"));
    }

    fn interact() -> crate::model::Input {
        crate::model::Input {
            action: 'e',
            ..Default::default()
        }
    }

    #[test]
    fn opposite_ridge_platforms_predict_the_next_two_real_calls() {
        let mut g = crate::fresh(2);
        g.tick = 0;
        for (id, side, direction) in [(0, 1., "East"), (1, -1., "West")] {
            g.players[id].pos = Pos::new(0., 0., side * 6.);
            let (target, board) = rail_board(&g, id, 0);
            assert!(
                board.contains(&format!("{direction} arrivals 60s 120s")),
                "{board}"
            );
            g.players[id].pos = target.unwrap();
            assert!(transit::prompt(&g, id).unwrap().contains("E board"));
            assert!(transit::ride(&mut g, id, interact()));
            let trip = journey(&g, id, id, Default::default(), None, 48, 17).unwrap();
            assert!(
                trip.lines
                    .join(" ")
                    .contains(if id == 0 { "E exit" } else { "Enter exit" })
            );
            assert!(trip.target.is_none() && trip.path.is_empty());
        }
    }

    #[test]
    fn split_riders_keep_their_own_bell_and_alight_prompts_after_reload() {
        let mut g = crate::fresh(2);
        g.tick = 0;
        let bay = buses::atlas::stops(0).next().unwrap().0;
        for id in 0..2 {
            g.players[id].pos = bay;
            assert!(buses::ride(&mut g, id, interact()));
            assert!(onboard(&g, id).is_some());
        }
        g.tick = 151;
        assert!(buses::ride(&mut g, 1, interact()));
        let mut loaded: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        let board = |g: &Game, id| {
            let j = journey(g, id, id, Default::default(), None, 42, 14).unwrap();
            assert!(j.path.is_empty() && j.target.is_none());
            let text = j.lines.join(" ");
            let (a, b) = super::super::rider_rows(&text, 42);
            assert!(a.chars().count() < 42 && !b.is_empty());
            assert_eq!(format!("{a} {b}"), text);
            text
        };
        assert!(board(&loaded, 0).contains("E request"));
        let requested = board(&loaded, 1);
        assert!(requested.contains("Requested") && requested.contains("Enter at stop"));
        assert!(requested.contains("/12") && requested.contains('+'));
        loaded.tick = 930;
        assert!(board(&loaded, 1).contains("Enter leave"));
        assert!(buses::ride(&mut loaded, 1, interact()));
        assert!(onboard(&loaded, 1).is_none());
        assert!(onboard(&loaded, 0).is_some());
    }

    #[test]
    fn ferry_diversion_and_restoration_track_real_gates_after_reload() {
        let mut g = crate::fresh(1);
        g.tick = 6 * ferry::LEG + 240;
        g.players[0].pos = ferry::landing();
        let (target, board) = ferry_board(&g, 0, 0);
        assert!(
            board.contains("West Pier") && board.contains("Basin Steps"),
            "{board}"
        );
        let west = target.unwrap();
        assert!(west.x < ferry::landing().x);
        let mut loaded: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        loaded.tick = 7 * ferry::LEG;
        assert_eq!(ferry_board(&loaded, 0, 0).0, Some(west));
        loaded.players[0].pos = west;
        assert!(ferry::prompt(&loaded, 0).unwrap().contains("E board"));
        assert!(ferry::ride(&mut loaded, 0, interact()));
        assert_eq!(onboard(&loaded, 0).unwrap().0, Guide::Ferry);
        loaded.tick = 8 * ferry::LEG;
        assert!(ferry::ride(&mut loaded, 0, interact()));
        assert_eq!(ferry_board(&loaded, 0, 0).0, Some(ferry::crane_quay()));
        loaded.players[0].pos = ferry::landing();
        assert_eq!(ferry_board(&loaded, 0, 0).0, Some(ferry::landing()));
    }

    #[test]
    fn turning_taxi_suppresses_walk_on_both_street_and_map() {
        let mut g = crate::fresh(1);
        g.players[0].pos = Pos::new(6.6, 0., 72.);
        g.changes.insert("service/street/walk".into(), 120);
        for (turn, open) in [(141, true), (142, false), (235, false), (236, true)] {
            g.changes.insert("service/street/cab".into(), turn);
            assert_eq!(crossing_open(&g), open);
            assert_eq!(
                crate::city::street_prompt(&g, 0).unwrap().contains("WALK"),
                open
            );
        }
    }

    #[test]
    fn regional_guide_uses_the_player_path_and_invalidates_on_closure() {
        let mut g = crate::fresh(2);
        let a = Pos::new(24., 0., 18.);
        let b = Pos::new(184., 0., 18.);
        g.players[0].pos = a;
        let v = super::super::View {
            guide: Guide::Walk,
            stairs: false,
            ..Default::default()
        };
        let trip = journey(&g, 0, 0, v, Some(("Ridge", b)), 40, 12).unwrap();
        assert_eq!(trip.path.last(), Some(&b));
        assert!(trip.hint.contains("via route"));
        let middle = trip.path[trip.path.len() / 2];
        let alternative = route(a, b, g.tick, true, &[middle]);
        assert!(!regional::blocked(&alternative, middle));
        assert_eq!(route(a, b, g.tick, true, &[]), trip.path);
    }

    #[test]
    fn directions_stop_before_corner_and_measure_both_legs() {
        let p = Pos::new(0., 0., 0.);
        let elbow = Pos::new(3., 0., 0.);
        assert_eq!(
            directions(p, &[p, elbow, Pos::new(3., 0., 4.)]),
            (elbow, 7.)
        );
    }

    #[test]
    fn same_column_is_not_a_step_free_transfer() {
        let mut p = Pos::new(4680., 0., 100.);
        p.y = world::height(p.x, p.z);
        let upper = Pos::new(p.x, world::drive_height(p.x, p.z, f32::MAX), p.z);
        assert!(upper.y > p.y + 2.);
        assert!(route(p, upper, 0, true, &[]).is_empty());
    }

    #[test]
    fn ferry_marks_move_with_snapshot_and_replay() {
        let mut g = crate::fresh(1);
        g.players[0].pos = ferry::landing();
        g.tick = 0;
        let start = ferry::fleet(g.tick).collect::<Vec<_>>();
        assert_eq!(start.len(), 3);
        g.tick = 720;
        assert!(
            ferry::fleet(g.tick)
                .zip(&start)
                .any(|(a, b)| a.dist(*b) > 1.)
        );
        g.tick = 0;
        assert_eq!(start, ferry::fleet(g.tick).collect::<Vec<_>>());
    }

    #[test]
    fn detour_and_restoration_follow_the_reloaded_incident() {
        let mut g = crate::fresh(1);
        let street = |z| Pos::new(2.9, world::height(2.9, z), z);
        let (p, q) = (street(32.), street(48.));
        let direct = route(p, q, 0, false, &[]);
        assert!(!direct.is_empty());
        g.changes.insert("service/street/site".into(), 40);
        g.changes.insert("service/street/incident".into(), 200);
        let mut loaded: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        let around = route(p, q, 0, false, &closures(&loaded));
        assert!(!around.is_empty() && around.iter().all(|a| a.dist(street(40.)) >= 4.));
        loaded.changes.remove("service/street/incident");
        assert_eq!(direct, route(p, q, 0, false, &closures(&loaded)));
    }

    #[test]
    fn snapshot_controls_closure_and_crossing() {
        let mut g = crate::fresh(1);
        g.changes.insert("service/street/site".into(), 40);
        g.changes.insert("service/street/incident".into(), 200);
        g.changes.insert("service/street/walk".into(), 46);
        assert_eq!(incident(&g).unwrap().z, 40.);
        assert!(crossing_open(&g));
        let saved: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        g.changes.remove("service/street/incident");
        g.changes.insert("service/street/walk".into(), 45);
        assert!(!crossing_open(&g));
        assert!(incident(&g).is_none());
        assert!(incident(&saved).is_some());
    }

    #[test]
    fn full_bus_reports_load_to_rider_and_queue_to_other_seat() {
        let mut g = crate::fresh(13);
        let bay = buses::atlas::stops(0).next().unwrap().0;
        for id in 0..13 {
            g.players[id].pos = bay;
            if id < 12 {
                assert!(buses::ride(&mut g, id, interact()));
            }
        }
        let v = super::super::View {
            guide: Guide::Bus,
            ..Default::default()
        };
        let rider = journey(&g, 0, 0, v, None, 40, 12).unwrap();
        let queue = journey(&g, 12, 1, v, None, 40, 12).unwrap();
        assert!(rider.lines.join(" ").contains("12/12"));
        assert!(queue.lines.join(" ").contains("Full · Enter queue"));
        assert!(queue.lines.join(" ").contains("last"));
        assert!(buses::ride(&mut g, 0, interact()));
        assert!(
            !journey(&g, 12, 1, v, None, 40, 12)
                .unwrap()
                .lines
                .join(" ")
                .contains("Full")
        );
    }

    #[test]
    fn split_capacity_delay_replay_matches_street_and_arrivals() {
        let mut samples = 0;
        let mut errors = [0usize; 3];
        for late in [false, true] {
            let (index, p, tick, close, delay, second) = buses::atlas::replay_call(late);
            for n in [1, 11, 12] {
                let mut g = crate::fresh(13);
                g.tick = tick;
                for i in 0..=12 {
                    g.players[i].pos = p;
                    if i < n {
                        assert!(buses::ride(&mut g, i, interact()));
                    }
                }
                let loaded: Game =
                    serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
                for snapshot in [&g, &loaded] {
                    let v = super::super::View {
                        guide: Guide::Bus,
                        ..Default::default()
                    };
                    let rider = journey(snapshot, 0, 0, v, None, 40, 12)
                        .unwrap()
                        .lines
                        .join(" ");
                    let curb = journey(snapshot, 12, 1, v, None, 40, 12)
                        .unwrap()
                        .lines
                        .join(" ");
                    let late_text = format!("+{}s", delay / 30);
                    let full = n == 12;
                    let (_, space) = buses::atlas::live_stops(snapshot).nth(index).unwrap();
                    errors[0] += usize::from(
                        space != Some(!full)
                            || !rider.contains(&format!("{n}/12"))
                            || !rider.contains(&late_text)
                            || curb.contains("Full · Enter queue") != full,
                    );
                    let mut blocks = Vec::new();
                    buses::blocks(snapshot, 12, &mut blocks);
                    let expected = if full { 0xff5946 } else { 0x7affbe };
                    errors[1] +=
                        usize::from(!blocks.iter().any(|b| {
                            b.color == expected && b.pos.dist(p) < 2.1 && b.size.y == 0.12
                        }));
                    let pair = format!("0s / {}s", second.div_ceil(30));
                    errors[2] += usize::from(!curb.contains(&pair) || !curb.contains(&late_text));
                    samples += 1;
                }
                g.tick = close;
                assert_eq!(buses::atlas::live_stops(&g).nth(index).unwrap().1, None);
                assert!(buses::ride(&mut g, 0, interact()));
                assert!(buses::atlas::onboard(&g, 0).unwrap().contains("Requested"));
                assert!(buses::atlas::onboard(&g, 12).is_none());
            }
        }
        println!("split snapshots={samples} HUD/street/arrival mismatches={errors:?}");
        assert_eq!(errors, [0; 3]);
    }

    #[test]
    fn split_changes_and_step_free_reopen_after_reload() {
        let mut g = crate::fresh(2);
        let a = Pos::new(7.7, 0., 32.);
        let b = Pos::new(7.7, 0., 48.);
        g.players[0].pos = a;
        g.players[0].goal = Some(b);
        let v = super::super::View {
            panel: crate::client::Panel::Map,
            guide: Guide::Walk,
            stairs: false,
            ..Default::default()
        };
        let walk = |g: &Game| journey(g, 0, 0, v, Some(("North", b)), 40, 12).unwrap();
        let normal = walk(&g).path;
        assert_eq!(normal.last(), Some(&b));
        let key = "service/street/closure/40/0/400";
        for (minute, closed) in [(569, false), (570, true), (960, true), (990, false)] {
            g.tick = (5 * 1440 + minute - 350) * 450;
            if closed {
                g.changes.insert(key.into(), 80);
            } else {
                g.changes.remove(key);
            }
            let saved: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
            let path = walk(&saved).path;
            assert_eq!(path.last(), Some(&b));
            assert_eq!(path != normal, closed);
            let changes = super::super::View {
                guide: Guide::Changes,
                ..v
            };
            let info = journey(&saved, 1, 1, changes, None, 40, 14).unwrap();
            let text = info.lines.join(" ");
            assert_eq!(text.contains('♪'), closed);
            assert_eq!(text.contains("incident(s)"), closed);
            assert_eq!(walk(&saved).path, path);
        }
        let stair = world::walk(Pos::new(14., world::height(14., 22.), 22.), 0., 0.5, 0);
        assert!(stair.y > 0.1);
        g.players[0].goal = Some(stair);
        let j = journey(&g, 0, 0, v, Some(("Stair", stair)), 40, 12).unwrap();
        assert!(!j.hint.contains("via route"));
        assert!(j.hint.contains("bearing only") || j.hint.starts_with("Exit only"));
        assert!(street_hint(&g, 0, 0, v).is_none());
    }

    #[test]
    fn bus_guide_uses_dispatch_board_and_fits_split_height() {
        let mut g = crate::fresh(1);
        g.players[0].pos = buses::lantern();
        let v = super::super::View {
            guide: Guide::Bus,
            ..Default::default()
        };
        let a = journey(&g, 0, 0, v, None, 48, 17).unwrap();
        assert_eq!(a.lines.join(" "), buses::board(g.tick, g.players[0].pos));
        assert!(a.lines.iter().all(|l| l.chars().count() < 48));
        assert!(journey(&g, 0, 0, v, None, 24, 8).unwrap().lines.len() <= 2);
    }

    fn rotated_house() -> (Pos, f32) {
        let mut found = None;
        world::buildings(-2000., -1600., 2000., 1600., |p, _, _| {
            if found.is_none()
                && let Some((center, yaw, sx, sz)) = world::building_pose(p)
                && (sx - sz).abs() > 0.1
                && yaw.sin().abs() > 0.65
                && yaw.cos().abs() > 0.3
            {
                found = Some((center, yaw));
            }
        });
        found.expect("a surveyed diagonal frontage")
    }

    fn capture(g: &Game, r: Rect, zoom: usize) -> String {
        let mut buffer = Buffer::empty(r);
        let mut frame = Frame::new(&mut buffer);
        let view = super::super::View {
            panel: super::super::Panel::Map,
            atlas_zoom: zoom,
            ..Default::default()
        };
        super::super::draw(&mut PaintCx::new(&mut frame), r, g, 0, 0, view, true);
        let mut text = String::new();
        for y in 0..r.height {
            for x in 0..r.width {
                text.push_str(buffer.get(Point::new(x, y)).unwrap().symbol.as_str());
            }
            text.push('\n');
        }
        text
    }

    #[test]
    fn landmark_entries_and_courts_are_surveyed() {
        for (name, center, ..) in world::landmarks() {
            let floor = world::AtlasFloor::at(center).unwrap();
            let (x, y) = project(center, 2);
            let mut plate = Plate::new(x - 48, y - 24, 96, 48, 2);
            assert!(plate.labels.iter().any(|l| l.text == name));
            let door = plate.xy(floor.entry());
            assert_eq!(plate.at(door).unwrap().ink.ch, 'X', "{name}");
            if let Some((u, v, ..)) = floor.court() {
                let at = plate.xy(floor.point(u, v));
                assert_ne!(plate.at(at).unwrap().ink.fg, ROOF, "{name}");
            }
        }
    }

    #[test]
    fn rotated_floor_and_survey_agree() {
        use super::super::{DIR, Floor, navigation};
        let (center, yaw) = rotated_house();
        let mut g = crate::fresh(1);
        g.players[0].pos = center;
        g.players[0].yaw = yaw;
        let f = Floor::at(center).unwrap();
        // Use the real approach rather than assuming the centre of a
        // rotated home is free or that its entrance is centred.
        let door = f.local(f.entry());
        g.players[0].pos = f.point(door.x, door.z + 1.);
        let exit = navigation(&g, 0, Some(f), false, None).unwrap().1.unwrap();
        let d = Pos::new(exit.x - center.x, 0., exit.z - center.z).unrotated(yaw, 0., 0.);
        assert!((d.x - door.x).abs() < 0.001 && d.z < door.z);
        assert!((door.z + f.size().1 / 2.).abs() < 0.001);
        g.players[0].pos = center;
        let local = f.local(f.point(9., -4.));
        assert!((local.x - 9.).abs() < 0.001 && (local.z + 4.).abs() < 0.001);
        let text = capture(&g, Rect::new(0, 0, 81, 28), 0);
        assert!(
            text.contains(&format!("{} up", DIR[compass(yaw)])),
            "{text}"
        );
        assert_eq!(text.lines().nth(13).unwrap().chars().nth(40), Some('↑'));
        let plan = text.lines().skip(1).take(25).collect::<String>();
        assert!(
            plan.contains('X') && plan.contains('#') && plan.contains('·'),
            "{text}"
        );
        let (x, y) = project(center, 2);
        let mut plate = Plate::new(x - 10, y - 6, 21, 13, 2);
        let mut different = false;
        for j in -4..=4 {
            for i in -8..=8 {
                let q = Pos::new(((x + i) * 2) as f32, center.y, (-(y + j) * 4) as f32);
                let inside = world::building_pose(q).is_some_and(|(c, ..)| c == center);
                let delta = Pos::new(q.x - center.x, 0., q.z - center.z);
                if delta.dist(Pos::default()) > (f.size().0 * 0.5).hypot(f.size().1 * 0.5) {
                    continue;
                }
                different |= inside
                    != (delta.x.abs() <= f.size().0 * 0.5 && delta.z.abs() <= f.size().1 * 0.5);
                let at = plate.xy(q);
                assert_eq!(plate.at(at).unwrap().ink.fg == ROOF, inside, "{q:?}");
            }
        }
        assert!(different);
    }
    #[test]
    #[ignore = "writes BMUX map captures under target/"]
    fn write_atlas_captures() -> std::io::Result<()> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        std::fs::create_dir_all(&dir)?;
        let mut g = crate::fresh(1);
        let (center, yaw) = rotated_house();
        for (name, p, heading, zoom) in [
            ("overview", Pos::default(), 0., 5),
            ("close", Pos::new(24., 0., 14.), std::f32::consts::PI, 0),
            ("rotated", center, yaw, 1),
            ("interior", center, yaw, 0),
        ] {
            g.players[0].pos = p;
            g.players[0].yaw = heading;
            let text = capture(&g, Rect::new(0, 0, 144, 56), zoom);
            let path = dir.join(format!("atlas-{name}.txt"));
            std::fs::write(&path, text)?;
            println!("{}", path.display());
        }
        Ok(())
    }
    #[test]
    fn shaded_land_uses_and_roof_terraces() {
        let sample = |x, z, dx| illustration::relief(x, z, world::height(x, z), dx, 0., 2.).bg;
        let park = sample(-80., 400., 0.);
        let bed = sample(4750., 240., 0.);
        assert!(matches!(park,Rgb(r,g,b) if g>r && g>b));
        assert!(matches!(bed,Rgb(r,g,b) if b>r && b>g));
        assert_ne!(sample(-80., 400., 0.3), sample(-80., 400., -0.3));
        let (_, center, ..) = world::landmarks()
            .into_iter()
            .find(|l| l.0 == "Tidal Crown")
            .unwrap();
        let f = world::AtlasFloor::at(center).unwrap();
        let (x, y) = project(center, 2);
        let mut plate = Plate::new(x - 30, y - 16, 60, 32, 2);
        let mut roof = |u| {
            let at = plate.xy(f.point(u, 0.));
            let ink = plate.at(at).unwrap().ink;
            assert_eq!(ink.fg, ROOF);
            ink.bg
        };
        let colors = [roof(8.), roof(24.), roof(34.)];
        assert!(colors[0] != colors[1] && colors[1] != colors[2]);
    }

    #[test]
    fn pocket_board_and_activity_labels_survive_clipping() {
        assert_eq!(wrap("Conservatory → quay", 8, 8), ["Conser…", "→ quay"]);
        assert!(wrap("North", 1, 8).is_empty());
        let plate = Plate::new(0, -10, 24, 12, 2);
        assert!(
            plate
                .labels
                .iter()
                .any(|l| l.text == "First Rise Bakery" && l.rank == 1)
        );
        let mut selected = [detail(Layer::Survey, Guide::Plan); 2];
        let mut g2 = crate::fresh(2);
        g2.players[0].pos = Pos::new(24., 0., 14.);
        selected[0].stop = Guide::Plan.destinations();
        selected[1].stop = Guide::Plan.destinations() - 1;
        g2.players[1].pos = Pos::new(504., 0., 14.);
        let [a, b] = split_maps(&g2, Rect::new(0, 0, 48, 8), selected);
        assert!(a[4..6].join(" ").contains("First Rise Bakery"), "{a:?}");
        assert!(b[4..6].join(" ").contains("Rooftop Market"), "{b:?}");
    }

    #[test]
    fn capture_survey() {
        let mut g = crate::fresh(1);
        g.players[0].pos = Pos::new(24., 0., 14.);
        g.players[0].goal = Some(Pos::new(350., 0., 20.));
        let r = Rect::new(0, 0, 100, 30);
        for scale in [2, 10, 40, 160] {
            let mut buffer = Buffer::empty(r);
            let start = std::time::Instant::now();
            {
                let mut frame = Frame::new(&mut buffer);
                draw(&mut PaintCx::new(&mut frame), r, &g, 0, 0, scale, None);
            }
            let cold = start.elapsed();
            let mut text = String::new();
            for y in 0..r.height {
                for x in 0..r.width {
                    text.push_str(buffer.get(Point::new(x, y)).unwrap().symbol.as_str());
                }
                text.push('\n');
            }
            assert!(text.contains('*') && text.contains('↓') && text.contains('T'));
            if scale == 2 {
                assert!(
                    text.contains("Salt Exchange") && text.contains("First Rise Bakery"),
                    "{text}"
                );
            }
            if scale == 10 {
                assert!(text.contains("Lantern Drive"), "{text}");
            }
            let start = std::time::Instant::now();
            {
                let mut frame = Frame::new(&mut buffer);
                draw(&mut PaintCx::new(&mut frame), r, &g, 0, 0, scale, None);
            }
            println!(
                "{scale}m/col · build+paint {cold:?} · cached paint {:?}\n{text}",
                start.elapsed()
            );
        }
    }
    #[test]
    fn only_the_active_sheet_can_pan_without_recentring() {
        let mut sheets = Sheets::default();
        let size = (15, 7);
        sheets.select(0, (0, 0), size, 10, Layer::Survey);
        let first = sheets.active[0].clone().unwrap();
        sheets.select(1, (0, 0), size, 10, Layer::Survey);
        assert!(std::rc::Rc::ptr_eq(
            &first,
            sheets.active[1].as_ref().unwrap()
        ));
        assert!(std::ptr::eq(
            &*first,
            sheets.select(0, (1, 1), size, 10, Layer::Survey)
        ));
        sheets.select(0, (0, 0), size, 10, Layer::Deck);
        let rebuilt = sheets.select(0, (1, 1), size, 10, Layer::Survey);
        assert_eq!((rebuilt.left, rebuilt.top), (-7, -3));
        assert_eq!(rebuilt.layer, Layer::Survey);
        let resized = sheets.select(0, (0, 0), (32, 13), 10, Layer::Survey);
        assert_eq!((resized.w, resized.h), (48, 21));
        assert_eq!(sheets.select(0, (0, 0), size, 2, Layer::Survey).scale, 2);
    }

    #[test]
    fn hud_map_round_trip_reuses_only_static_ink() {
        let mut g = crate::fresh(2);
        g.players[0].pos = Pos::new(24., 0., 14.);
        g.players[1].pos = g.players[0].pos;
        let paint = |g: &Game, local, r: Rect, scale| {
            let mut buffer = Buffer::empty(r);
            {
                let mut frame = Frame::new(&mut buffer);
                draw(
                    &mut PaintCx::new(&mut frame),
                    r,
                    g,
                    local,
                    local,
                    scale,
                    None,
                );
            }
            buffer
        };
        let hud = Rect::new(0, 0, 15, 7);
        let full = Rect::new(0, 0, 48, 16);
        CACHE.with_borrow_mut(|c| *c = Sheets::default());
        let before = paint(&g, 0, hud, 10);
        let original = CACHE.with_borrow(|c| c.active[0].clone().unwrap());
        paint(&g, 0, full, 2);
        g.tick += 317;
        g.players[0].yaw += std::f32::consts::PI;
        g.players[0].goal = Some(Pos::new(60., 0., 14.));
        let restored = paint(&g, 0, hud, 10);
        assert_ne!(before, restored);
        let split = paint(&g, 1, hud, 10);
        CACHE.with_borrow_mut(|c| {
            for sheet in &c.active {
                assert!(std::rc::Rc::ptr_eq(&original, sheet.as_ref().unwrap()));
            }
            *c = Sheets::default();
        });
        assert_eq!(restored, paint(&g, 0, hud, 10));
        CACHE.with_borrow_mut(|c| *c = Sheets::default());
        assert_eq!(split, paint(&g, 1, hud, 10));
    }

    #[test]
    fn stream_matches_cold_sheet_across_old_edges() {
        for layer in [Layer::Survey, Layer::Ground, Layer::Below, Layer::Deck] {
            let before = Plate::for_layer(-505, 195, 24, 9, 10, layer);
            let moved = Plate::stream(-516, 201, 24, 9, 10, layer, Some(&before));
            let cold = Plate::for_layer(-516, 201, 24, 9, 10, layer);
            assert_eq!(moved.base, cold.base);
            assert!(
                moved
                    .tiles
                    .iter()
                    .zip(&cold.tiles)
                    .all(|(a, b)| a.ink == b.ink && a.fixed == b.fixed && a.links == b.links)
            );
        }
    }
    #[test]
    fn outer_cities_ocean_and_edge_are_on_the_sheet() {
        for (name, x, z) in world::ATLAS_CITIES {
            let p = Pos::new(x, world::height(x, z), z);
            let (i, j) = project(p, 10);
            let plate = Plate::new(i - 12, j - 4, 24, 8, 10);
            assert!(
                plate
                    .labels
                    .iter()
                    .any(|l| l.text == name && l.at == plate.xy(p))
            );
            assert!(regional::activities().contains(&(name, p)));
            assert_ne!(plate.sample(i, j).unwrap().1, levels::EMPTY);
            assert!(surface(x, z, Layer::Ground).is_some());
        }
        for (x, z) in [(-10000., 9000.), (10000., -9000.)] {
            assert!(world::on_sheet(x, z));
            assert!(surface(x * 1.001, z, Layer::Ground).is_none());
            assert_eq!(
                illustration::relief(x, z * 1.001, 0., 0., 0., 10.),
                levels::EMPTY
            );
        }
        let sea = illustration::relief(9000., 0., -36., 0., 0., 10.);
        assert_eq!(sea.bg, Rgb(18, 54, 82));
        assert!(!world::atlas_sea(6720., 4350., 86.));
        assert!(!world::atlas_sea(4750., 240., -9.));
    }
    #[test]
    fn surveyed_tracks_follow_actual_mid_leg_positions() {
        let mut plate = Plate::new(-2400, -12, 240, 24, 2);
        for run in RAIL.iter().filter(|run| run.bounds.x1 < -3900.) {
            let q = run.samples[run.samples.len() / 2];
            let at = plate.xy(q);
            assert_eq!(plate.at(at).unwrap().ink.ch, '═');
            if q.z.abs() > 8. {
                let chord = plate.xy(Pos { z: 0., ..q });
                assert_ne!(plate.at(chord).unwrap().ink.ch, '═');
            }
        }
    }

    #[test]
    fn neighborhoods_are_indexed_and_projected() {
        let mut g = crate::fresh(1);
        g.players[0].pos = Pos::default();
        let text = capture(&g, Rect::new(0, 0, 144, 56), 4);
        let plate = Plate::new(-72, -28, 144, 56, 40);
        for &(name, x, z) in world::quarter_centers() {
            let at = plate.xy(Pos::new(x, 0., z));
            if !(0..plate.w).contains(&at.0) || !(0..plate.h).contains(&at.1) {
                continue;
            }
            assert!(plate.labels.iter().any(|l| l.text == name && l.at == at));
            assert!(text.contains(name), "{name}");
        }
    }
    #[test]
    fn road_links_follow_only_the_survey() {
        let mut plate = Plate::new(-100, -80, 200, 160, 10);
        for (_, route) in world::road_routes() {
            for &p in route {
                let at = plate.xy(p);
                if let Some(t) = plate.at(at) {
                    assert!(t.fixed, "missing surveyed road at {p:?}");
                }
            }
        }
        for y in 0..plate.h {
            for x in 0..plate.w {
                let (wx, wz) = (
                    ((x + plate.left) * plate.scale) as f32,
                    (-(y + plate.top) * 2 * plate.scale) as f32,
                );
                let t = plate.at((x, y)).unwrap();
                if t.links != 0 {
                    assert!(
                        world::road_distance(wx, wz) <= 2.5 * plate.scale as f32,
                        "unsurveyed road at {wx},{wz}"
                    );
                }
            }
        }
        assert!(plate.contains(-98, -79, 200, 160, 10));
        assert!(!plate.contains(-98, -79, 200, 160, 20));
    }
}
