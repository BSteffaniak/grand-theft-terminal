//! One placement per resolved near tile, shared by overlapping seats. No second
//! tile index: the last edge eviction also releases the prepared geometry.
#[cfg(all(test, target_os = "macos"))]
use super::tour_cpu::near;
use super::{Affine, Environment, FrameBuffer, Mesh, Vec3, View};
use crate::stage::{self, Ground as Piece, Stage};
use bmux_tui_components::raster3d::{Part, PreparedMesh};
use std::{
    cell::{Cell, OnceCell},
    sync::Arc,
};

// Additional retained payload across all passes on the render thread. Charge
// the boxed descriptor too. Source vertices/indices are shared, not copied.
const LIMIT: usize = 8 * 1024 * 1024;
thread_local! {
    static USED: Cell<usize> = const { Cell::new(0) };
    #[cfg(test)]
    pub(crate) static BYPASS: Cell<bool> = const { Cell::new(false) };
}

pub(super) struct Ground {
    source: Arc<Mesh>,
    placement: OnceCell<Box<PreparedMesh>>,
    // For `bmux_raster3d`, which prepares and limits its own.
    part: OnceCell<Part>,
}

impl Ground {
    pub(super) fn new(mesh: impl Into<Arc<Mesh>>) -> Self {
        Self {
            source: mesh.into(),
            placement: OnceCell::new(),
            part: OnceCell::new(),
        }
    }

    #[cfg(test)]
    pub(super) fn source(&self) -> &Mesh {
        &self.source
    }

    pub(super) fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.source.bounds()
    }

    fn prepared(&self) -> Option<&PreparedMesh> {
        if let Some(mesh) = self.placement.get() {
            #[cfg(all(test, target_os = "macos"))]
            near::count(|f| f.hits += 1);
            return Some(mesh);
        }
        #[cfg(all(test, target_os = "macos"))]
        let _prepare = near::span(|f, ns| {
            f.prepare_ns += ns;
            if self.placement.get().is_some() {
                f.admissions += 1;
            } else {
                f.refusals += 1;
            }
        });
        // Ground is flat shaded. Check the position and face arrays before
        // allocating, then guard admission against the API's actual payload.
        let available = LIMIT - USED.get();
        let count = self.source.vertices().len() + self.source.triangles().len();
        if count > available.saturating_sub(size_of::<PreparedMesh>()) / size_of::<Vec3>() {
            return None;
        }
        let mesh = PreparedMesh::new(self.source.clone(), Affine::IDENTITY);
        let bytes = size_of::<PreparedMesh>() + mesh.geometry_bytes();
        if bytes > available {
            return None;
        }
        USED.set(USED.get() + bytes);
        Some(self.placement.get_or_init(|| Box::new(mesh)))
    }

    pub(super) fn draw(
        &self,
        raster: &mut Stage,
        frame: &mut FrameBuffer,
        view: &View,
        env: &Environment,
    ) {
        if raster.renderer.is_library() {
            let part = self.part.get_or_init(|| stage::ground(&self.source));
            return raster.draw_ground(frame, view, env, Piece::Part(part));
        }
        #[cfg(test)]
        let bypass = BYPASS.get();
        #[cfg(not(test))]
        let bypass = false;
        if !bypass && let Some(mesh) = self.prepared() {
            #[cfg(all(test, target_os = "macos"))]
            let _draw = near::span(|f, ns| {
                f.prepared_draw_ns += ns;
                f.prepared_draws += 1;
            });
            raster.draw_ground(frame, view, env, Piece::Prepared(mesh));
        } else {
            #[cfg(all(test, target_os = "macos"))]
            let _draw = near::span(|f, ns| {
                f.direct_draw_ns += ns;
                f.direct_draws += 1;
            });
            raster.draw_ground(frame, view, env, Piece::Mesh(&self.source));
        }
    }
}

impl Drop for Ground {
    fn drop(&mut self) {
        if let Some(mesh) = self.placement.get() {
            let bytes = size_of::<PreparedMesh>() + mesh.geometry_bytes();
            #[cfg(all(test, target_os = "macos"))]
            near::count(|f| f.releases += 1);
            let _ = USED.try_with(|used| used.set(used.get() - bytes));
        }
    }
}

#[cfg(test)]
pub(crate) fn retained_bytes() -> usize {
    USED.get()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{NearTiles, Rect, SIDE, ground};
    use bmux_tui_components::world::Camera;

    #[test]
    fn shared_geometry_releases_on_last_wrap_and_falls_back_at_limit() {
        let tiles = || NearTiles(std::array::from_fn(|_| None));
        let mut first = tiles();
        let mut second = tiles();
        let tile = first.entry(-1, 0).resolve(|| None);
        let geometry = tile.prepared().unwrap();
        let bytes = geometry.geometry_bytes() + size_of::<PreparedMesh>();
        assert!(geometry.matches(&tile.source, &Affine::IDENTITY));
        let peer = second.entry(-1, 0).resolve(|| Some(tile.clone()));
        assert!(std::ptr::eq(geometry, peer.prepared().unwrap()));
        first.entry(SIDE - 1, 0);
        assert_eq!(retained_bytes(), bytes);
        second.entry(SIDE - 1, 0);
        assert_eq!(retained_bytes(), 0);

        let mut seats = [tiles(), tiles(), tiles(), tiles()];
        let mut charged = 0;
        let mut rejected = 0;
        for (i, seat) in seats.iter_mut().enumerate() {
            for x in 0..SIDE {
                for z in 0..SIDE {
                    let tile = seat.entry(x + i as i32 * SIDE, z).resolve(|| None);
                    if let Some(mesh) = tile.prepared() {
                        charged += mesh.geometry_bytes() + size_of::<PreparedMesh>();
                    } else {
                        rejected += 1;
                    }
                    assert_eq!(charged, retained_bytes());
                    assert!(charged <= LIMIT);
                }
            }
        }
        assert!(rejected > 0);
        eprintln!("prepared bytes={charged} refused={rejected}");
        drop(seats);
        assert_eq!(retained_bytes(), 0);
    }

    #[test]
    fn moving_ground_is_exact_with_relighting_resize_and_refusal() {
        crate::stage::classic_only();
        let tile = Ground::new(ground(0, 0));
        let mut raster = Stage::default();
        let mut direct = FrameBuffer::new();
        let mut actual = FrameBuffer::new();
        let mut covered = false;
        for step in 0..16 {
            let t = f64::from(step);
            let eye = Vec3::new(
                10. + t,
                f64::from(crate::world::height(20., 20.)) + 6.,
                5. - t,
            );
            let camera = Camera::new(eye, eye + Vec3::new(0.12, -0.35, -1.)).clip(0.08, 180.);
            let density = 1 + step % 2;
            let view = View::with_density(
                &camera,
                Rect::new(0, 0, 91 + step, 29).size(),
                2.,
                [density, 2 * density],
            )
            .unwrap();
            let mut env = Environment {
                ambient: t / 16.,
                ..Environment::DEFAULT
            };
            env.light.direction.x = t - 8.;
            raster.begin(&mut direct, &view, &env);
            raster.draw_ground(&mut direct, &view, &env, Piece::Mesh(&tile.source));
            let stats = raster.stats();
            if step == 0 {
                USED.set(LIMIT);
            }
            raster.begin(&mut actual, &view, &env);
            tile.draw(&mut raster, &mut actual, &view, &env);
            if step == 0 {
                assert!(tile.placement.get().is_none());
                USED.set(0);
            } else {
                assert!(tile.placement.get().is_some());
            }
            assert_eq!(stats, raster.stats());
            assert_eq!(direct, actual);
            for y in 0..direct.pixels().height {
                for x in 0..direct.pixels().width {
                    covered |= direct.depth(x, y).is_some();
                    assert_eq!(
                        direct.depth(x, y).map(f64::to_bits),
                        actual.depth(x, y).map(f64::to_bits)
                    );
                }
            }
        }
        assert!(covered);
    }
}
