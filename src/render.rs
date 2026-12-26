//! Seat-local perspective raster. Only presentation state survives between paints.
use crate::stage::{Stage, tag};
use crate::{
    env,
    model::{Block, Game, Look, Player, Pos},
    scene, world,
};
use bmux_tui::{
    geometry::Rect,
    paint::PaintCx,
    style::{Color, Style},
};
use bmux_tui_components::{
    raster3d::{
        Affine, ColorHold, DirectionalLight, Environment, Fog, FrameBuffer, Instance, Material,
        Mesh, MeshRef, PointLight, View,
    },
    world::Vec3,
};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, OnceLock},
};

// The racer convention: reflect world Z into BMUX so screen right is +X.
fn point(p: Pos) -> Vec3 {
    Vec3::new(p.x.into(), p.y.into(), -f64::from(p.z))
}
fn rgb(c: u32) -> Color {
    Color::Rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |s: u32| {
        let x = ((a >> s) & 255) as f32;
        let y = ((b >> s) & 255) as f32;
        ((x + (y - x) * t) as u32) << s
    };
    channel(16) | channel(8) | channel(0)
}

mod director;
pub use director::CameraMode;
mod checkpoint;
mod horizon;
mod library;
mod lighting;
mod paving;
pub(crate) mod prepared;
use prepared::Ground;
pub(crate) mod pose;
mod reflections;
#[cfg(target_os = "macos")]
pub(crate) mod scheduling;
pub(crate) mod service;
mod sky;
#[cfg(test)]
pub(crate) mod tour_cpu;
mod twin;
#[cfg(test)]
use pose::camera;

const MARKS: usize = 21;
fn marks(tile: i32) -> [f32; MARKS] {
    std::array::from_fn(|i| (tile * 40 + i as i32 * 2) as f32)
}
// Only synchronous fallbacks on the painting thread, never prediction work.
// Cache hits do not touch the trace, and misses read no clocks outside it.
#[derive(Clone, Copy, Default)]
pub(crate) struct PredictionMisses {
    pub not_requested: u64,
    pub pending: u64,
    pub ready_unconsumed: u64,
}

impl PredictionMisses {
    pub(crate) fn total(self) -> u64 {
        self.not_requested + self.pending + self.ready_unconsumed
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct TerrainMisses {
    pub near: PredictionMisses,
    pub far: PredictionMisses,
    pub wall: std::time::Duration,
}

thread_local! {
    static MISSES: std::cell::Cell<Option<TerrainMisses>> = const { std::cell::Cell::new(None) };
}

pub(crate) fn trace_terrain(paint: impl FnOnce()) -> TerrainMisses {
    MISSES.set(Some(TerrainMisses::default()));
    paint();
    MISSES.take().unwrap()
}

fn terrain_miss<T, V>(
    counter: fn(&mut TerrainMisses) -> &mut PredictionMisses,
    requested: bool,
    ticket: Option<std::sync::Arc<std::sync::OnceLock<V>>>,
    life: Option<&service::far::Life>,
    build: impl FnOnce() -> T,
) -> T {
    let Some(mut misses) = MISSES.get() else {
        drop(ticket);
        return build();
    };
    // The decision is final. Sample publication without waiting or retrying,
    // then release the ticket before building, just as on the untraced path.
    let counts = counter(&mut misses);
    let ready = requested && ticket.as_ref().is_some_and(|slot| slot.get().is_some());
    if !requested {
        counts.not_requested += 1;
    } else if ready {
        counts.ready_unconsumed += 1;
    } else {
        counts.pending += 1;
    }
    drop(ticket);
    let start = std::time::Instant::now();
    let result = build();
    let elapsed = start.elapsed();
    misses.wall += elapsed;
    if let Some(row) = life {
        let _ = row.fallback.set((start, elapsed, ready));
    }
    MISSES.set(Some(misses));
    result
}

// Only time cache misses; a warm draw may construct no tiles at all.
#[cfg(test)]
thread_local! {static MESH_TIME: std::cell::Cell<std::time::Duration> = const {std::cell::Cell::new(std::time::Duration::ZERO)};}
#[cfg(test)]
pub(crate) fn take_mesh_time() -> std::time::Duration {
    MESH_TIME.take()
}
#[cfg(test)]
pub(crate) fn take_stream_counts() -> [u64; 4] {
    horizon::take_stream_counts()
}
#[cfg(test)]
pub(crate) fn take_survey_time() -> std::time::Duration {
    horizon::SURVEY_TIME.take()
}
// Adjacent near tiles share their perimeter. Keep only immutable survey values,
// never paint or vertex indices. A slot collision must be an ordinary miss.
#[derive(Clone, Copy)]
struct EdgeSample {
    key: (u32, u32),
    offset: f32,
    height: f32,
}

const EDGE_SLOTS: usize = 2048;
type GroundEdges = [Option<EdgeSample>; EDGE_SLOTS];

fn ground_sample(x: f32, z: f32) -> (f32, f32) {
    let offset = world::curve_offset(x, z);
    (offset, horizon::surface(x, z, world::mesh_height(x, z)))
}

fn ground(x: i32, z: i32) -> Mesh {
    thread_local! {
        static EDGES: RefCell<GroundEdges> = const { RefCell::new([None; EDGE_SLOTS]) };
    }
    #[cfg(test)]
    let start = std::time::Instant::now();
    let mesh = EDGES.with_borrow_mut(|edges| ground_mesh(x, z, Some(edges), ground_sample));
    #[cfg(test)]
    MESH_TIME.set(MESH_TIME.get() + start.elapsed());
    mesh
}

fn ground_mesh(
    x: i32,
    z: i32,
    mut edges: Option<&mut GroundEdges>,
    mut sample: impl FnMut(f32, f32) -> (f32, f32),
) -> Mesh {
    let mut mesh = Mesh::new();
    let xs = marks(x);
    let zs = marks(z);
    // Share vertices across paint boundaries: triangle colors keep the lines sharp.
    let mut offsets = [0.; MARKS * MARKS];
    let white = rgb(0xffffff).rgb().unwrap();
    for (j, (&z, row)) in zs
        .iter()
        .zip(offsets.as_chunks_mut::<MARKS>().0.iter_mut())
        .enumerate()
    {
        for (i, (&x, offset)) in xs.iter().zip(row).enumerate() {
            let (d, y) = if (i == 0 || j == 0 || i == MARKS - 1 || j == MARKS - 1)
                && let Some(cache) = edges.as_deref_mut()
            {
                // Hash two-metre grid coordinates, but compare the actual float bits.
                let index = (x as i64 / 2) + 89 * (z as i64 / 2);
                let slot = &mut cache[index as usize % EDGE_SLOTS];
                let key = (x.to_bits(), z.to_bits());
                match *slot {
                    Some(s) if s.key == key => (s.offset, s.height),
                    _ => {
                        let (offset, height) = sample(x, z);
                        *slot = Some(EdgeSample {
                            key,
                            offset,
                            height,
                        });
                        (offset, height)
                    }
                }
            } else {
                sample(x, z)
            };
            *offset = d;
            mesh.push_vertex(point(Pos::new(x, y, z)), white);
        }
    }
    let stride = xs.len() as u32;
    for (i, u) in xs.windows(2).enumerate() {
        for (j, v) in zs.windows(2).enumerate() {
            let a = (u[0] + u[1]) * 0.5;
            let b = (v[0] + v[1]) * 0.5;
            let d = world::road_distance(a, b);
            let first = j as u32 * stride + i as u32;
            let next = first + stride;
            let ids = [first, first + 1, next + 1, next];
            paving::panel(&mut mesh, &offsets, ids, a, b, d);
        }
    }
    mesh
}

// A distant flat tile can lie entirely between two pixel rows. In front of
// the near plane, the projected row of any point in the box is a convex
// combination of the corner rows (weights proportional to camera depth).
// This includes paving cuts and vertices generated by frustum clipping.
// BMUX snaps to 1/256 px before sampling at n+0.5; leave a full subpixel
// on both ends for rounding. Never extrapolate across the near plane.
fn misses_rows(view: &View, min: Vec3, max: Vec3) -> bool {
    let lens = view.lens();
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for x in [min.x, max.x] {
        for z in [min.z, max.z] {
            for y in [min.y, max.y] {
                let [_, up, depth] = view.to_camera(Vec3::new(x, y, z));
                if depth <= lens.camera.near {
                    return false;
                }
                let row = (-lens.fy).mul_add(up / depth, lens.cy);
                if !row.is_finite() {
                    return false;
                }
                low = low.min(row);
                high = high.max(row);
                if high - low >= 1. {
                    return false;
                }
            }
        }
    }
    const PAD: f64 = 1. / 256.;
    (low - 0.5 - PAD).ceil() > high - 0.5 + PAD
}

// A 9x9 draw window plus one predictive tile on every side. Coordinates
// within that window cannot collide. After travel or a teleport the index
// alone says nothing about identity: always check both signed coordinates.
const SIDE: i32 = 11;
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NearCounts {
    queued: u64,
    rejected: u64,
    predicted_peer: u64,
    ready: u64,
    peer: u64,
    pub(crate) not_requested: u64,
    pub(crate) pending: u64,
}

#[cfg(test)]
thread_local! {
    static NEAR_COUNTS: std::cell::Cell<NearCounts> = Default::default();
}

#[cfg(test)]
fn count_near(update: impl FnOnce(&mut NearCounts)) {
    let mut counts = NEAR_COUNTS.get();
    update(&mut counts);
    NEAR_COUNTS.set(counts);
}

#[cfg(test)]
pub(crate) fn take_near_counts() -> NearCounts {
    NEAR_COUNTS.take()
}

type NearTicket = OnceLock<Arc<Mesh>>;
type NearOutput = Arc<NearTicket>;
struct NearTile {
    key: (i32, i32),
    center: std::cell::OnceCell<Vec3>,
    mesh: Option<Rc<Ground>>,
    pending: Option<NearOutput>,
}

impl NearTile {
    fn center(&self) -> Vec3 {
        // Prediction must not sample terrain on the draw thread, even for culling.
        *self.center.get_or_init(|| {
            let (x, z) = self.key;
            let a = (x * 40 + 20) as f32;
            let b = (z * 40 + 20) as f32;
            // Culling uses the bare ground, not the excavated mesh or its bounds.
            point(Pos::new(a, world::height(a, b), b))
        })
    }

    fn resolve(&mut self, peer: impl FnOnce() -> Option<Rc<Ground>>) -> &Rc<Ground> {
        let (x, z) = self.key;
        self.mesh.get_or_insert_with(|| {
            let pending = self.pending.take();
            let peer_mesh = peer();
            #[cfg(test)]
            if peer_mesh.is_some() {
                count_near(|c| c.peer += 1);
            }
            peer_mesh.unwrap_or_else(|| {
                let requested = pending.is_some();
                // Publication, not release of the worker's ticket, makes the mesh usable.
                let ready = pending.as_ref().and_then(|slot| slot.get()).cloned();
                #[cfg(test)]
                count_near(|c| match (ready.is_some(), requested) {
                    (true, _) => c.ready += 1,
                    (false, true) => c.pending += 1,
                    (false, false) => c.not_requested += 1,
                });
                let mesh = ready.unwrap_or_else(|| {
                    terrain_miss(
                        |m| &mut m.near,
                        requested,
                        pending,
                        None,
                        || {
                            #[cfg(all(test, target_os = "macos"))]
                            let _build = tour_cpu::near::span(|f, ns| {
                                f.build_ns += ns;
                                f.builds += 1;
                            });
                            ground(x, z)
                        },
                    )
                    .into()
                });
                Rc::new(Ground::new(mesh))
            })
        })
    }
}

struct NearTiles([Option<NearTile>; (SIDE * SIDE) as usize]);

impl NearTiles {
    fn index(x: i32, z: i32) -> usize {
        (x.rem_euclid(SIDE) * SIDE + z.rem_euclid(SIDE)) as usize
    }

    fn mesh(&self, x: i32, z: i32) -> Option<&Rc<Ground>> {
        self.0[Self::index(x, z)]
            .as_ref()
            .filter(|t| t.key == (x, z))?
            .mesh
            .as_ref()
    }

    fn entry(&mut self, x: i32, z: i32) -> &mut NearTile {
        let slot = &mut self.0[Self::index(x, z)];
        if slot.as_ref().is_some_and(|t| t.key != (x, z)) {
            *slot = None;
        }
        slot.get_or_insert_with(|| NearTile {
            key: (x, z),
            center: Default::default(),
            mesh: None,
            pending: None,
        })
    }

    fn retain_predictions(&mut self, current: (i32, i32), ahead: [Option<(i32, i32)>; 2]) {
        for tile in self.0.iter_mut().flatten() {
            let Some(slot) = &tile.pending else { continue };
            let within =
                |(x, z): (i32, i32)| tile.key.0.abs_diff(x) <= 4 && tile.key.1.abs_diff(z) <= 4;
            // Cancel obsolete work, but keep published meshes until slot replacement.
            if !within(current) && !ahead.into_iter().flatten().any(within) && slot.get().is_none()
            {
                tile.pending = None;
            }
        }
    }

    fn warm(
        &mut self,
        (x, z): (i32, i32),
        peer: &impl Fn(i32, i32) -> Option<Rc<Ground>>,
        submit: &impl Fn((i32, i32), &NearOutput) -> bool,
        remaining: &mut u8,
    ) {
        if self.0[Self::index(x, z)].as_ref().is_some_and(|entry| {
            entry.key == (x, z) && (entry.mesh.is_some() || entry.pending.is_some())
        }) {
            return;
        }
        if let Some(mesh) = peer(x, z) {
            #[cfg(test)]
            count_near(|c| c.predicted_peer += 1);
            self.entry(x, z).mesh = Some(mesh);
            return;
        }
        let slot = NearOutput::default();
        if !submit((x, z), &slot) {
            #[cfg(test)]
            count_near(|c| c.rejected += 1);
            // Do not retry a saturated queue with lower priority work.
            *remaining = 0;
            return;
        }
        #[cfg(test)]
        count_near(|c| c.queued += 1);
        self.entry(x, z).pending = Some(slot);
        *remaining -= 1;
    }

    fn predict(
        &mut self,
        (tx, tz): (i32, i32),
        (nx, nz): (i32, i32),
        peer: impl Fn(i32, i32) -> Option<Rc<Ground>>,
        submit: impl Fn((i32, i32), &NearOutput) -> bool,
        remaining: &mut u8,
    ) {
        // Share the survey pool: alternate leading edges from their midpoints
        // outward, and charge only successful submissions against this frame.
        let dx = nx - tx;
        let dz = nz - tz;
        for offset in [0, -1, 1, -2, 2, -3, 3, -4, 4] {
            let column = (dx != 0).then_some((nx + 4 * dx, nz + offset));
            // The column already covers the shared corner on diagonal moves.
            let row =
                (dz != 0 && (dx == 0 || offset != 4 * dx)).then_some((nx + offset, nz + 4 * dz));
            for (x, z) in column.into_iter().chain(row) {
                if *remaining == 0 {
                    return;
                }
                self.warm((x, z), &peer, &submit, remaining);
            }
        }
    }

    // The mask records exactly which sphere tests demanded a mesh, not
    // which tiles happen to be cached from an earlier camera direction.
    fn fringe(
        &mut self,
        (tx, tz): (i32, i32),
        visible: [u16; 9],
        peer: impl Fn(i32, i32) -> Option<Rc<Ground>>,
        submit: impl Fn((i32, i32), &NearOutput) -> bool,
        remaining: &mut u8,
    ) {
        // Grow one ring at a time so both edges of the lens get first refusal.
        // With spare ticks, continue behind the camera for sharp turns. Eight
        // expansions cover the 9x9 window even from a single visible corner.
        let mut covered = visible;
        for _ in 0..8 {
            let mut expanded = covered;
            for (i, &row) in covered.iter().enumerate() {
                if *remaining == 0 {
                    return;
                }
                let adjacent = row | covered[i.saturating_sub(1)] | covered[(i + 1).min(8)];
                expanded[i] = (adjacent | adjacent << 1 | adjacent >> 1) & 0x1ff;
                let mut candidates = expanded[i] & !row;
                while candidates != 0 && *remaining != 0 {
                    let j = candidates.trailing_zeros() as i32;
                    candidates &= candidates - 1;
                    self.warm((tx + i as i32 - 4, tz + j - 4), &peer, &submit, remaining);
                }
            }
            if expanded == covered {
                break;
            }
            covered = expanded;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct PictureCell {
    centers: [[u8; 3]; 2],
    drop: bool,
}

// Far seats assemble different geometry, but buildings and multipart models
// repeat orientations. Only the unscaled rotation is independent of both the
// eye and the part. Never reuse translation, LOD-dependent size or visibility.
struct Rotation {
    angles: [u32; 3],
    matrix: [[f64; 3]; 3],
}

const ROTATIONS: usize = 256;
struct Rotations {
    entries: [Option<Rotation>; ROTATIONS],
    pending: [[u32; 3]; ROTATIONS],
}
impl Rotations {
    const fn new() -> Self {
        Self {
            entries: [const { None }; ROTATIONS],
            pending: [[0; 3]; ROTATIONS],
        }
    }

    #[inline(always)]
    fn transform(&mut self, b: &Block) -> Affine {
        if b.yaw == 0. && b.pitch == 0. && b.roll == 0. {
            return Affine {
                translation: point(b.pos),
                matrix: [
                    [b.size.x.into(), 0., 0.],
                    [0., b.size.y.into(), 0.],
                    [0., 0., b.size.z.into()],
                ],
            };
        }
        self.rotated(b)
    }

    #[inline(never)]
    fn rotated(&mut self, b: &Block) -> Affine {
        if !b.yaw.is_finite() || !b.pitch.is_finite() || !b.roll.is_finite() {
            return pose::transform(b);
        }
        let angles = [b.yaw, b.pitch, b.roll].map(f32::to_bits);
        let [y, p, r] = angles;
        let hash = (y ^ p.rotate_left(11) ^ r.rotate_left(22)).wrapping_mul(0x9e3779b9);
        let i = (hash >> (32 - ROTATIONS.ilog2())) as usize;
        let mut matrix = match &self.entries[i] {
            Some(entry) if entry.angles == angles => {
                self.pending[i] = angles;
                entry.matrix
            }
            // A one-off collision is cheaper to draw directly. Only replace
            // a resident after the same challenger visits this slot twice in a row.
            Some(_) if self.pending[i] != angles => {
                self.pending[i] = angles;
                return pose::transform(b);
            }
            _ => {
                let unit = Block {
                    size: Pos::new(1., 1., 1.),
                    ..*b
                };
                let matrix = pose::transform(&unit).matrix;
                self.entries[i] = Some(Rotation { angles, matrix });
                matrix
            }
        };
        // BMUX Transform::affine scales columns last. Multiplication by one
        // above is exact, including signed zero; retain the same final products.
        for row in &mut matrix {
            row[0] *= f64::from(b.size.x);
            row[1] *= f64::from(b.size.y);
            row[2] *= f64::from(b.size.z);
        }
        Affine {
            matrix,
            translation: point(b.pos),
        }
    }
}
thread_local! {static BOX_ROTATIONS: RefCell<Rotations> = const { RefCell::new(Rotations::new()) };}

fn visible_block(view: &View, b: &Block) -> bool {
    let scale = Vec3::new(b.size.x.into(), b.size.y.into(), b.size.z.into());
    view.sphere_visible(point(b.pos), scale.length() * 0.5)
}

struct Pass {
    checkpoint: checkpoint::Checkpoint,
    scene_blocks: Vec<Block>,
    picture_cells: Vec<PictureCell>,
    picture_columns: Vec<Vec3>,
    picture_rows: Vec<f64>,
    director: director::Director,
    motion: pose::Motion,
    frame: FrameBuffer,
    raster: Stage,
    cube: MeshRef,
    wheel: MeshRef,
    glow: MeshRef,
    horizon: horizon::Horizon,
    last_pose: Option<(u64, Pos)>,
    tiles: NearTiles,
    bands: Vec<u8>,
    preview_bands: Vec<u8>,
    scanline: Vec<bmux_tui::paint::SizedCell<'static>>,
    image_key: Option<bmux_tui::image::ImageKey>,
    hold: ColorHold,
    library: Option<library::Library>,
    lights: Vec<PointLight>,
    surfaces: reflections::Surfaces,
    #[cfg(test)]
    conversion: std::time::Duration,
}
impl Pass {
    fn draw_blocks(
        &mut self,
        batch: &[Block],
        indoor: bool,
        view: &View,
        environment: &Environment,
        rotations: &mut Rotations,
    ) {
        for b in batch {
            if !indoor && reflections::plate(b) {
                continue;
            }
            if !indoor && !visible_block(view, b) {
                continue;
            }
            self.raster.tag = if !indoor && reflections::tide(b) {
                tag::OPEN_WATER
            } else {
                0
            };
            if crate::mesh::emit(b, &mut self.raster, &mut self.frame, view, environment) {
                continue;
            }
            let transform = rotations.transform(b);
            let tint = rgb(b.color).rgb().unwrap();
            let luminous = lighting::luminous(b.color);
            self.raster.draw(
                &mut self.frame,
                view,
                environment,
                if b.wheel {
                    &self.wheel
                } else if luminous {
                    &self.glow
                } else {
                    &self.cube
                },
                &Instance::new(transform).tinted(tint),
            );
        }
    }
}

impl Default for Pass {
    fn default() -> Self {
        let cube = Mesh::cuboid(
            Vec3::new(-0.5, -0.5, -0.5),
            Vec3::new(0.5, 0.5, 0.5),
            rgb(0xffffff).rgb().unwrap(),
        );
        Self {
            checkpoint: Default::default(),
            scene_blocks: Vec::new(),
            picture_cells: Vec::new(),
            picture_columns: Vec::new(),
            picture_rows: Vec::new(),
            director: director::Director::default(),
            motion: pose::Motion::default(),
            frame: FrameBuffer::new(),
            raster: Stage::default(),
            glow: cube
                .clone()
                .with_material(Material::DEFAULT.emissive(0.83))
                .into(),
            cube: cube.into(),
            wheel: pose::wheel().into(),
            horizon: horizon::Horizon::default(),
            last_pose: None,
            tiles: NearTiles(std::array::from_fn(|_| None)),
            bands: Vec::new(),
            preview_bands: Vec::new(),
            scanline: Vec::new(),
            image_key: None,
            hold: ColorHold::new(4),
            library: None,
            lights: Vec::new(),
            surfaces: reflections::Surfaces::default(),
            #[cfg(test)]
            conversion: std::time::Duration::ZERO,
        }
    }
}
// All split views present the same live tick, even during replay. Share
// two near requests; repeated paints of a frozen tick cannot flood the pool.
thread_local! {
    static NEAR_BUDGET: std::cell::Cell<(u64, u8)> = const { std::cell::Cell::new((0, 2)) };
}
/// Say on stderr what drew each seat's view and why, as `bmux_raster3d` chose it.
#[cfg(feature = "native")]
pub(crate) fn report() {
    PASSES.with_borrow(|passes| {
        for (seat, pass) in passes.iter().enumerate() {
            if let Some(report) = pass.library.as_ref().and_then(|l| l.report()) {
                eprintln!("GTT_PERF view of seat {}\n{report}", seat + 1);
            }
        }
    });
}

thread_local! {static PASSES:RefCell<Vec<Pass>>=const {RefCell::new(Vec::new())};}

// Roof tests use the actual overlapping deck segments and station canopies,
// not a second copy of the rail alignment or a blanket exclusion at z = 0.
fn sheltered(p: &Player, blocks: &[Block]) -> bool {
    p.train.is_some()
        || env::covered(p.pos)
        || blocks.iter().any(|b| {
            b.size.x >= 2.
                && b.size.z >= 2.
                && pose::hit(
                    Pos::new(p.pos.x, p.pos.y + 1.6, p.pos.z),
                    Pos::new(0., 100., 0.),
                    b,
                    0.,
                ) < 1.
        })
}

fn district_light(p: Pos) -> u32 {
    match world::district(p) {
        "Tideworks" | "Breakwater" => 0x65ded9,
        "High Lantern" | "Old Cut" => 0xff9964,
        "West Yards" | "Salt Exchange" => 0xffc669,
        "Reservoir" | "Glass Mile" => 0x79aeff,
        "South Circuit" => 0xf483ba,
        _ => 0xb8a0ff,
    }
}

// Predict the first edge and a possible corner, never the distant end of a fast
// train's two-second displacement. No camera or simulation state depends
// on the prediction. On foot and in vehicles use recent observed motion.
fn next_tiles(tick: u64, p: &Player, last: Option<(u64, Pos)>) -> [Option<(i32, i32)>; 2] {
    let (dx, dz) = if let Some(id) = p.train.filter(|&id| id < crate::transit::TRAIN_COUNT) {
        let now = crate::transit::train_pos(tick, id);
        let ahead = crate::transit::train_pos(tick.saturating_add(60), id);
        (ahead.x - now.x, ahead.z - now.z)
    } else {
        let Some((t, pos)) = last else {
            return [None; 2];
        };
        let elapsed = tick.saturating_sub(t);
        if !(1..=10).contains(&elapsed) || p.pos.dist(pos) > 20. {
            return [None; 2];
        }
        let scale = 30. / elapsed as f32;
        ((p.pos.x - pos.x) * scale, (p.pos.z - pos.z) * scale)
    };
    let edge = |v: f32, d: f32| {
        let tile = (v / 40.).floor() as i32;
        let fraction = if d == 0. {
            f32::INFINITY
        } else {
            (((tile + i32::from(d > 0.)) * 40) as f32 - v) / d
        };
        (tile, fraction)
    };
    let (x, fx) = edge(p.pos.x, dx);
    let (z, fz) = edge(p.pos.z, dz);
    let first = fx.min(fz);
    if first > 1. {
        return [None; 2];
    }
    let nx = x + dx.signum() as i32;
    let nz = z + dz.signum() as i32;
    let next = (
        if first == fx { nx } else { x },
        if first == fz { nz } else { z },
    );
    // The other axis may cross before another presented frame. Only speculate
    // inside the one-tile halo, and don't duplicate an exact diagonal crossing.
    let second = fx.max(fz);
    let lead_speed = if fx < fz { dx.abs() } else { dz.abs() };
    let corner =
        (fx != fz && second <= 1. && (second - first) * lead_speed < 40.).then_some((nx, nz));
    [Some(next), corner]
}

#[allow(dead_code)]
pub fn draw(
    cx: &mut PaintCx<'_, '_>,
    area: Rect,
    game: &Game,
    seat: usize,
    glyph: bool,
    first: bool,
) {
    draw_look(cx, area, game, seat, glyph, first, Look::default());
}

pub fn draw_look(
    cx: &mut PaintCx<'_, '_>,
    area: Rect,
    game: &Game,
    seat: usize,
    glyph: bool,
    first: bool,
    look: Look,
) {
    let mode = if first && game.players.get(seat).is_some_and(|p| p.car.is_some()) {
        CameraMode::Cockpit
    } else if first {
        CameraMode::First
    } else {
        CameraMode::Chase
    };
    draw_mode(cx, area, game, seat, glyph, mode, look);
}

/// Pass the live game every paint, even for stills and quarter-speed replay.
/// Look controls remain live. Use Chase or First to return to the live feed.
pub fn draw_mode(
    cx: &mut PaintCx<'_, '_>,
    area: Rect,
    game: &Game,
    seat: usize,
    glyph: bool,
    mode: CameraMode,
    look: Look,
) {
    draw_pass::<false>(cx, area, game, seat, glyph, mode, look);
}

/// Preview a live pose against the last completed camera sample. Reuse render
/// buffers and geometry, but discard temporal and survey selection changes.
pub(crate) fn draw_subframe(
    cx: &mut PaintCx<'_, '_>,
    area: Rect,
    game: &Game,
    seat: usize,
    glyph: bool,
    mode: CameraMode,
    look: Look,
) {
    debug_assert!(mode != CameraMode::Replay);
    // Resolve the shutter before touching pass state. A skipped capture must
    // never reveal the live world in a photo preview.
    let photo = if mode == CameraMode::Photo {
        let Some(still) =
            PASSES.with_borrow(|passes| passes.get(seat)?.director.photo_preview(game))
        else {
            return;
        };
        Some(still)
    } else {
        None
    };
    let game = photo.as_deref().unwrap_or(game);
    if seat >= game.players.len() || area.width == 0 || area.height == 0 {
        return;
    }
    let saved = PASSES.with_borrow_mut(|passes| {
        if passes.len() <= seat {
            passes.resize_with(seat + 1, Pass::default);
        }
        let pass = &mut passes[seat];
        // Keep the endpoint's allocation intact. A glyph preview needs the
        // previous bands, but a solid preview will immediately clear them.
        if glyph {
            pass.preview_bands.clone_from(&pass.bands);
        }
        std::mem::swap(&mut pass.bands, &mut pass.preview_bands);
        (pass.horizon.clone(), pass.hold.clone())
    });
    draw_pass::<true>(cx, area, game, seat, glyph, mode, look);
    PASSES.with_borrow_mut(|passes| {
        let pass = &mut passes[seat];
        std::mem::swap(&mut pass.bands, &mut pass.preview_bands);
        (pass.horizon, pass.hold) = saved;
    });
}

fn draw_pass<const SUBFRAME: bool>(
    cx: &mut PaintCx<'_, '_>,
    area: Rect,
    game: &Game,
    seat: usize,
    glyph: bool,
    mode: CameraMode,
    look: Look,
) {
    if seat >= game.players.len() || area.width == 0 || area.height == 0 {
        return;
    }
    #[cfg(test)]
    tour_cpu::lap(|t, ns| t.paint += ns);
    let (snapshot, scratch) = PASSES.with_borrow_mut(|passes| {
        if passes.len() <= seat {
            passes.resize_with(seat + 1, Pass::default);
        }
        let (before, rest) = passes.split_at_mut(seat);
        let (pass, after) = rest.split_first_mut().unwrap();
        // The director retains the first observation per tick. Never offer
        // it a preview, even if a slow writer later skips the endpoint.
        let (frame, cut) = if SUBFRAME {
            (None, false)
        } else if before.is_empty() && after.is_empty() {
            pass.director.select(game, mode)
        } else {
            let peers = before.iter().chain(after.iter()).map(|p| &p.director);
            pass.director.select_with_peers(game, mode, peers)
        };
        if cut {
            pass.motion = pose::Motion::default();
            pass.last_pose = None;
            pass.bands.clear();
            pass.hold = ColorHold::new(4);
        }
        (frame, std::mem::take(&mut pass.scene_blocks))
    });
    let live_tick = game.tick;
    let game = snapshot.as_deref().unwrap_or(game);
    let p = &game.players[seat];
    let indoor = world::inside(p.pos) || p.train.is_some();
    // Indoor checkpoint misses still draw exact terrain, but don't need a pool.
    let workers = !indoor && horizon::Horizon::workers_enabled();
    let mut remaining = 0;
    // Start the current survey before scene assembly, not immediately before
    // rasterization. A sudden turn or missed prediction now gets the entire
    // scene and camera pass to finish its background work.
    let tx = (p.pos.x / 40.).floor() as i32;
    let tz = (p.pos.z / 40.).floor() as i32;
    if workers {
        let (tick, spare) = NEAR_BUDGET.get();
        remaining = if tick == live_tick { spare } else { 2 };
        PASSES.with_borrow_mut(|passes| {
            let (before, rest) = passes.split_at_mut(seat);
            let (pass, after) = rest.split_first_mut().unwrap();
            let peers = || before.iter().chain(after.iter()).map(|p| &p.horizon);
            pass.horizon.select((tx, tz), peers());
            pass.horizon.start_current();
            // Preview draws can demand the current tile, but only endpoints
            // may change the prediction window or spend the shared budget.
            if SUBFRAME || pass.last_pose == Some((game.tick, p.pos)) {
                return;
            }
            let ahead = next_tiles(game.tick, p, pass.last_pose);
            pass.tiles.retain_predictions((tx, tz), ahead);
            pass.horizon.predict(ahead, peers());
            let mut from = (tx, tz);
            for next in ahead.into_iter().flatten() {
                pass.tiles.predict(
                    from,
                    next,
                    |x, z| {
                        before
                            .iter()
                            .chain(after.iter())
                            .find_map(|other| other.tiles.mesh(x, z).cloned())
                    },
                    horizon::Horizon::queue_near,
                    &mut remaining,
                );
                from = next;
            }
            NEAR_BUDGET.set((live_tick, remaining));
        });
    }
    let (mut blocks, avatar_start) = scene::with_avatar_reusing(game, seat, scratch);
    let drops_allowed = !sheltered(p, &blocks[..avatar_start]);
    let (camera, at_eye) = PASSES.with_borrow_mut(|passes| {
        // Every preview starts from the same endpoint. In particular it
        // cannot consume the elapsed tick needed for the real boom update.
        let mut preview;
        let motion = if SUBFRAME {
            preview = passes[seat].motion.clone();
            &mut preview
        } else {
            &mut passes[seat].motion
        };
        motion.animate(game.tick, p, seat, &mut blocks, avatar_start);
        director::lens(motion, game, p, &mut blocks, avatar_start, mode, look)
    });
    let camera = camera.clip(camera.near, horizon::FAR);
    // Same lens and visibility pass. Only a picture presenter pays for
    // extra samples; cap the pixel budget on large windows.
    let scale = if !glyph && cx.picture_capabilities().draws_pictures() {
        let cells = u32::from(area.width) * u32::from(area.height);
        (2..=5u16)
            .rev()
            .find(|&d| cells <= 320_000 / u32::from(d).pow(2))
            .unwrap_or(1)
    } else {
        1
    };
    let Some(view) = View::with_density(&camera, area.size(), 2., [scale, 2 * scale]) else {
        blocks.clear();
        PASSES.with_borrow_mut(|passes| passes[seat].scene_blocks = blocks);
        return;
    };
    if at_eye {
        blocks.truncate(avatar_start);
    }
    let day = env::light(game.tick);
    let front = env::front(game.tick, p.pos.x, p.pos.z);
    let drops = front.rain > 0. && drops_allowed;
    world::skyline(p.pos, &mut blocks);
    let accent = district_light(p.pos);
    let weather = Weather::from_front(game.tick, day, accent, front, drops);
    let sun = lighting::daylight(day);
    let environment = Environment {
        sky: rgb(weather.horizon).rgb().unwrap(),
        ambient: if indoor {
            0.60
        } else {
            let clear = 0.20 + 0.23 * f64::from(sun);
            clear + (lighting::rain_ambient(sun) - clear) * f64::from(weather.overcast)
        },
        light: DirectionalLight {
            direction: if indoor {
                Vec3::new(-0.65, -1., -0.45)
            } else {
                // Keep the cool night fill above the skyline when the sun sets.
                Vec3::new(
                    -weather.sun.x,
                    -weather.sun.y.abs().max(0.14),
                    -weather.sun.z,
                )
            },
            color: rgb(if indoor {
                0xffe5c6
            } else {
                lighting::outdoor_key(
                    sun,
                    weather.twilight,
                    weather.sun.y as f32,
                    weather.overcast,
                )
            })
            .rgb()
            .unwrap(),
        },
        // Apply layered aerial perspective once at cell conversion, after local lighting.
        fog: Fog::None,
    };
    PASSES.with_borrow_mut(|passes| {
        // Ground depends only on tile coordinates. Reuse overlapping seats' meshes
        // on misses, keeping eviction, camera and temporal state seat-local.
        let (before, rest) = passes.split_at_mut(seat);
        let (pass, after) = rest.split_first_mut().unwrap();
        let peer_tile = |x, z| {
            before
                .iter()
                .chain(after.iter())
                .find_map(|other| other.tiles.mesh(x, z).cloned())
        };
        let library = pass.raster.renderer.is_library();
        let shown = match &pass.library {
            Some(library) => library.cells,
            None => pass.frame.cells(),
        };
        if shown != area.size() || !glyph {
            pass.bands.clear();
        }
        #[cfg(test)]
        tour_cpu::lap(|t, ns| t.scene += ns);

        if !SUBFRAME {
            pass.last_pose = Some((game.tick, p.pos));
        }
        lighting::collect(
            &mut pass.lights,
            &blocks,
            p.pos,
            indoor,
            sun,
            p.car.and_then(|id| game.cars.get(id)),
        );
        // Reflections need the unfiltered outdoor scene. Inside, discard
        // invisible geometry before comparing the ordered raster inputs.
        if indoor {
            blocks.retain(|b| visible_block(&view, b));
        }
        let plan = pass
            .checkpoint
            .plan(indoor, view, environment, (tx, tz), &blocks);
        let mut terrain = |pass: &mut Pass| {
            pass.raster.begin(&mut pass.frame, &view, &environment);
            let mut visible = [0u16; 9];
            if !workers {
                let peers = before.iter().chain(after.iter()).map(|p| &p.horizon);
                pass.horizon.select((tx, tz), peers);
            }
            let mut draw_ground = || {
                #[cfg(test)]
                tour_cpu::lap(|t, ns| t.terrain += ns);
                for x in tx - 4..=tx + 4 {
                    for z in tz - 4..=tz + 4 {
                        let entry = pass.tiles.entry(x, z);
                        if !view.sphere_visible(entry.center(), 36.) {
                            continue;
                        }
                        visible[(x - tx + 4) as usize] |= 1 << (z - tz + 4);
                        let mesh = entry.resolve(|| peer_tile(x, z));
                        // Use the exact cached height range to reject tiles above or below the lens.
                        if let Some((min, max)) = mesh.bounds()
                            && (!view.box_visible(min, max) || misses_rows(&view, min, max))
                        {
                            continue;
                        }
                        mesh.draw(&mut pass.raster, &mut pass.frame, &view, &environment);
                    }
                }
            };
            if workers {
                pass.horizon.alongside_ground(draw_ground);
            } else {
                draw_ground();
            }
            if !SUBFRAME && remaining != 0 {
                pass.tiles.fringe(
                    (tx, tz),
                    visible,
                    peer_tile,
                    horizon::Horizon::queue_near,
                    &mut remaining,
                );
                NEAR_BUDGET.set((live_tick, remaining));
            }
            #[cfg(test)]
            tour_cpu::lap(|t, ns| t.near += ns);
            pass.horizon
                .draw(&mut pass.raster, &mut pass.frame, &view, &environment);
            #[cfg(test)]
            tour_cpu::lap(|t, ns| t.far += ns);
            #[cfg(test)]
            tour_cpu::lap(|t, ns| t.terrain += ns);
        };
        if library || !matches!(plan, checkpoint::Plan::Resume(_)) {
            terrain(pass);
        }
        // Include the puddle tops in the ground depth snapshot. Foreground
        // silhouettes and raised glints drawn later occlude the reflection.
        if !indoor {
            pass.raster.tag = tag::GROUND;
            for b in blocks.iter().filter(|b| reflections::plate(b)) {
                crate::mesh::emit(b, &mut pass.raster, &mut pass.frame, &view, &environment);
            }
        }
        pass.raster.tag = 0;
        pass.surfaces.prepare(&blocks, &pass.frame, indoor);
        // Keep the prefix in the live frame when nothing follows it. Paint
        // reads that frame but must still advance color holds and glyph bands.
        BOX_ROTATIONS.with_borrow_mut(|rotations| {
            let mut draw = |pass: &mut Pass, batch: &[Block]| {
                pass.draw_blocks(batch, indoor, &view, &environment, rotations);
            };
            if matches!(plan, checkpoint::Plan::Draw) {
                draw(pass, &blocks);
                if !library && indoor && pass.lights.is_empty() && environment.fog == Fog::None {
                    pass.checkpoint.retain_complete(blocks.len());
                }
            } else {
                let mut cache = std::mem::take(&mut pass.checkpoint);
                if library {
                    cache.record(pass, plan, &blocks, &mut draw);
                } else if !cache.replay(pass, plan, &blocks, &mut draw) {
                    terrain(pass);
                    draw(pass, &blocks);
                }
                pass.checkpoint = cache;
            }
        });
        blocks.clear();
        #[cfg(test)]
        tour_cpu::lap(|t, ns| t.objects += ns);
        pass.scene_blocks = blocks;
        pass.raster
            .light(&mut pass.frame, &view, &environment, &pass.lights);
        pass.raster.finish(&mut pass.frame, &environment);
        #[cfg(test)]
        tour_cpu::lap(|t, ns| t.lighting += ns);
        #[cfg(test)]
        let start = std::time::Instant::now();
        let night_sun = (!indoor && sun < 0.5).then_some(sun);
        if scale > 1 {
            pass.image_key.get_or_insert_with(|| {
                bmux_tui::image::ImageKey::new(format!("port-meridian/view/{seat}"))
            });
        }
        if library {
            let shot = library::Shot {
                area,
                view: &view,
                environment: &environment,
                glyph,
                weather,
                night_sun,
                preview: SUBFRAME,
            };
            pass.paint_library(cx, &shot, seat);
        } else {
            pass.paint(cx, area, &view, glyph, weather, night_sun);
        }
        #[cfg(test)]
        {
            pass.conversion = start.elapsed();
            tour_cpu::lap(|t, ns| t.conversion += ns);
        }
    });
}

#[derive(Clone, Copy)]
struct Weather {
    zenith: u32,
    horizon: u32,
    cloud: u32,
    cloud_base: u32,
    air: u32,
    dusk: u32,
    twilight: f32,
    sun: Vec3,
    drift: (f32, f32),
    front: env::Front,
    overcast: f32,
    drops: bool,
    tick: u64,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Weather {
    // Pose calibration has no world coordinates; use a fixed clear sky.
    #[cfg(test)]
    fn new(tick: u64, day: f32, accent: u32, storm: bool, drops: bool) -> Self {
        let front = env::front(if storm { 2000 } else { 0 }, 0., 0.);
        Self::from_front(tick, day, accent, front, drops)
    }
    fn from_front(tick: u64, day: f32, accent: u32, front: env::Front, drops: bool) -> Self {
        let time = env::minute_of_day(tick);
        let (east, vertical) = (time * std::f64::consts::TAU / 1440.).sin_cos();
        let sun = Vec3::new(east, 0.075 - vertical * 0.85, 0.36)
            .normalized()
            .unwrap();
        let twilight = smooth(1. - (vertical.abs() as f32 / 0.52));
        let noon = lighting::daylight(day);
        let overcast = smooth((front.cloud - 0.35) / 0.55);
        let dusk = if east > 0. { 0xffbb89 } else { 0xff7449 };
        let zenith = mix(
            mix(mix(0x050920, 0x135491, noon), 0x393877, twilight),
            mix(0x090f20, 0x344d69, noon),
            overcast,
        );
        let horizon = mix(
            mix(mix(0x14223f, 0xc9e7f3, noon), 0x917fa3, twilight),
            mix(0x263246, 0xacc2ca, noon),
            overcast,
        );
        let cloud = mix(
            mix(mix(0x1e2e4c, 0xf6f5ee, noon), 0xf5b7ad, twilight),
            mix(0x1a2437, 0xa2b2bf, noon),
            overcast,
        );
        let horizon = mix(horizon, accent, 0.13 * (1. - day));
        Self {
            zenith,
            horizon,
            air: mix(horizon, zenith, 0.54),
            dusk,
            cloud_base: mix(zenith, cloud, 0.32),
            cloud,
            sun,
            twilight,
            front,
            overcast,
            drops,
            tick,
            drift: {
                let (s, c) = ((tick % 108000) as f32 * std::f32::consts::TAU / 108000.).sin_cos();
                (s * 8., c * 5.)
            },
        }
    }

    // The same directional colour sits behind the ridges and in front of them.
    fn skyline(&self, ray: Vec3) -> u32 {
        let strength = self.twilight * (1. - self.overcast);
        if strength == 0. {
            return self.horizon;
        }
        let toward = smooth(0.5 + 0.5 * ray.dot(self.sun) as f32);
        mix(self.horizon, self.dusk, strength * toward)
    }

    // BMUX stores forward depth. Integrate along the actual ray so panning a
    // ridge from centre to edge doesn't change its optical distance.
    fn haze(&self, color: u32, depth: f64, ray: Vec3, eye: f64) -> u32 {
        let length = ray.length();
        let d = (depth * length - 12.) as f32;
        if d <= 0. {
            return color;
        }
        let target = eye + depth * ray.y;
        let marine = horizon::marine_density(eye as f32, target as f32);
        let low = d * marine;
        let near = (0.39 + 0.32 * self.front.rain + 0.58 * self.front.fog).min(0.92) * low
            / (low + 108. - 73. * self.front.fog);
        // Keep some scattering above the inversion, even in clear weather.
        let path = 0.55 * d + 0.45 * low;
        let far = (0.84 + 0.14 * self.front.fog) * path / (path + self.front.visibility);
        let sky = self.skyline(ray.scale(1. / length));
        mix(mix(color, self.air, near), sky, far)
    }
}

fn banded(c: u32, mask: u32) -> Color {
    rgb(c & mask)
}

// Compare relative depths, not RGB: a painted stripe isn't a silhouette.
fn edge(frame: &FrameBuffer, x: u16, y: u16) -> Option<&'static str> {
    let depth = |a, b| frame.depth(a, b).unwrap_or(horizon::FAR * 2.);
    let a = depth(x, y);
    let b = depth(x, y + 1);
    let jump = |u: f64, v: f64| (u - v) / u.max(v);
    let dy = jump(a, b);
    let dx = if x == 0 {
        0.
    } else {
        jump(depth(x - 1, y).min(depth(x - 1, y + 1)), a.min(b))
    };
    match (dx.abs() > 0.23, dy.abs() > 0.23) {
        (true, true) => Some(if dx * dy > 0. { "/" } else { "\\" }),
        (true, false) => Some("|"),
        (false, true) => Some("-"),
        _ => None,
    }
}

fn ascii(c: u32, band: &mut u8, outline: Option<&'static str>) -> (&'static str, Style) {
    const RAMP: [&str; 10] = [".", ":", ";", "=", "+", "*", "o", "O", "#", "@"];
    let luma = (((c >> 16) * 3 + ((c >> 8) & 255) * 6 + (c & 255)) / 10) as u8;
    let level = luma / 25;
    if luma.abs_diff(band.saturating_mul(25).saturating_add(12)) > 16 {
        *band = level.min(9);
    }
    let ink = mix(c, 0xfff6dc, if outline.is_some() { 0.47 } else { 0.21 });
    let bg = mix(0x080e1c, c, 0.29);
    (
        outline.unwrap_or(RAMP[*band as usize]),
        Style::new()
            .fg(banded(ink, 0xf0f0f0))
            .bg(banded(bg, 0xf8f8f8)),
    )
}

// Mix both axes before selecting the high byte. Taking it directly from
// the XOR of two linear sequences produces diagonal chains of drops.
fn rain_sample(x: u32, row: u32) -> u32 {
    let seed = x.wrapping_mul(0x9e3779b9) ^ row.wrapping_mul(0x85ebca6b);
    (seed ^ (seed >> 16)).wrapping_mul(0x7feb352d) >> 24
}

// Keep the two-tone streak readable without turning every night drop into a lamp.
fn rain_streak(base: u32, tip: bool, night: f32) -> u32 {
    let alpha = if tip { 0.56 } else { 0.33 };
    mix(base, 0xbcd6f2, alpha * (1. - 0.45 * night))
}

impl Pass {
    fn paint(
        &mut self,
        cx: &mut PaintCx<'_, '_>,
        area: Rect,
        view: &View,
        glyph: bool,
        weather: Weather,
        night_sun: Option<f32>,
    ) {
        let w = usize::from(area.width);
        if glyph {
            self.bands.resize(w * usize::from(area.height), 0);
        }
        self.hold.resize(area.size());
        let lens = view.lens();
        let scale = view.pixels().width / area.width;
        let frame = &self.frame;
        // Even a corner ray inside this forward depth travels at most 12 m.
        let pixels = view.pixels();
        let dx = lens.cx.max(f64::from(pixels.width) - lens.cx) / lens.fx;
        let dy = lens.cy.max(f64::from(pixels.height) - lens.cy) / lens.fy;
        let clear_depth = 12. / (1. + dx * dx + dy * dy).sqrt();
        let reflective = self.surfaces.active();
        let reflection_view = reflections::ReflectionView {
            lens,
            frame,
            ground: None,
            lights: &self.lights,
            weather: &weather,
        };
        let column = |x: u16| {
            lens.basis
                .forward
                .add_scaled(lens.basis.right, (f64::from(x) + 0.5 - lens.cx) / lens.fx)
        };
        let row_factor = |y: u16| (lens.cy - f64::from(y) - 0.5) / lens.fy;
        let clear = night_sun.is_none() && !reflective;
        let shade = |x: u16, py: u16, ray: Vec3, depth: f64, mut color: u32| {
            if let Some(sun) = night_sun {
                color = lighting::night_shadows(color, sun, depth, ray.y);
            }
            if reflective {
                color = self
                    .surfaces
                    .shade(&reflection_view, [x, py], ray, depth, color);
            }
            if depth > clear_depth {
                color = weather.haze(color, depth, ray, lens.camera.eye.y);
            }
            rgb(color).rgb().unwrap()
        };
        let pixel = |x: u16, py: u16| {
            let ray = || column(x).add_scaled(lens.basis.up, row_factor(py));
            if let Some(depth) = frame.depth(x, py) {
                let c = frame.pixel(x, py).unwrap();
                if depth <= clear_depth && clear {
                    return c;
                }
                let color = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
                shade(x, py, ray(), depth, color)
            } else {
                rgb(weather.sky(ray())).rgb().unwrap()
            }
        };
        // Project the same world wind onto each lens. Shear by row, not
        // elapsed time: a small gust must not teleport the whole particle field.
        let [east, south] = weather.front.wind;
        let wind = lens
            .basis
            .right
            .dot(Vec3::new(east.into(), 0., -f64::from(south))) as f32;
        let night = night_sun.map_or(0., |sun| smooth(1. - 2. * sun));
        let rain_ink = rgb(mix(0xaccde8, 0x708ca8, night));
        let density = (weather.front.rain * 6.).ceil() as u32;
        let drop_at = |x: u16, row: u16| {
            let t = (weather.tick / 2) as u32;
            let drift = (wind * f32::from(row) / 14.).round() as i32;
            weather.drops
                && rain_sample(
                    u32::from(x).wrapping_sub_signed(drift),
                    u32::from(row).wrapping_sub(t),
                ) < density
                && frame
                    .depth(x * scale + scale / 2, 2 * row * scale + scale / 2)
                    .unwrap_or(160.)
                    > 1.
        };
        if scale > 1 {
            // One entry per fallback cell, bounded by the picture pixel budget.
            let cells = &mut self.picture_cells;
            cells.resize(w * usize::from(area.height), PictureCell::default());
            for row in 0..area.height {
                for x in 0..area.width {
                    cells[usize::from(row) * w + usize::from(x)].drop = drop_at(x, row);
                }
            }
            // Preserve both fused adds in order. Only their inputs are separable:
            // scaling up by the row factor first would round the ray differently.
            let columns = &mut self.picture_columns;
            columns.clear();
            columns.extend((0..pixels.width).map(column));
            let rows = &mut self.picture_rows;
            rows.clear();
            rows.extend((0..pixels.height).map(row_factor));
            let flat_horizon = weather.twilight * (1. - weather.overcast) == 0.;
            let payload = frame.image_payload_shaded(|x, y, scene| {
                let ray =
                    || columns[usize::from(x)].add_scaled(lens.basis.up, rows[usize::from(y)]);
                // The payload walk already read coverage and color. Only covered
                // pixels need a depth lookup; sky never needs a framebuffer read.
                let c = if let Some(c) = scene {
                    let depth = frame.depth(x, y).unwrap();
                    if depth <= clear_depth && clear {
                        c
                    } else {
                        let color = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
                        shade(x, y, ray(), depth, color)
                    }
                } else {
                    let ray = ray();
                    // Normalization cannot turn a downward ray upward.
                    let sky = if flat_horizon && ray.y <= 0. {
                        weather.horizon
                    } else {
                        weather.sky(ray)
                    };
                    rgb(sky).rgb().unwrap()
                };
                let step = y % (2 * scale);
                let index = || usize::from(y / (2 * scale)) * w + usize::from(x / scale);
                // ColorHold needs the exact shaded samples before either rain overlay.
                if (step == scale / 2 || step == scale + scale / 2) && x % scale == scale / 2 {
                    cells[index()].centers[usize::from(step >= scale)] = [c.r, c.g, c.b];
                }
                if weather.drops {
                    let streak = scale / 2 + 1 - step / 4;
                    let left = streak.min(scale - 1);
                    let offset = if wind > 0. { scale - 1 - left } else { left };
                    if x % scale == offset && cells[index()].drop {
                        let base = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
                        return rgb(rain_streak(base, step >= scale, night)).rgb().unwrap();
                    }
                }
                c
            });
            cx.push_image(FrameBuffer::image(
                self.image_key.clone().unwrap(),
                payload,
                area,
            ));
        }
        for row in 0..area.height {
            let y = 2 * row;
            for x in 0..area.width {
                let (samples, drop) = if scale > 1 {
                    let cell = self.picture_cells[usize::from(row) * w + usize::from(x)];
                    (
                        cell.centers
                            .map(|[r, g, b]| Color::Rgb(r, g, b).rgb().unwrap()),
                        cell.drop,
                    )
                } else {
                    ([pixel(x, y), pixel(x, y + 1)], drop_at(x, row))
                };
                let [upper, lower] = self.hold.hold(x, row, samples);
                let [mut a, mut b] = [upper, lower]
                    .map(|c| (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b));
                let (ch, style) = if glyph {
                    let band = &mut self.bands[usize::from(row) * w + usize::from(x)];
                    let line = edge(&self.frame, x, y);
                    if drop {
                        (
                            if wind > 0. { "\\" } else { "/" },
                            Style::new().fg(rain_ink).bg(rgb(0x202e42)),
                        )
                    } else if self.frame.depth(x, y).is_none()
                        && self.frame.depth(x, y + 1).is_none()
                        && line.is_none()
                    {
                        (
                            " ",
                            Style::new().bg(banded(mix(0x050b1c, mix(a, b, 0.5), 0.64), 0xf8f8f8)),
                        )
                    } else {
                        ascii(mix(a, b, 0.5), band, line)
                    }
                } else {
                    if drop {
                        a = rain_streak(a, false, night);
                        b = rain_streak(b, true, night);
                    }
                    let upper = banded(a, 0xfcfcfc);
                    let lower = banded(b, 0xfcfcfc);
                    if upper == lower {
                        (" ", Style::new().bg(lower))
                    } else {
                        ("▀", Style::new().fg(upper).bg(lower))
                    }
                };
                self.scanline.push(bmux_tui::paint::SizedCell {
                    symbol: ch,
                    width: 1,
                    style,
                });
            }
            // Evaluate every sample before clipping: held colors and glyph bands
            // must advance even for cells outside the current visible region.
            cx.replace_cells(
                i32::from(area.x),
                i64::from(area.y) + i64::from(row),
                self.scanline.drain(..),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bmux_tui::{buffer::Buffer, frame::Frame, geometry::Point};

    #[test]
    fn invalid_angles_and_axis_aligned_boxes_bypass_rotation_cache() {
        let mut rotations = Rotations::new();
        let mut b = Block::new(Pos::default(), 1., 2., 3., 0);
        for yaw in [-0., f32::INFINITY, f32::NAN] {
            b.yaw = yaw;
            let _ = rotations.transform(&b);
        }
        assert!(rotations.entries.iter().all(Option::is_none));
    }

    #[test]
    fn rotation_collision_requires_a_repeat_to_replace_the_resident() {
        let mut rotations = Rotations::new();
        let mut b = Block::new(Pos::default(), 1., 2., 3., 0);
        // Equal hash inputs: pitch bits rotated by 11 cancel the yaw bit change.
        let mut other = b;
        b.yaw = 1.;
        other.pitch = 0.5;
        other.yaw = f32::from_bits(b.yaw.to_bits() ^ other.pitch.to_bits().rotate_left(11));
        for part in [&b, &other, &b, &other] {
            assert_eq!(rotations.transform(part), pose::transform(part));
        }
        let resident = |r: &Rotations| r.entries.iter().flatten().next().unwrap().angles[0];
        assert_eq!(resident(&rotations), b.yaw.to_bits());
        assert_eq!(rotations.transform(&other), pose::transform(&other));
        assert_eq!(resident(&rotations), other.yaw.to_bits());
    }

    #[test]
    fn split_rotations_match_direct_transforms_bit_for_bit() {
        let mut rotations = Rotations::new();
        let bits = |a: Affine| {
            let t = a.translation;
            (
                a.matrix.map(|row| row.map(f64::to_bits)),
                [t.x, t.y, t.z].map(f64::to_bits),
            )
        };
        let mut check = |b: &Block| {
            assert_eq!(bits(rotations.transform(b)), bits(pose::transform(b)));
        };
        // Force replacements and alternate sizes, signs and translations on hits.
        for i in 0..=ROTATIONS * 2 {
            let yaw = i as f32 * 0.013;
            for pitch in [0., -0., -0.17] {
                let mut b = Block::new(Pos::new(-0., 3., 0.), 1., 2., 3., 0);
                b.yaw = yaw;
                b.pitch = pitch;
                b.roll = pitch * 2.;
                check(&b);
                b.size = Pos::new(0.01, -0., 8.75);
                b.pos = Pos::new(3200., -4., -6500.);
                check(&b);
            }
        }
        let mut g = crate::fresh(2);
        for (seat, (x, z)) in [(2., 67.), (3200., -6500.)].into_iter().enumerate() {
            let eye = Pos::new(x, world::height(x, z), z);
            g.players[seat].pos = eye;
        }
        for seat in [0, 1, 0] {
            let mut blocks = scene::blocks(&g, seat);
            world::skyline(g.players[seat].pos, &mut blocks);
            for b in &blocks {
                check(b);
            }
        }
    }

    #[test]
    fn row_rejection_keeps_snap_boundaries_and_near_crossings() {
        use bmux_tui_components::world::Camera;
        let camera = Camera::new(Vec3::new(0., 0., 0.), Vec3::Z);
        let view = View::new(&camera, Rect::new(0, 0, 80, 24).size(), 2.).unwrap();
        let at = |row: f64| Vec3::new(0., -row * 100. / view.lens().fy, 100.);
        assert!(misses_rows(&view, at(0.25), at(0.)));
        for row in [-0.501, -0.5, 0.499, 0.5, 0.501] {
            assert!(!misses_rows(&view, at(row), at(row)));
        }
        assert!(!misses_rows(&view, Vec3::new(0., 0., -1.), at(0.)));
    }

    #[test]
    fn row_rejection_matches_unculled_depth_and_color() {
        use bmux_tui_components::world::Camera;
        let mut skipped = 0;
        let env = Environment::default();
        for (tx, tz) in [(0, 0), (-6, 5), (-94, 66), (80, -163)] {
            let tiles: Vec<_> = (-2..=2).map(|dx| ground(tx + dx, tz)).collect();
            let x = (tx * 40 + 20) as f32;
            let z = (tz * 40 + 20) as f32;
            let y = world::height(x, z);
            for (w, h, scale) in [(41, 15, 1), (120, 40, 1), (61, 24, 5)] {
                for (d, height, pitch, side) in [
                    (0., 1.6, -0.3, 0.4),
                    (120., 0.1, 0., 0.),
                    (159., 1.6, 0.08, -0.6),
                    (140., 4., -0.02, 0.9),
                ] {
                    let eye = point(Pos::new(x, y + height, z - d));
                    let camera = Camera::new(eye, eye + Vec3::new(side, pitch, -1.))
                        .clip(0.08, horizon::FAR);
                    let view = View::with_density(
                        &camera,
                        Rect::new(0, 0, w, h).size(),
                        2.,
                        [scale, scale * 2],
                    )
                    .unwrap();
                    let mut draw = |reject| {
                        let mut frame = FrameBuffer::new();
                        let mut raster = bmux_tui_components::raster3d::Rasterizer::new();
                        raster.begin(&mut frame, &view, &env);
                        for mesh in &tiles {
                            let (min, max) = mesh.bounds().unwrap();
                            if reject && misses_rows(&view, min, max) {
                                skipped += usize::from(view.box_visible(min, max));
                                continue;
                            }
                            raster.draw(&mut frame, &view, &env, mesh, &Instance::IDENTITY);
                        }
                        frame.digest()
                    };
                    assert_eq!(draw(false), draw(true));
                }
            }
        }
        assert!(skipped > 0);
    }

    #[test]
    fn warm_first_edge_before_fast_or_diagonal_crossings() {
        let mut g = crate::fresh(1);
        let p = &mut g.players[0];
        p.pos = Pos::new(39., 0., -2.);
        let last = Some((10, Pos::new(36., 0., -1.)));
        assert_eq!(next_tiles(11, p, last), [Some((1, -1)), None]);
        assert_eq!(next_tiles(10, p, last), [None; 2]);
        assert_eq!(next_tiles(100, p, last), [None; 2]);
        p.pos = Pos::new(36., 0., -1.);
        assert_eq!(next_tiles(11, p, last), [None; 2]);
    }

    #[test]
    fn corner_lookahead_is_ordered_and_stays_in_the_halo() {
        let mut game = crate::fresh(1);
        let p = &mut game.players[0];
        p.pos = Pos::new(-1., 0., -38.);
        let predict = |x, z| next_tiles(11, p, Some((10, Pos::new(x, 0., z))));
        assert_eq!(predict(-2., -37.), [Some((0, -1)), Some((0, -2))]);
        assert_eq!(predict(-2., -35.), [Some((-1, -2)), Some((0, -2))]);
        assert_eq!(predict(-2., -36.), [Some((0, -2)), None]);
        // A second X crossing would precede the Z crossing.
        assert_eq!(predict(-5., -37.875), [Some((0, -1)), None]);
        assert_eq!(predict(-25., -37.), [None; 2]);
    }

    #[test]
    fn near_slots_cover_the_halo_and_reject_wrapped_coordinates() {
        let mut tiles = NearTiles(std::array::from_fn(|_| None));
        let mesh = Rc::new(Ground::new(Mesh::new()));
        for x in -7..=3 {
            for z in -5..=5 {
                tiles.entry(x, z).mesh = Some(mesh.clone());
            }
        }
        assert_eq!(Rc::strong_count(&mesh), 122);
        assert!(tiles.mesh(4, -5).is_none());
        assert!(tiles.mesh(-7, 6).is_none());
        let wrapped = tiles.entry(4, 6);
        assert!(wrapped.mesh.is_none());
        assert_eq!(
            wrapped.center(),
            point(Pos::new(180., world::height(180., 260.), 260.))
        );
        assert!(tiles.mesh(-7, -5).is_none());
        assert!(tiles.mesh(-7, -4).is_some());
    }

    #[test]
    fn shared_ready_near_slot_reuses_published_geometry() {
        let mut tiles = NearTiles(std::array::from_fn(|_| None));
        let worker = NearOutput::default();
        let tile = tiles.entry(5, 2);
        tile.pending = Some(worker.clone());
        worker.set(Arc::new(ground(5, 2))).unwrap();
        let published = worker.get().unwrap();
        take_near_counts();
        let misses = trace_terrain(|| {
            assert!(std::ptr::eq(
                tile.resolve(|| None).source(),
                published.as_ref()
            ));
        });
        assert_eq!(misses.near.total(), 0);
        assert_eq!(take_near_counts().ready, 1);
        assert!(tile.pending.is_none());
    }

    #[test]
    fn deceleration_keeps_completed_edge_and_cancels_unfinished_work() {
        let mut tiles = NearTiles(std::array::from_fn(|_| None));
        tiles.predict((0, 0), (1, 0), |_, _| None, |_, _| true, &mut 2);
        let source = Arc::new(ground(5, 0));
        tiles
            .entry(5, 0)
            .pending
            .as_ref()
            .unwrap()
            .set(source.clone())
            .unwrap();
        let queued = Arc::downgrade(tiles.entry(5, -1).pending.as_ref().unwrap());
        tiles.retain_predictions((0, 0), [None; 2]);
        assert!(queued.upgrade().is_none());
        assert!(tiles.mesh(5, 0).is_none());
        let tile = tiles.entry(5, 0);
        assert!(tile.center.get().is_none());
        assert!(std::ptr::eq(
            tile.resolve(|| None).source(),
            source.as_ref()
        ));
    }

    #[test]
    fn wrapped_slot_releases_retained_prediction() {
        let mut tiles = NearTiles(std::array::from_fn(|_| None));
        let ticket = NearOutput::default();
        ticket.set(Arc::new(Mesh::new())).unwrap();
        let source = Arc::downgrade(ticket.get().unwrap());
        tiles.entry(-5, 0).pending = Some(ticket);
        tiles.retain_predictions((0, 0), [None; 2]);
        assert!(source.upgrade().is_some());
        let replacement = tiles.entry(-5 + SIDE, 0);
        assert!(replacement.pending.is_none() && replacement.mesh.is_none());
        assert!(source.upgrade().is_none());
    }

    #[test]
    fn late_publication_cannot_replace_near_fallback() {
        let mut tiles = NearTiles(std::array::from_fn(|_| None));
        let worker = NearOutput::default();
        let tile = tiles.entry(5, 2);
        tile.pending = Some(worker.clone());
        let misses = trace_terrain(|| {
            assert_eq!(tile.resolve(|| None).source(), &ground(5, 2));
        });
        assert_eq!(misses.near.pending, 1);
        assert!(tile.pending.is_none());
        let fallback = tile.mesh.as_ref().unwrap().clone();
        worker.set(Arc::new(Mesh::new())).unwrap();
        assert!(Rc::ptr_eq(tile.resolve(|| None), &fallback));
    }

    #[test]
    fn near_counts_classify_first_resolution_only() {
        let mut tiles = NearTiles(std::array::from_fn(|_| None));
        take_near_counts();
        tiles.predict(
            (0, 0),
            (1, 0),
            |_, z| (z == 0).then(|| Rc::new(Ground::new(Mesh::new()))),
            |(_, z), slot| {
                if z == -1 {
                    slot.set(Arc::new(Mesh::new())).unwrap();
                }
                true
            },
            &mut 2,
        );
        let misses = trace_terrain(|| {
            for z in [-1, 1, 2, 2] {
                tiles.entry(5, z).resolve(|| None);
            }
            tiles
                .entry(5, 3)
                .resolve(|| Some(Rc::new(Ground::new(Mesh::new()))));
        });
        assert_eq!((misses.near.total(), misses.far.total()), (2, 0));
        assert_eq!(misses.near.not_requested, 1);
        assert_eq!(misses.near.pending, 1);
        let warm = trace_terrain(|| {
            tiles.entry(5, 2).resolve(|| None);
        });
        assert_eq!(warm.near.total() + warm.far.total(), 0);
        assert!(warm.wall.is_zero());
        assert_eq!(
            take_near_counts(),
            NearCounts {
                queued: 2,
                rejected: 0,
                predicted_peer: 1,
                ready: 1,
                peer: 1,
                pending: 1,
                not_requested: 1
            }
        );
        assert_eq!(take_near_counts(), NearCounts::default());
    }

    #[test]
    fn fringe_uses_only_spare_requests_and_clips_at_signed_window_edges() {
        let mut tiles = NearTiles(std::array::from_fn(|_| None));
        let current = (-12, -7);
        let mut visible = [0u16; 9];
        visible[0] = 1 << 8;
        // A wrapped mesh must not suppress the exact invisible neighbour.
        tiles.entry(-5, -4).mesh = Some(Rc::new(Ground::new(Mesh::new())));
        let jobs = RefCell::new(Vec::new());
        let submit = |key, _: &NearOutput| {
            jobs.borrow_mut().push(key);
            true
        };
        let mut remaining = 2;
        tiles.predict(
            current,
            (-11, -7),
            |_, z| (z != -7).then(|| Rc::new(Ground::new(Mesh::new()))),
            submit,
            &mut remaining,
        );
        assert_eq!(remaining, 1);
        tiles.fringe(current, visible, |_, _| None, submit, &mut remaining);
        assert_eq!(remaining, 0);
        assert_eq!(jobs.borrow().as_slice(), &[(-7, -7), (-16, -4)]);
        // A second view cannot restart the budget. Next frame skips pending
        // neighbours and does not wrap the mask into the opposite edge.
        tiles.fringe(current, visible, |_, _| None, submit, &mut remaining);
        assert_eq!(jobs.borrow().len(), 2);
        tiles.fringe(current, visible, |_, _| None, submit, &mut 2);
        assert_eq!(&jobs.borrow()[2..], &[(-15, -4), (-15, -3)]);
        tiles.fringe(current, visible, |_, _| None, submit, &mut 2);
        assert_eq!(&jobs.borrow()[4..], &[(-16, -5), (-15, -5)]);
    }

    #[test]
    fn spare_ticks_cover_a_reverse_turn_without_duplicate_or_outside_work() {
        let mut tiles = NearTiles(std::array::from_fn(|_| None));
        let mut visible = [0; 9];
        visible[0] = 1;
        let jobs = RefCell::new(std::collections::HashSet::new());
        for tick in 1..=41 {
            tiles.fringe(
                (-6, 3),
                visible,
                |_, _| None,
                |key, _: &NearOutput| {
                    assert!(jobs.borrow_mut().insert(key));
                    true
                },
                &mut 2,
            );
            assert_eq!(jobs.borrow().len(), (tick * 2).min(80));
        }
        for x in -10..=-2 {
            for z in -1..=7 {
                assert_eq!(jobs.borrow().contains(&(x, z)), (x, z) != (-10, -1));
            }
        }
        let rear = tiles.entry(-2, 7);
        assert!(rear.center.get().is_none());
        assert!(
            rear.pending
                .as_ref()
                .unwrap()
                .set(Arc::new(ground(-2, 7)))
                .is_ok()
        );
        take_near_counts();
        assert_eq!(rear.resolve(|| None).source(), &ground(-2, 7));
        assert_eq!(
            take_near_counts(),
            NearCounts {
                ready: 1,
                ..Default::default()
            }
        );
    }

    #[test]
    fn near_prediction_skips_cached_tiles_without_spending_the_budget() {
        let mut tiles = NearTiles(std::array::from_fn(|_| None));
        tiles.entry(0, -5).mesh = Some(Rc::new(Ground::new(Mesh::new())));
        let jobs = RefCell::new(Vec::new());
        tiles.predict(
            (0, 0),
            (0, -1),
            |_, _| None,
            |key, _| {
                jobs.borrow_mut().push(key);
                true
            },
            &mut 2,
        );
        assert_eq!(jobs.into_inner(), [(-1, -5), (1, -5)]);
    }

    #[test]
    fn near_prediction_only_queues_the_new_edge_and_cancels_on_turn() {
        let mut tiles = NearTiles(std::array::from_fn(|_| None));
        let current = (-3, 2);
        let next = (-2, 1);
        let jobs = RefCell::new(Vec::new());
        let submit = |key, slot: &NearOutput| {
            jobs.borrow_mut()
                .push((key, std::sync::Arc::downgrade(slot)));
            true
        };
        for frame in 1..=10 {
            tiles.predict(current, next, |_, _| None, submit, &mut 2);
            assert_eq!(jobs.borrow().len(), (frame * 2).min(17));
        }
        let jobs = jobs.into_inner();
        assert_eq!([jobs[0].0, jobs[1].0], [(2, 1), (-2, -3)]);
        for &((x, z), ref slot) in &jobs {
            assert!(x == 2 || z == -3);
            let entry = tiles.entry(x, z);
            assert!(entry.center.get().is_none() && entry.mesh.is_none());
            assert!(slot.upgrade().is_some());
        }
        tiles.retain_predictions(current, [Some((-2, 2)), None]);
        assert_eq!(
            jobs.iter()
                .filter(|(_, slot)| slot.upgrade().is_some())
                .count(),
            8
        );
        tiles.retain_predictions(current, [None; 2]);
        assert!(jobs.iter().all(|(_, slot)| slot.upgrade().is_none()));
    }

    #[test]
    fn idle_spawn_reuses_draws_beyond_the_first_change() {
        let run = |reuse: bool| {
            PASSES.with_borrow_mut(Vec::clear);
            let mut game = crate::fresh(1);
            let area = Rect::new(0, 0, 120, 40);
            let mut out = Vec::new();
            if !reuse {
                PASSES.with_borrow_mut(|passes| {
                    let mut pass = Pass::default();
                    pass.checkpoint.bypass = true;
                    passes.push(pass);
                });
            }
            let mut saved = 0;
            for _ in 0..8 {
                crate::advance(&mut game, &[]);
                let mut buffer = Buffer::empty(area);
                draw(
                    &mut PaintCx::new(&mut Frame::new(&mut buffer)),
                    area,
                    &game,
                    0,
                    false,
                    true,
                );
                PASSES.with_borrow_mut(|passes| {
                    let pass = &mut passes[0];
                    out.push((pass.frame.digest(), buffer));
                    saved += pass.checkpoint.reused_after_gap;
                });
            }
            if reuse {
                PASSES.with_borrow(|passes| {
                    eprintln!(
                        "idle_spawn first changed visible draw: {:?}; reused after gap: {saved}",
                        passes[0].checkpoint.first_change
                    )
                });
                assert!(saved >= 100, "only {saved} post-gap draws reused");
            }
            out
        };
        assert_eq!(run(false), run(true));
    }

    #[test]
    fn checkpoint_matches_full_rgb_and_depth_through_motion_and_resize() {
        let run = |reuse: bool| {
            PASSES.with_borrow_mut(Vec::clear);
            let mut game = crate::fresh(1);
            let mut out = Vec::new();
            let mut hits = 0;
            for i in 0..18 {
                crate::advance(&mut game, &[]);
                if i == 6 {
                    game.players[0].yaw += 0.5;
                }
                if i == 15 {
                    game.players[0].pos = Pos::new(2., 0., 67.);
                }
                let area = Rect::new(0, 0, if i < 10 { 64 } else { 80 }, 24);
                if !reuse {
                    PASSES.with_borrow_mut(|passes| {
                        if let Some(p) = passes.first_mut() {
                            p.checkpoint = Default::default();
                        }
                    });
                }
                let mut buffer = Buffer::empty(area);
                draw(
                    &mut PaintCx::new(&mut Frame::new(&mut buffer)),
                    area,
                    &game,
                    0,
                    false,
                    false,
                );
                PASSES.with_borrow(|passes| {
                    let pass = &passes[0];
                    hits += pass.checkpoint.hits;
                    out.push(pass.frame.digest());
                });
            }
            if reuse {
                assert!(hits > 0);
            }
            out
        };
        assert_eq!(run(false), run(true));
    }

    #[test]
    fn previews_leave_replay_camera_and_prediction_at_the_last_endpoint() {
        let area = Rect::new(0, 0, 32, 16);
        let paint = |game: &Game, preview: bool| {
            let mut buffer = Buffer::empty(area);
            let mut frame = Frame::new(&mut buffer);
            let mut cx = PaintCx::new(&mut frame);
            let draw = if preview { draw_subframe } else { draw_mode };
            draw(
                &mut cx,
                area,
                game,
                0,
                true,
                CameraMode::Chase,
                Look::default(),
            );
        };
        let mut game = crate::fresh(1);
        game.tick = 10;
        PASSES.with_borrow_mut(Vec::clear);
        paint(&game, false);
        let state = || {
            PASSES.with_borrow(|passes| {
                let p = &passes[0];
                (
                    p.motion.clone(),
                    p.last_pose,
                    p.bands.clone(),
                    p.hold.clone(),
                )
            })
        };
        let pos = game.players[0].pos;
        let edge = (
            (pos.x / 40.).floor() as i32 + 5,
            (pos.z / 40.).floor() as i32,
        );
        let request = NearOutput::default();
        PASSES.with_borrow_mut(|passes| {
            passes[0].tiles.entry(edge.0, edge.1).pending = Some(request.clone());
        });
        // Repainting an unchanged endpoint must not interpret zero elapsed
        // ticks as a request to cancel the predicted edge either.
        paint(&game, false);
        assert_eq!(std::sync::Arc::strong_count(&request), 2);
        let before = state();
        let budget = NEAR_BUDGET.get();
        game.tick += 1;
        let bands = || {
            PASSES.with_borrow(|passes| {
                let p = &passes[0];
                (p.bands.as_ptr(), p.preview_bands.as_ptr())
            })
        };
        let original = bands().0;
        let mut storage = None;
        for offset in [0.1, 0.2] {
            game.players[0].pos.x = pos.x + offset;
            paint(&game, true);
            let (endpoint, scratch) = bands();
            assert_eq!(endpoint, original);
            assert_ne!(endpoint, scratch);
            assert_eq!(*storage.get_or_insert(scratch), scratch);
            assert_eq!(state(), before);
            assert_eq!(NEAR_BUDGET.get(), budget);
            assert_eq!(std::sync::Arc::strong_count(&request), 2);
        }
        game.players[0].pos.x = pos.x + 0.4;
        paint(&game, false);
        let after = state();
        assert_eq!(after.1, Some((11, game.players[0].pos)));
        PASSES.with_borrow_mut(|passes| {
            let director = &mut passes[0].director;
            let first = director.select(&game, CameraMode::Replay).0.unwrap();
            assert_eq!(first.tick, 10);
            game.tick += 4;
            let replay = director.select(&game, CameraMode::Replay).0.unwrap();
            assert_eq!(replay.tick, 11);
            assert_eq!(replay.players[0].pos, game.players[0].pos);
        });
        // Compare the endpoint's actual camera history with 30 Hz alone.
        PASSES.with_borrow_mut(Vec::clear);
        game.tick = 10;
        game.players[0].pos = pos;
        paint(&game, false);
        paint(&game, false);
        game.tick = 11;
        game.players[0].pos.x += 0.4;
        paint(&game, false);
        assert_eq!(state().0, after.0);
    }

    #[test]
    fn split_draws_retain_separate_scene_allocations() {
        let game = crate::fresh(2);
        let area = Rect::new(0, 0, 32, 16);
        PASSES.with_borrow_mut(Vec::clear);
        let render = |seat| {
            let mut buffer = Buffer::empty(area);
            let mut frame = Frame::new(&mut buffer);
            let mut cx = PaintCx::new(&mut frame);
            draw(&mut cx, area, &game, seat, false, true);
            PASSES.with_borrow(|passes| {
                let blocks = &passes[seat].scene_blocks;
                assert!(blocks.is_empty() && blocks.capacity() > 0);
                (blocks.as_ptr(), blocks.capacity())
            })
        };
        let a = render(0);
        let b = render(1);
        assert_ne!(a.0, b.0);
        assert_eq!(render(0), a);
        assert_eq!(render(1), b);
    }

    #[test]
    fn split_views_reuse_ground_on_cold_draw() {
        let mut game = crate::fresh(2);
        game.players[1] = game.players[0].clone();
        let area = Rect::new(0, 0, 60, 40);
        PASSES.with_borrow_mut(Vec::clear);
        for seat in [0, 1] {
            let mut buffer = Buffer::empty(area);
            let mut frame = Frame::new(&mut buffer);
            let mut cx = PaintCx::new(&mut frame);
            take_survey_time();
            draw(&mut cx, area, &game, seat, false, true);
            assert_eq!(take_survey_time().is_zero(), seat == 1);
        }
        PASSES.with_borrow(|passes| {
            let mut shared = 0;
            for entry in passes[1].tiles.0.iter().flatten() {
                if let Some(mesh) = &entry.mesh {
                    let (x, z) = entry.key;
                    assert!(Rc::ptr_eq(mesh, passes[0].tiles.mesh(x, z).unwrap()));
                    shared += 1;
                }
            }
            assert!(shared > 0);
        });
    }

    #[test]
    fn equal_sight_lines_keep_their_haze_when_panning() {
        let sky = Weather::new(0, env::light(0), 0xb8a0ff, false, false);
        let ray = Vec3::new(1., 0., 0.);
        let edge = ray.scale(1.25);
        assert_eq!(sky.haze(0x143556, 9., edge, 0.), 0x143556);
        assert_eq!(sky.haze(0, 400., ray, 0.), sky.haze(0, 320., edge, 0.));
        let contrast =
            |y| (sky.haze(0xffffff, 400., ray, y) & 255) - (sky.haze(0, 400., ray, y) & 255);
        assert!(contrast(360.) > contrast(0.));
    }

    #[test]
    fn dawn_colour_follows_the_sun_until_rain_closes_in() {
        let east = Vec3::new(1., 0., 0.);
        let west = east.scale(-1.);
        let clear = env::Front {
            cloud: 0.,
            rain: 0.,
            fog: 0.,
            visibility: 2600.,
            wind: [0.; 2],
        };
        let make = |front| Weather::from_front(0, env::light(0), 0xb8a0ff, front, false);
        let dawn = make(clear);
        assert!(dawn.sky(east) >> 16 > dawn.sky(west) >> 16);
        assert!(dawn.haze(0, 3000., east, 0.) >> 16 > dawn.haze(0, 3000., west, 0.) >> 16);
        let rain = make(env::Front {
            cloud: 1.,
            rain: 1.,
            visibility: 190.,
            ..clear
        });
        assert_eq!(rain.sky(east), rain.sky(west));
        assert_eq!(rain.haze(0, 3000., east, 0.), rain.haze(0, 3000., west, 0.));
    }

    #[test]
    fn picture_hold_matches_direct_centers_before_rain() {
        crate::stage::classic_only();
        let area = Rect::new(0, 0, 7, 3);
        let camera = bmux_tui_components::world::Camera::new(Vec3::ZERO, Vec3::new(0., 0., -1.));
        let mut pass = Pass {
            image_key: Some(bmux_tui::image::ImageKey::new("test")),
            ..Pass::default()
        };
        let mut expected = ColorHold::new(4);
        expected.resize(area.size());
        let mut front = env::front(0, 0., 0.);
        front.wind = [0., 0.];
        front.rain = 1.;
        for scale in 2..=5 {
            let view = View::with_density(&camera, area.size(), 2., [scale, 2 * scale]).unwrap();
            pass.raster
                .begin(&mut pass.frame, &view, &Environment::default());
            let lens = view.lens();
            for drops in [true, false] {
                // At tick zero the first cell always gets a streak when rain is enabled.
                let sky = || Weather::from_front(0, 0.5, 0xb8a0ff, front, drops);
                let mut buffer = Buffer::empty(area);
                pass.paint(
                    &mut PaintCx::new(&mut Frame::new(&mut buffer)),
                    area,
                    &view,
                    false,
                    sky(),
                    None,
                );
                assert_eq!(pass.picture_cells[0].drop, drops);
                let weather = sky();
                for row in 0..area.height {
                    for x in 0..area.width {
                        let samples = [2 * row, 2 * row + 1].map(|py| {
                            let px = x * scale + scale / 2;
                            let py = py * scale + scale / 2;
                            let ray = lens
                                .basis
                                .forward
                                .add_scaled(
                                    lens.basis.right,
                                    (f64::from(px) + 0.5 - lens.cx) / lens.fx,
                                )
                                .add_scaled(
                                    lens.basis.up,
                                    (lens.cy - f64::from(py) - 0.5) / lens.fy,
                                );
                            rgb(weather.sky(ray)).rgb().unwrap()
                        });
                        let _ = expected.hold(x, row, samples);
                    }
                }
                assert_eq!(pass.hold, expected);
            }
        }
    }

    #[test]
    fn sunset_clouds_are_stable_in_both_cell_styles() {
        let area = Rect::new(0, 0, 80, 24);
        let tick = 730 * 450;
        let make_sky = || {
            Weather::from_front(
                tick,
                env::light(tick),
                0xb8a0ff,
                env::front(tick, 0., 0.),
                false,
            )
        };
        let sky = make_sky();
        assert!(sky.sun.x < -0.9);
        let west = sky.sky(sky.sun);
        let east = sky.sky(Vec3::new(-sky.sun.x, sky.sun.y, sky.sun.z));
        assert!(west & 255 > east & 255);
        let camera =
            bmux_tui_components::world::Camera::new(Vec3::ZERO, Vec3::new(-1., 0.35, 0.36));
        let view = View::new(&camera, area.size(), 2.).unwrap();
        let mut pass = Pass::default();
        pass.frame.resize(area.size());
        pass.raster
            .begin(&mut pass.frame, &view, &Environment::default());
        for glyph in [false, true] {
            let mut buffer = Buffer::empty(area);
            let mut capture = || {
                pass.paint(
                    &mut PaintCx::new(&mut Frame::new(&mut buffer)),
                    area,
                    &view,
                    glyph,
                    make_sky(),
                    None,
                );
                (0..area.width)
                    .map(|x| buffer.get(Point::new(x, 10)).unwrap().style)
                    .collect::<Vec<_>>()
            };
            let row = capture();
            assert_eq!(row, capture());
            assert!(row.windows(2).filter(|p| p[0] != p[1]).count() > 5);
        }
    }

    #[test]
    fn horizon_peaks_reach_the_bmux_depth_buffer() {
        crate::stage::classic_only();
        let area = Rect::new(0, 0, 120, 40);
        let mut g = crate::fresh(1);
        g.tick = 170100;
        for (x, z, height) in [(0., 240., 0.), (0., 80., 35.)] {
            let p = &mut g.players[0];
            p.pos = Pos::new(x, world::height(x, z) + height, z);
            p.yaw = 0.;
            let mut buffer = Buffer::empty(area);
            draw_look(
                &mut PaintCx::new(&mut Frame::new(&mut buffer)),
                area,
                &g,
                0,
                false,
                true,
                Look {
                    pitch: 0.10,
                    ..Look::default()
                },
            );
            PASSES.with_borrow(|passes| {
                let frame = &passes[0].frame;
                let mut far = 0;
                let mut peak = 40;
                for y in 0..40 {
                    for x in 0..120 {
                        if frame.depth(x, y).is_some_and(|d| d > 500.) {
                            far += 1;
                            peak = peak.min(y);
                        }
                    }
                }
                println!(
                    "elevation +{height}m: {far} distant samples above horizon, peak {}px above",
                    40 - peak
                );
                assert!(far > 10 && peak < 37);
            });
        }
    }

    #[test]
    fn ground_material_survives_the_detail_boundary() {
        for (x, z) in [(24., 15.), (0., 40.), (-86., 157.), (40., 40.)] {
            let face = world::urban::ground(x, z);
            assert_eq!(
                horizon::material(x, z, world::height(x, z), 0.),
                face.material.color(x, z),
                "{x},{z}"
            );
        }
        // The country control crosses a real road. Neither a warm curb nor
        // a tactile pad may leak out of the city tile cache.
        let mut rural_samples = 0;
        for x in -1200..-1160 {
            for z in 1480..1520 {
                let (x, z) = (x as f32, z as f32);
                let face = world::urban::ground(x, z);
                if matches!(
                    face.usage,
                    world::urban::Use::Road | world::urban::Use::Shoulder
                ) {
                    assert_eq!(
                        horizon::material(x, z, world::height(x, z), 0.),
                        face.material.color(x, z)
                    );
                    rural_samples += 1;
                }
            }
        }
        assert!(rural_samples > 0);
        let tile = ground(-30, 37);
        let mut shoulder = false;
        for tri in tile.triangles() {
            let c = tri.color.unwrap();
            let color = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
            assert!(!matches!(color, 0xd1c7b4 | 0xe3b45a | 0xddd8c7));
            shoulder |= matches!(color, 0xa99577 | 0xad9b7f);
        }
        assert!(shoulder);
    }

    #[test]
    #[ignore = "serial camera survey: print cold tile and first draw costs"]
    fn ground_cameras() {
        use std::time::Instant;
        let area = Rect::new(0, 0, 120, 40);
        let mut output = Buffer::empty(area);
        let mut game = crate::fresh(1);
        use std::f32::consts::{FRAC_PI_2, PI};
        for (name, x, z, yaw) in [
            ("First Rise", 24., 15., PI),
            ("Salt Exchange", 8., 17., 2.9),
            ("Jade Street", 24., 88., -FRAC_PI_2),
            ("Lantern Court", -86., 162., 3.15),
            ("Northlight Works", -804., -139., -2.05),
            ("Ridge", 3., 240., 0.12),
            ("train approach", 8., 9., -FRAC_PI_2),
            ("Basalt Pass", -1185., 1515., -0.7),
        ] {
            let p = &mut game.players[0];
            p.pos = Pos::new(x, world::height(x, z), z);
            p.yaw = yaw;
            let start = Instant::now();
            let tile = ground((x / 40.).floor() as i32, (z / 40.).floor() as i32);
            eprintln!(
                "{name} {x},{z} yaw={yaw}: {:?}, {} vertices, {} triangles",
                start.elapsed(),
                tile.vertices().len(),
                tile.triangles().len()
            );
            for tick in [170100, 437400] {
                game.tick = tick;
                for glyph in [false, true] {
                    PASSES.with_borrow_mut(Vec::clear);
                    output.reset(area);
                    let mut frame = Frame::new(&mut output);
                    let mut cx = PaintCx::new(&mut frame);
                    let start = Instant::now();
                    draw(&mut cx, area, &game, 0, glyph, false);
                    eprintln!(" {tick} glyph={glyph}: {:?}", start.elapsed());
                    std::hint::black_box(&output);
                }
            }
        }
    }

    #[test]
    fn surveyed_core_has_crossings_and_no_retired_grid_paint() {
        // Check both sides of the former 80 m rows near the curved market streets.
        let mut crossings = 0;
        let mut centerlines = 0;
        for tx in -11..=0 {
            for tz in 1..=3 {
                let tile = ground(tx, tz);
                for tri in tile.triangles() {
                    let c = tri.color.unwrap();
                    let color = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
                    match color {
                        0xddd8c7 => crossings += 1,
                        0xffbf54 => centerlines += 1,
                        0xcccabf | 0xc6c4b6 | 0xffcb69 => panic!("retired grid paint"),
                        _ => continue,
                    }
                    let [a, b, c] = tri.indices.map(|i| tile.vertices()[i as usize].position);
                    let centroid = (a + b + c).scale(1. / 3.);
                    let distance = world::road_distance(centroid.x as f32, -centroid.z as f32);
                    assert!(distance <= 6., "paint outside surveyed road: {centroid:?}");
                }
            }
        }
        assert!(crossings > 0 && centerlines > 0);
    }

    #[test]
    fn retired_intersection_has_no_paint() {
        // Find a former 80 m junction away from *any* surveyed road.
        let tx = (10..55)
            .find(|&i| world::road_distance((i * 80) as f32, 800.) > 75.)
            .unwrap()
            * 2;
        let tile = ground(tx, 20);
        assert!(!tile.triangles().is_empty());
        for tri in tile.triangles() {
            let c = tri.color.unwrap();
            let color = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
            assert!(!matches!(
                color,
                0xffcb69 | 0xcccabf | 0xc6c4b6 | 0x464e59 | 0xffbf54 | 0xdcd6bf | 0xaaa398
            ));
        }
    }

    #[test]
    fn shared_ground_samples_preserve_ordered_mesh_bits() {
        let mut edges = [None; EDGE_SLOTS];
        let bits = |p: Vec3| [p.x, p.y, p.z].map(f64::to_bits);
        // Both seam directions, garage cut, graded paint, coast and a cache wrap.
        for (x, z) in [
            (0, 0),
            (0, 1),
            (-1, 1),
            (-3, -2),
            (-3, -1),
            (-6, 5),
            (-5, 5),
            (128, -206),
            (512, 0),
            (0, 0),
        ] {
            let expected = ground_mesh(x, z, None, ground_sample);
            let mut calls = 0;
            let actual = ground_mesh(x, z, Some(&mut edges), |x, z| {
                calls += 1;
                ground_sample(x, z)
            });
            if (x, z) == (0, 1) || (x, z) == (-1, 1) {
                assert_eq!(calls, MARKS * (MARKS - 1));
            }
            assert_eq!(actual.triangles(), expected.triangles());
            assert_eq!(actual.vertices().len(), expected.vertices().len());
            for (a, b) in actual.vertices().iter().zip(expected.vertices()) {
                assert_eq!(bits(a.position), bits(b.position));
                assert_eq!(a.normal.map(bits), b.normal.map(bits));
                assert_eq!(a.color, b.color);
            }
        }
    }

    #[test]
    fn terrain_tiles_share_the_survey_at_their_seam() {
        let left = ground(-6, 5);
        let right = ground(-5, 5);
        let seam = |mesh: &Mesh| {
            mesh.vertices()
                .iter()
                .map(|v| v.position)
                .filter(|v| v.x == -200.)
                .collect::<Vec<_>>()
        };
        let edge = seam(&left);
        assert!(edge.len() > 20);
        // Survey vertices precede the paint cuts. Each additional edge point
        // must lie on the identical shared segment, even at a T-junction.
        let count = marks(5).len();
        let (survey, cuts) = edge.split_at(count);
        let other = seam(&right);
        assert_eq!(survey, &other[..count]);
        for p in survey {
            assert_eq!(p.y, f64::from(world::height(p.x as f32, -p.z as f32)));
        }
        assert!(!cuts.is_empty());
        for p in cuts.iter().chain(&other[count..]) {
            assert!(survey.windows(2).any(|pair| {
                let [a, b] = [pair[0], pair[1]];
                let t = (p.z - a.z) / (b.z - a.z);
                (0.0..=1.0).contains(&t) && (a.y + t * (b.y - a.y) - p.y).abs() < 1e-8
            }));
        }
    }

    #[test]
    fn camera_modes_draw_distinct_street_views_in_both_styles() {
        crate::stage::classic_only();
        use CameraMode::*;
        let mut g = crate::fresh(1);
        g.tick = 170100;
        let area = Rect::new(0, 0, 80, 24);
        for glyph in [false, true] {
            PASSES.with_borrow_mut(Vec::clear);
            let mut views = Vec::new();
            for mode in [Chase, First, Cockpit, Hood, Photo, Replay] {
                let p = &mut g.players[0];
                p.pos = Pos::new(3., world::height(3., 42.), 42.);
                p.car = matches!(mode, Cockpit | Hood | Photo | Replay).then_some(1);
                if p.car.is_some() {
                    g.cars[1].pos = p.pos;
                    g.cars[1].yaw = p.yaw;
                } else {
                    g.cars[1].pos = Pos::new(30., 0., 42.);
                }
                g.tick += 1;
                let mut buffer = Buffer::empty(area);
                draw_mode(
                    &mut PaintCx::new(&mut Frame::new(&mut buffer)),
                    area,
                    &g,
                    0,
                    glyph,
                    mode,
                    Look::default(),
                );
                PASSES.with_borrow(|passes| {
                    let frame = &passes[0].frame;
                    let digest = frame.digest();
                    assert!(!views.contains(&digest), "duplicate {mode:?}");
                    views.push(digest);
                    if matches!(mode, Cockpit | Hood) {
                        assert!(
                            frame.depth(40, 24).is_none_or(|d| d > 1.),
                            "{mode:?} obstructed"
                        );
                    }
                });
            }
        }
    }

    #[test]
    fn banked_van_can_be_orbited_in_both_styles() {
        crate::stage::classic_only();
        let mut game = crate::fresh(1);
        let p = &mut game.players[0];
        p.pos = Pos::new(3., 0., 42.);
        p.yaw = 0.2;
        p.car = Some(1);
        let car = &mut game.cars[1];
        car.pos = p.pos;
        car.yaw = p.yaw;
        car.pitch = 0.13;
        car.roll = -0.11;
        let area = Rect::new(0, 0, 80, 24);
        for glyph in [false, true] {
            let mut digests = Vec::new();
            for yaw in [0., std::f32::consts::FRAC_PI_2] {
                let mut buffer = Buffer::empty(area);
                let mut frame = Frame::new(&mut buffer);
                draw_look(
                    &mut PaintCx::new(&mut frame),
                    area,
                    &game,
                    0,
                    glyph,
                    false,
                    Look {
                        yaw,
                        pitch: 0.04,
                        zoom: 0.8,
                    },
                );
                PASSES.with_borrow(|passes| {
                    let image = &passes[0].frame;
                    assert!(
                        image.depth(40, 24).unwrap_or(0.) > 2.,
                        "camera inside vehicle"
                    );
                    digests.push(image.digest());
                });
                assert!((0..area.height).any(|y| {
                    (0..area.width)
                        .any(|x| buffer.get(Point::new(x, y)).unwrap().symbol.as_str() != " ")
                }));
            }
            assert_ne!(digests[0], digests[1]);
        }
    }

    #[test]
    fn weather_cover_tracks_the_support_not_the_column() {
        let h = world::height(0., 120.);
        for (x, z, bottom, top) in [(0., 120., h, h + 5.), (4708., 390., 0., 7.2)] {
            assert!(env::covered(Pos::new(x, bottom, z)));
            assert!(!env::covered(Pos::new(x, top, z)));
        }
        assert!(!env::covered(Pos::new(4768., 0., 390.)));
    }

    #[test]
    fn night_fog_preserves_near_contrast_in_both_styles() {
        let tick = 18 * 24300 + 10600;
        assert!(env::light(tick) < 0.2);
        let fog = env::front(tick, 0., 0.);
        assert!(fog.fog >= 0.6 && fog.visibility < 110. && fog.rain == 0.);
        let sky = Weather::from_front(tick, env::light(tick), 0xb8a0ff, fog, false);
        let haze = |c, d| sky.haze(c, d, Vec3::new(1., 0., 0.), 0.);
        let contrast = |d| (haze(0xffffff, d) & 255) - (haze(0, d) & 255);
        assert_eq!(contrast(12.), 255);
        assert!(contrast(160.) < 100);
        let area = Rect::new(0, 0, 60, 20);
        let mut g = crate::fresh(1);
        g.tick = tick;
        for glyph in [true, false] {
            for pos in [Pos::new(120., 0., 0.), Pos::new(3., 0., 42.)] {
                g.players[0].pos = pos;
                let mut output = Buffer::empty(area);
                draw(
                    &mut PaintCx::new(&mut Frame::new(&mut output)),
                    area,
                    &g,
                    0,
                    glyph,
                    true,
                );
                let row: Vec<_> = (0..area.width)
                    .map(|x| output.get(Point::new(x, 10)).unwrap().style)
                    .collect();
                assert!(row.windows(2).any(|pair| pair[0] != pair[1]));
                assert!(row.iter().all(|style| style.bg != Some(rgb(0x202e42))));
            }
        }
    }

    #[test]
    fn shelter_and_first_person() {
        let mut game = crate::fresh(2);
        game.tick = 2000;
        // The railway now curves away from (120, 0). Use the surveyed
        // lower street under the stacked road deck, with a nearby observer.
        game.players[0].pos = Pos::new(0., 0., 120.);
        game.players[1].pos = Pos::new(-3., 0., 120.);
        let (blocks, start) = scene::with_avatar(&game, 0);
        let p = &game.players[0];
        assert!(env::rain_at(game.tick, p.pos.x, p.pos.z));
        assert!(sheltered(p, &blocks[..start]));
        assert!(start < blocks.len());
        // A nearby passenger remains in the camera's obstacle prefix. Removing
        // that passenger must not change the size of the local avatar suffix.
        let mut alone = game.clone();
        alone.players.pop();
        let (single, local) = scene::with_avatar(&alone, 0);
        assert!(local < start);
        assert_eq!(blocks.len() - start, single.len() - local);
        game.players[0].car = Some(0);
        let (driving, end) = scene::with_avatar(&game, 0);
        assert_eq!(end, driving.len());
        game.players[0].car = None;
        game.players[0].pos = Pos::new(3., 0., 42.);
        assert!(!sheltered(&game.players[0], &scene::blocks(&game, 0)));
        game.players[0].train = Some(0);
        assert!(sheltered(&game.players[0], &[]));
    }

    #[test]
    fn rider_can_see_the_underpass_in_both_styles() {
        let mut game = crate::fresh(1);
        let area = Rect::new(0, 0, 80, 24);
        game.tick = (0..2 * crate::transit::LEG)
            .find(|&t| {
                let pos = crate::transit::train_pos(t, 0);
                pos.y < -5. && !crate::transit::trench(pos.x, pos.z)
            })
            .expect("Ridge must pass beneath a covered street");
        let p = &mut game.players[0];
        p.train = Some(0);
        p.pos = crate::transit::train_pos(game.tick, 0);
        assert!(p.pos.y + 4. < world::height(p.pos.x, p.pos.z));
        for glyph in [false, true] {
            let mut buffer = Buffer::empty(area);
            let mut target = Frame::new(&mut buffer);
            let mut cx = PaintCx::new(&mut target);
            draw(&mut cx, area, &game, 0, glyph, true);
            let mut colors = Vec::new();
            for y in 0..24 {
                let mut row = String::new();
                for x in 0..80 {
                    let cell = buffer.get(Point::new(x, y)).unwrap();
                    if !colors.contains(&cell.style) {
                        colors.push(cell.style);
                    }
                    row.push_str(cell.symbol.as_str());
                }
                if glyph && y % 3 == 0 {
                    println!("{row}");
                }
            }
            assert!(colors.len() > 3);
        }
    }

    #[test]
    fn rain_keeps_a_distinct_tip_with_less_night_glare() {
        let road = 0x1c242c;
        for (tip, alpha) in [(false, 0.33), (true, 0.56)] {
            let day = rain_streak(road, tip, 0.);
            assert_eq!(day, mix(road, 0xbcd6f2, alpha));
            let night = rain_streak(road, tip, 1.);
            assert!(road < night && night < day);
        }
        let green = |tip| (rain_streak(road, tip, 1.) >> 8) & 0xfc;
        assert!(green(true) >= green(false) + 16);
    }

    #[test]
    fn rain_does_not_repeat_along_short_diagonals() {
        let mut drops = 0;
        let mut pairs = [0; 9];
        for row in 0..640 {
            for x in 4..116 {
                if rain_sample(x, row) < 6 {
                    drops += 1;
                    for (dx, count) in pairs.iter_mut().enumerate() {
                        *count += i32::from(rain_sample(x - 4 + dx as u32, row + 1) < 6);
                    }
                }
            }
        }
        // Full rain covers 6/256 cells; a neighbour should be similarly rare.
        assert!((1400..1900).contains(&drops));
        assert!(pairs.iter().all(|n| n * 16 < drops), "{pairs:?}");
    }

    #[test]
    fn rendered_first_person_and_local_rain() {
        let area = Rect::new(0, 0, 80, 24);
        let mut game = crate::fresh(1);
        let mut output = Buffer::empty(area);
        for (tick, x, z, wet) in [
            (1400, 3., 42., true),
            (1400, 243., 42., false),
            (2000, 0., 120., false),
        ] {
            game.tick = tick;
            game.players[0].pos = Pos::new(x, 0., z);
            game.players[0].yaw = 0.78;
            output.reset(area);
            draw(
                &mut PaintCx::new(&mut Frame::new(&mut output)),
                area,
                &game,
                0,
                true,
                true,
            );
            let mut drops = 0;
            let mut symbols = std::collections::BTreeSet::new();
            for y in 0..area.height {
                let mut line = String::new();
                for x in 0..area.width {
                    let cell = output.get(Point::new(x, y)).unwrap();
                    drops += usize::from(cell.style.bg == Some(rgb(0x202e42)));
                    symbols.insert(cell.symbol.as_str());
                    line.push_str(cell.symbol.as_str());
                }
                if wet {
                    println!("{line}");
                }
            }
            assert_eq!(drops > 0, wet);
            assert!(symbols.len() >= 4);
            PASSES.with_borrow(|passes| {
                let frame = &passes[0].frame;
                assert!((0..48).all(|y| (0..80).all(|x| frame.depth(x, y).unwrap_or(160.) > 0.30)));
            });
        }
    }

    // cargo test --offline --release render::tests::frame_cost -- --ignored --nocapture
    #[test]
    #[ignore = "release BMUX frame timings"]
    fn frame_cost() {
        use std::time::{Duration, Instant};
        if cfg!(debug_assertions) {
            panic!("run with --release");
        }
        println!("us: scene size views solid(median/cells/p95/max) ascii(median/cells/p95/max)");
        for (name, tick) in [
            ("ridge", 170100),
            ("crown", 170100),
            ("works", 170100),
            ("indoor", 0),
            ("street", 170100),
            ("night", 437400),
            ("rain", 172100),
        ] {
            for (w, h) in [(120, 40), (80, 24)] {
                for seats in [1, 2] {
                    let area = Rect::new(0, 0, w, h);
                    let mut output = Buffer::empty(area);
                    let mut game = crate::fresh(seats);
                    if matches!(name, "works" | "crown") {
                        let (_, center, yaw, _, depth) =
                            world::landmarks()[usize::from(name == "works")];
                        let (s, c) = yaw.sin_cos();
                        for (i, p) in game.players.iter_mut().enumerate() {
                            let front = depth / 2. - 5. - i as f32;
                            p.pos = Pos::new(center.x - s * front, center.y, center.z - c * front);
                            p.yaw = yaw;
                        }
                    } else if name != "indoor" {
                        for (i, p) in game.players.iter_mut().enumerate() {
                            let x = 3. - 6. * i as f32;
                            let z = if name == "ridge" { 240. } else { 42. };
                            p.pos = Pos::new(x, world::height(x, z), z);
                            p.yaw = 0.12 + i as f32 * 3.;
                            assert_eq!(env::rain_at(tick, p.pos.x, p.pos.z), name == "rain");
                            assert_eq!(env::light(tick) < 0.2, name == "night");
                        }
                    }
                    print!("{name} {w}x{h} {seats}");
                    for glyph in [false, true] {
                        PASSES.with_borrow_mut(Vec::clear);
                        let mut total = Vec::new();
                        let mut cells = Vec::new();
                        for i in 0..35 {
                            game.tick = tick + i;
                            output.reset(area);
                            let mut frame = Frame::new(&mut output);
                            let mut cx = PaintCx::new(&mut frame);
                            let start = Instant::now();
                            for seat in 0..seats {
                                let width = w / seats as u16;
                                draw(
                                    &mut cx,
                                    Rect::new(width * seat as u16, 0, width, h),
                                    &game,
                                    seat,
                                    glyph,
                                    false,
                                );
                            }
                            let elapsed = start.elapsed();
                            std::hint::black_box(&output);
                            if i >= 4 {
                                total.push(elapsed.as_micros());
                                cells.push(PASSES.with_borrow(|v| {
                                    v.iter().map(|p| p.conversion).sum::<Duration>().as_micros()
                                }));
                            }
                        }
                        total.sort_unstable();
                        cells.sort_unstable();
                        print!(" {}/{}/{}/{}", total[15], cells[15], total[29], total[30]);
                    }
                    println!();
                }
            }
        }
    }

    #[test]
    fn boom_stops_before_rotated_wall() {
        let p = Player::default();
        let mut wall = Block::new(Pos::new(0., 2., -2.), 0.05, 4., 6., 0);
        wall.yaw = std::f32::consts::FRAC_PI_2;
        let clipped = camera(&p, &[wall], false, false, Look::default(), None).0;
        assert!((1.7..1.9).contains(&clipped.eye.z));
        assert_eq!(
            camera(&p, &[wall], true, false, Look::default(), None)
                .0
                .eye
                .z,
            0.
        );
        assert!(camera(&p, &[], false, false, Look::default(), None).0.eye.z > 4.);
    }

    #[test]
    fn split_styles_and_gutter() {
        let game = Game {
            players: vec![
                Player {
                    pos: Pos::new(3., 0., 42.),
                    yaw: 0.15,
                    ..Player::default()
                },
                Player {
                    pos: world::spawn(),
                    ..Player::default()
                },
            ],
            ..Game::default()
        };
        for (w, h) in [(80, 24), (120, 40)] {
            let mut buffer = Buffer::empty(Rect::new(0, 0, w, h));
            let left = Rect::new(0, 1, w / 2 - 1, h - 2);
            let right = Rect::new(w / 2, 1, w / 2, h - 2);
            {
                let mut target = Frame::new(&mut buffer);
                let mut cx = PaintCx::new(&mut target);
                draw(&mut cx, left, &game, 0, false, false);
                draw(&mut cx, right, &game, 1, true, true);
            }
            let mut solid = false;
            let mut glyph = false;
            for y in 0..h {
                for x in 0..w {
                    let pt = Point::new(x, y);
                    let cell = buffer.get(pt).unwrap();
                    if left.contains(pt) {
                        solid |= cell.symbol.as_str() == "▀";
                    } else if right.contains(pt) {
                        assert!(cell.symbol.is_ascii());
                        glyph |= cell.symbol.as_str() != " ";
                    } else {
                        assert_eq!(cell.style, Style::new());
                    }
                }
            }
            assert!(
                solid && glyph,
                "{w}: solid={solid}, glyph={glyph}, center={:?}",
                buffer.get(Point::new(w / 4, h / 2)).unwrap().style
            );
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "write focused BMUX terminal captures"]
fn light_studies() {
    use bmux_tui::{buffer::Buffer, frame::Frame, geometry::Point};
    let area = Rect::new(0, 0, 240, 72);
    std::fs::create_dir_all("target/light").unwrap();
    for (name, x, z, height, yaw, pitch, tick) in [
        ("dawn", 0., 240., 64., 1.9, 0.17, 0),
        ("sunset", -1800., -3450., 56., -1.92, 0.19, 328500),
        ("ridge", -4466., 3344., 10., -0.653, 0.12, 157500),
        ("day", 0., 80., 35., 0., 0.06, 170100),
        ("water", 4752., 199., 2., 0.7, -0.14, 170100),
        ("tide", 4802., 191., 2., -1.18, -0.08, 328500),
        ("wet", 25., 87.6, 0., -1.9, -0.07, 1801000),
        ("night", 0., 108., 0., 0., 0.02, 436500),
        ("storm", 0., 80., 35., 0., 0.09, 172300),
        ("curb", 2., 67., 0., 0.63, 0.12, 170100),
    ] {
        PASSES.with_borrow_mut(Vec::clear);
        let mut g = crate::fresh(1);
        g.tick = tick;
        g.players[0].pos = Pos::new(x, world::height(x, z) + height, z);
        g.players[0].yaw = yaw;
        let mut buf = Buffer::empty(area);
        draw_look(
            &mut PaintCx::new(&mut Frame::new(&mut buf)),
            area,
            &g,
            0,
            false,
            true,
            Look {
                pitch,
                ..Look::default()
            },
        );
        let mut data = format!("P6\n{} {}\n255\n", area.width, area.height * 2).into_bytes();
        for y in 0..area.height * 2 {
            for x in 0..area.width {
                let cell = buf.get(Point::new(x, y / 2)).unwrap();
                let c = if y % 2 == 0 && cell.symbol.as_str() == "▀" {
                    cell.style.fg
                } else {
                    cell.style.bg
                }
                .unwrap()
                .rgb()
                .unwrap();
                data.extend_from_slice(&[c.r, c.g, c.b]);
            }
        }
        println!("{name}: {:?}", env::front(tick, x, z));
        std::fs::write(format!("target/light/{name}.ppm"), data).unwrap();
    }
}
