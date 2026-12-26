//! Direct native host. Only a local button press can enter relative mode.
#[path = "native_keys.rs"]
mod keys;
use crate::{
    Session,
    client::{
        NativeUi, PhoneWait,
        perf::{Perf, Timing},
    },
};
use bmux_keyboard::{KeyCode, KeyStroke, Modifiers, csi_u::KeyEventKind as Phase};
use bmux_tui::{
    damage::Damage,
    event::{Event, FocusEvent},
    geometry::Rect,
    native_picture::PictureCapabilities,
    paint::PaintCx,
    presentation::{PreparedPresentation, PresentationState},
};
use bterm_native_renderer::{
    FrameTelemetry, NativeRenderer, PhysicalSize, RenderError, RendererOptions,
};
use keys::Keyboards;
use std::{
    future::Future,
    io::{self, Write},
    sync::{Arc, mpsc},
    task::{Context, Poll, Wake, Waker},
    thread,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, KeyCode as Code, ModifiersState, NamedKey, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};

const STEP: Duration = Duration::from_nanos(1_000_000_000 / 30);
const TITLE: &str = "GTT — click to capture mouse";

// GPU initialization is the only asynchronous operation in this host.
fn wait<F: Future>(future: F) -> F::Output {
    struct Notify(thread::Thread);
    impl Wake for Notify {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(Notify(thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(value) => return value,
            Poll::Pending => thread::park(),
        }
    }
}

fn key_code(key: &Key) -> Option<KeyCode> {
    Some(match key {
        Key::Character(text) => KeyCode::Char(text.chars().next()?),
        Key::Named(NamedKey::Space) => KeyCode::Char(' '),
        Key::Named(NamedKey::Escape) => KeyCode::Escape,
        Key::Named(NamedKey::Enter) => KeyCode::Enter,
        Key::Named(NamedKey::Tab) => KeyCode::Tab,
        Key::Named(NamedKey::Delete) => KeyCode::Delete,
        Key::Named(NamedKey::Home) => KeyCode::Home,
        Key::Named(NamedKey::End) => KeyCode::End,
        Key::Named(NamedKey::PageUp) => KeyCode::PageUp,
        Key::Named(NamedKey::PageDown) => KeyCode::PageDown,
        Key::Named(NamedKey::Insert) => KeyCode::Insert,
        Key::Named(NamedKey::Backspace) => KeyCode::Backspace,
        Key::Named(NamedKey::ArrowUp) => KeyCode::Up,
        Key::Named(NamedKey::ArrowDown) => KeyCode::Down,
        Key::Named(NamedKey::ArrowLeft) => KeyCode::Left,
        Key::Named(NamedKey::ArrowRight) => KeyCode::Right,
        _ => return None,
    })
}

type Frame = Arc<PreparedPresentation>;
type Draw = Box<dyn FnOnce(&mut PaintCx<'_, '_>) + Send>;
struct Job {
    area: Rect,
    capabilities: PictureCapabilities,
    draw: Draw,
}

// Only CPU paint lives here. Keep a single thread for camera/replay history.
// Full snapshots need no interaction metadata or incremental BMUX baseline:
// present_shared advances the renderer's baseline only on successful output.
fn paint(rx: mpsc::Receiver<Job>, send: impl Fn(Option<Frame>) -> bool) -> io::Result<()> {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut state = PresentationState::new(Rect::new(0, 0, 1, 1));
        while let Ok(job) = rx.recv() {
            state.resize(job.area);
            state.set_picture_capabilities(job.capabilities);
            let frame = state
                .prepare(Damage::Full, job.draw)
                .ok_or("native paint failed")?;
            if !send(Some(Arc::new(frame))) {
                break;
            }
        }
        if std::env::var_os("GTT_PERF").is_some_and(|v| v == "1") {
            crate::render::report();
        }
        Ok(())
    }))
    .unwrap_or(Err("native painter panicked"));
    result.map_err(|message| {
        // Wake a running loop, but also report through join if it already exited.
        send(None);
        io::Error::other(message)
    })
}

#[derive(Debug, PartialEq)]
enum Redraw<T> {
    Fresh(T),
    Exposure(T),
}

#[derive(Clone, Copy)]
struct PaintTiming {
    start: Instant,
    request: Option<(Instant, Instant)>, // sampled, requested
}

fn measure<T>(timing: &mut Timing, start: Option<Instant>, call: impl FnOnce() -> T) -> T {
    let result = call();
    timing.finish(start);
    result
}

// Renderer calls on the event loop, not worker time or end-to-end latency.
#[derive(Default)]
struct UiWall {
    init: Timing,
    resize: Timing,
    scale: Timing,
    fresh: Timing,
    exposure: Timing,
    acquire: Timing,
    previous_wait: Timing,
    encode_submit: Timing,
    validation: Timing,
}

impl UiWall {
    fn record_phases(&mut self, sample: FrameTelemetry) {
        for (time, ns) in [
            (&mut self.acquire, sample.surface_acquire_ns),
            (&mut self.previous_wait, sample.gpu_wait_ns),
            (&mut self.encode_submit, sample.gpu_encode_submit_ns),
            (&mut self.validation, sample.gpu_validation_ns),
        ] {
            // BMUX leaves unreached stages at zero, e.g. after acquisition fails.
            if ns != 0 {
                time.add(Duration::from_nanos(ns));
            }
        }
    }

    fn report(&self, out: &mut impl Write) -> io::Result<()> {
        write!(out, "GTT_PERF native_ui_wall count/mean/max")?;
        for (name, time) in [
            ("renderer_init", &self.init),
            ("resize", &self.resize),
            ("scale", &self.scale),
            ("present_fresh", &self.fresh),
            ("present_exposure", &self.exposure),
            ("surface_acquire", &self.acquire),
            ("previous_submission_wait", &self.previous_wait),
            ("gpu_encode_submit", &self.encode_submit),
            ("gpu_validation", &self.validation),
        ] {
            time.report(out, name)?;
        }
        writeln!(out)
    }
}

struct Frames<T> {
    wall: UiWall,
    pending: Option<(Instant, Instant)>,
    painting: Option<PaintTiming>,
    retries: u8,
    requested: PhysicalSize,
    configured: Option<PhysicalSize>,
    pending_scale: Option<f32>,
    retry: Option<T>,
    busy: bool,
    obsolete: bool,
    dirty: bool,
    ready: Option<T>,
    shown: Option<T>,
}
impl<T> Default for Frames<T> {
    fn default() -> Self {
        Self {
            wall: UiWall::default(),
            pending: None,
            painting: None,
            retries: 0,
            requested: PhysicalSize::default(),
            configured: None,
            pending_scale: None,
            retry: None,
            busy: false,
            obsolete: false,
            dirty: false,
            ready: None,
            shown: None,
        }
    }
}
impl<T> Frames<T> {
    // While painting, retain only intent: take the latest snapshot when free.
    fn request(&mut self) -> bool {
        let first = !self.dirty;
        self.retry = None;
        self.dirty = true;
        first && !self.busy && self.ready.is_none()
    }
    fn invalidate(&mut self) {
        self.painting = None;
        self.obsolete = self.busy;
        self.ready = None;
        self.retry = None;
        self.shown = None;
        self.dirty = true;
    }
    // Resize events can arrive while painting; recheck the actual size at
    // redraw too. Neither path should allocate a GPU target for a snapshot.
    fn request_extent(&mut self, size: PhysicalSize) -> bool {
        if self.requested == size {
            return false;
        }
        self.requested = size;
        // Even A → B → A can discard the window contents. Invalidate BMUX's
        // retained output on the next presentation, not at each resize event.
        self.configured = None;
        self.invalidate();
        true
    }
    // Completion wakes the host. Until then, don't query window geometry or
    // consume the last scale event. A minimized surface also defers scale.
    fn surface(
        &mut self,
        measure: impl FnOnce() -> PhysicalSize,
    ) -> Option<(PhysicalSize, Option<f32>)> {
        if self.busy {
            return None;
        }
        let size = measure();
        self.request_extent(size);
        let scale = if size.is_empty() {
            None
        } else {
            self.pending_scale.take()
        };
        Some((size, scale))
    }
    fn begin(&mut self) -> bool {
        if self.busy || self.ready.is_some() || !self.dirty {
            return false;
        }
        self.busy = true;
        self.dirty = false;
        true
    }
    fn for_redraw(&mut self) -> Option<Redraw<T>>
    where
        T: Clone,
    {
        // Give each completion one attempt even under continuous ticks. A
        // failed attempt or a cached exposure must not delay newer work.
        if let Some(frame) = self.ready.take() {
            return Some(Redraw::Fresh(frame));
        }
        if self.dirty || self.busy {
            return None;
        }
        self.retry
            .take()
            .map(Redraw::Fresh)
            .or_else(|| self.shown.clone().map(Redraw::Exposure))
    }
    fn failed(&mut self, redraw: Redraw<T>) {
        // An exposure remains in shown; never promote it to a new frame.
        if !self.busy
            && !self.dirty
            && let Redraw::Fresh(frame) = redraw
        {
            self.retry = Some(frame);
        }
    }
    fn redraw<R>(
        &mut self,
        perf: &mut Perf,
        renderer: &mut R,
        dispatch: impl FnOnce(&R, &mut Perf) -> io::Result<()>,
        resize: impl FnOnce(&mut R, PhysicalSize),
        present: impl FnOnce(&mut R, &Redraw<T>) -> Result<(), RenderError>,
    ) -> io::Result<()>
    where
        T: Clone,
    {
        // Reserve the completed frame and its clocks before starting its successor.
        let redraw = self.for_redraw();
        let timing = redraw.as_ref().and_then(|_| self.painting.take());
        let mut dispatched = Ok(());
        if self.begin() {
            let start = perf.start();
            perf.queue
                .finish(self.pending.map(|(_, requested)| requested));
            dispatched = dispatch(renderer, perf);
            if dispatched.is_ok() {
                let request = self.pending.take();
                self.painting = start.map(|start| PaintTiming { start, request });
            } else {
                self.busy = false;
                self.dirty = true;
            }
        }
        // Even a disconnected worker must not suppress the last completed frame.
        if let Some(redraw) = redraw {
            // Only a surviving completion can need a new target. Configuration
            // persists even if the subsequent surface acquisition needs a retry.
            if !self.requested.is_empty() && self.configured != Some(self.requested) {
                measure(&mut self.wall.resize, perf.start(), || {
                    resize(renderer, self.requested)
                });
                self.configured = Some(self.requested);
            }
            // Time every attempt, including retries and fatal errors. Only a
            // successful present contributes to the existing delivery metrics.
            let wall = match &redraw {
                Redraw::Fresh(_) => &mut self.wall.fresh,
                Redraw::Exposure(_) => &mut self.wall.exposure,
            };
            let attempt = perf.start();
            let start = timing.map(|t| t.start).or(attempt);
            match measure(wall, attempt, || present(renderer, &redraw)) {
                Ok(()) => {
                    if let Redraw::Fresh(frame) = redraw {
                        self.shown = Some(frame);
                    }
                    self.retries = 0;
                    let request = timing.and_then(|t| t.request);
                    if self.busy || dispatched.is_err() {
                        if let Some(now) = perf.start() {
                            perf.native_delivered_at(now, start, request);
                        }
                    } else {
                        perf.delivered(start, request.map(|(sampled, _)| sampled));
                    }
                }
                Err(RenderError::Surface(_)) if self.retries < 40 => {
                    self.retries += 1;
                    perf.skipped += 1;
                    self.failed(redraw);
                    if self.retry.is_some() {
                        self.painting = timing;
                    }
                }
                Err(e) => return Err(io::Error::other(e)),
            }
        }
        dispatched
    }
    fn complete(&mut self, frame: T) {
        self.busy = false;
        if !std::mem::take(&mut self.obsolete) {
            self.ready = Some(frame);
        }
    }
}

struct PendingWait {
    wait: PhoneWait,
    sampled: Option<Instant>,
    step: Option<Instant>,
}

struct App {
    phone_wait: Option<PendingWait>,
    session: Session,
    ui: NativeUi,
    renderer: Option<NativeRenderer>,
    window: Option<Arc<Window>>,
    jobs: mpsc::SyncSender<Job>,
    frames: Frames<Frame>,
    occluded: bool,
    focused: bool,
    locked: bool,
    keyboards: Keyboards<DeviceId>,
    modifiers: ModifiersState,
    tick: u64,
    next: Instant,
    perf: Perf,
    error: Option<io::Error>,
}

impl App {
    fn new(session: Session, jobs: mpsc::SyncSender<Job>) -> Self {
        Self {
            phone_wait: None,
            ui: NativeUi::new(&session.seats, session.remote.is_some()),
            session,
            window: None,
            renderer: None,
            jobs,
            frames: Frames::default(),
            occluded: false,
            focused: false,
            locked: false,
            keyboards: Keyboards::new(),
            modifiers: ModifiersState::empty(),
            tick: 0,
            perf: Perf::new(),
            next: Instant::now(),
            error: None,
        }
    }

    fn advance_tick(&mut self, now: Instant) -> io::Result<Poll<Option<Instant>>> {
        let (sampled, step, result) = if let Some(mut pending) = self.phone_wait.take() {
            if !pending.wait.advance_slice() {
                self.phone_wait = Some(pending);
                return Ok(Poll::Pending);
            }
            (
                pending.sampled,
                pending.step,
                pending.wait.commit(&mut self.session),
            )
        } else {
            let sampled = self.perf.sampled(now, self.next);
            let mut inputs = self
                .ui
                .sample(self.tick, &self.session.game, &self.session.seats);
            self.perf.sample.finish(sampled);
            self.tick += 1;
            self.next += STEP;
            if now.saturating_duration_since(self.next) > STEP * 4 {
                self.next = now + STEP;
            }
            let step = self.perf.start();
            let remaining = self.ui.take_wait(&mut inputs);
            if remaining != 0 {
                self.phone_wait = Some(PendingWait {
                    wait: PhoneWait::new(&self.session.game, remaining, inputs),
                    sampled,
                    step,
                });
                return Ok(Poll::Pending);
            }
            (sampled, step, self.session.step(inputs))
        };
        result?;
        self.perf.tick.finish(step);
        Ok(Poll::Ready(sampled))
    }

    fn drive(&mut self, now: Instant, has_window: bool) -> io::Result<(ControlFlow, bool)> {
        if !has_window {
            return Ok((ControlFlow::Wait, false));
        }
        let committing_wait = self.phone_wait.is_some();
        if !committing_wait && now < self.next {
            return Ok((ControlFlow::WaitUntil(self.next), false));
        }
        let Poll::Ready(sampled) = self.advance_tick(now)? else {
            return Ok((ControlFlow::Poll, false));
        };
        if committing_wait {
            // Exposure paints between slices still show the pre-wait city.
            self.frames.invalidate();
        }
        let flow = ControlFlow::WaitUntil(self.next);
        if self.occluded {
            self.perf.skipped += 1;
            self.frames.pending = None;
            return Ok((flow, false));
        }
        if let Some(sampled) = sampled
            && self
                .frames
                .pending
                .replace((sampled, Instant::now()))
                .is_some()
        {
            self.perf.dropped += 1;
        }
        // invalidate already set dirty, so request would miss the wake.
        // A busy painter wakes us on completion even when obsolete.
        let redraw = if committing_wait {
            !self.frames.busy
        } else {
            self.frames.request()
        };
        Ok((flow, redraw))
    }

    fn finish_wait(&mut self) {
        // A close or paint error can now arrive inside an accepted wait. Finish
        // it outside the event loop before the normal final save, without sampling.
        if let Some(pending) = self.phone_wait.take() {
            let step = pending.step;
            if let Err(e) = pending.wait.finish(&mut self.session) {
                self.error.get_or_insert(e);
            }
            self.perf.tick.finish(step);
        }
    }

    fn title(&self) -> &'static str {
        if self.session.seats.len() == 2 {
            self.keyboards.title()
        } else {
            TITLE
        }
    }
    fn refresh_keys(&mut self) {
        self.unlock();
        self.ui.assign(self.keyboards.paired());
        if let Some(window) = &self.window {
            window.set_title(self.title());
        }
    }
    fn shared(&mut self) {
        self.keyboards = Keyboards::new();
        self.refresh_keys();
    }

    fn unlock(&mut self) {
        if self.locked
            && let Some(window) = &self.window
        {
            window.set_cursor_visible(true);
            window.set_title(self.title());
            if let Err(e) = window.set_cursor_grab(CursorGrabMode::None) {
                self.error
                    .get_or_insert_with(|| io::Error::other(format!("mouse release: {e}")));
            } else {
                self.locked = false;
            }
            self.ui.capture(false);
        }
    }

    fn invalidate(&mut self) {
        self.frames.invalidate();
        self.wake_redraw();
    }

    fn wake_redraw(&self) {
        if !self.occluded
            && !self.frames.busy
            && let Some(window) = &self.window
        {
            window.request_redraw();
        }
    }

    fn focus(&mut self, focused: bool) {
        if self.focused != focused {
            self.invalidate();
        }
        self.focused = focused;
        if !focused {
            self.keyboards.blur();
            self.unlock();
            if let Some(window) = &self.window {
                window.set_title(self.title());
            }
            self.modifiers = ModifiersState::empty();
        }
        let focus = if focused {
            FocusEvent::Gained
        } else {
            FocusEvent::Lost
        };
        self.ui.event(Event::Focus(focus), Phase::Press, self.tick);
    }

    fn draw(&mut self, window: &Arc<Window>) -> io::Result<()> {
        let Some((size, scale)) = self.frames.surface(|| {
            let size = window.inner_size();
            PhysicalSize {
                width: size.width,
                height: size.height,
            }
        }) else {
            return Ok(());
        };
        if size.is_empty() {
            return Ok(());
        }
        if let Some(renderer) = &mut self.renderer {
            if let Some(scale) = scale {
                measure(&mut self.frames.wall.scale, self.perf.start(), || {
                    renderer.set_scale_factor(scale)
                })
                .map_err(io::Error::other)?;
            }
        } else {
            let mut renderer = measure(&mut self.frames.wall.init, self.perf.start(), || {
                wait(NativeRenderer::for_window(
                    window.clone(),
                    RendererOptions {
                        size,
                        scale_factor: window.scale_factor() as f32,
                        ..Default::default()
                    },
                ))
            })
            .map_err(io::Error::other)?;
            if self.perf.enabled {
                renderer.set_telemetry_enabled(true);
            }
            self.frames.configured = Some(size);
            self.renderer = Some(renderer);
        }
        let renderer = self.renderer.as_mut().unwrap();
        let mut attempted = false;
        let result = self.frames.redraw(
            &mut self.perf,
            renderer,
            |renderer, perf| {
                let [cw, ch] = renderer.cell_size();
                let area = Rect::new(
                    0,
                    0,
                    (size.width as f32 / cw).clamp(1., 400.) as u16,
                    (size.height as f32 / ch).clamp(1., 200.) as u16,
                );
                let snapshot = perf.start();
                let draw = self
                    .ui
                    .paint_job(area, &self.session.game, &self.session.seats);
                perf.snapshot.finish(snapshot);
                self.jobs
                    .try_send(Job {
                        area,
                        capabilities: renderer.picture_capabilities(),
                        draw: Box::new(draw),
                    })
                    .map_err(|_| io::Error::other("native painter unavailable"))
            },
            NativeRenderer::resize,
            |renderer, redraw| {
                attempted = true;
                match redraw {
                    Redraw::Fresh(frame) => renderer.present_shared(frame.clone()),
                    Redraw::Exposure(frame) => renderer.present_exposure(frame.clone()),
                }
                .map(|_| ())
            },
        );
        // BMUX updates its last sample even on failure, but not on dispatch-only
        // redraws. Poll once per attempt, outside the wall and delivery timers.
        if self.perf.enabled
            && attempted
            && let Some(sample) = renderer.last_frame_telemetry()
        {
            self.frames.wall.record_phases(sample);
        }
        result
    }

    fn handle(
        &mut self,
        el: &ActiveEventLoop,
        window: &Arc<Window>,
        event: WindowEvent,
    ) -> io::Result<()> {
        match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => el.exit(),
            WindowEvent::Focused(focused) => self.focus(focused && !self.occluded),
            WindowEvent::Occluded(hidden) => {
                self.occluded = hidden;
                if hidden {
                    self.frames.configured = None;
                }
                self.invalidate();
                self.focus(!hidden && window.has_focus());
            }
            WindowEvent::Resized(size) => {
                let size = PhysicalSize {
                    width: size.width,
                    height: size.height,
                };
                if size.is_empty() {
                    self.unlock();
                }
                if self.frames.request_extent(size) {
                    self.wake_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.frames.pending_scale = Some(scale_factor as f32);
                self.invalidate();
            }
            WindowEvent::RedrawRequested if !self.occluded => self.draw(window)?,
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            } if self.focused
                && !self.locked
                && self.ui.can_capture()
                && self.renderer.is_some()
                && window.has_focus() =>
            {
                match window.set_cursor_grab(CursorGrabMode::Locked) {
                    Ok(()) => {
                        self.locked = true;
                        window.set_cursor_visible(false);
                        window.set_title("GTT — Esc releases mouse");
                        self.ui.capture(true);
                    }
                    Err(e) => {
                        window.set_title("GTT — mouse lock unavailable");
                        eprintln!("Mouse lock unavailable: {e}");
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.focused => {
                self.ui.zoom(match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.,
                });
            }
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if self.focused => {
                // F8 also works when a backend stops delivering raw input.
                if self.session.seats.len() == 2
                    && event.physical_key == Code::F8
                    && !event.repeat
                    && event.state.is_pressed()
                {
                    self.shared();
                    return Ok(());
                }
                if self.keyboards.paired() {
                    return Ok(());
                }
                let Some(key) = key_code(&event.logical_key) else {
                    return Ok(());
                };
                let phase = match event.state {
                    ElementState::Released => Phase::Release,
                    ElementState::Pressed if event.repeat => Phase::Repeat,
                    ElementState::Pressed => Phase::Press,
                };
                if key == KeyCode::Escape && self.locked && phase == Phase::Press {
                    self.unlock();
                    return Ok(());
                }
                let modifiers = Modifiers {
                    ctrl: self.modifiers.control_key(),
                    alt: self.modifiers.alt_key(),
                    shift: self.modifiers.shift_key(),
                    super_key: self.modifiers.super_key(),
                    ..Default::default()
                };
                if self
                    .ui
                    .event(Event::Key(KeyStroke { key, modifiers }), phase, self.tick)
                {
                    el.exit();
                }
                if self.locked && !self.ui.can_capture() {
                    self.unlock();
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.unlock();
    }
}

impl ApplicationHandler<Option<Frame>> for App {
    fn user_event(&mut self, el: &ActiveEventLoop, result: Option<Frame>) {
        let Some(frame) = result else {
            self.error = Some(io::Error::other("native paint failed"));
            el.exit();
            return;
        };
        self.frames.complete(frame);
        if !self.occluded
            && let Some(window) = &self.window
        {
            window.request_redraw();
        }
    }

    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes()
                .with_title(self.title())
                .with_inner_size(winit::dpi::LogicalSize::new(1100, 700));
            match el.create_window(attrs) {
                Ok(window) => self.window = Some(Arc::new(window)),
                Err(e) => {
                    self.error = Some(io::Error::other(e));
                    el.exit();
                    return;
                }
            }
        }
        self.occluded = false;
        self.invalidate();
        self.focus(self.window.as_ref().unwrap().has_focus());
        self.next = Instant::now();
    }

    fn suspended(&mut self, el: &ActiveEventLoop) {
        self.occluded = true;
        self.invalidate();
        self.frames.pending = None;
        self.focus(false);
        self.renderer = None;
        if self.error.is_some() {
            el.exit();
        }
        self.window = None;
        el.set_control_flow(ControlFlow::Wait);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(window) = self.window.clone().filter(|w| w.id() == id) else {
            return;
        };
        let input = if matches!(
            &event,
            WindowEvent::KeyboardInput { .. }
                | WindowEvent::MouseInput { .. }
                | WindowEvent::MouseWheel { .. }
        ) {
            self.perf.start()
        } else {
            None
        };
        if let Err(e) = self.handle(el, &window, event) {
            self.error = Some(e);
        }
        self.perf.input.finish(input);
        if self.error.is_some() || el.exiting() {
            self.unlock();
            el.exit();
        }
    }

    fn device_event(&mut self, el: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        match event {
            DeviceEvent::Removed if self.keyboards.removed(id) => self.shared(),
            DeviceEvent::MouseMotion { delta: (dx, dy) } if self.locked && self.focused => {
                let start = self.perf.start();
                self.ui.motion(dx, dy);
                self.perf.input.finish(start);
            }
            DeviceEvent::Key(raw) if self.focused && self.session.seats.len() == 2 => {
                let PhysicalKey::Code(code) = raw.physical_key else {
                    return;
                };
                if code == Code::F9 && raw.state.is_pressed() && !self.keyboards.paired() {
                    self.keyboards.claim(id);
                    if self.keyboards.paired() {
                        self.refresh_keys();
                    } else if let Some(window) = &self.window {
                        window.set_title(self.title());
                    }
                    return;
                }
                let Some((seat, stroke, phase)) = self.keyboards.key(id, code, raw.state) else {
                    return;
                };
                if self.locked
                    && seat == 0
                    && stroke.key == KeyCode::Escape
                    && phase == Phase::Press
                {
                    self.unlock();
                    return;
                }
                let start = self.perf.start();
                let quit = self.ui.assigned_key(seat, stroke, phase, self.tick);
                self.perf.input.finish(start);
                if quit {
                    el.exit();
                }
                if self.locked && !self.ui.can_capture() {
                    self.unlock();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if el.exiting() {
            return;
        }
        match self.drive(Instant::now(), self.window.is_some()) {
            Ok((flow, redraw)) => {
                el.set_control_flow(flow);
                if redraw && let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            Err(e) => {
                self.error = Some(e);
                self.unlock();
                el.exit();
            }
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.unlock();
    }
}

pub fn run(session: Session) -> io::Result<()> {
    NativeUi::validate(session.seats.len())?;
    let el = EventLoop::<Option<Frame>>::with_user_event()
        .build()
        .map_err(io::Error::other)?;
    let proxy = el.create_proxy();
    let (jobs, rx) = mpsc::sync_channel(1);
    let worker = thread::Builder::new()
        .name("native-paint".into())
        .spawn(move || paint(rx, |event| proxy.send_event(event).is_ok()))?;
    let mut app = App::new(session, jobs);
    let result = el.run_app(&mut app);
    app.finish_wait();
    app.perf.report("native");
    if app.perf.enabled {
        let _ = app.frames.wall.report(&mut io::stderr().lock());
    }
    let saved = app.session.finish();
    let error = app.error.take();
    drop(app);
    worker
        .join()
        .map_err(|_| io::Error::other("native painter panicked"))??;
    result.map_err(io::Error::other)?;
    error.map_or(saved, Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waiting_app() -> App {
        let session = Session {
            game: crate::fresh(1),
            seats: vec![0],
            remote: None,
            saves: None,
        };
        let mut app = App::new(session, mpsc::sync_channel(1).0);
        app.perf.enabled = true;
        let now = Instant::now();
        app.next = now + STEP;
        app.frames.pending = Some((now - STEP, now));
        app.phone_wait = Some(PendingWait {
            wait: PhoneWait::new(&app.session.game, 1, vec![crate::Input::default()]),
            sampled: Some(now),
            step: Some(now),
        });
        app
    }

    fn old_frame() -> Frame {
        let state = PresentationState::new(Rect::new(0, 0, 1, 1));
        Arc::new(state.prepare(Damage::Full, |_| {}).unwrap())
    }

    #[test]
    fn phone_wait_replaces_ready_frame_even_when_already_dirty() {
        for hidden in [false, true] {
            let mut app = waiting_app();
            app.occluded = hidden;
            app.frames.ready = Some(old_frame());
            app.frames.dirty = true;
            let now = app.next - STEP;
            assert_eq!(
                app.drive(now, true).unwrap(),
                (ControlFlow::WaitUntil(app.next), !hidden)
            );
            assert!(app.frames.ready.is_none() && app.frames.dirty);
            assert_eq!(app.frames.pending.map(|p| p.0), (!hidden).then_some(now));
            assert_eq!(app.perf.dropped, u64::from(!hidden));
            assert_eq!(app.perf.skipped, u64::from(hidden));
        }
    }

    #[test]
    fn phone_wait_discards_busy_completion_before_replacement() {
        let mut app = waiting_app();
        app.frames.busy = true;
        let now = app.next - STEP;
        assert_eq!(
            app.drive(now, true).unwrap(),
            (ControlFlow::WaitUntil(app.next), false)
        );
        assert!(app.frames.obsolete && app.frames.dirty);
        app.frames.complete(old_frame());
        assert!(app.frames.for_redraw().is_none());
        assert!(app.frames.begin());
        assert_eq!(app.frames.pending.map(|p| p.0), Some(now));
    }

    #[test]
    fn phone_wait_parks_without_window_and_resumes_before_deadline() {
        let mut app = waiting_app();
        let now = app.next - STEP;
        app.phone_wait.as_mut().unwrap().wait.remaining = PhoneWait::MAX_STEPS + 1;
        assert_eq!(app.drive(now, true).unwrap(), (ControlFlow::Poll, false));
        let left = app.phone_wait.as_ref().unwrap().wait.remaining;
        assert_eq!(app.drive(now, false).unwrap(), (ControlFlow::Wait, false));
        assert_eq!(app.phone_wait.as_ref().unwrap().wait.remaining, left);
        for _ in 0..left {
            let (flow, redraw) = app.drive(now, true).unwrap();
            if app.phone_wait.is_none() {
                assert_eq!((flow, redraw), (ControlFlow::WaitUntil(app.next), true));
                break;
            }
            assert_eq!((flow, redraw), (ControlFlow::Poll, false));
        }
        assert_eq!(app.session.game.tick, PhoneWait::MAX_STEPS + 2);
    }

    fn phone_replay(minutes: u64, quit: bool) {
        // No periodic checkpoint on the live step. Extra saved players must
        // receive neutral inputs even though only seat zero is active.
        let session = Session {
            game: crate::fresh(2),
            seats: vec![0],
            remote: None,
            saves: None,
        };
        let mut app = App::new(session, mpsc::sync_channel(1).0);
        let mut expected = app.session.game.clone();
        let key = |key| Event::Key(KeyStroke::simple(key));
        app.ui.event(key(KeyCode::Tab), Phase::Press, 0);
        if minutes == 1 {
            app.ui.event(key(KeyCode::Char('d')), Phase::Press, 0);
        }
        for c in ['c', 'w'] {
            app.ui.event(key(KeyCode::Char(c)), Phase::Press, 0);
        }
        let now = app.next;
        assert!(app.advance_tick(now).unwrap().is_pending());
        let mut left = minutes * 450;
        assert_eq!(app.phone_wait.as_ref().unwrap().wait.remaining, left);
        let mut slices = 0;
        let mut longest = Duration::ZERO;
        loop {
            let start = Instant::now();
            let done = app.advance_tick(start).unwrap().is_ready();
            longest = longest.max(start.elapsed());
            slices += 1;
            assert_eq!(app.tick, 1);
            assert_eq!(app.next, now + STEP);
            if done {
                assert!(left <= PhoneWait::MAX_STEPS);
                break;
            }
            assert_eq!(app.session.game.tick, 0);
            let remaining = app.phone_wait.as_ref().unwrap().wait.remaining;
            assert!((1..=PhoneWait::MAX_STEPS).contains(&(left - remaining)));
            left = remaining;
            if slices == 1 {
                app.ui
                    .event(key(KeyCode::Char('w')), Phase::Release, app.tick);
                for phase in [Phase::Press, Phase::Release] {
                    app.ui.event(key(KeyCode::Char('s')), phase, app.tick);
                }
                if quit {
                    app.ui
                        .event(Event::Focus(FocusEvent::Lost), Phase::Press, app.tick);
                    app.finish_wait();
                    break;
                }
            }
        }
        assert!(app.phone_wait.is_none() && app.error.is_none());
        eprintln!("{minutes} min, quit={quit}: {slices} slices, longest {longest:?}");
        for _ in 0..minutes * 450 {
            crate::advance(&mut expected, &[]);
        }
        crate::advance(
            &mut expected,
            &[crate::Input {
                forward: 1.,
                ..Default::default()
            }],
        );
        assert_eq!(crate::hash(&app.session.game), crate::hash(&expected));
        if !quit {
            let next = app.ui.sample(app.tick, &app.session.game, &[0]);
            assert_eq!((next[0].forward, next[0].action), (-1., '\0'));
        }
    }

    #[test]
    fn phone_wait_yields_and_preserves_sample_and_next_tap() {
        phone_replay(1, false);
        phone_replay(1, true);
    }

    #[test]
    #[ignore = "full hour plus reference replay"]
    fn phone_wait_full_hour() {
        phone_replay(60, false);
    }

    fn wall_report(wall: &UiWall) -> String {
        let mut out = Vec::new();
        wall.report(&mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn ui_wall_counts_attempts_only_when_enabled() {
        for enabled in [false, true] {
            let mut perf = Perf::default();
            perf.enabled = enabled;
            let mut frames = Frames {
                ready: Some(1),
                ..Default::default()
            };
            for attempt in 0..3 {
                let result = frames.redraw(
                    &mut perf,
                    &mut (),
                    |_, _| panic!("unexpected dispatch"),
                    |_, _| panic!("unexpected resize"),
                    |_, redraw| {
                        if attempt == 0 {
                            assert_eq!(*redraw, Redraw::Fresh(1));
                        } else {
                            assert_eq!(*redraw, Redraw::Exposure(1));
                        }
                        if attempt == 2 {
                            Err(RenderError::Device("lost".into()))
                        } else {
                            Ok(())
                        }
                    },
                );
                assert_eq!(result.is_err(), attempt == 2);
            }
            let report = wall_report(&frames.wall);
            if enabled {
                assert!(report.contains(" present_fresh_us=1/"));
                assert!(report.contains(" present_exposure_us=2/"));
            } else {
                assert_eq!(report, "GTT_PERF native_ui_wall count/mean/max\n");
            }
        }
    }

    #[test]
    fn ui_wall_reports_only_observed_operations_in_microseconds() {
        let mut wall = UiWall::default();
        for _ in 0..2 {
            measure(&mut wall.resize, Some(Instant::now()), || ());
        }
        let report = wall_report(&wall);
        let times = report
            .trim_end()
            .strip_prefix("GTT_PERF native_ui_wall count/mean/max resize_us=2/")
            .unwrap();
        let (mean, max) = times.split_once('/').unwrap();
        assert!(mean.parse::<u128>().unwrap() <= max.parse::<u128>().unwrap());
    }

    #[test]
    fn renderer_phases_report_independent_counts_and_microseconds() {
        let mut wall = UiWall::default();
        wall.record_phases(FrameTelemetry {
            surface_acquire_ns: 1_500,
            ..Default::default()
        });
        assert_eq!(
            wall_report(&wall),
            "GTT_PERF native_ui_wall count/mean/max surface_acquire_us=1/1/1\n"
        );
        wall.record_phases(FrameTelemetry {
            surface_acquire_ns: 4_500,
            gpu_wait_ns: 17_000,
            gpu_encode_submit_ns: 8_000,
            gpu_validation_ns: 500,
            ..Default::default()
        });
        assert_eq!(
            wall_report(&wall),
            "GTT_PERF native_ui_wall count/mean/max surface_acquire_us=2/3/4 \
            previous_submission_wait_us=1/17/17 gpu_encode_submit_us=1/8/8 gpu_validation_us=1/0/0\n"
        );
    }

    #[test]
    fn painter_runs_during_present_and_keeps_its_own_timing() {
        for surface_error in [false, true] {
            let mut perf = Perf::default();
            perf.enabled = true;
            let now = Instant::now();
            let old = now - STEP;
            let mut frames = Frames {
                ready: Some(1),
                dirty: true,
                painting: Some(PaintTiming {
                    start: old,
                    request: Some((old, old)),
                }),
                pending: Some((now, now)),
                ..Default::default()
            };
            let (tx, rx) = mpsc::sync_channel(1);
            let (done, result) = mpsc::channel();
            let gate = Arc::new(std::sync::Barrier::new(2));
            let worker_gate = gate.clone();
            let worker = thread::spawn(move || {
                paint(rx, |frame| {
                    done.send(frame.is_some()).unwrap();
                    false
                })
            });
            let sent = std::cell::Cell::new(false);
            frames
                .redraw(
                    &mut perf,
                    &mut (),
                    |_, _| {
                        tx.try_send(Job {
                            area: Rect::new(0, 0, 4, 2),
                            capabilities: PictureCapabilities::default(),
                            draw: Box::new(move |_| {
                                worker_gate.wait();
                            }),
                        })
                        .unwrap();
                        sent.set(true);
                        Ok(())
                    },
                    |_, _| panic!("unexpected resize"),
                    |_, redraw| {
                        assert!(sent.get());
                        assert_eq!(*redraw, Redraw::Fresh(1));
                        gate.wait();
                        assert!(result.recv_timeout(Duration::from_secs(5)).unwrap());
                        if surface_error {
                            Err(RenderError::Surface("lost".into()))
                        } else {
                            Ok(())
                        }
                    },
                )
                .unwrap();
            worker.join().unwrap().unwrap();
            assert!(frames.busy && !frames.dirty && frames.retry.is_none());
            assert_eq!(frames.shown, (!surface_error).then_some(1));
            assert_eq!(perf.skipped, u64::from(surface_error));
            assert!(frames.pending.is_none());
            let next = frames.painting.unwrap();
            assert!(next.start >= now);
            assert_eq!(next.request, Some((now, now)));
            frames.complete(2);
            frames
                .redraw(
                    &mut perf,
                    &mut (),
                    |_, _| panic!("extra paint"),
                    |_, _| panic!("unexpected resize"),
                    |_, redraw| {
                        assert_eq!(*redraw, Redraw::Fresh(2));
                        Ok(())
                    },
                )
                .unwrap();
            assert_eq!(frames.shown, Some(2));
            assert_eq!(frames.retries, 0);
            assert!(frames.painting.is_none());
        }
    }

    #[test]
    fn dispatch_failure_still_attempts_ready_frame_and_propagates_errors() {
        for fatal in [false, true] {
            let mut frames = Frames {
                ready: Some(1),
                dirty: true,
                ..Default::default()
            };
            let error = frames
                .redraw(
                    &mut Perf::default(),
                    &mut (),
                    |_, _| Err(io::Error::other("disconnected")),
                    |_, _| panic!("unexpected resize"),
                    |_, redraw| {
                        assert_eq!(*redraw, Redraw::Fresh(1));
                        if fatal {
                            Err(RenderError::Device("lost".into()))
                        } else {
                            Ok(())
                        }
                    },
                )
                .unwrap_err();
            assert_eq!(
                error.to_string(),
                if fatal {
                    "native device: lost"
                } else {
                    "disconnected"
                }
            );
            assert_eq!(frames.shown, (!fatal).then_some(1));
            assert!(!frames.busy && frames.dirty);
        }
    }

    #[test]
    fn surface_retry_keeps_original_timing_until_limit() {
        let mut perf = Perf::default();
        perf.enabled = true;
        let now = Instant::now();
        let mut frames = Frames {
            ready: Some(1),
            painting: Some(PaintTiming {
                start: now,
                request: Some((now, now)),
            }),
            ..Default::default()
        };
        for attempt in 1..=41 {
            let result = frames.redraw(
                &mut perf,
                &mut (),
                |_, _| panic!("retry repainted"),
                |_, _| panic!("unexpected resize"),
                |_, redraw| {
                    assert_eq!(*redraw, Redraw::Fresh(1));
                    Err(RenderError::Surface("lost".into()))
                },
            );
            if attempt <= 40 {
                result.unwrap();
                assert_eq!(frames.painting.unwrap().start, now);
            } else {
                assert!(result.is_err());
            }
        }
        assert_eq!(perf.skipped, 40);
        let report = wall_report(&frames.wall);
        assert!(report.contains(" present_fresh_us=41/"));
        assert!(!report.contains("present_exposure_us="));
    }

    #[test]
    fn painter_failure_survives_event_loop_shutdown() {
        let (tx, rx) = mpsc::sync_channel(1);
        tx.send(Job {
            area: Rect::new(0, 0, 4, 2),
            capabilities: PictureCapabilities::default(),
            draw: Box::new(|_| panic!("paint fault")),
        })
        .unwrap();
        drop(tx);
        let notified = std::cell::Cell::new(false);
        let error = paint(rx, |event| {
            notified.set(event.is_none());
            false
        })
        .unwrap_err();
        assert!(notified.get());
        assert_eq!(error.to_string(), "native painter panicked");
    }

    #[test]
    fn busy_paint_coalesces_ticks_without_starving_the_completed_frame() {
        let mut frames = Frames::default();
        assert!(frames.request());
        assert!(frames.begin());
        for _ in 0..120 {
            assert!(!frames.request());
            assert!(!frames.begin());
        }
        frames.complete(1);
        assert!(!frames.begin());
        assert_eq!(frames.for_redraw(), Some(Redraw::Fresh(1)));
        assert!(frames.begin());
        frames.complete(121);
        assert_eq!(frames.for_redraw(), Some(Redraw::Fresh(121)));
        frames.shown = Some(121);
        assert_eq!(frames.for_redraw(), Some(Redraw::Exposure(121)));
        assert!(!frames.begin());
        assert!(frames.request());
        assert_eq!(frames.for_redraw(), None);
    }

    #[test]
    fn retries_never_displace_dirty_work_or_change_exposure_provenance() {
        let mut frames = Frames {
            shown: Some(1),
            ..Default::default()
        };
        let exposure = frames.for_redraw().unwrap();
        assert_eq!(exposure, Redraw::Exposure(1));
        frames.failed(exposure);
        assert_eq!(frames.for_redraw(), Some(Redraw::Exposure(1)));
        assert!(frames.request());
        assert!(frames.begin());
        assert_eq!(frames.for_redraw(), None);
        frames.complete(2);
        let fresh = frames.for_redraw().unwrap();
        frames.failed(fresh);
        let retry = frames.for_redraw().unwrap();
        assert_eq!(retry, Redraw::Fresh(2));
        frames.failed(retry);
        assert!(frames.request());
        assert_eq!(frames.for_redraw(), None);
        assert!(frames.begin());
        assert!(!frames.request());
        frames.complete(3);
        let fresh = frames.for_redraw().unwrap();
        assert_eq!(fresh, Redraw::Fresh(3));
        frames.failed(fresh);
        assert!(frames.retry.is_none());
        assert!(frames.begin());
    }

    const A: PhysicalSize = PhysicalSize {
        width: 800,
        height: 600,
    };

    fn dispatch_only(frames: &mut Frames<PhysicalSize>, size: PhysicalSize) {
        assert_eq!(frames.surface(|| size), Some((size, None)));
        frames
            .redraw(
                &mut Perf::default(),
                &mut (),
                |_, _| Ok(()),
                |_, _| panic!("resized before completion"),
                |_, _| panic!("stale presentation"),
            )
            .unwrap();
        assert!(frames.busy);
    }

    #[test]
    fn resize_skips_obsolete_target_and_reuses_configuration_on_retry_and_exposure() {
        let b = PhysicalSize { width: 900, ..A };
        let c = PhysicalSize { width: 1000, ..A };
        let mut frames = Frames {
            requested: A,
            configured: Some(A),
            shown: Some(A),
            ..Default::default()
        };
        dispatch_only(&mut frames, b);
        assert!(frames.request_extent(c));
        frames.complete(b);
        dispatch_only(&mut frames, c);
        assert_eq!(frames.configured, None);
        frames.complete(c);
        let mut perf = Perf::default();
        perf.enabled = true;
        let mut resized = Vec::new();
        for attempt in 0..3 {
            frames
                .redraw(
                    &mut perf,
                    &mut resized,
                    |_, _| panic!("unexpected snapshot"),
                    |log, size| log.push(size),
                    |log, redraw| {
                        assert_eq!(log.as_slice(), &[c]);
                        if attempt == 2 {
                            assert_eq!(*redraw, Redraw::Exposure(c));
                        } else {
                            assert_eq!(*redraw, Redraw::Fresh(c));
                        }
                        if attempt == 0 {
                            Err(RenderError::Surface("lost".into()))
                        } else {
                            Ok(())
                        }
                    },
                )
                .unwrap();
        }
        assert_eq!(frames.configured, Some(c));
        assert!(wall_report(&frames.wall).contains(" resize_us=1/"));
    }

    #[test]
    fn returning_to_the_same_extent_reconfigures_before_presenting() {
        for intermediate in [PhysicalSize::default(), PhysicalSize { width: 900, ..A }] {
            check_restore(intermediate);
        }
    }

    fn check_restore(intermediate: PhysicalSize) {
        let mut frames = Frames {
            requested: A,
            configured: Some(A),
            shown: Some(A),
            ready: Some(A),
            ..Default::default()
        };
        if intermediate.is_empty() {
            assert!(frames.request_extent(intermediate));
            assert!(frames.request_extent(A));
        } else {
            dispatch_only(&mut frames, intermediate);
            assert!(frames.request_extent(A));
            frames.complete(intermediate);
        }
        assert!(frames.shown.is_none());
        dispatch_only(&mut frames, A);
        frames.complete(A);
        frames.invalidate(); // focus changed before presentation
        dispatch_only(&mut frames, A);
        frames.complete(A);
        let mut resized = None;
        frames
            .redraw(
                &mut Perf::default(),
                &mut resized,
                |_, _| panic!("unexpected snapshot"),
                |target, size| *target = Some(size),
                |target, redraw| {
                    assert_eq!(*target, Some(A));
                    assert_eq!(*redraw, Redraw::Fresh(A));
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(frames.shown, Some(A));
        assert_eq!(resized, Some(A));
    }

    #[test]
    fn blocked_painter_discards_old_surface_and_coalesces_scale_changes() {
        let gate = Arc::new(std::sync::Barrier::new(2));
        let worker_gate = gate.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let mut frames = Frames::default();
        assert!(frames.request());
        assert!(frames.begin());
        tx.send(Job {
            area: Rect::new(0, 0, 24, 8),
            capabilities: PictureCapabilities::default(),
            draw: Box::new(move |_| {
                worker_gate.wait();
                worker_gate.wait();
            }),
        })
        .unwrap();
        drop(tx);
        let worker = thread::spawn(move || {
            let result = std::cell::Cell::new(None);
            paint(rx, |frame| {
                result.set(frame);
                true
            })
            .unwrap();
            result.into_inner().unwrap()
        });
        gate.wait();
        for scale in [1.25, 2., 1.5] {
            frames.pending_scale = Some(scale);
            frames.invalidate();
            frames.invalidate(); // paired resize must not clear the scale
            assert!(frames.surface(|| panic!("busy resize")).is_none());
            assert!(!frames.request());
            assert!(!frames.begin());
        }
        gate.wait();
        frames.complete(worker.join().unwrap());
        assert!(frames.for_redraw().is_none());
        let size = PhysicalSize {
            width: 1200,
            height: 800,
        };
        assert_eq!(
            frames.surface(PhysicalSize::default),
            Some((PhysicalSize::default(), None))
        );
        assert_eq!(frames.surface(|| size), Some((size, Some(1.5))));
        assert_eq!(frames.surface(|| size), Some((size, None)));
        assert!(frames.begin());
        assert!(!frames.begin());
    }

    #[test]
    fn surface_change_discards_in_flight_ready_and_cached_frames() {
        let mut frames = Frames {
            shown: Some(1),
            ..Default::default()
        };
        frames.request();
        assert!(frames.begin());
        frames.invalidate();
        frames.invalidate();
        assert!(!frames.begin());
        frames.complete(2);
        assert_eq!(frames.for_redraw(), None);
        assert!(frames.shown.is_none());
        assert!(frames.begin());
        frames.complete(3);
        frames.invalidate();
        assert_eq!(frames.for_redraw(), None);
        assert!(frames.begin());
        frames.complete(4);
        assert_eq!(frames.for_redraw(), Some(Redraw::Fresh(4)));
    }
}
