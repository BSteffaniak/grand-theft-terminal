//! Static silhouettes between the individual elevations and the terrain horizon.
//! Split seats share a bounded cache of pages built from surveyed lots and roads.
use super::*;
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, LazyLock, Mutex, OnceLock},
};

pub(super) const DETAIL: f32 = 1050.;
const REACH: f32 = 3400.;
const BAND: f32 = 240.;

pub(super) fn detail_radius(h: House) -> f32 {
    if h.modern() {
        // Beyond the street elevations, only the pavilion changes at this
        // handoff. Its span scales with the lot, not the tower height. Keep
        // the 392 m minimum and give wide roofs more time in full section.
        // Both skyline traversal and the cache use this same centre radius.
        (392. + 6. * (h.w().max(h.d()) - 24.).max(0.)).min(DETAIL)
    } else {
        (340. + h.floors as f32 * 52.).min(DETAIL)
    }
}

// The last landmark sections are view-independent beyond the tower fins
// (950 m). Keep them through the renderer's far plane: the former 4 km cut
// could remove an entire tower while still in view from the high divide.
pub(super) fn landmarks(eye: Pos, out: &mut Vec<Block>) {
    const STATIC: f32 = 1000.;
    static PROFILES: LazyLock<Vec<(House, Vec<Block>)>> = LazyLock::new(|| {
        sites()
            .iter()
            .map(|&h| {
                let mut blocks = Vec::new();
                monuments::emit(h, h.point(0., h.c.y, -h.d() * 0.5 - STATIC), &mut blocks);
                (h, blocks)
            })
            .collect()
    });
    for (h, profile) in PROFILES.iter() {
        let d = h.distance_to_edge(eye);
        if d >= STATIC {
            out.extend_from_slice(profile);
        } else if d >= 110. {
            monuments::emit(*h, eye, out);
        }
    }
}

struct Mass {
    block: Block,
    roof: Option<Block>,
}

struct Lot {
    house: &'static House,
    start: f32,
    end: f32,
    model: OnceLock<Mass>,
}

fn horizon(h: House) -> f32 {
    REACH - 700. + (h.seed % 700) as f32 + (h.floors.min(10) as f32 * 45.)
}

// Sloped roof sheets carry most of their rise on the local X axis.
fn peak(b: &Block) -> f32 {
    let (s, c) = b.roll.sin_cos();
    let (p, q) = b.pitch.sin_cos();
    b.pos.y + 0.5 * ((s.abs() * b.size.x + c.abs() * b.size.y) * q.abs() + p.abs() * b.size.z)
}

fn mass(h: House, start: f32, parts: &mut Vec<Block>) -> Mass {
    // Sample the actual last elevation once. This includes address variants,
    // quarter overrides and the occupied terrace above the last floor.
    parts.clear();
    if h.modern() {
        frontages::emit(h, h.point(0., h.c.y, -start), parts);
    } else {
        architecture::silhouette(h, parts);
    }
    let deck = h.y(h.floors);
    let ridge = parts.iter().map(peak).fold(deck, f32::max);
    // Keep the largest shaped section (including its orientation and offset).
    // For sheet-built roofs use a single transverse ridge instead of a flat box.
    let area = |b: &Block| b.size.x * b.size.z;
    let mut roof = parts
        .iter()
        .filter(|b| b.shape != Shape::Box && b.pos.y > deck)
        .max_by(|a, b| area(a).total_cmp(&area(b)))
        .copied();
    let eaves = if let Some(b) = &roof {
        (b.pos.y - b.size.y * 0.5).max(deck)
    } else if h.modern() {
        let mut cap = Block::new(h.c, h.d() + 1., 1., h.w() + 1., parts.last().unwrap().color)
            .shaped(Shape::Hip);
        cap.yaw = h.yaw + std::f32::consts::FRAC_PI_2;
        roof = Some(cap);
        // The upright end screens terminate at the spring line.
        parts
            .iter()
            .filter(|b| b.pos.y > deck && b.pos.y - b.size.y * 0.5 <= deck && b.roll == 0.)
            .map(peak)
            .fold(deck, f32::max)
    } else {
        ridge
    };
    if let Some(cap) = &mut roof {
        cap.size.y = ridge - eaves;
        cap.pos.y = (ridge + eaves) * 0.5;
    }
    let foot = h.c.y - 3.;
    let mut block = Block::new(
        Pos::new(h.c.x, (foot + eaves) * 0.5, h.c.z),
        h.w(),
        eaves - foot,
        h.d(),
        parts[0].color,
    );
    block.yaw = h.yaw;
    Mass { block, roof }
}

// One page covers four settlement cells per axis. Only chord endpoints are
// indexed globally; grading strips and assembling roofs happen on demand.
const PAGE: i32 = 4;
const METRES: f32 = PAGE as f32 * 80.;
const BUDGET: usize = 5000;
type Key = (i32, i32);
fn page(v: f32) -> i32 {
    cell(v).div_euclid(PAGE)
}

#[derive(Default)]
struct Page {
    city: Vec<Lot>,
    roads: Vec<(&'static (Pos, Pos), OnceLock<Block>)>,
}
impl Page {
    fn len(&self) -> usize {
        self.city.len() + self.roads.len()
    }
    fn load(key: Key) -> Self {
        let mut result = Self::default();
        let cells = |k: i32| {
            (k * PAGE).max(settlement::CELLS.start)..((k + 1) * PAGE).min(settlement::CELLS.end)
        };
        for i in cells(key.0) {
            for j in cells(key.1) {
                for house in settlement::lots(i, j) {
                    if house.landmark().is_none() {
                        result.city.push(Lot {
                            house,
                            start: detail_radius(*house),
                            end: horizon(*house),
                            model: OnceLock::new(),
                        });
                    }
                }
            }
        }
        if let Some(chords) = CHORDS.get(&key) {
            result
                .roads
                .extend(chords.iter().map(|pair| (pair, OnceLock::new())));
        }
        result
    }
}

type View = Arc<[Arc<Page>]>;
type Snapshot = (Vec<Key>, View);

thread_local! {
    // The presenter alternates two seats on one thread. A regional view can
    // exceed the shared FIFO by itself, so retain two independently capped
    // surveys, never clipped blocks. Count even shared pages against each cap.
    static RECENT: std::cell::RefCell<VecDeque<Snapshot>> = const { std::cell::RefCell::new(VecDeque::new()) };
}

#[derive(Default)]
struct Cache {
    pages: HashMap<Key, Arc<Page>>,
    order: VecDeque<Key>,
    views: VecDeque<Snapshot>,
    entries: usize,
    evictions: u64,
}
impl Cache {
    fn render_view(shared: &Mutex<Self>, keys: Vec<Key>) -> View {
        RECENT.with_borrow_mut(|recent| {
            if let Some(i) = recent.iter().position(|(old, _)| *old == keys) {
                recent.swap(0, i);
                return recent[0].1.clone();
            }
            // A moving seat usually changes just a few fringe keys. Recover
            // evicted pages from either survey before rebuilding geometry.
            let pages = Self::snapshot(shared, &keys, |key| {
                recent
                    .iter()
                    .find_map(|(old, pages)| old.binary_search(&key).ok().map(|i| pages[i].clone()))
                    .unwrap_or_else(|| Arc::new(Page::load(key)))
            });
            if pages.len() <= 1024 && pages.iter().map(|p| p.len()).sum::<usize>() <= 2 * BUDGET {
                if recent.len() == 2 {
                    recent.pop_back();
                }
                recent.push_front((keys, pages.clone()));
            }
            pages
        })
    }

    fn snapshot(
        shared: &Mutex<Self>,
        keys: &[Key],
        mut load: impl FnMut(Key) -> Arc<Page>,
    ) -> View {
        debug_assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
        // Declare before the guard so evicted geometry is freed after unlock.
        let mut retired = Vec::new();
        let mut old_views = VecDeque::new();
        let Ok(mut cache) = shared.try_lock() else {
            // Another seat is publishing. Reuse only exact page matches;
            // fill gaps locally in the new view's traversal order.
            return keys.iter().copied().map(load).collect();
        };
        // Split seats often revisit exactly the same ordered page list even
        // while moving. Never reuse eye-dependent visibility or clipping.
        if let Some((_, pages)) = cache.views.iter().find(|(old, _)| old.as_slice() == keys) {
            return pages.clone();
        }
        let mut slots: Vec<_> = keys.iter().map(|k| cache.pages.get(k).cloned()).collect();
        if slots.iter().any(Option::is_none) {
            let generation = cache.evictions;
            drop(cache);
            let mut missing = Vec::new();
            for (index, slot) in slots.iter_mut().enumerate() {
                if slot.is_none() {
                    missing.push(index);
                    *slot = Some(load(keys[index]));
                }
            }
            // All slots are ready. Publishing is optional, drawing is not.
            let Ok(publisher) = shared.try_lock() else {
                return slots.into_iter().map(Option::unwrap).collect();
            };
            cache = publisher;
            // Reconcile only misses unless another seat evicted a hit during load.
            if generation != cache.evictions {
                missing = (0..keys.len()).collect();
            }
            // Walk the FIFO only once, protecting the entire ordered view.
            let mut remaining = cache.order.len();
            for index in missing {
                let key = keys[index];
                if let Some(existing) = cache.pages.get(&key) {
                    slots[index] = Some(existing.clone());
                    continue;
                }
                let page = slots[index].as_ref().unwrap();
                while cache.entries + page.len() >= BUDGET || cache.pages.len() >= 1024 {
                    if remaining == 0 {
                        // Oversized view: draw every page, but don't pin overflow.
                        drop(cache);
                        return slots.into_iter().map(Option::unwrap).collect();
                    }
                    remaining -= 1;
                    let old = cache.order.pop_front().unwrap();
                    if keys.binary_search(&old).is_ok() {
                        cache.order.push_back(old);
                    } else {
                        cache.evictions += 1;
                        old_views.append(&mut cache.views);
                        let evicted = cache.pages.remove(&old).unwrap();
                        cache.entries -= evicted.len();
                        retired.push(evicted);
                    }
                }
                cache.entries += page.len();
                cache.pages.insert(key, page.clone());
                cache.order.push_back(key);
            }
        }
        let pages: View = slots.into_iter().map(Option::unwrap).collect();
        if cache.views.len() == 4 {
            old_views.push_back(cache.views.pop_front().unwrap());
        }
        cache.views.push_back((keys.to_vec(), pages.clone()));
        pages
    }
}
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);

// The renderer lays nine 40m tiles across. Clip to that same square, not a
// player-centred circle which would draw asphalt across the detailed corners.
const EDGE: f32 = 180.;
type Chords = HashMap<Key, Vec<(Pos, Pos)>>;
static CHORDS: LazyLock<Chords> = LazyLock::new(|| {
    let mut strips = Chords::new();
    for (_, route) in road_routes() {
        let Some(&first) = route.first() else {
            continue;
        };
        let mut a = first;
        for (i, &p) in route.iter().enumerate().skip(1) {
            let run = a.dist(p);
            if run < 1. {
                continue;
            }
            // Keep long chords on straights, shorten them in bends before
            // they can cut through frontage lots. The survey spacing is ~3m.
            if run < 68. && i + 1 < route.len() {
                let next = route[i + 1];
                let dx = next.x - p.x;
                let dz = next.z - p.z;
                let cross = (p.x - a.x) * dz - (p.z - a.z) * dx;
                if cross.abs() < 7. * dx.hypot(dz) || run < 16. {
                    continue;
                }
            }
            let key = (page((a.x + p.x) * 0.5), page((a.z + p.z) * 0.5));
            strips.entry(key).or_default().push((a, p));
            a = p;
        }
    }
    strips
});

fn strip(mut a: Pos, mut b: Pos) -> Block {
    let run = a.dist(b);
    a.y = height(a.x, a.z);
    b.y = height(b.x, b.z);
    let dy = b.y - a.y;
    let mut strip = Block::new(
        Pos::new(
            (a.x + b.x) * 0.5,
            (a.y + b.y) * 0.5 - 0.33,
            (a.z + b.z) * 0.5,
        ),
        13.,
        1.2,
        run.hypot(dy) + 2.,
        0x464e59,
    );
    strip.pitch = dy.atan2(run);
    strip.yaw = (b.x - a.x).atan2(b.z - a.z);
    strip
}

pub(super) fn emit(eye: Pos, out: &mut Vec<Block>) {
    draw(&Cache::render_view(&CACHE, visible_keys(eye)), eye, out);
}

fn draw(pages: &[Arc<Page>], eye: Pos, out: &mut Vec<Block>) {
    let tile = |v: f32| (v / 40.).floor() * 40. + 20.;
    let (cx, cz) = (tile(eye.x), tile(eye.z));
    let mut parts = Vec::new();
    for page in pages {
        emit_page(page, eye, cx, cz, &mut parts, out);
    }
}

fn visible_keys(eye: Pos) -> Vec<Key> {
    // Tallest ordinary lots extend up to 450 m beyond REACH. Test the
    // page rectangle, not its centre, including negative edge cells.
    const LIMIT: f32 = REACH + 450.;
    let span = |v| page(v - LIMIT)..=page(v + LIMIT);
    let gap =
        |v: f32, i: i32| (v - (i as f32 + 0.5) * METRES).abs().max(METRES * 0.5) - METRES * 0.5;
    let mut keys = Vec::with_capacity(span(eye.x).count() * span(eye.z).count());
    for i in span(eye.x) {
        for j in span(eye.z) {
            let distance = gap(eye.x, i).hypot(gap(eye.z, j));
            if distance > LIMIT {
                continue;
            }
            keys.push((i, j));
        }
    }
    keys
}
fn emit_page(p: &Page, eye: Pos, cx: f32, cz: f32, parts: &mut Vec<Block>, out: &mut Vec<Block>) {
    for m in &p.city {
        let x = m.house.c.x - eye.x;
        let z = m.house.c.z - eye.z;
        let d2 = x * x + z * z;
        // Use the same hypot as skyline at the inclusive boundary, not a
        // separately rounded squared comparison. Reject distant lots cheaply.
        if d2 >= m.end * m.end {
            continue;
        }
        let d = if d2 > (m.start + BAND).powi(2) {
            m.start + BAND
        } else {
            x.hypot(z)
        };
        if d < m.start {
            continue;
        }
        let model = m.model.get_or_init(|| mass(*m.house, m.start, parts));
        emit_mass(model, m.start, d, out);
    }
    for (pair, graded) in &p.roads {
        let (a, b) = **pair;
        let x = (a.x + b.x) * 0.5 - cx;
        let z = (a.z + b.z) * 0.5 - cz;
        if x * x + z * z > REACH * REACH {
            continue;
        }
        let road = *graded.get_or_init(|| strip(a, b));
        emit_road(road, x, z, out);
    }
}

fn emit_mass(model: &Mass, start: f32, d: f32, out: &mut Vec<Block>) {
    let mut body = model.block;
    if let Some(mut roof) = model.roof {
        // Converge on one volume halfway between eaves and ridge. Only
        // a narrow annulus pays for a second block; no abrupt roof loss.
        let fold = ((d - start) / BAND).min(1.);
        let lift = roof.size.y * 0.5 * fold;
        body.size.y += lift;
        body.pos.y += lift * 0.5;
        roof.size.y *= 1. - fold;
        if roof.size.y > 0.01 {
            out.push(roof);
        }
    }
    out.push(body);
}

fn emit_road(road: Block, x: f32, z: f32, out: &mut Vec<Block>) {
    let range = x.abs().max(z.abs());
    if range > EDGE + road.size.z * 0.5 {
        out.push(road);
        return;
    }
    if range < EDGE - road.size.z * 0.5 {
        return;
    }
    let axis = Pos::new(0., 0., 1.).rotated(road.yaw, road.pitch, 0.);
    // Intersect the segment with both tile-square slabs. Only the two
    // disjoint tails outside that interval belong to the horizon.
    let half = road.size.z * 0.5;
    let mut lo = -half;
    let mut hi = half;
    for (p, v) in [(x, axis.x), (z, axis.z)] {
        if v.abs() < 0.0001 {
            if p.abs() > EDGE {
                lo = half;
            }
        } else {
            let a = (-EDGE - p) / v;
            let b = (EDGE - p) / v;
            lo = lo.max(a.min(b));
            hi = hi.min(a.max(b));
        }
    }
    if lo >= hi {
        out.push(road);
        return;
    }
    for (a, b) in [(-half, lo), (hi, half)] {
        if b - a > 0.1 {
            let mut cut = road;
            let shift = (a + b) * 0.5;
            cut.pos.x += axis.x * shift;
            cut.pos.y += axis.y * shift;
            cut.pos.z += axis.z * shift;
            cut.size.z = b - a;
            out.push(cut);
        }
    }
}

#[cfg(test)]
fn eager(eye: Pos) -> Vec<Block> {
    // Reference traversal evaluates every profile and grade before testing range.
    let mut out = Vec::new();
    let mut parts = Vec::new();
    let tile = |v: f32| (v / 40.).floor() * 40. + 20.;
    for (i, j) in visible_keys(eye) {
        for x in i * PAGE..(i + 1) * PAGE {
            for z in j * PAGE..(j + 1) * PAGE {
                for &h in settlement::lots(x, z) {
                    if h.landmark().is_some() {
                        continue;
                    }
                    let start = detail_radius(h);
                    let model = mass(h, start, &mut parts);
                    let dx = model.block.pos.x - eye.x;
                    let dz = model.block.pos.z - eye.z;
                    let squared = dx * dx + dz * dz;
                    if squared >= horizon(h).powi(2) {
                        continue;
                    }
                    let d = if squared > (start + BAND).powi(2) {
                        start + BAND
                    } else {
                        dx.hypot(dz)
                    };
                    if d >= start {
                        emit_mass(&model, start, d, &mut out);
                    }
                }
            }
        }
        if let Some(chords) = CHORDS.get(&(i, j)) {
            for &(a, b) in chords {
                let road = strip(a, b);
                let x = road.pos.x - tile(eye.x);
                let z = road.pos.z - tile(eye.z);
                if x * x + z * z <= REACH * REACH {
                    emit_road(road, x, z, &mut out);
                }
            }
        }
    }
    out
}

#[cfg(test)]
fn assert_ordered(actual: &[Block], expected: &[Block]) {
    let bits = |b: &Block| {
        (
            b.shape,
            b.color,
            b.wheel,
            [
                b.pos.x, b.pos.y, b.pos.z, b.size.x, b.size.y, b.size.z, b.yaw, b.pitch, b.roll,
            ]
            .map(f32::to_bits),
        )
    };
    assert_eq!(actual.len(), expected.len());
    for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(bits(a), bits(b), "block {i}");
    }
}

#[test]
fn cold_and_reused_views_match_eager_block_order() {
    let cache = Mutex::new(Cache::default());
    for eye in [
        Pos::new(-320.01, 0., -40.01),
        Pos::new(-320., 0., -40.),
        sites()[0].c,
    ] {
        let expected = eager(eye);
        assert!(!expected.is_empty());
        for _ in 0..2 {
            let mut actual = Vec::new();
            draw(
                &Cache::render_view(&cache, visible_keys(eye)),
                eye,
                &mut actual,
            );
            assert_ordered(&actual, &expected);
        }
    }
}

#[test]
fn split_far_keeps_both_ordered_surveys_across_shared_eviction() {
    // Same alternating render thread and starting positions as perf_tour.
    let cache = Mutex::new(Cache::default());
    let a = Pos::new(2., 0., 67.);
    let b = Pos::new(3200., 0., -6500.);
    let first = Cache::render_view(&cache, visible_keys(a));
    let second = Cache::render_view(&cache, visible_keys(b));
    let mut union = HashMap::new();
    for (eye, pages) in [(a, &first), (b, &second)] {
        union.extend(
            visible_keys(eye)
                .into_iter()
                .zip(pages.iter().map(|p| p.len())),
        );
    }
    let entries = union.values().sum::<usize>();
    assert!(entries >= BUDGET, "split survey now fits: {entries}");
    assert!(cache.lock().unwrap().entries < BUDGET);
    for (eye, original) in [(a, &first), (b, &second)] {
        let warm = Cache::render_view(&cache, visible_keys(eye));
        assert!(Arc::ptr_eq(original, &warm));
        let mut actual = Vec::new();
        draw(&warm, eye, &mut actual);
        assert_ordered(&actual, &eager(eye));
    }

    // Cross a page boundary with an empty FIFO. Even pages that never fit
    // the shared cache must retain their initialized models and road grades.
    let moved = Pos::new(a.x + METRES, 0., a.z);
    let old = visible_keys(a);
    let new = visible_keys(moved);
    assert_ne!(old, new);
    *cache.lock().unwrap() = Cache::default();
    let shifted = Cache::render_view(&cache, new.clone());
    for (i, key) in new.iter().enumerate() {
        if let Ok(j) = old.binary_search(key) {
            assert!(Arc::ptr_eq(&first[j], &shifted[i]));
        }
    }
    let mut actual = Vec::new();
    draw(&shifted, moved, &mut actual);
    assert_ordered(&actual, &eager(moved));
    RECENT.with_borrow(|recent| assert_eq!(recent.len(), 2));
}

#[test]
fn busy_cache_draws_exact_view_and_reuses_only_matching_pages() {
    let cache = Mutex::new(Cache::default());
    let guard = cache.lock().unwrap();
    // Keep the guard on this thread throughout: a blocking lookup cannot finish.
    let first = Cache::render_view(&cache, vec![(0, 0), (0, 1)]);
    let repeat = Cache::render_view(&cache, vec![(0, 0), (0, 1)]);
    assert!(Arc::ptr_eq(&first, &repeat));
    let eye = Pos::new(-320.01, 0., -40.01);
    let keys = visible_keys(eye);
    let index = keys.binary_search(&(0, 0)).unwrap();
    let pages = Cache::render_view(&cache, keys);
    assert!(Arc::ptr_eq(&first[0], &pages[index]));
    let mut blocks = Vec::new();
    draw(&pages, eye, &mut blocks);
    assert_ordered(&blocks, &eager(eye));
    assert!(guard.pages.is_empty());
}

#[test]
fn busy_publication_keeps_loaded_pages_in_order() {
    let cache = Mutex::new(Cache::default());
    let eye = sites()[0].c;
    let mut guard = None;
    let pages = Cache::snapshot(&cache, &visible_keys(eye), |key| {
        // Acquire after the initial lookup and hold through publication.
        guard.get_or_insert_with(|| cache.lock().unwrap());
        Arc::new(Page::load(key))
    });
    let mut blocks = Vec::new();
    draw(&pages, eye, &mut blocks);
    assert_ordered(&blocks, &eager(eye));
    assert!(guard.unwrap().pages.is_empty());
}

#[test]
fn held_view_survives_eviction_without_pinning_resident_pages() {
    let cache = Mutex::new(Cache::default());
    let keys = vec![(0, 0), (0, 1)];
    let snapshot = |keys: &[Key]| Cache::snapshot(&cache, keys, |key| Arc::new(Page::load(key)));
    let view = snapshot(&keys);
    assert!(Arc::ptr_eq(&view, &snapshot(&keys)));
    let eye = Pos::new(-600., 0., 0.);
    let mut before = Vec::new();
    draw(&view, eye, &mut before);
    snapshot(&(100..1124).map(|i| (i, 0)).collect::<Vec<_>>());
    assert_eq!(cache.lock().unwrap().pages.len(), 1024);
    let reloaded = snapshot(&keys);
    assert!(!Arc::ptr_eq(&view[0], &reloaded[0]));
    for pages in [view, reloaded] {
        let mut after = Vec::new();
        draw(&pages, eye, &mut after);
        assert_ordered(&after, &before);
    }
}

#[test]
fn ordinary_pavilion_lod_tracks_span_instead_of_storeys() {
    let lot = House {
        c: Pos::new(410., 0., 95.),
        yaw: 0.5,
        sx: 1.,
        sz: 1.,
        floors: 2,
        seed: 22,
    };
    let tower = House { floors: 27, ..lot };
    let wide = House { sx: 1.6, ..tower };
    assert_eq!(detail_radius(lot), detail_radius(tower));
    assert!(detail_radius(wide) > detail_radius(tower));
    let mut parts = Vec::new();
    for h in [lot, tower, wide] {
        let start = detail_radius(h);
        let m = mass(h, start, &mut parts);
        assert!((392. ..500.).contains(&start));
        assert!(m.roof.is_some());
    }
}

#[test]
fn skyline_cache_budget_and_tile_handoff() {
    let mut blocks = Vec::new();
    let mut peak = 0;
    let mut resident = 0;
    for eye in sites()
        .iter()
        .map(|h| h.c)
        .chain(settlement::CENTERS.map(|(_, x, z)| Pos::new(x, 0., z)))
    {
        blocks.clear();
        emit(eye, &mut blocks);
        peak = peak.max(blocks.len());
        let cache = CACHE.lock().unwrap();
        let size = cache.pages.values().map(|p| p.len()).sum::<usize>();
        assert_eq!(size, cache.entries);
        resident = resident.max(size);
        drop(cache);
        let relative = |v: f32, c: f32| (v - (c / 40.).floor() * 40. - 20.).abs();
        for b in &blocks {
            let p = b.pos;
            if b.color == 0x464e59 {
                for t in [-0.5, 0., 0.5] {
                    let v = Pos::new(0., 0., b.size.z * t).rotated(b.yaw, b.pitch, 0.);
                    assert!(
                        relative(p.x + v.x, eye.x).max(relative(p.z + v.z, eye.z)) >= EDGE - 0.01
                    );
                }
            } else if b.shape == Shape::Box {
                // Only the body is centred on the lot; a ridge can be offset.
                assert!(p.dist(eye) >= 392.);
            }
        }
    }
    eprintln!("peak {resident} cached lots and strips; peak {peak} distant blocks");
    assert!(peak > 0 && resident > 0 && resident < 5000);
}

#[test]
fn landmark_profiles_cross_cache_and_old_horizon_once() {
    let mut expected = Vec::new();
    let mut sky = Vec::new();
    for &h in sites() {
        for range in [999., 1001., 3999., 4001.] {
            let eye = h.point(h.w() * 0.5 + range, h.c.y, 0.);
            expected.clear();
            sky.clear();
            monuments::emit(h, eye, &mut expected);
            super::skyline(eye, &mut sky);
            assert!(!expected.is_empty());
            let same = |a: &Block, b: &Block| {
                a.pos == b.pos
                    && a.size == b.size
                    && a.shape == b.shape
                    && a.color == b.color
                    && a.yaw == b.yaw
                    && a.pitch == b.pitch
                    && a.roll == b.roll
            };
            for part in &expected {
                let count = |blocks: &[Block]| blocks.iter().filter(|b| same(b, part)).count();
                assert_eq!(count(&sky), count(&expected), "{h:?} {range} {part:?}");
            }
        }
    }
}

#[test]
fn ordinary_profiles_keep_their_wall_and_ridge_at_handoff() {
    let mut sections = Vec::new();
    let mut shapes = std::collections::BTreeSet::new();
    let pages =
        settlement::CELLS.start.div_euclid(PAGE)..=(settlement::CELLS.end - 1).div_euclid(PAGE);
    for lot in pages
        .clone()
        .flat_map(|i| pages.clone().flat_map(move |j| Page::load((i, j)).city))
    {
        let m = mass(*lot.house, lot.start, &mut sections);
        let p = m.block.pos;
        let h = settlement::lots(cell(p.x), cell(p.z))
            .iter()
            .copied()
            .find(|h| h.c.x == p.x && h.c.z == p.z)
            .unwrap();
        assert!(h.landmark().is_none());
        if !h.modern() {
            continue;
        }
        sections.clear();
        frontages::emit(h, h.point(lot.start - 1., h.c.y, 0.), &mut sections);
        assert_eq!(m.block.color, sections[0].color);
        let roof = m.roof.unwrap();
        assert!(roof.size.y > 0.);
        assert!((peak(&m.block) - (roof.pos.y - roof.size.y * 0.5)).abs() < 0.001);
        let high = sections.iter().map(peak).fold(h.c.y, f32::max);
        assert!((peak(&roof) - high).abs() < 0.001, "{h:?}");
        shapes.insert(roof.shape as u8);
    }
    for shape in [Shape::Hip, Shape::Vault, Shape::Bevel] {
        assert!(shapes.contains(&(shape as u8)), "{shape:?}");
    }
}
