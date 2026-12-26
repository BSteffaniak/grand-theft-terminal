//! Where a view's draws go: into the classic `Rasterizer` at once, or into a list that
//! `bmux_raster3d` draws ([`Pass::paint_modern`](crate::render)). `GTT_RENDER` chooses.
use bmux_tui_components::raster3d::{
    Environment, FrameBuffer, Instance, Mesh, MeshRef, Part, PointLight, PreparedMesh, RasterStats,
    Rasterizer, View,
};
use std::sync::OnceLock;

/// Who draws a view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Renderer {
    /// `classic`: GTT's own passes over a [`Rasterizer`], on one thread. The way back.
    Classic,
    /// `raster3d`: the library on the CPU. The same picture bit for bit.
    Cpu,
    /// `raster3d-auto`: the library decides, by the user's bmux settings (`BMUX_RENDER_*`,
    /// `[rendering]`) if it is built with them. A GPU's picture is not the same to the last bit.
    /// With a single core for the process it is [`Self::Classic`]: see [`Self::on`].
    #[default]
    Auto,
}

impl Renderer {
    /// What `GTT_RENDER` asks for.
    pub fn from_env() -> Result<Self, String> {
        Self::parse(std::env::var("GTT_RENDER").ok().as_deref())
    }

    fn parse(name: Option<&str>) -> Result<Self, String> {
        match name {
            None | Some("" | "raster3d-auto") => Ok(Self::Auto),
            Some("raster3d") => Ok(Self::Cpu),
            Some("classic") => Ok(Self::Classic),
            Some(other) => Err(format!(
                "GTT_RENDER={other}: expected classic, raster3d or raster3d-auto"
            )),
        }
    }

    /// The process's. `main` has already refused a name nobody knows.
    pub fn chosen() -> Self {
        #[cfg(test)]
        if let Some(renderer) = CHOSEN.get() {
            return renderer;
        }
        static RENDERER: OnceLock<Renderer> = OnceLock::new();
        *RENDERER.get_or_init(|| {
            // What this process may use, by affinity and cgroup quota, not what the machine has.
            let cores = std::thread::available_parallelism().map_or(1, usize::from);
            Self::from_env().unwrap_or_default().on(cores)
        })
    }

    /// Who draws with this many cores. The library is faster from two on; on one, the tour of
    /// the world took it 11 to 14 % longer in cells and 29 % in pictures.
    fn on(self, cores: usize) -> Self {
        match self {
            Self::Auto if cores < 2 => Self::Classic,
            chosen => chosen,
        }
    }

    /// Whether the library draws.
    pub fn is_library(self) -> bool {
        self != Self::Classic
    }
}

#[cfg(test)]
thread_local! {
    /// What this thread's new views are drawn with, whatever the environment says.
    pub static CHOSEN: std::cell::Cell<Option<Renderer>> = const { std::cell::Cell::new(None) };
}

/// For a test of the classic renderer's own state: its frame, its checkpoint, its counters, or
/// what it leaves on this thread.
#[cfg(test)]
pub fn classic_only() {
    CHOSEN.set(Some(Renderer::Classic));
}

/// What a pixel shows, as far as the shading asks.
pub mod tag {
    pub const GROUND: u32 = 1;
    pub const OPEN_WATER: u32 = 2;
}

/// `mesh`, a piece of ground in world coordinates, as what stays from frame to frame.
pub fn ground(mesh: &Mesh) -> Part {
    let mesh = MeshRef::new(mesh.clone());
    Part::record(|part| part.draw(&mesh, &Instance::IDENTITY.tagged(tag::GROUND)))
}

/// A view's draws, in the order they are drawn.
pub struct Stage {
    pub renderer: Renderer,
    classic: Rasterizer,
    /// For the library: what stays, drawn first, and everything after it.
    pub parts: Vec<Part>,
    pub draws: Vec<(MeshRef, Instance)>,
    /// The tag of the draws from here on.
    pub tag: u32,
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            renderer: Renderer::chosen(),
            classic: Rasterizer::new(),
            parts: Vec::new(),
            draws: Vec::new(),
            tag: 0,
        }
    }
}

impl Stage {
    /// What the classic renderer counted.
    pub fn stats(&self) -> RasterStats {
        self.classic.stats()
    }

    pub fn begin(&mut self, frame: &mut FrameBuffer, view: &View, env: &Environment) {
        self.parts.clear();
        self.draws.clear();
        self.tag = 0;
        if !self.renderer.is_library() {
            self.classic.begin(frame, view, env);
        }
    }

    pub fn draw(
        &mut self,
        frame: &mut FrameBuffer,
        view: &View,
        env: &Environment,
        mesh: &MeshRef,
        instance: &Instance,
    ) {
        if self.renderer.is_library() {
            self.draws.push((mesh.clone(), instance.tagged(self.tag)));
        } else {
            self.classic.draw(frame, view, env, mesh, instance);
        }
    }

    /// Draw a piece of ground: `part` of it for the library, else `mesh` or what is prepared.
    pub fn draw_ground(
        &mut self,
        frame: &mut FrameBuffer,
        view: &View,
        env: &Environment,
        ground: Ground<'_>,
    ) {
        match ground {
            Ground::Part(part) => self.parts.push(part.clone()),
            Ground::Mesh(mesh) => self
                .classic
                .draw(frame, view, env, mesh, &Instance::IDENTITY),
            Ground::Prepared(mesh) => self.classic.draw_prepared(frame, view, env, mesh, None),
        }
    }

    /// The draws so far as a part, to be drawn again without recording them.
    pub fn take_part(&mut self) -> Part {
        Part::record(|part| {
            for (mesh, instance) in self.draws.drain(..) {
                part.draw(&mesh, &instance);
            }
        })
    }

    pub fn light(
        &mut self,
        frame: &mut FrameBuffer,
        view: &View,
        env: &Environment,
        lights: &[PointLight],
    ) {
        if !self.renderer.is_library() {
            self.classic.light(frame, view, env, lights);
        }
    }

    pub fn finish(&mut self, frame: &mut FrameBuffer, env: &Environment) {
        if !self.renderer.is_library() {
            self.classic.finish(frame, env);
        }
    }
}

/// A piece of ground, as its renderer wants it.
pub enum Ground<'g> {
    Part(&'g Part),
    Mesh(&'g Mesh),
    Prepared(&'g PreparedMesh),
}

#[test]
fn the_library_draws_unless_told_otherwise_or_alone_on_one_core() {
    let on = |name, cores| Renderer::parse(name).map(|r| r.on(cores));
    for unset in [None, Some(""), Some("raster3d-auto")] {
        assert_eq!(on(unset, 1), Ok(Renderer::Classic));
        assert_eq!(on(unset, 2), Ok(Renderer::Auto));
    }
    for cores in [1, 8] {
        assert_eq!(on(Some("classic"), cores), Ok(Renderer::Classic));
        assert_eq!(on(Some("raster3d"), cores), Ok(Renderer::Cpu));
    }
    assert!(on(Some("gpu"), 8).is_err());
}
