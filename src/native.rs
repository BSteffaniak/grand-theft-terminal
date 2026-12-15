//! Direct native host. Only a local button press can enter relative mode.
use crate::{Session, client::NativeUi};
use bmux_keyboard::{KeyCode, KeyStroke, Modifiers, csi_u::KeyEventKind as Phase};
use bmux_tui::{
    damage::Damage,
    event::{Event, FocusEvent},
    geometry::Rect,
    presentation::PresentationState,
};
use bterm_native_renderer::{NativeRenderer, PhysicalSize, RenderError, RendererOptions};
use std::{
    future::Future,
    io,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
    thread,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, ModifiersState, NamedKey},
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
        Key::Named(NamedKey::Backspace) => KeyCode::Backspace,
        Key::Named(NamedKey::ArrowUp) => KeyCode::Up,
        Key::Named(NamedKey::ArrowDown) => KeyCode::Down,
        Key::Named(NamedKey::ArrowLeft) => KeyCode::Left,
        Key::Named(NamedKey::ArrowRight) => KeyCode::Right,
        _ => return None,
    })
}

struct App {
    session: Session,
    ui: NativeUi,
    renderer: Option<NativeRenderer>,
    window: Option<Arc<Window>>,
    presentation: PresentationState,
    occluded: bool,
    focused: bool,
    locked: bool,
    modifiers: ModifiersState,
    tick: u64,
    next: Instant,
    retries: u8,
    error: Option<io::Error>,
}

impl App {
    fn unlock(&mut self) {
        if self.locked
            && let Some(window) = &self.window
        {
            window.set_cursor_visible(true);
            window.set_title(TITLE);
            if let Err(e) = window.set_cursor_grab(CursorGrabMode::None) {
                self.error
                    .get_or_insert_with(|| io::Error::other(format!("mouse release: {e}")));
            } else {
                self.locked = false;
            }
            self.ui.capture(false);
        }
    }

    fn focus(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.unlock();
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
        let size = window.inner_size();
        let size = PhysicalSize {
            width: size.width,
            height: size.height,
        };
        if size.is_empty() {
            return Ok(());
        }
        if self.renderer.is_none() {
            self.renderer = Some(
                wait(NativeRenderer::new(
                    window.clone(),
                    RendererOptions {
                        size,
                        scale_factor: window.scale_factor() as f32,
                        ..Default::default()
                    },
                ))
                .map_err(io::Error::other)?,
            );
        }
        let renderer = self.renderer.as_mut().unwrap();
        let [cw, ch] = renderer.cell_size();
        let area = Rect::new(
            0,
            0,
            (size.width as f32 / cw).clamp(1., 400.) as u16,
            (size.height as f32 / ch).clamp(1., 200.) as u16,
        );
        self.presentation.resize(area);
        self.presentation
            .set_picture_capabilities(renderer.picture_capabilities());
        let frame = self.presentation.prepare(Damage::Full, |cx| {
            self.ui
                .draw(cx, area, &self.session.game, &self.session.seats)
        });
        match self
            .presentation
            .present_prepared(frame, |prepared, _| renderer.present(prepared))
        {
            Ok(_) => self.retries = 0,
            Err(RenderError::Surface(_)) if self.retries < 40 => self.retries += 1,
            Err(e) => return Err(io::Error::other(e)),
        }
        Ok(())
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
                self.focus(!hidden && window.has_focus());
            }
            WindowEvent::Resized(size) => {
                let size = PhysicalSize {
                    width: size.width,
                    height: size.height,
                };
                if size.is_empty() {
                    self.unlock();
                } else if let Some(renderer) = &mut self.renderer {
                    renderer.resize(size);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(renderer) = &mut self.renderer {
                    renderer
                        .set_scale_factor(scale_factor as f32)
                        .map_err(io::Error::other)?;
                }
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

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes()
                .with_title(TITLE)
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
        self.focus(self.window.as_ref().unwrap().has_focus());
        self.next = Instant::now();
    }

    fn suspended(&mut self, el: &ActiveEventLoop) {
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
        if let Err(e) = self.handle(el, &window, event) {
            self.error = Some(e);
        }
        if self.error.is_some() || el.exiting() {
            self.unlock();
            el.exit();
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if self.locked
            && self.focused
            && let DeviceEvent::MouseMotion { delta: (dx, dy) } = event
        {
            self.ui.motion(dx, dy);
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if el.exiting() {
            return;
        }
        let Some(window) = &self.window else {
            return;
        };
        let now = Instant::now();
        if now >= self.next {
            let mut inputs = self
                .ui
                .sample(self.tick, &self.session.game, &self.session.seats);
            self.ui.apply_wait(&mut self.session.game, &mut inputs);
            if let Err(e) = self.session.step(inputs) {
                self.error = Some(e);
                self.unlock();
                el.exit();
                return;
            }
            self.tick += 1;
            self.next += STEP;
            if now.saturating_duration_since(self.next) > STEP * 4 {
                self.next = now + STEP;
            }
            if !self.occluded {
                window.request_redraw();
            }
        }
        el.set_control_flow(ControlFlow::WaitUntil(self.next));
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.unlock();
    }
}

pub fn run(session: Session) -> io::Result<()> {
    let el = EventLoop::new().map_err(io::Error::other)?;
    let mut app = App {
        ui: NativeUi::new(&session.seats, session.remote.is_some()),
        session,
        window: None,
        renderer: None,
        presentation: PresentationState::new(Rect::new(0, 0, 1, 1)),
        occluded: false,
        focused: false,
        locked: false,
        modifiers: ModifiersState::empty(),
        tick: 0,
        next: Instant::now(),
        retries: 0,
        error: None,
    };
    el.run_app(&mut app).map_err(io::Error::other)?;
    app.error.take().map_or(Ok(()), Err)
}
