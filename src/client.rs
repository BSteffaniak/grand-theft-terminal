//! Input and simulation stay on the caller's clock. Only immutable snapshots cross
//! to the BMUX presenter; a blocked terminal can never accumulate a frame queue.
mod atlas;
mod bindings;
mod confirm;
mod damage;
mod guide;
mod interpolate;
mod mailbox;
mod mouse;
pub(crate) mod perf;
mod prepare;
use perf::Perf;
#[cfg(feature = "native")]
#[path = "native_ui.rs"]
mod native_ui;
#[cfg(feature = "native")]
pub(crate) use native_ui::NativeUi;
#[cfg(any(target_os = "macos", target_os = "linux", test))]
mod wire;
use crate::model::{Game, Input, Pos};
use crate::render::CameraMode;
use crate::world::{AtlasFloor as Floor, Feature};
use bmux_keyboard::{KeyCode as Key, KeyStroke, csi_u::KeyEventKind as Phase};
use bmux_tui::{
    event::{Event, FocusEvent},
    geometry::{Rect, Size},
    paint::{LocalRect, PaintCx},
    style::{Color, Style},
    terminal::Terminal,
    terminal_io::{TerminalGuard, terminal_size},
};
use std::{
    collections::VecDeque,
    io::{self, Write},
    thread,
    time::{Duration, Instant},
};

const STEP: Duration = Duration::from_nanos(1_000_000_000 / 30);
#[derive(Default, Clone, Copy, PartialEq)]
enum Panel {
    #[default]
    Street,
    Phone,
    Map,
}
#[derive(Default, Clone, Copy)]
struct View {
    // Set only on a disposable terminal paint, never on a sampled view.
    subframe: bool,
    second_keyboard: bool,
    native: bool,
    look: crate::model::Look,
    mouse: mouse::Mode,
    edge: bool,
    glyph: bool,
    camera: CameraMode,
    driving: bool,
    orbit: f32,
    panel: Panel,
    atlas_zoom: usize,
    layer: atlas::Layer,
    guide: atlas::Guide,
    stop: usize,
    site: usize,
    contrast: bool,
    calm: bool,
    stairs: bool,
    swap: bool,
    phone_page: guide::Page,
    scroll: usize,
    wait: Option<crate::env::SoloWait>,
    confirm: Option<(usize, u64)>,
}

// In binding order: forward, reverse, left, right, sidestep left/right, brake, solo look left/right/up/down.
#[derive(Default)]
struct Controls {
    view: View,
    held: [u64; 11],
    tapped: [bool; 11],
    sprint: bool,
    actions: VecDeque<char>,
    last: Option<(Key, u64)>,
}

// Convert the other keyboard half to the same command vocabulary. Never copy
// the focused player's movement or menu state to a second seat.
// One source of truth for routing and key legends. Keys are normalized by bindings::map.
const SECOND: &[(Key, Key)] = {
    use Key::*;
    &[
        (Up, Char('w')),
        (Down, Char('s')),
        (Left, Char('a')),
        (Right, Char('d')),
        (Char('['), Char('q')),
        (Char(']'), Char('r')),
        (Enter, Char('e')),
        (Char('u'), Char('f')),
        (Char(';'), Char('l')),
        (Char('i'), Char('j')),
        (Char('o'), Char('b')),
        (Char('p'), Char('h')),
        (Char('n'), Char('x')),
        (Char('y'), Char('k')),
        (Char('t'), Char('c')),
        (Char('6'), Char('1')),
        (Char('7'), Char('2')),
        (Char('8'), Char('3')),
        (Char('9'), Char('4')),
        (Char('0'), Char('5')),
        (Char('-'), Char('z')),
        (Char('\\'), Space),
        (Backspace, Tab),
        (Char('.'), Char('m')),
        (Char(','), Char('v')),
        (Char('/'), Char('g')),
        (Delete, Escape),
    ]
};
fn binding(key: Key) -> (usize, Key) {
    if let Some((_, command)) = SECOND.iter().find(|&&(k, _)| k == key) {
        (1, *command)
    } else {
        (0, key)
    }
}
#[derive(Clone, Copy)]
enum Legend {
    Primary,
    SharedSecond,
    PairedSecond,
}
impl View {
    fn legend(self, local: usize) -> Legend {
        if local == 0 {
            Legend::Primary
        } else if self.second_keyboard {
            Legend::PairedSecond
        } else {
            Legend::SharedSecond
        }
    }
}
fn label(local: Legend, command: Key) -> String {
    if matches!(local, Legend::PairedSecond) {
        return bindings::display(bindings::mapped(command, true));
    }
    let physical = if matches!(local, Legend::Primary) {
        command
    } else {
        SECOND
            .iter()
            .find(|&&(_, c)| c == command)
            .map_or(command, |&(k, _)| k)
    };
    bindings::label(physical)
}
impl View {
    fn cinematic(self) -> bool {
        !self.calm
            && self.panel == Panel::Street
            && matches!(self.camera, CameraMode::Photo | CameraMode::Replay)
    }
    fn lens(self, driving: bool) -> CameraMode {
        match self.camera {
            CameraMode::First if driving => CameraMode::Cockpit,
            CameraMode::Hood | CameraMode::Cockpit if !driving => CameraMode::First,
            mode => mode,
        }
    }
}
impl Controls {
    fn cycle_camera(&mut self) {
        use CameraMode::*;
        let next = match self.view.lens(self.view.driving) {
            Chase => First,
            Cockpit => Hood,
            First | Hood => Photo,
            Photo => Replay,
            Replay => Chase,
        };
        self.set_camera(next);
    }
    fn set_camera(&mut self, mode: CameraMode) {
        self.view.camera = mode;
        self.view.orbit = 0.;
        self.view.look = Default::default();
        if matches!(
            mode,
            CameraMode::Photo | CameraMode::Replay | CameraMode::Chase
        ) {
            self.actions.clear();
            self.view.confirm = None;
            self.held.fill(0);
            self.tapped.fill(false);
        }
    }
    fn panel(&mut self, panel: Panel) {
        self.view.panel = if self.view.panel == panel {
            Panel::Street
        } else {
            panel
        };
        self.view.confirm = None;
        self.view.phone_page = guide::Page::default();
        self.view.scroll = 0;
        self.view.atlas_zoom = 0;
        self.held.fill(0);
        self.tapped.fill(false);
        self.actions.clear();
        self.sprint = false;
    }
    fn key(&mut self, key: Key, shift: bool, phase: Phase, tick: u64, exact: bool) {
        if phase == Phase::Release && self.last.is_some_and(|(k, _)| k == key) {
            self.last = None;
        }
        let key = if key == Key::Space {
            Key::Char(' ')
        } else {
            key
        };
        let axis = match key {
            Key::Char(ch) => "wsadqr ".find(ch),
            Key::Left => Some(7),
            Key::Right => Some(8),
            Key::Up => Some(9),
            Key::Down => Some(10),
            _ => None,
        };
        if let Some(i) = axis {
            if phase == Phase::Release {
                self.held[i] = 0;
                return;
            }
            if self.view.panel == Panel::Street {
                if phase == Phase::Repeat && self.held[i] == 0 {
                    return;
                }
                self.held[i] = if exact { u64::MAX } else { tick + 6 };
                self.tapped[i] = true;
                if i < 6 {
                    self.sprint = shift;
                }
            } else if self.view.panel == Panel::Map && i < 2 {
                if phase == Phase::Press {
                    self.view.atlas_zoom = if i == 0 {
                        self.view.atlas_zoom.saturating_sub(1)
                    } else {
                        (self.view.atlas_zoom + 1).min(atlas::SCALES.len())
                    };
                }
            } else if self.view.panel == Panel::Map && i < 4 && phase == Phase::Press {
                let count = self.view.guide.destinations();
                let (choice, n) = if count > 0 {
                    (&mut self.view.stop, count + 1)
                } else {
                    (&mut self.view.site, crate::world::landmarks().len() + 1)
                };
                *choice = (*choice + if i == 2 { n - 1 } else { 1 }) % n;
            } else if self.view.panel == Panel::Map && phase == Phase::Press {
                match i {
                    4 => self.view.layer = self.view.layer.next(),
                    5 => {
                        self.view.guide = self.view.guide.next();
                        self.view.stop = 0;
                    }
                    _ => {}
                }
            } else if self.view.panel == Panel::Phone
                && (2..4).contains(&i)
                && phase == Phase::Press
                && let Some(wait) = &mut self.view.wait
            {
                wait.cycle(i == 3);
            } else if self.view.panel == Panel::Phone && matches!(i, 4 | 5) && phase == Phase::Press
            {
                self.view.phone_page.cycle(i == 5);
                self.view.scroll = 0;
            } else if self.view.panel == Panel::Phone && i < 2 {
                self.view.scroll = if i == 0 {
                    self.view.scroll.saturating_sub(1)
                } else {
                    (self.view.scroll + 1).min(64)
                };
            }
            return;
        }
        if phase != Phase::Press {
            return;
        }
        let duplicate = self
            .last
            .is_some_and(|(k, at)| k == key && (exact || tick - at < 5));
        self.last = Some((key, tick));
        if duplicate {
            return;
        }
        match key {
            Key::Tab => self.panel(Panel::Phone),
            Key::Char('m') => self.panel(Panel::Map),
            Key::Char('1') => self.view.contrast ^= true,
            Key::Char('2') => {
                self.view.calm ^= true;
                self.view.look = Default::default();
                self.held[7..].fill(0);
                self.tapped[7..].fill(false);
            }
            Key::Char('3') => self.view.stairs ^= true,
            Key::Char('4') => self.view.swap ^= true,
            Key::Char('z') => self.view.edge ^= true,
            Key::Char('g') => self.view.glyph ^= true,
            Key::Char('v') => self.cycle_camera(),
            Key::Char(c) if "efjbhxkcl".contains(c) && self.view.panel != Panel::Map => {
                if self.view.cinematic() {
                    return;
                }
                if matches!(self.view.camera, CameraMode::Photo | CameraMode::Replay) {
                    self.set_camera(CameraMode::Chase);
                }
                if self.view.panel == Panel::Phone {
                    self.panel(Panel::Street);
                }
                // A burst queued before the prompt is visible must not confirm it.
                if self.actions.len() < 8 && !(c == 'e' && self.actions.contains(&'e')) {
                    self.actions.push_back(c);
                }
            }
            _ => {}
        }
    }
    fn sample(&mut self, tick: u64) -> Input {
        let axis = |a: usize, b: usize| {
            let down = |i: usize| u8::from(self.tapped[i] || self.held[i] > tick) as f32;
            down(a) - down(b)
        };
        if !self.view.calm {
            self.view.look.pitch = (self.view.look.pitch + axis(9, 10) * 0.045).clamp(-1.25, 1.25);
        }
        if self.view.cinematic() {
            self.view.orbit += axis(3, 2) * 0.052;
            self.view.look.pitch = (self.view.look.pitch + axis(0, 1) * 0.035).clamp(-1.25, 1.25);
            self.view.look.zoom = (self.view.look.zoom * (1. + axis(4, 5) * 0.035)).clamp(0.6, 2.5);
            self.actions.clear();
        }
        let mut input = Input {
            forward: axis(0, 1),
            turn: axis(3, 2),
            strafe: axis(5, 4),
            run: false,
            action: self.actions.pop_front().unwrap_or_default(),
            handbrake: self.tapped[6] || self.held[6] > tick,
            look_yaw: axis(8, 7) * 0.076,
        };
        if self.view.swap {
            std::mem::swap(&mut input.turn, &mut input.strafe);
        }
        input.run = self.sprint && (input.forward != 0. || input.strafe != 0.);
        self.tapped.fill(false);
        input
    }
}
struct Desk {
    mouse: mouse::Mouse,
    size: Size,
    resize_epoch: u64,
    seats: Vec<Controls>,
    exact: bool,
    focused: bool,
}
impl Desk {
    fn take_wait(&self, inputs: &mut [Input]) -> u64 {
        if let (Some(wait), [input]) = (self.seats[0].view.wait, inputs)
            && input.action == 'c'
        {
            // Consume C before Session::step's hour fallback.
            input.action = '\0';
            return wait.ticks();
        }
        0
    }

    // Preserve the existing mouse, swap and binding path. In cinematic views
    // consume walking yaw locally just as driving already does, never steer.
    fn camera_inputs(&mut self, tick: u64, game: &Game, seats: &[usize]) -> Vec<Input> {
        let mut inputs = self.inputs(tick, game, seats);
        for ((seat, input), &id) in self.seats.iter_mut().zip(&mut inputs).zip(seats) {
            let v = &mut seat.view;
            v.driving = game.players.get(id).is_some_and(|p| p.car.is_some());
            if v.cinematic() {
                v.orbit = (v.orbit + input.look_yaw).rem_euclid(std::f32::consts::TAU);
                *input = Input::default();
            }
        }
        inputs
    }
    fn event(&mut self, event: Event, phase: Phase, tick: u64) -> bool {
        match event {
            Event::Mouse(event) if self.focused => self.pointer(event),
            Event::Resize(size) => {
                if size != self.size {
                    self.resize_epoch += 1;
                    self.uncapture();
                }
                self.size = size;
            }
            Event::Focus(FocusEvent::Gained) if self.focused => {}
            Event::Focus(focus) => {
                self.uncapture();
                self.focused = focus == FocusEvent::Gained;
                for seat in &mut self.seats {
                    *seat = Controls {
                        view: View {
                            confirm: None,
                            ..seat.view
                        },
                        ..Default::default()
                    };
                }
            }
            Event::Key(stroke) if self.focused => {
                let KeyStroke { key, modifiers: m } = stroke.binding();
                if phase == Phase::Release && !self.exact {
                    self.exact = true;
                    for seat in &mut self.seats {
                        for until in &mut seat.held {
                            if *until > tick {
                                *until = u64::MAX;
                            }
                        }
                    }
                }
                if m.ctrl && key == Key::Char('c') && phase == Phase::Press {
                    return true;
                }
                let key = bindings::map(key);
                if matches!(key, Key::Escape | Key::Delete) && phase == Phase::Press {
                    let i = usize::from(key == Key::Delete);
                    let solo = self.seats.len() == 1;
                    if let Some(seat) = self.seats.get_mut(i) {
                        if seat.view.confirm.is_some()
                            || seat.view.panel != Panel::Street
                            || !seat.actions.is_empty()
                        {
                            seat.panel(Panel::Street);
                        } else if seat.view.cinematic() {
                            seat.set_camera(CameraMode::Chase);
                        } else if seat.view.mouse != mouse::Mode::Off {
                            self.uncapture();
                        } else if solo {
                            return true;
                        }
                    }
                } else if phase == Phase::Release
                    || !(m.ctrl || m.alt || m.super_key || m.meta || m.hyper)
                {
                    let (index, command) = if self.seats.len() == 1
                        && matches!(key, Key::Up | Key::Down | Key::Left | Key::Right)
                    {
                        (0, key)
                    } else {
                        binding(key)
                    };
                    if let Some(seat) = self.seats.get_mut(index) {
                        let toggle = command == Key::Char('5')
                            && phase == Phase::Press
                            && !seat.last.is_some_and(|(k, at)| {
                                k == command && (self.exact || tick - at < 5)
                            });
                        seat.key(command, m.shift, phase, tick, self.exact);
                        if toggle {
                            self.capture(index);
                        }
                        self.check_panel();
                    }
                }
            }
            _ => {}
        }
        false
    }
}

#[cfg_attr(test, derive(Clone))]
struct Snapshot {
    size: Size,
    resize_epoch: u64,
    game: Game,
    views: Vec<View>,
    focused: bool,
}
impl Snapshot {
    fn capture(spare: Option<Self>, game: &Game, desk: &Desk) -> Self {
        let mut frame = spare.unwrap_or_else(|| Self {
            size: desk.size,
            resize_epoch: desk.resize_epoch,
            game: Game::default(),
            views: Vec::new(),
            focused: desk.focused,
        });
        // Exhaustive so additions to Game can't silently retain stale state.
        let Game {
            tick,
            players,
            cars,
            pvp,
            changes,
        } = game;
        frame.game.tick = *tick;
        frame.game.players.clone_from(players);
        frame.game.cars.clone_from(cars);
        frame.game.pvp = *pvp;
        frame.game.changes.clone_from(changes);
        frame.size = desk.size;
        frame.resize_epoch = desk.resize_epoch;
        frame.focused = desk.focused;
        frame.views.clear();
        frame.views.extend(desk.seats.iter().map(|s| s.view));
        frame
    }
}

#[cfg_attr(test, derive(Clone))]
struct Delivery {
    slot: Option<perf::Slot>,
    // Remaining quarter-ticks behind the published endpoint (zero for cuts).
    lag_quarters: u8,
    tick: u64,
    frame: Snapshot,
    sampled: Option<Instant>,
    ready: Option<Instant>,
}

fn paint_snapshot(cx: &mut PaintCx<'_, '_>, area: Rect, seats: &[usize], frame: &Snapshot) {
    if resize_hint(cx, area, seats.len()) {
        return;
    }
    for (local, (&id, view)) in seats.iter().zip(&frame.views).enumerate() {
        let r = viewport(area, seats.len(), local);
        cx.with_child(
            r.x.into(),
            r.y.into(),
            LocalRect::new(0, 0, r.width, r.height),
            |cx| {
                draw(
                    cx,
                    Rect::new(0, 0, r.width, r.height),
                    &frame.game,
                    id,
                    local,
                    *view,
                    frame.focused,
                );
            },
        );
    }
}
fn motion(frame: &Snapshot, seats: &[usize]) -> Option<perf::Motion> {
    let area = Rect::new(0, 0, frame.size.width, frame.size.height);
    if needs_resize(area, seats.len()) {
        return None;
    }
    seats.first().and_then(|&id| {
        let car = frame.game.players.get(id)?.car?;
        let view = frame.views.first()?;
        Some(perf::Motion {
            car,
            pos: frame.game.cars.get(car)?.pos,
            chase: view.panel == Panel::Street
                && !view.calm
                && view.lens(true) == CameraMode::Chase,
        })
    })
}
fn present(
    writer: &mut impl Write,
    seats: &[usize],
    mut next: impl FnMut(Option<Delivery>) -> Option<Delivery>,
    perf: &mut Perf,
    mut trace: Option<(
        &mut perf::Tail<perf::Display>,
        &std::cell::Cell<perf::OutputTrace>,
    )>,
) -> io::Result<()> {
    let mut area = Rect::new(0, 0, 0, 0);
    let mut terminal = Terminal::new(writer, area);
    let mut damage = damage::Runs::default();
    let mut resize_epoch = 0;
    let mut presentation = 0;
    let mut finished = None;
    while let Some(delivery) = next(finished.take()) {
        let start = perf.start();
        let render = trace.as_ref().map(|_| start.unwrap_or_else(Instant::now));
        perf.queue.begin(delivery.ready, start);
        let frame = &delivery.frame;
        let Size { width, height } = frame.size;
        if width == 0 || height == 0 {
            if let Some((tail, _)) = &mut trace {
                tail.discarded(delivery.tick);
            }
            perf.skipped += 1;
            finished = Some(delivery);
            continue;
        }
        // A slow write can hide an entire shrink/restore cycle: the mailbox
        // replaces the smaller frame, but the terminal may have lost cells.
        if resize_epoch != frame.resize_epoch && area.size() == frame.size {
            terminal.reset();
        }
        resize_epoch = frame.resize_epoch;
        if area.size() != frame.size {
            area = Rect::new(0, 0, width, height);
            terminal.resize(area);
        }
        let mut measured = None;
        let paint = |cx: &mut PaintCx<'_, '_>| {
            measured = perf::paint(render.is_some(), || paint_snapshot(cx, area, seats, frame));
        };
        let result = if matches!(&frame.views[..], [v] if v.driving && v.panel == Panel::Street && !v.calm)
        {
            damage.draw(&mut terminal, paint)
        } else {
            terminal.draw(paint)
        };
        if let (Some((tail, output)), Some(render)) = (&mut trace, render) {
            tail.push(perf::Display {
                slot: delivery.slot,
                paint: measured,
                tick: delivery.tick,
                presentation,
                lag_quarters: delivery.lag_quarters,
                render,
                done: Instant::now(),
                // Observe the first local seat in the actual presented snapshot,
                // including fractional draws. Never infer driving from input.
                motion: motion(frame, seats),
                prepared: None,
                output: output.take(),
                success: result.is_ok(),
            });
            presentation += 1;
        }
        result?;
        perf.delivered(start, delivery.sampled);
        finished = Some(delivery);
    }
    Ok(())
}
fn needs_resize(area: Rect, count: usize) -> bool {
    let pane = viewport(area, count, count.saturating_sub(1));
    pane.width < 24 || pane.height < 8
}
fn resize_hint(cx: &mut PaintCx<'_, '_>, area: Rect, count: usize) -> bool {
    if !needs_resize(area, count) {
        return false;
    }
    if cx.picture_capabilities().draws_pictures() {
        cx.declare_images();
    }
    let need = if count == 1 { "24x8" } else { "48x8 or 24x16" };
    text(cx, 0, 0, &format!("Resize: {need}"), PAPER, INK);
    if area.height > 1 {
        text(cx, 0, 1, "Ctrl+C quit", GOLD, INK);
    }
    true
}
fn viewport(area: Rect, count: usize, index: usize) -> Rect {
    if count == 1 {
        return area;
    }
    let (w, h) = (area.width, area.height);
    // Prefer readable panes over aspect ratio. Stack even on short screens
    // when halving the width would make the HUD unusable.
    let across = w >= 48 && h >= 8;
    let stacked = w >= 24 && h >= 16;
    if !across && !stacked {
        return if index == 0 {
            area
        } else {
            Rect::new(0, 0, 0, 0)
        };
    }
    if across && (!stacked || (w >= 80 && w >= h.saturating_mul(3))) {
        let cut = w / 2;
        if index == 0 {
            Rect::new(0, 0, cut, h)
        } else {
            Rect::new(cut, 0, w - cut, h)
        }
    } else {
        let cut = h / 2;
        if index == 0 {
            Rect::new(0, 0, w, cut)
        } else {
            Rect::new(0, cut, w, h - cut)
        }
    }
}
// Only a local authority with one active seat can offer a wait. Other saved
// players may still exist, but cannot join during a local session.
fn solo_wait(remote: bool, seats: &[usize]) -> Option<crate::env::SoloWait> {
    (!remote && seats.len() == 1).then(crate::env::SoloWait::default)
}

// The session stays at the last complete tick for exposure paints and saves.
// Events during the wait belong to the next sample, never to this owned input.
pub(crate) struct PhoneWait {
    game: crate::Game,
    pub(crate) remaining: u64,
    inputs: Vec<crate::Input>,
}

impl PhoneWait {
    pub(crate) const MAX_STEPS: u64 = 64;
    const BUDGET: Duration = Duration::from_millis(3);

    pub(crate) fn new(game: &Game, remaining: u64, inputs: Vec<Input>) -> Self {
        Self {
            game: game.clone(),
            remaining,
            inputs,
        }
    }

    pub(crate) fn advance_slice(&mut self) -> bool {
        let start = Instant::now();
        for _ in 0..self.remaining.min(Self::MAX_STEPS) {
            crate::advance(&mut self.game, &[]);
            self.remaining -= 1;
            if start.elapsed() >= Self::BUDGET {
                break;
            }
        }
        self.remaining == 0
    }

    pub(crate) fn finish(mut self, session: &mut crate::Session) -> io::Result<()> {
        while self.remaining != 0 {
            self.advance_slice();
        }
        self.commit(session)
    }

    pub(crate) fn commit(self, session: &mut crate::Session) -> io::Result<()> {
        debug_assert_eq!(self.remaining, 0);
        session.game = self.game;
        session.step(self.inputs)
    }
}

#[cfg(test)]
mod drive_tests;

// Keep the input drain (including Escape timeout and mouse negotiation) on
// its existing schedule. Near the tick, absorb coarse timer slack before a
// short final blocking sleep. Neither wake adds an input sample or spins.
fn wait_for_poll(
    now: Instant,
    next: Instant,
    mut sleep: impl FnMut(Duration),
    clock: impl FnOnce() -> Instant,
) {
    const POLL: Duration = Duration::from_millis(6);
    const MARGIN: Duration = Duration::from_millis(1);
    let remaining = next.saturating_duration_since(now);
    let delay = remaining.min(POLL);
    let coarse = remaining.saturating_sub(MARGIN);
    if !coarse.is_zero() && coarse < delay {
        sleep(coarse);
        let tail = (now + delay).saturating_duration_since(clock());
        if !tail.is_zero() {
            sleep(tail);
        }
    } else if !delay.is_zero() {
        sleep(delay);
    }
}

// Only suppress fast catch-up bursts. A full-step cutoff drops every other
// snapshot when late ticks finish just under one step apart.
fn skip_snapshot(next: Instant, now: Instant, last_publish: Option<Instant>) -> bool {
    next <= now && last_publish.is_some_and(|last| now.duration_since(last) < STEP / 2)
}

// Keep a single decoder (including partial reports and Escape timeouts) across
// normal polls and wait slices. Mouse negotiation must finish before returning.
struct InputDrain<'a> {
    gate: Option<&'a std::sync::Mutex<()>>,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    tty: std::fs::File,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    decoder: wire::Decoder,
    #[cfg(all(unix, not(any(target_os = "macos", target_os = "linux"))))]
    reader: bmux_tui::terminal_io::input::RawInput,
}

impl InputDrain<'_> {
    fn poll(
        &mut self,
        desk: &mut Desk,
        tick: u64,
        publication: u64,
        _resize_due: bool,
        frames: &mailbox::Sender<Delivery>,
        perf: &mut Perf,
    ) -> io::Result<bool> {
        let poll = perf.start();
        // Budget the drain even during a paste/mouse flood. read_ready also
        // checks tty size and resolves a pending standalone Escape on timeout.
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            if _resize_due {
                desk.event(Event::Resize(terminal_size()?), Phase::Press, tick);
            }
            if self.decoder.poll(&mut self.tty, desk, tick)? {
                return Ok(true);
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        for _ in 0..128 {
            #[cfg(unix)]
            let (event, phase) = {
                use bmux_tui::terminal_io::input::RawInputPacket as Packet;
                match self.reader.read_ready(Instant::now())? {
                    Some(Packet::Key { stroke, kind }) => (Event::Key(stroke), kind),
                    Some(Packet::Event(event)) => (event, Phase::Press),
                    Some(packet) => {
                        let _ = packet.into_event();
                        continue;
                    }
                    None => break,
                }
            };
            #[cfg(not(unix))]
            let (event, phase) = match bmux_tui::terminal_io::poll_event(Duration::ZERO)? {
                Some(e) => (e, Phase::Press),
                None => break,
            };
            if desk.event(event, phase, tick) {
                return Ok(true);
            }
        }
        // Apply mouse mode changes before another input poll or a slow step.
        if let Some(gate) = self.gate
            && !desk.mouse.output.is_empty()
        {
            frames.invalidate(publication);
            let _guard = gate
                .lock()
                .map_err(|_| io::Error::other("output panicked"))?;
            desk.mouse.flush()?;
        } else {
            desk.mouse.flush()?;
        }
        perf.input.finish(poll);
        Ok(false)
    }
}

// Close admission before any more simulation on shutdown. The presenter can
// finish an in-flight write, but must not start a queued frame.
fn service_wait<T>(
    wait: &mut PhoneWait,
    publication: u64,
    frames: &mailbox::Sender<T>,
    mut service: impl FnMut(u64, u64) -> io::Result<bool>,
) -> io::Result<bool> {
    while !wait.advance_slice() {
        // The outstanding publication must still pass prepared admission.
        match service(publication + 1, publication) {
            Ok(false) => (),
            stop => {
                frames.close();
                return stop;
            }
        }
    }
    Ok(false)
}

struct Presenter<'a> {
    handle: thread::ScopedJoinHandle<'a, io::Result<()>>,
    stopped_first: bool,
}

impl Presenter<'_> {
    fn poll_wait(&mut self, poll: impl FnOnce() -> io::Result<bool>) -> io::Result<bool> {
        if self.handle.is_finished() {
            self.stopped_first = true;
            return Ok(true);
        }
        poll()
    }

    fn finish(self, simulation: io::Result<()>) -> io::Result<()> {
        let displayed = self
            .handle
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("presenter panicked")));
        // Defer the join, not the priority of an already observed failure.
        if self.stopped_first {
            displayed.and(simulation)
        } else {
            simulation.and(displayed)
        }
    }
}

fn drive(
    session: &mut crate::Session,
    paced: bool,
    gate: Option<&std::sync::Mutex<()>>,
    mut frames: mailbox::Sender<Delivery>,
    presenter: &mut Presenter<'_>,
    perf: &mut Perf,
    mut trace: Option<&mut perf::Tail<perf::Simulation>>,
) -> io::Result<()> {
    let mut desk = Desk {
        resize_epoch: 0,
        mouse: Default::default(),
        size: terminal_size()?,
        seats: session.seats.iter().map(|_| Controls::default()).collect(),
        exact: false,
        focused: true,
    };
    desk.seats[0].view.wait = solo_wait(session.remote.is_some(), &session.seats);
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        desk.mouse.raw = true;
    }
    let mut drain = InputDrain {
        gate,
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        tty: wire::open()?,
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        decoder: wire::Decoder::default(),
        #[cfg(all(unix, not(any(target_os = "macos", target_os = "linux"))))]
        reader: bmux_tui::terminal_io::input::RawInput::open_stdout_tty()?,
    };
    let mut next = Instant::now();
    let mut last_publish = None;
    let mut tick = 0;
    loop {
        if drain.poll(&mut desk, tick, tick, Instant::now() >= next, &frames, perf)? {
            return Ok(());
        }
        let now = Instant::now();
        if now < next {
            wait_for_poll(now, next, thread::sleep, Instant::now);
            continue;
        }
        let sampled = perf.sampled(now, next);
        let mut inputs = desk.camera_inputs(tick, &session.game, &session.seats);
        perf.sample.finish(sampled);
        let step = perf.start();
        let trace_step = trace.as_ref().map(|_| step.unwrap_or_else(Instant::now));
        let remaining = desk.take_wait(&mut inputs);
        let stop = if remaining == 0 {
            session.step(inputs)?;
            Ok(false)
        } else {
            let mut wait = PhoneWait::new(&session.game, remaining, inputs);
            let stop = service_wait(&mut wait, tick, &frames, |input, publication| {
                presenter
                    .poll_wait(|| drain.poll(&mut desk, input, publication, true, &frames, perf))
            });
            if let Err(error) = wait.finish(session) {
                return stop.and(Err(error));
            }
            stop
        };
        perf.tick.finish(step);
        let mut row = trace.as_deref_mut().zip(trace_step).map(|(tail, step)| {
            tail.push(perf::Simulation {
                tick,
                sample: now,
                step,
                stepped: Instant::now(),
                publish: None,
                replaced: false,
            })
        });
        if stop? {
            return Ok(());
        }
        let frame_tick = tick;
        tick += 1;
        next += STEP;
        // Don't replay seconds of stale movement after suspension or time skip.
        let now = Instant::now();
        if now.saturating_duration_since(next) > STEP * 4 {
            next = now + STEP;
        }
        if (remaining != 0 || next <= now) && presenter.handle.is_finished() {
            return Ok(());
        }
        if skip_snapshot(next, now, last_publish) {
            perf.skipped += 1;
            continue;
        }
        let start = perf.start();
        let frame = Snapshot::capture(frames.spare().map(|d| d.frame), &session.game, &desk);
        perf.snapshot.finish(start);
        let published_at = Instant::now();
        last_publish = Some(published_at);
        let ready = (perf.enabled || paced).then_some(published_at);
        if let Some(row) = &mut row {
            row.publish = last_publish;
        }
        let published = frames.publish(Delivery {
            slot: None,
            lag_quarters: 0,
            tick: frame_tick,
            frame,
            sampled,
            ready,
        });
        if let Some(row) = row {
            row.replaced = published == Some(true);
        }
        match published {
            Some(true) => perf.dropped += 1,
            Some(false) => (),
            None => return Ok(()),
        }
    }
}
pub fn run(mut session: crate::Session) -> io::Result<()> {
    bindings::validate()?;
    let seats = session.seats.clone();
    if !(1..=2).contains(&seats.len()) {
        return Err(io::Error::other("expected one or two local seats"));
    }
    let mut simulation_perf = Perf::new();
    let mut display_perf = Perf::new();
    let mut trace = perf::Trace::new();
    let mut guard = TerminalGuard::enter(io::stdout())?;
    let writer = guard.writer_mut().expect("terminal owns stdout");
    let result = writer
        .write_all(mouse::OFF)
        .and_then(|()| writer.write_all(b"\x1b[?1004h"))
        .and_then(|()| writer.flush())
        .and_then(|()| {
            let rate = interpolate::rate(std::env::var("GTT_PRESENT_HZ").ok().as_deref());
            let gate = (rate.is_some()
                && seats.len() == 1
                && std::env::var_os("GTT_PREPARE").is_some_and(|s| s == "1"))
            .then(std::sync::Mutex::<()>::default);
            thread::scope(|scope| {
                let (tx, rx) = mailbox::latest();
                let (sim_trace, display_trace) = match &mut trace {
                    Some(t) => (Some(&mut t.simulation), Some(&mut t.display)),
                    None => (None, None),
                };
                let presenter = scope.spawn(|| {
                    #[cfg(target_os = "macos")]
                    crate::render::scheduling::interactive();
                    if let Some(lock) = &gate {
                        return prepare::run(
                            writer,
                            &seats,
                            rx,
                            rate.unwrap(),
                            lock,
                            &mut display_perf,
                            display_trace,
                        );
                    }
                    let next = interpolate::source(rx, rate, display_trace.is_some());
                    if display_perf.enabled || display_trace.is_some() {
                        let mut output = perf::Output::default();
                        let timing = std::cell::Cell::default();
                        let service = display_trace.as_ref().and_then(|t| t.service.clone());
                        let draw = || {
                            present(
                                &mut perf::Meter(
                                    &mut *writer,
                                    &mut output,
                                    display_trace.as_ref().map(|_| &timing),
                                ),
                                &seats,
                                next,
                                &mut display_perf,
                                display_trace.map(|tail| (tail, &timing)),
                            )
                        };
                        let result = match service {
                            Some(service) => service.collect(draw),
                            None => draw(),
                        };
                        display_perf.output = output;
                        result
                    } else {
                        present(writer, &seats, next, &mut display_perf, None)
                    }
                });
                // Give input and publication the same latency class as drawing.
                // A dedicated Darwin thread keeps the caller's scheduling policy
                // intact even on error. Other platforms need no extra thread.
                let mut presenter = Presenter {
                    handle: presenter,
                    stopped_first: false,
                };
                let run = || {
                    drive(
                        &mut session,
                        rate.is_some(),
                        gate.as_ref(),
                        tx,
                        &mut presenter,
                        &mut simulation_perf,
                        sim_trace,
                    )
                };
                #[cfg(target_os = "macos")]
                let simulation = thread::scope(|workers| {
                    workers
                        .spawn(move || {
                            crate::render::scheduling::interactive();
                            run()
                        })
                        .join()
                })
                .map_err(|_| io::Error::other("simulation panicked"))?;
                #[cfg(not(target_os = "macos"))]
                let simulation = run();
                presenter.finish(simulation)
            })
        });
    let shown = writer
        .write_all(mouse::OFF)
        .and_then(|()| writer.write_all(b"\x1b[?1004l\x1b[?25h"))
        .and_then(|()| writer.flush());
    let restored = guard.leave().map(|_| ());
    simulation_perf.report("terminal-sim");
    display_perf.report("terminal-display");
    if let Some(trace) = trace {
        trace.report();
    }
    let saved = session.finish();
    result.and(shown).and(restored).and(saved)
}

const INK: Color = Color::Rgb(12, 20, 34);
const SLATE: Color = Color::Rgb(25, 42, 60);
const PAPER: Color = Color::Rgb(238, 245, 252);
const MINT: Color = Color::Rgb(93, 241, 204);
const GOLD: Color = Color::Rgb(255, 206, 100);
const ROSE: Color = Color::Rgb(255, 125, 136);
const BLUE: Color = Color::Rgb(132, 201, 255);
fn style(fg: Color, bg: Color) -> Style {
    Style::new().fg(fg).bg(bg)
}
fn text(cx: &mut PaintCx<'_, '_>, x: u16, y: u16, s: &str, fg: Color, bg: Color) {
    // Printable ASCII is one cell per byte. Keep the existing one-column
    // advance for other scalars, including the holes left by controls.
    let style = style(fg, bg);
    let mut rest = s;
    let mut left = usize::from(cx.clip().width);
    let mut column = i32::from(x);
    while left > 0 && !rest.is_empty() {
        let n = rest
            .bytes()
            .take(left)
            .take_while(|b| matches!(b, 0x20..=0x7e))
            .count();
        if n > 0 {
            cx.replace_ascii_run(column, y.into(), &rest.as_bytes()[..n], style);
            rest = &rest[n..];
            left -= n;
            column += n as i32;
        } else {
            let ch = rest.chars().next().unwrap();
            if !ch.is_control() {
                cx.replace_cell(column, y.into(), &rest[..ch.len_utf8()], style);
            }
            rest = &rest[ch.len_utf8()..];
            left -= 1;
            column += 1;
        }
    }
}
fn bar(cx: &mut PaintCx<'_, '_>, width: u16, y: u16, s: &str, fg: Color, bg: Color) {
    cx.replace_blanks(0, y.into(), width, style(fg, bg));
    text(cx, 1, y, s, fg, bg);
}
fn compass(yaw: f32) -> usize {
    ((yaw / std::f32::consts::FRAC_PI_4).round() as i32).rem_euclid(8) as usize
}
const DIR: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
fn bearing(p: Pos, q: Pos) -> String {
    let yaw = (q.x - p.x).atan2(q.z - p.z);
    format!("{} {:.0}m", DIR[compass(yaw)], p.dist(q))
}
// Wrap passenger cues before clipping the action or the next stop in split view.
fn rider_rows(text: &str, width: u16) -> (&str, &str) {
    let Some((end, _)) = text
        .char_indices()
        .nth(usize::from(width.saturating_sub(1)))
    else {
        return (text, "");
    };
    let split = text[..end].rfind(' ').unwrap_or(end);
    (&text[..split], text[split..].trim_start())
}
fn seat_text(s: &str, local: Legend) -> String {
    let mut out = String::with_capacity(s.len());
    for (i, word) in s.split(' ').enumerate() {
        if i != 0 {
            out.push(' ');
        }
        let key = match word {
            "Tab" => Key::Tab,
            "Esc" => Key::Escape,
            "Space" => Key::Space,
            _ if word.len() == 1 && "EFLJBHXKCMVG".contains(word) => {
                Key::Char(word.as_bytes()[0].to_ascii_lowercase() as char)
            }
            _ => {
                out.push_str(word);
                continue;
            }
        };
        out.push_str(&label(local, key));
    }
    out
}
impl Floor {
    fn label(self) -> String {
        if self.roof {
            "ROOF".into()
        } else {
            format!("F{}", self.level)
        }
    }
}
#[derive(Clone, Copy)]
struct Cue(&'static str, Option<Pos>);
impl Cue {
    fn describe(self, p: Pos, yaw: f32, local: Legend) -> String {
        let Some(q) = self.1 else {
            return seat_text(self.0, local);
        };
        let angle = (q.x - p.x).atan2(q.z - p.z);
        let relative = [
            "ahead", "right", "right", "back R", "behind", "back L", "left", "left",
        ][compass(angle - yaw)];
        format!("{} {} {}", self.0, relative, bearing(p, q))
    }
}
fn navigation(
    g: &Game,
    id: usize,
    floor: Option<Floor>,
    stairs: bool,
    site: Option<(&'static str, Pos)>,
) -> Option<Cue> {
    let p = &g.players[id];
    let pos = p.pos;
    if p.train.is_some() || p.car.is_some() {
        return None;
    }
    let Some(f) = floor else {
        if let Some((name, door)) = site {
            return Some(Cue(name, Some(door)));
        }
        // Through the south door, clear the facade before turning west. Stop
        // guiding once inside the actual boarding zone, not just near the stop.
        if p.goal.is_some() || !(0.0..=26.).contains(&pos.x) || !(0.0..=18.).contains(&pos.z) {
            return None;
        }
        let (x, z) = (pos.x, pos.z);
        return if z > 15.5 && x > 11. {
            Some(Cue("Street", Some(Pos::new(x, 0., 15.))))
        } else if x > 0.7 && (x > 9. || z > 8.) {
            Some(Cue("Rail", Some(Pos::new(0., 0., z))))
        } else if z > 8. {
            Some(Cue("Doors", Some(Pos::new(0., 0., 6.))))
        } else {
            None
        };
    };
    if f.modern() {
        return f
            .navigate_live(
                pos,
                g,
                stairs,
                p.goal.filter(|_| site.is_none()),
                site.is_some_and(|(name, _)| Some(name) == f.site()),
            )
            .map(|(name, q)| Cue(name, q));
    }
    // Protected tour and starting addresses retain their authored routes.
    let Pos { x, z, .. } = f.local(pos);
    let go = |name, x, z| Some(Cue(name, Some(f.point(x, z))));
    let hint = || crate::world::prompt(g, id).unwrap_or_default();
    if x < -8. && z > -5. {
        if z >= 5. && f.level == 1 && !f.roof {
            return go("Hall", -6., z);
        }
        return go("Down", -10., -6.);
    }
    if x < -7.5 && z <= -5. {
        return go("Aisle", -6., z);
    }
    if f.roof {
        if x > -5.5 {
            return go("Stairs", -6., z.min(3.));
        }
        if z < 5.6 {
            return go("Landing", -6., 6.);
        }
        return go("Stairs", -10., 6.);
    }
    if (x - 9.).abs() < 2. && (-3.0..1.).contains(&z) {
        return Some(Cue(
            if f.level == 1 && hint().starts_with("E Exit") {
                "E exit at F1"
            } else {
                "Ride to F1"
            },
            None,
        ));
    }
    // First clear the bedroom partition through its central sliding door.
    let room = (-4.0..5.).contains(&x);
    if room && z.abs() > 1.2 {
        if x.abs() > 0.65 {
            return go("Align", 0., z);
        }
        if f.level == 1 && z < 0. {
            return go("Exit", 0., -12.);
        }
        return go("Door", 0., 0.);
    }
    if x > 5. && z > 4.5 && hint().contains("Pass through") {
        return Some(Cue("E leave utility room", None));
    }
    if x > 5. && z > 4.5 && (x - 9.).abs() > 0.55 {
        return go("Door", 9., z);
    }
    if x > 5. && z > 4.5 {
        return go("Door", 9., 3.6);
    }
    if x > 6.5 && z > 1.5 {
        return go("Aisle", 6., z);
    }
    if (stairs || f.level == 1) && x > 6.5 && z < -3. {
        return go("Aisle", 6., z);
    }
    if (stairs && x > 5. || !stairs && x < -3.5) && z.abs() > 0.65 {
        return go("Hall", x, 0.);
    }
    if f.level == 1 {
        if z.abs() > 0.65 && !room {
            return go("Hall", x, 0.);
        }
        if x.abs() > 0.65 {
            return go("Lobby", 0., 0.);
        }
        return go("Exit", 0., -12.);
    }
    if stairs {
        if x > -5.5 {
            return go("Stairs", -6., 0.);
        }
        if z < 5.6 {
            return go("Landing", -6., 6.);
        }
        return go("Stairs", -10., 6.);
    }
    if (x - 9.).abs() < 1.5 && (-5.0..-3.).contains(&z) {
        return Some(Cue(
            if hint().starts_with("E Board") {
                "E board for F1"
            } else {
                "Wait for lift"
            },
            None,
        ));
    }
    if x < 5.6 {
        return go("Lift", 6., 0.);
    }
    if z > -3.6 {
        return go("Lift", 6., -4.);
    }
    go("Lift", 9., -4.)
}

fn floor_plan(cx: &mut PaintCx<'_, '_>, r: Rect, g: &Game, id: usize, f: Floor, cue: Option<Cue>) {
    let p = &g.players[id];
    // Preserve physical proportions, including the 2:1 terminal cell aspect.
    let (width, depth) = f.size();
    let sx = ((r.width - 1) as f32 / width).min((r.height - 1) as f32 * 2. / depth);
    let sz = sx * 0.5;
    let project = |q: Pos| {
        (
            (r.width as f32 / 2. - 0.5 + q.x * sx).round() as i32,
            (r.height as f32 / 2. - 0.5 - q.z * sz).round() as i32,
        )
    };
    cx.fill(
        LocalRect::new(r.x.into(), r.y.into(), r.width, r.height),
        " ",
        style(PAPER, INK),
    );
    let mut put = |x: i32, y: i32, s: &str, fg, bg| {
        if (0..i32::from(r.width)).contains(&x) && (0..i32::from(r.height)).contains(&y) {
            cx.replace_cell(
                i32::from(r.x) + x,
                i64::from(r.y) + i64::from(y),
                s,
                style(fg, bg),
            );
        }
    };
    let mut symbols = Vec::new();
    f.survey(|x, z, w, d, kind| {
        let (ch, fg, bg) = match kind {
            Feature::Wall => ("#", BLUE, SLATE),
            Feature::Furnishing => ("·", PAPER, SLATE),
            Feature::Void => ("░", BLUE, INK),
            Feature::Court => ("·", MINT, INK),
            Feature::Stair => ("=", MINT, SLATE),
            Feature::Lift => ("□", BLUE, SLATE),
            Feature::Exit | Feature::Service | Feature::Locked => (" ", MINT, INK),
        };
        // A wall thinner than a cell still needs a stroke. Sample longer
        // spans at cell centres so neighbouring walls don't close a door.
        let span = |mid: f32, length: f32| {
            let a = (mid - length * 0.5).ceil() as i32;
            let b = (mid + length * 0.5).floor() as i32;
            if a > b {
                let c = mid.round() as i32;
                (c, c)
            } else {
                (a, b)
            }
        };
        let (left, right) = span((r.width as f32 - 1.) / 2. + x * sx, w * sx);
        let (top, bottom) = span((r.height as f32 - 1.) / 2. - z * sz, d * sz);
        for j in top..=bottom {
            for i in left..=right {
                put(i, j, ch, fg, bg);
            }
        }
        let (symbol, color) = match kind {
            Feature::Stair => ("S", MINT),
            Feature::Lift => ("L", BLUE),
            Feature::Exit => ("X", MINT),
            Feature::Service => ("@", GOLD),
            Feature::Locked if f.locked(g) => ("!", ROSE),
            Feature::Locked => ("/", MINT),
            _ => return,
        };
        symbols.push((f.point(x, z), symbol, color));
    });
    let mut mark = |q, s, fg| {
        let (x, y) = project(f.local(q));
        put(x, y, s, INK, fg);
    };
    for (q, s, color) in symbols.into_iter().rev() {
        mark(q, s, color);
    }
    for (i, q) in g.players.iter().enumerate() {
        if i != id && f.same_level(q.pos) {
            mark(q.pos, "+", ROSE);
        }
    }
    if let Some(Cue(_, Some(q))) = cue {
        let offset = f.local(q);
        // Keep the exit symbol visible when the next waypoint is outside.
        if offset.z > -depth / 2. {
            mark(q, "*", GOLD);
        }
    }
    mark(
        p.pos,
        ["↑", "↗", "→", "↘", "↓", "↙", "←", "↖"][compass(p.yaw - f.yaw)],
        PAPER,
    );
}
fn draw(
    cx: &mut PaintCx<'_, '_>,
    area: Rect,
    g: &Game,
    id: usize,
    local: usize,
    v: View,
    focused: bool,
) {
    // Declare even an empty scene on transitions to glyph, calm or panels.
    if local == 0 && cx.picture_capabilities().draws_pictures() {
        cx.declare_images();
    }
    let (w, h) = (area.width, area.height);
    if w < 24 || h < 8 {
        text(cx, 0, 0, "Enlarge terminal", GOLD, INK);
        return;
    }
    let Some(p) = g.players.get(id) else {
        text(cx, 0, 0, "Waiting for player", GOLD, INK);
        return;
    };
    let floor = Floor::at(p.pos);
    let site = v.site.checked_sub(1).and_then(|i| {
        let (name, center, ..) = *crate::world::landmarks().get(i)?;
        let destination = Floor::at(center)?;
        let q = if floor.and_then(Floor::site) == Some(name) {
            destination.entry()
        } else {
            destination.approach(p.pos)
        };
        Some((name, q))
    });
    let cue = navigation(g, id, floor, v.stairs, site);
    let legend = v.legend(local);
    let instructions = cue.map(|c| c.describe(p.pos, p.yaw, legend));
    let accent = if v.contrast {
        PAPER
    } else if local == 0 {
        MINT
    } else {
        BLUE
    };
    let weather = if crate::env::rain_at(g.tick, p.pos.x, p.pos.z) {
        "RAIN"
    } else {
        "CLEAR"
    };
    let district = crate::world::quarter(p.pos);
    let place = crate::world::purpose(p.pos).unwrap_or(district);
    let heading = DIR[compass(p.yaw)];
    let mode = if let Some(c) = p.car.and_then(|i| g.cars.get(i)) {
        format!("{:.0} km/h", c.speed.abs() * 3.6)
    } else if p.train.is_some() {
        "RAIL".into()
    } else if let Some(f) = floor {
        f.label()
    } else {
        "WALK".into()
    };
    let mut header = format!(
        "P{}  {}  {}  {}  {}  {}",
        id + 1,
        place,
        heading,
        crate::env::clock(g.tick),
        weather,
        mode
    );
    if header.chars().count() + 2 > w as usize {
        header = format!("P{} {} {} {}", id + 1, heading, mode, place);
    }
    let cancel = label(legend, Key::Escape);
    let key = |c| label(legend, Key::Char(c));
    let mouse_key = if local == 0 { "5" } else { "0" };
    if v.mouse != mouse::Mode::Off {
        header = format!(
            "P{} {} {} {:.1}x {cancel} free  {} {}",
            id + 1,
            heading,
            v.mouse.label(),
            1. / v.look.zoom,
            mode,
            district
        );
        if v.edge && v.mouse == mouse::Mode::Cell {
            header = header.replace("CELL", "EDGE");
        }
    } else if !v.native && v.panel == Panel::Street && header.chars().count() + 11 <= usize::from(w)
    {
        header.push_str(&format!("  {mouse_key} mouse"));
    }
    let status = format!("${}  HP {}  HEAT {}", p.cash, p.hp, p.heat);
    let help = seat_text("Tab phone   M map   V camera   G style", legend);
    match v.panel {
        Panel::Street => {
            let scene = Rect::new(0, 1, w, h - 3);
            if v.calm {
                if let Some(f) = floor {
                    floor_plan(cx, scene, g, id, f, cue);
                } else {
                    atlas::draw(cx, scene, g, id, local, 2, site);
                }
            } else {
                let camera = v.lens(p.car.is_some());
                let mut look = v.look;
                if v.cinematic() {
                    look.yaw += v.orbit;
                }
                let render = if v.subframe {
                    crate::render::draw_subframe
                } else {
                    crate::render::draw_mode
                };
                render(cx, scene, g, id, v.glyph || v.contrast, camera, look);
                if camera != CameraMode::Chase {
                    let name = match camera {
                        CameraMode::Photo => "PHOTO",
                        CameraMode::Replay => "REPLAY ¼x",
                        CameraMode::First => "FIRST",
                        CameraMode::Cockpit => "COCKPIT",
                        CameraMode::Hood => "HOOD",
                        CameraMode::Chase => unreachable!(),
                    };
                    header = format!("P{} {name}  {} next  {mode}", id + 1, key('v'));
                }
                if v.cinematic() {
                    let hint = format!(
                        "{}{} orbit  {}{} tilt  {}{} zoom",
                        key('a'),
                        key('d'),
                        key('w'),
                        key('s'),
                        key('q'),
                        key('r')
                    );
                    bar(cx, w, h - 2, &hint, PAPER, SLATE);
                    bar(
                        cx,
                        w,
                        h - 1,
                        &format!("{} live · world running", cancel),
                        GOLD,
                        INK,
                    );
                } else if w >= 44 && h >= 15 {
                    let inset = Rect::new(1, h - 10, if floor.is_some() { 19 } else { 15 }, 7);
                    // Picture presenters composite images above cells. Leave the
                    // seat's map in cell space like the header and footers.
                    if cx.picture_capabilities().draws_pictures() && !(v.glyph || v.contrast) {
                        cx.occlude_images(LocalRect::terminal(inset));
                    }
                    if let Some(f) = floor {
                        floor_plan(cx, inset, g, id, f, cue);
                    } else {
                        atlas::draw(cx, inset, g, id, local, 10, site);
                    }
                }
            }
            if !v.cinematic() {
                let rider = atlas::onboard(g, id);
                let instructions = if rider.is_some() {
                    None
                } else if floor.is_none() {
                    atlas::street_hint(g, id, local, v).or_else(|| {
                        matches!(v.guide, atlas::Guide::Off | atlas::Guide::Changes)
                            .then_some(instructions)
                            .flatten()
                    })
                } else {
                    instructions
                };
                let prompt = seat_text(
                    &rider
                        .as_ref()
                        .map_or_else(|| crate::prompt(g, id), |(_, text)| text.clone()),
                    legend,
                );
                let reminder = format!(
                    "{}{}{}{} · {} help · {} map",
                    key('w'),
                    key('a'),
                    key('s'),
                    key('d'),
                    label(legend, Key::Tab),
                    key('m')
                );
                let prompt = if prompt.contains("Room light") {
                    format!("{reminder}  ·  {} light", key('e'))
                } else {
                    prompt
                };
                let (prompt, overflow) = if rider.is_some() && instructions.is_none() {
                    rider_rows(&prompt, w)
                } else {
                    (prompt.as_str(), "")
                };
                if v.confirm.is_some() {
                    bar(cx, w, h - 2, "Take occupied car? +heat", PAPER, SLATE);
                } else if let Some(route) = &instructions {
                    let other = if v.stairs { "lift" } else { "stairs" };
                    let switch = key('3');
                    let extra = if floor.is_some_and(|f| f.level > 1 && !f.roof && f.has_choice()) {
                        format!("  ·  {switch} for {other}")
                    } else {
                        String::new()
                    };
                    bar(cx, w, h - 2, &format!("{route}{extra}"), GOLD, SLATE);
                } else {
                    bar(cx, w, h - 2, prompt, PAPER, SLATE);
                }
                let notice = if g.tick < p.until && !p.msg.is_empty() {
                    seat_text(&p.msg, legend)
                } else if let Some(goal) = p.goal {
                    format!("{}  {}  ·  {}", p.job, bearing(p.pos, goal), help)
                } else {
                    help
                };
                let footer = if v.confirm.is_some() {
                    format!("{} again · {cancel} cancel", key('e'))
                } else if instructions.is_some() {
                    if p.msg.starts_with("PORT MERIDIAN") && g.tick < p.until {
                        format!("{reminder}  ·  {prompt}")
                    } else if g.tick < p.until
                        && !p.msg.is_empty()
                        && !p.msg.starts_with("PORT MERIDIAN")
                    {
                        format!("{}  ·  {prompt}", seat_text(&p.msg, legend))
                    } else if floor.is_some() && crate::world::prompt(g, id).is_none() {
                        format!("{reminder}  ·  {prompt}")
                    } else {
                        prompt.into()
                    }
                } else if !overflow.is_empty()
                    && p.heat == 0
                    && (g.tick >= p.until || p.msg.is_empty())
                {
                    overflow.into()
                } else if w as usize > header.chars().count() + status.len() + 5 {
                    notice
                } else {
                    format!("{status}  {notice}")
                };
                bar(
                    cx,
                    w,
                    h - 1,
                    &footer,
                    if p.heat > 0 { ROSE } else { GOLD },
                    INK,
                );
            }
        }
        Panel::Phone => {
            header = v.phone_page.header(legend, id, heading);
            phone(cx, area, g, id, local, accent, v);
        }
        Panel::Map => {
            let plan = floor.filter(|_| {
                v.atlas_zoom == 0 && v.guide == atlas::Guide::Off && v.layer == atlas::Layer::Survey
            });
            let guide = atlas::journey(
                g,
                id,
                local,
                v,
                // The compass uses a moving flank waypoint. The street map
                // needs a stable destination at the actual public entrance.
                site.map(|(name, waypoint)| {
                    let entrance = crate::world::landmarks()
                        .get(v.site - 1)
                        .and_then(|&(_, center, ..)| Floor::at(center))
                        .map_or(waypoint, Floor::entry);
                    (name, entrance)
                })
                .or_else(|| p.goal.map(|q| ("Goal", q))),
                w,
                h,
            );
            // The first level is the room plan indoors. Outside use the extra
            // step for a full-region overview on compact split screens.
            let scale = if floor.is_some() {
                atlas::SCALES[v.atlas_zoom.saturating_sub(1)]
            } else {
                atlas::SCALES.get(v.atlas_zoom).copied().unwrap_or(240)
            };
            if let Some(f) = plan {
                floor_plan(cx, Rect::new(0, 1, w, h - 3), g, id, f, cue);
            } else {
                // Dense streets can leave no uninterrupted space for a name.
                // Keep a bearing index on roomy maps without obscuring roads.
                let index = guide.is_none() && w >= 96 && h >= 20 && scale >= 10;
                let rows = guide.as_ref().map_or(0, |a| a.lines.len() as u16);
                atlas::map(
                    cx,
                    Rect::new(0, 1, w, h - 3 - u16::from(index) - rows),
                    g,
                    id,
                    local,
                    scale,
                    site,
                    v.layer,
                    guide.as_ref(),
                );
                if let Some(a) = &guide {
                    for (j, line) in a.lines.iter().enumerate() {
                        bar(cx, w, h - 2 - rows + j as u16, line, MINT, INK);
                    }
                }
                if index {
                    let mut names = String::new();
                    for &(name, x, z) in crate::world::quarter_centers() {
                        let dir = DIR[compass((x - p.pos.x).atan2(z - p.pos.z))];
                        names.push_str(&format!("{name} {dir}  "));
                    }
                    bar(cx, w, h - 3, &names, MINT, INK);
                }
            }
            let kind = if matches!(v.guide, atlas::Guide::Off | atlas::Guide::Changes) {
                "site"
            } else {
                "target"
            };
            let select = format!("{}/{} {kind}", key('a'), key('d'));
            let zoom = format!("{}/{} zoom", key('w'), key('s'));
            bar(
                cx,
                w,
                h - 2,
                &if let Some(f) = plan {
                    format!(
                        "{} up  {zoom}  {select}  * next  X exit  S stairs  L lift  @ service  ░ void  ! locked",
                        DIR[compass(f.yaw)]
                    )
                } else {
                    let keys = format!("{} layer {} trip {} access", key('q'), key('r'), key('3'));
                    format!(
                        "{} {keys}  {zoom}  {select}  b bay B bus F ferry P pier R relief T rail ◆ train * goal",
                        v.layer.name()
                    )
                },
                PAPER,
                SLATE,
            );
            let route = site
                .map(|(name, q)| format!("{name} {}", bearing(p.pos, q)))
                .or_else(|| {
                    p.goal
                        .or(p.home)
                        .map(|q| format!("{} {}", crate::world::quarter(q), bearing(p.pos, q)))
                })
                .unwrap_or_else(|| {
                    crate::transit::stations()
                        .min_by(|a, b| a.0.dist(p.pos).total_cmp(&b.0.dist(p.pos)))
                        .map_or(String::new(), |(q, name)| {
                            format!("T {name} {}", bearing(p.pos, q))
                        })
                });
            bar(
                cx,
                w,
                h - 1,
                &if let Some(f) = plan {
                    format!(
                        "{} {:+.1}m  {}  ·  {}  {cancel} back",
                        f.label(),
                        p.pos.y,
                        instructions.unwrap_or_else(|| "No route".into()),
                        site.map_or("", |(name, _)| name)
                    )
                } else if let Some(a) = &guide {
                    a.hint.clone()
                } else if v.layer != atlas::Layer::Survey {
                    atlas::layer_readout(p.pos, scale)
                } else {
                    format!(
                        "{route}  ·  {scale}m/col  {district}  ·  X{:+.0} Z{:+.0}  elev {:+.0}m",
                        p.pos.x,
                        p.pos.z,
                        crate::world::height(p.pos.x, p.pos.z)
                    )
                },
                GOLD,
                INK,
            );
        }
    }
    bar(cx, w, 0, &header, INK, accent);
    if w as usize > header.chars().count() + status.len() + 5 {
        text(cx, w - status.len() as u16 - 2, 0, &status, INK, accent);
    }
    if !focused {
        bar(cx, w, h - 1, "Focus lost  ·  controls released", INK, GOLD);
    }
    if v.contrast {
        cx.restyle(
            LocalRect::new(0, 0, w, 1),
            style(Color::Rgb(0, 0, 0), Color::Rgb(255, 255, 255)),
        );
        cx.restyle(
            LocalRect::new(0, 1, w, h - 1),
            style(Color::Rgb(255, 255, 255), Color::Rgb(0, 0, 0)),
        );
    }
}

fn phone_help(g: &Game, id: usize, local: Legend, v: View) -> Vec<String> {
    let p = &g.players[id];
    let (station, station_name) = crate::transit::stations()
        .min_by(|(a, _), (b, _)| p.pos.dist(*a).total_cmp(&p.pos.dist(*b)))
        .expect("rail network");
    let route = match p.goal {
        Some(q) => format!(
            "{}  {}  {}",
            p.job,
            crate::world::quarter(q),
            bearing(p.pos, q)
        ),
        None if !p.job.is_empty() => p.job.clone(),
        _ => "Free roam".into(),
    };
    let home = p
        .home
        .map(|q| bearing(p.pos, q))
        .unwrap_or_else(|| "no deed".into());
    let key = |c| label(local, Key::Char(c));
    let cancel = label(local, Key::Escape);
    let on = |flag| if flag { "on" } else { "off" };
    vec![
        format!("MERIDIAN  /  P{}   ${}   HP {}", id + 1, p.cash, p.hp),
        format!(
            "{} nearby, rides & events · {} Wind Atlas",
            key('r'),
            key('q')
        ),
        if v.native {
            format!(
                "{} jump/brake · arrows look (solo/paired)",
                label(local, Key::Space)
            )
        } else {
            format!(
                "{} mouse · {} jump/brake",
                key('5'),
                label(local, Key::Space)
            )
        },
        if v.native {
            "Mouse: P1 click to lock · Esc release".into()
        } else {
            format!(
                "Mouse: {}/{} strafe · wheel zoom · {cancel} release",
                key('a'),
                key('d')
            )
        },
        if v.native {
            format!("{cancel} back · Ctrl+C quit")
        } else {
            format!("{} edge turn {} (cell, on foot)", key('z'), on(v.edge))
        },
        "Driving: mouse looks · keys steer".into(),
        format!("PLACES  {}", seat_text(&crate::places::guide(g, id), local)),
        format!(
            "{} contrast {}  {} calm (reduced motion) {}",
            key('1'),
            on(v.contrast),
            key('2'),
            on(v.calm)
        ),
        format!(
            "{} via {}  {} swap {}",
            key('3'),
            if v.stairs { "stairs" } else { "lift" },
            key('4'),
            on(v.swap)
        ),
        format!(
            "{}/{} move  {}/{} {}  {}/{} {}  Shift run",
            key('w'),
            key('s'),
            key('a'),
            key('d'),
            if v.swap { "strafe" } else { "turn" },
            key('q'),
            key('r'),
            if v.swap { "turn" } else { "strafe" }
        ),
        seat_text("E interact  F action  J job  X cancel", local),
        match v.wait {
            Some(wait) => format!(
                "{}  {} wait {} min → {} ({}/{} adjust)",
                seat_text("B buy  H home  K garage", local),
                key('c'),
                wait.minutes(),
                crate::env::clock(g.tick + wait.ticks()),
                key('a'),
                key('d')
            ),
            None => seat_text("B buy  H home  K garage  C wait (solo)", local),
        },
        seat_text("M map  L places  V camera  G style  Tab back", local),
        format!("{cancel} back · Ctrl+C quit · GTT_KEYS remap"),
        format!("JOB    {route}"),
        format!("RAIL   {}  {}", station_name, bearing(p.pos, station)),
        format!("HOME   {home}  ·  {} cars", p.owned.len()),
        format!("CITY   {} visited  ·  score {}", p.visited.len(), p.score),
        format!("INBOX  {}", seat_text(&p.msg, local)),
        seat_text(&crate::prompt(g, id), local),
    ]
}

fn phone(
    cx: &mut PaintCx<'_, '_>,
    area: Rect,
    g: &Game,
    id: usize,
    local: usize,
    accent: Color,
    v: View,
) {
    let (w, h) = (area.width, area.height);
    let local = v.legend(local);
    let key = |c| label(local, Key::Char(c));
    let cancel = label(local, Key::Escape);
    let rows = v.phone_page.rows(g, id, local, v);
    let width = usize::from((w - 2).min(60));
    let lines = guide::wrap(&rows, width);
    let start = 1 + h.saturating_sub(lines.len() as u16 + 2) / 2;
    let overflow = lines.len().saturating_sub(usize::from(h - 2));
    let scroll = v.scroll.min(overflow);
    for y in 1..h - 1 {
        bar(cx, w, y, "", PAPER, INK);
    }
    for (i, (line, row)) in lines
        .iter()
        .skip(scroll)
        .take(usize::from(h - 2))
        .enumerate()
    {
        text(
            cx,
            (w - width as u16) / 2,
            start + i as u16,
            line,
            match *row {
                0 => accent,
                1 => GOLD,
                _ => PAPER,
            },
            INK,
        );
    }
    let back = if overflow == 0 {
        format!("{cancel} back · world live")
    } else {
        format!("{}/{} scroll {cancel} back", key('w'), key('s'))
    };
    bar(cx, w, h - 1, &back, PAPER, SLATE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn present(
        writer: &mut impl Write,
        seats: &[usize],
        frames: mpsc::Receiver<Snapshot>,
    ) -> io::Result<()> {
        let mut frames = frames.into_iter();
        super::present(
            writer,
            seats,
            |_| {
                frames.next().map(|frame| Delivery {
                    slot: None,
                    lag_quarters: 0,
                    tick: 0,
                    frame,
                    sampled: None,
                    ready: None,
                })
            },
            &mut Perf::default(),
            None,
        )
    }
    fn desk() -> Desk {
        Desk {
            resize_epoch: 0,
            mouse: Default::default(),
            size: Size::new(100, 30),
            seats: vec![Controls::default(), Controls::default()],
            exact: false,
            focused: true,
        }
    }
    #[test]
    fn replay_and_replacement_do_not_steer_or_starve_the_other_seat() {
        let mut d = desk();
        d.exact = true;
        let mut game = crate::fresh(2);
        let mut reference = game.clone();
        let (mut tx, mut rx) = mailbox::latest();
        for _ in 0..3 {
            d.event(key(Key::Char('v')), Phase::Press, 0);
            d.event(key(Key::Char('v')), Phase::Release, 0);
        }
        assert!(d.seats[0].view.camera == CameraMode::Replay);
        d.event(key(Key::Char('d')), Phase::Press, 0);
        d.event(key(Key::Up), Phase::Press, 0);
        for tick in 0..4 {
            let inputs = d.camera_inputs(tick, &game, &[0, 1]);
            crate::advance(&mut game, &inputs);
            crate::advance(
                &mut reference,
                &[
                    Input::default(),
                    Input {
                        forward: 1.,
                        ..Default::default()
                    },
                ],
            );
            let snapshot = Snapshot::capture(tx.spare(), &game, &d);
            assert_eq!(tx.publish(snapshot), Some(tick != 0));
        }
        let latest = rx.next(None).unwrap();
        assert_eq!(crate::hash(&latest.game), crate::hash(&reference));
        assert!(latest.views[0].camera == CameraMode::Replay);
        assert!(latest.views[0].orbit > 0.);
    }

    #[cfg(feature = "native")]
    #[test]
    fn native_replay_samples_match_terminal_between_redraws() {
        let mut terminal = desk();
        terminal.exact = true;
        let seats = [1, 0];
        let game = crate::fresh(2);
        let mut native = NativeUi::new(&seats, false);
        for k in [
            Key::Char('v'),
            Key::Char('v'),
            Key::Char('v'),
            Key::Char('w'),
            Key::Up,
        ] {
            for phase in [Phase::Press, Phase::Release] {
                terminal.event(key(k), phase, 0);
                native.event(key(k), phase, 0);
            }
        }
        for tick in 0..3 {
            let expected = terminal.camera_inputs(tick, &game, &seats);
            let actual = native.sample(tick, &game, &seats);
            assert_eq!(
                serde_json::to_vec(&actual).unwrap(),
                serde_json::to_vec(&expected).unwrap()
            );
            assert_eq!(actual[0].forward, 0.);
            assert_eq!(actual[1].forward, if tick == 0 { 1. } else { 0. });
        }
    }

    #[test]
    fn recycled_snapshot_replaces_all_state_and_owns_its_storage() {
        let mut d = desk();
        let mut game = crate::fresh(2);
        game.changes.insert("old".into(), 1);
        let old = Snapshot::capture(None, &game, &d);
        let storage = (
            old.game.players.as_ptr(),
            old.game.cars.as_ptr(),
            old.views.as_ptr(),
        );
        game.tick += 1;
        game.pvp = !game.pvp;
        game.players[0].msg = "new".into();
        game.changes.clear();
        d.size = Size::new(50, 16);
        d.focused = false;
        d.seats.pop();
        d.seats[0].view.panel = Panel::Map;
        let frame = Snapshot::capture(Some(old), &game, &d);
        assert_eq!(
            storage,
            (
                frame.game.players.as_ptr(),
                frame.game.cars.as_ptr(),
                frame.views.as_ptr()
            )
        );
        assert_eq!(
            serde_json::to_vec(&frame.game).unwrap(),
            serde_json::to_vec(&game).unwrap()
        );
        game.players[0].msg.clear();
        assert_eq!(frame.game.players[0].msg, "new");
        assert!(frame.size == d.size && !frame.focused);
        assert!(frame.views.len() == 1 && frame.views[0].panel == Panel::Map);
    }

    #[test]
    fn blocked_terminal_keeps_sampling_and_resumes_at_latest_authority() {
        // Gate the first actual write, not the receive. Only the producer can
        // release it; the timeout is a deadlock guard, not a timing assertion.
        struct Gate {
            entered: mpsc::Sender<()>,
            release: Option<mpsc::Receiver<()>>,
            flushes: usize,
        }
        impl Write for Gate {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                if let Some(release) = self.release.take() {
                    self.entered.send(()).unwrap();
                    release.recv_timeout(Duration::from_secs(30)).unwrap();
                }
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                self.flushes += 1;
                Ok(())
            }
        }

        let mut d = desk();
        d.seats.truncate(1);
        d.size = Size::new(22, 4); // Real terminal commit, cheap resize hint.
        let mut session = crate::Session {
            game: crate::fresh(1),
            seats: vec![0],
            remote: None,
            saves: None,
        };
        let mut reference = session.game.clone();
        let mut decoder = wire::Decoder::default();
        let (tx, rx) = mailbox::latest::<Delivery>();
        let (entered, blocked) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        let mut gate = Gate {
            entered,
            release: Some(resume),
            flushes: 0,
        };
        let mut shown = Vec::new();
        thread::scope(|scope| {
            // Drop both senders on a producer panic before joining the worker.
            let (mut tx, release) = (tx, release);
            let presenter = scope.spawn(|| {
                let mut source = interpolate::source(rx, Some(4), false);
                super::present(
                    &mut gate,
                    &[0],
                    |done| {
                        // Stop after the second completed paint without racing
                        // sender shutdown against the pending publication.
                        if shown.len() == 2 {
                            return None;
                        }
                        let frame = source(done)?;
                        shown.push((
                            frame.tick,
                            frame.lag_quarters,
                            crate::hash(&frame.frame.game),
                        ));
                        Some(frame)
                    },
                    &mut Perf::default(),
                    None,
                )
            });
            for tick in 0..=12 {
                if tick == 1 {
                    blocked.recv_timeout(Duration::from_secs(30)).unwrap();
                }
                if tick == 2 || tick == 5 {
                    let mut input = if tick == 2 { &b"w"[..] } else { &b"s"[..] };
                    assert!(!decoder.poll(&mut input, &mut d, tick).unwrap());
                }
                let inputs = d.camera_inputs(tick, &session.game, &session.seats);
                session.step(inputs).unwrap();
                // Each raw tap holds six ticks; opposite axes cancel on overlap.
                let forward = match tick {
                    2..=4 => 1.,
                    8..=10 => -1.,
                    _ => 0.,
                };
                crate::advance(
                    &mut reference,
                    &[Input {
                        forward,
                        ..Default::default()
                    }],
                );
                assert_eq!(crate::hash(&session.game), crate::hash(&reference));
                let frame =
                    Snapshot::capture(tx.spare().map(|d: Delivery| d.frame), &session.game, &d);
                assert_eq!(
                    tx.publish(Delivery {
                        tick,
                        frame,
                        slot: None,
                        lag_quarters: 0,
                        sampled: None,
                        ready: Some(Instant::now()),
                    }),
                    Some(tick > 1)
                );
            }
            release.send(()).unwrap();
            presenter.join().unwrap().unwrap();
        });
        assert_eq!(gate.flushes, 2);
        assert_eq!(shown[0].0, 0);
        assert_eq!(shown[1], (12, 0, crate::hash(&reference)));
    }

    #[test]
    fn failed_flush_disconnects_the_presenter() {
        struct Broken;
        impl Write for Broken {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
        }
        let (mut tx, mut rx) = mailbox::latest();
        let make = || Delivery {
            slot: None,
            lag_quarters: 0,
            tick: 0,
            frame: Snapshot {
                resize_epoch: 0,
                size: Size::new(22, 4),
                game: Game::default(),
                views: vec![],
                focused: false,
            },
            ready: None,
            sampled: None,
        };
        assert_eq!(tx.publish(make()), Some(false));
        let mut output = perf::Output::default();
        let error = super::present(
            &mut perf::Meter(&mut Broken, &mut output, None),
            &[0],
            move |done| rx.next(done),
            &mut Perf::default(),
            None,
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(tx.publish(make()), None);
    }

    fn key(k: Key) -> Event {
        Event::Key(KeyStroke::simple(k))
    }
    #[test]
    fn solo_wait_requires_private_authority_and_explicit_action() {
        assert!(solo_wait(true, &[0]).is_none());
        assert!(solo_wait(false, &[0, 1]).is_none());
        let mut d = desk();
        d.seats[0].view.wait = solo_wait(false, &[0]);
        let mut inputs = [Input::default()];
        assert_eq!(d.take_wait(&mut inputs), 0);
        inputs[0].action = 'c';
        d.seats[0].view.wait = None;
        assert_eq!(d.take_wait(&mut inputs), 0);
        assert_eq!(inputs[0].action, 'c');
    }

    #[test]
    fn solo_wait_matches_idle_replay_at_delayed_bus_doors() {
        let mut d = desk();
        d.seats.truncate(1);
        d.seats[0].view.wait = solo_wait(false, &[0]);
        for k in [Key::Tab, Key::Char('d'), Key::Char('c'), Key::Char('w')] {
            d.event(key(k), Phase::Press, 0);
        }
        let wait = d.seats[0].view.wait;
        assert_eq!(wait.unwrap().minutes(), 1);
        let (_, stop, open, close, _, _) = crate::buses::atlas::replay_call(true);
        let mut g = crate::fresh(1);
        g.tick = 648_000 + open - 450;
        let mut expected = g.clone();
        let mut inputs = d.inputs(0, &g, &[0]);
        let ticks = d.take_wait(&mut inputs);
        assert_eq!(ticks, 450);
        assert_eq!(inputs[0].action, '\0');
        assert_eq!(inputs[0].forward, 1.);
        for _ in 0..450 {
            crate::advance(&mut expected, &[]);
        }
        let mut wait = PhoneWait::new(&g, ticks, inputs);
        while !wait.advance_slice() {
            assert_eq!(g.tick, 648_000 + open - 450);
        }
        assert_eq!(crate::hash(&wait.game), crate::hash(&expected));
        let doors = |g: &Game| {
            crate::buses::atlas::live_board(g, stop, None)
                .1
                .contains("/12")
        };
        assert!(doors(&wait.game));
        let mut session = crate::Session {
            game: g,
            seats: vec![0],
            remote: None,
            saves: None,
        };
        wait.commit(&mut session).unwrap();
        let g = &mut session.game;
        crate::advance(
            &mut expected,
            &[Input {
                forward: 1.,
                ..Default::default()
            }],
        );
        assert_eq!(crate::hash(g), crate::hash(&expected));
        for _ in open + 1..close {
            assert!(doors(g));
            crate::advance(g, &[]);
        }
        assert!(!doors(g));
    }

    fn terminal_wait() -> (Desk, crate::Session, PhoneWait) {
        let mut d = desk();
        d.seats.truncate(1);
        d.seats[0].view.wait = solo_wait(false, &[0]);
        let session = crate::Session {
            game: crate::fresh(2),
            seats: vec![0],
            remote: None,
            saves: None,
        };
        for k in [Key::Tab, Key::Char('d'), Key::Char('c'), Key::Char('w')] {
            d.event(key(k), Phase::Press, 7);
        }
        let mut inputs = d.camera_inputs(7, &session.game, &session.seats);
        let ticks = d.take_wait(&mut inputs);
        assert_eq!(ticks, 450);
        let wait = PhoneWait::new(&session.game, ticks, inputs);
        (d, session, wait)
    }

    #[test]
    fn terminal_wait_parity_and_queued_taps_survive_until_next_sample() {
        let (mut d, mut session, mut wait) = terminal_wait();
        let mut expected = session.game.clone();
        let mut polls = 0;
        let (tx, _rx) = mailbox::latest::<()>();
        let stop = service_wait(&mut wait, 7, &tx, |tick, publication| {
            assert_eq!((tick, publication), (8, 7));
            polls += 1;
            if polls == 1 {
                d.event(key(Key::Char('w')), Phase::Release, tick);
                for k in ['s', 'j', 'b'] {
                    for phase in [Phase::Press, Phase::Release] {
                        d.event(key(Key::Char(k)), phase, tick);
                    }
                }
            }
            Ok(false)
        });
        assert!(!stop.unwrap());
        assert_eq!(wait.remaining, 0);
        wait.finish(&mut session).unwrap();
        assert!(polls >= 450 / PhoneWait::MAX_STEPS);
        for _ in 0..450 {
            crate::advance(&mut expected, &[]);
        }
        crate::advance(
            &mut expected,
            &[Input {
                forward: 1.,
                ..Default::default()
            }],
        );
        assert_eq!(crate::hash(&session.game), crate::hash(&expected));
        for (tick, forward, action) in [(8, -1., 'j'), (9, 0., 'b'), (10, 0., '\0')] {
            let input = d.camera_inputs(tick, &session.game, &session.seats)[0];
            assert_eq!((input.forward, input.action), (forward, action));
        }
    }

    #[test]
    fn terminal_wait_focus_loss_clears_only_future_input() {
        let (mut d, mut session, mut wait) = terminal_wait();
        let mut polls = 0;
        let (tx, _rx) = mailbox::latest::<()>();
        let stop = service_wait(&mut wait, 7, &tx, |tick, _| {
            polls += 1;
            if polls == 1 {
                d.event(key(Key::Char('j')), Phase::Press, tick);
                d.event(Event::Focus(FocusEvent::Lost), Phase::Press, tick);
                d.event(key(Key::Char('s')), Phase::Press, tick);
            }
            Ok(false)
        });
        assert!(!stop.unwrap());
        assert_eq!(wait.remaining, 0);
        wait.finish(&mut session).unwrap();
        let input = d.camera_inputs(8, &session.game, &session.seats)[0];
        assert_eq!((input.forward, input.action), (0., '\0'));
        assert_eq!(session.game.tick, 451);
    }

    #[test]
    fn terminal_wait_shutdown_commits_once_and_stops_polling() {
        use io::ErrorKind::{BrokenPipe, UnexpectedEof};
        let mut expected = crate::fresh(2);
        for _ in 0..450 {
            crate::advance(&mut expected, &[]);
        }
        crate::advance(
            &mut expected,
            &[Input {
                forward: 1.,
                ..Default::default()
            }],
        );
        for failure in [None, Some(UnexpectedEof), Some(BrokenPipe)] {
            let (_, mut session, mut wait) = terminal_wait();
            let dir =
                std::env::temp_dir().join(format!("gtt-wait-{}-{failure:?}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            session.saves = Some(crate::autosave::Autosave::new(dir.clone()).unwrap());
            let (mut tx, mut rx) = mailbox::latest();
            assert_eq!(tx.publish(6), Some(false));
            let mut polls = 0;
            let stop = service_wait(&mut wait, 7, &tx, |_, _| {
                polls += 1;
                failure.map_or(Ok(true), |kind| Err(io::Error::from(kind)))
            });
            assert_eq!(stop.map_err(|e| e.kind()), failure.map_or(Ok(true), Err));
            assert_eq!(polls, 1);
            // Check both presenter paths *before* the remaining slices run,
            // while the sender still exists and a stale publication is queued.
            assert!(wait.remaining > 0);
            assert_eq!(session.game.tick, 0);
            assert_eq!(rx.slot(Instant::now(), false), None);
            assert_eq!(rx.next(None), None);
            wait.finish(&mut session).unwrap();
            assert_eq!(crate::hash(&session.game), crate::hash(&expected));
            session.finish().unwrap();
            let saved = crate::store::load(&dir).unwrap().unwrap();
            std::fs::remove_dir_all(dir).unwrap();
            assert_eq!(saved.tick, 451);
            assert_eq!(crate::hash(&saved), crate::hash(&expected));
        }
    }

    #[test]
    fn terminal_wait_presenter_failure_precedes_later_error() {
        thread::scope(|scope| {
            let (_, mut session, mut wait) = terminal_wait();
            let (mut tx, mut rx) = mailbox::latest();
            tx.publish(6).unwrap();
            let mut presenter = Presenter {
                handle: scope.spawn(|| Err(io::Error::from(io::ErrorKind::BrokenPipe))),
                stopped_first: false,
            };
            while !presenter.handle.is_finished() {
                thread::yield_now();
            }
            let stop = service_wait(&mut wait, 7, &tx, |_, _| {
                presenter.poll_wait(|| panic!("polled after presenter exit"))
            });
            assert!(stop.unwrap());
            assert!(wait.remaining > 0);
            assert_eq!(rx.next(None), None);
            wait.finish(&mut session).unwrap();
            assert_eq!(session.game.tick, 451);
            let result = presenter.finish(Err(io::Error::other("later error")));
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::BrokenPipe);
        });
    }

    #[test]
    fn physical_keys_and_labels_route_to_same_local_seat() {
        let mut d = desk();
        bindings::validate().unwrap();
        for (local, physical) in [Key::Char('e'), Key::Enter].into_iter().enumerate() {
            let k = bindings::map(physical);
            d.event(key(k), Phase::Press, 0);
            assert_eq!(d.seats[local].sample(0).action, 'e');
            assert_eq!(
                seat_text("E board", View::default().legend(local)),
                format!("{} board", bindings::label(physical))
            );
        }
        let k = bindings::map(Key::Up);
        d.event(key(k), Phase::Press, 1);
        assert_eq!(d.seats[1].sample(1).forward, 1.);
        d.event(key(k), Phase::Release, 2);
        assert_eq!(d.seats[1].sample(2).forward, 0.);
    }

    #[test]
    fn keyboard_run_and_jump_vault_the_courtyard_wall() {
        for run in [false, true] {
            let mut d = desk();
            d.seats.truncate(1);
            d.exact = true;
            let mut g = crate::fresh(1);
            let ground = crate::world::height(24., 38.9);
            g.players[0].pos = Pos::new(24., ground, 38.9);
            g.players[0].yaw = 0.;

            let mut forward = KeyStroke::simple(bindings::map(Key::Char('w')));
            forward.modifiers.shift = run;
            d.event(Event::Key(forward), Phase::Press, 0);
            // An unshifted jump must not overwrite the movement key's Shift state.
            d.event(key(bindings::map(Key::Space)), Phase::Press, 0);
            let mut peak = ground;
            for tick in 0..35 {
                let inputs = d.inputs(tick, &g, &[0]);
                assert_eq!(inputs[0].run, run);
                assert!(inputs[0].handbrake && inputs[0].forward == 1.);
                crate::advance(&mut g, &inputs);
                peak = peak.max(g.players[0].pos.y);
            }
            let p = &g.players[0];
            if run {
                assert!((1.0..1.2).contains(&(peak - ground)));
                assert!(p.pos.z > 41.1 && !p.gait.airborne && !p.perched);
            } else {
                assert!(peak - ground > 1.2, "walking should give a normal jump");
            }
        }
    }

    #[test]
    fn solo_look_never_moves_or_steers_and_releases_on_focus_loss() {
        let mut d = desk();
        d.seats.truncate(1);
        let mut g = crate::fresh(1);
        for k in [Key::Up, Key::Right] {
            d.event(key(k), Phase::Press, 0);
        }
        let cmd = d.inputs(0, &g, &[0])[0];
        assert!(cmd.look_yaw > 0. && d.seats[0].view.look.pitch > 0.);
        assert_eq!((cmd.forward, cmd.turn), (0., 0.));
        g.players[0].car = Some(0);
        let cmd = d.inputs(1, &g, &[0])[0];
        assert_eq!((cmd.look_yaw, cmd.turn), (0., 0.));
        assert!(d.seats[0].view.look.yaw > 0.);
        d.event(Event::Focus(FocusEvent::Lost), Phase::Press, 2);
        g.players[0].car = None;
        assert_eq!(d.inputs(2, &g, &[0])[0].look_yaw, 0.);
    }

    #[test]
    fn cancel_and_accessibility_stay_with_their_seat() {
        let mut d = desk();
        for k in [Key::Tab, Key::Char('.'), Key::Escape] {
            assert!(!d.event(key(k), Phase::Press, 0));
        }
        assert!(d.seats[0].view.panel == Panel::Street && d.seats[1].view.panel == Panel::Map);
        assert!(!d.event(key(Key::Escape), Phase::Press, 1));
        assert!(d.seats[1].view.panel == Panel::Map);
        d.capture(0);
        assert!(!d.event(key(Key::Delete), Phase::Press, 2));
        assert!(d.seats[1].view.panel == Panel::Street);
        assert_eq!(d.seats[0].view.mouse, mouse::Mode::Cell);
        for c in ['1', '2', '5'] {
            d.event(key(Key::Char(c)), Phase::Press, 3);
        }
        assert_eq!(d.seats[0].view.mouse, mouse::Mode::Off);
        assert!(d.seats[0].view.contrast && d.seats[0].view.calm);
        assert!(!d.seats[1].view.contrast && !d.seats[1].view.calm);
    }

    #[test]
    fn traffic_prompt_is_local_and_boarding_is_immediate() {
        let mut d = desk();
        let mut g = crate::fresh(2);
        let p = Pos::new(160., crate::world::height(160., 0.), 0.);
        g.players[0].pos = p;
        g.cars = vec![crate::model::Car {
            pos: p,
            traffic: true,
            ..Default::default()
        }];
        d.event(key(Key::Enter), Phase::Press, 0);
        assert_eq!(d.inputs(0, &g, &[1, 0])[1].action, '\0');
        assert!(d.seats[0].view.confirm.is_none());
        assert_eq!(d.seats[1].view.confirm, Some((0, 0)));
        let (tx, rx) = mpsc::channel();
        tx.send(Snapshot {
            resize_epoch: d.resize_epoch,
            size: d.size,
            game: g.clone(),
            views: d.seats.iter().map(|s| s.view).collect(),
            focused: true,
        })
        .unwrap();
        drop(tx);
        let mut bytes = Vec::new();
        present(&mut bytes, &[1, 0], rx).unwrap();
        let frame = String::from_utf8_lossy(&bytes);
        assert!(
            frame.contains("Take occupied car?") && frame.contains("Enter again · Del cancel"),
            "{frame}"
        );
        d.event(key(Key::Enter), Phase::Repeat, 6);
        assert_eq!(d.inputs(6, &g, &[1, 0])[1].action, '\0');
        d.event(key(Key::Delete), Phase::Press, 7);
        d.event(key(Key::Enter), Phase::Press, 8);
        assert_eq!(d.inputs(8, &g, &[1, 0])[1].action, '\0');
        d.event(key(Key::Enter), Phase::Press, 15);
        assert_eq!(d.inputs(15, &g, &[1, 0])[1].action, 'e');
        g.players[0].pos = Pos::new(0., 0., 6.);
        g.cars[0].pos = g.players[0].pos;
        d.event(key(Key::Char('e')), Phase::Press, 22);
        let cmds = d.inputs(22, &g, &[0, 1]);
        assert_eq!(cmds[0].action, 'e');
        crate::advance(&mut g, &cmds);
        assert!(g.players[0].train.is_some());
    }

    #[test]
    fn split_camera_uses_local_bindings_and_keeps_orbit_out_of_inputs() {
        use CameraMode::*;
        let mut d = desk();
        let mut g = crate::fresh(2);
        g.players[0].car = Some(0);
        d.camera_inputs(0, &g, &[1, 0]);
        for (tick, expected) in [(1, Cockpit), (2, Hood), (3, Photo)] {
            d.event(key(Key::Char(',')), Phase::Press, tick);
            d.event(key(Key::Char(',')), Phase::Repeat, tick);
            d.event(key(Key::Char(',')), Phase::Release, tick);
            assert_eq!(d.seats[1].view.lens(true), expected);
            assert_eq!(d.seats[0].view.camera, Chase);
        }
        for k in [Key::Right, Key::Up, Key::Enter, Key::Char('w')] {
            d.event(key(k), Phase::Press, 4);
        }
        let inputs = d.camera_inputs(4, &g, &[1, 0]);
        assert_eq!(inputs[0].forward, 1.);
        assert_eq!(
            (inputs[1].forward, inputs[1].turn, inputs[1].action),
            (0., 0., '\0')
        );
        assert!(d.seats[1].view.orbit > 0. && d.seats[1].view.look.pitch > 0.);
        d.event(key(Key::Char(',')), Phase::Press, 5);
        assert_eq!(d.seats[1].view.camera, Replay);
        assert!(!d.event(key(Key::Delete), Phase::Press, 6));
        assert_eq!(d.seats[1].view.camera, Chase);
        assert_eq!(d.camera_inputs(6, &g, &[1, 0])[1].forward, 0.);
    }

    #[test]
    fn split_focus_and_ordered_actions() {
        let mut d = desk();
        for k in [
            Key::Char('W'),
            Key::Up,
            Key::Char('g'),
            Key::Char(','),
            Key::Backspace,
        ] {
            d.event(key(k), Phase::Press, 0);
        }
        let a = d.seats[0].sample(0);
        assert!(
            a.run
                && a.forward == 1.
                && d.seats[0].view.glyph
                && d.seats[0].view.camera == CameraMode::Chase
        );
        assert!(d.seats[1].view.camera == CameraMode::First && !d.seats[1].view.glyph);
        assert_eq!(d.seats[1].sample(0).forward, 0.);
        d.event(key(Key::Enter), Phase::Press, 1);
        d.event(key(Key::Enter), Phase::Repeat, 1);
        d.event(key(Key::Char('i')), Phase::Press, 1);
        assert_eq!(d.seats[1].sample(1).action, 'e');
        assert_eq!(d.seats[1].sample(2).action, 'j');
        assert_eq!(d.seats[1].sample(3).action, '\0');
        d.event(Event::Focus(FocusEvent::Lost), Phase::Press, 4);
        d.event(key(Key::Up), Phase::Press, 4);
        for seat in &mut d.seats {
            assert_eq!(seat.sample(4).forward, 0.);
        }
    }
    #[test]
    fn legacy_timeout_and_short_tap() {
        let mut d = desk();
        let w = Key::Char('w');
        d.event(key(w), Phase::Press, 0);
        assert_eq!(d.seats[0].sample(0).forward, 1.);
        assert_eq!(d.seats[0].sample(8).forward, 0.);
        d.event(key(w), Phase::Press, 9);
        d.event(key(w), Phase::Release, 9);
        assert_eq!(d.seats[0].sample(9).forward, 1.);
        assert_eq!(d.seats[0].sample(10).forward, 0.);
        d.event(key(w), Phase::Press, 11);
        assert_eq!(d.seats[0].sample(11).forward, 1.);
        assert_eq!(d.seats[0].sample(200).forward, 1.);
        d.event(key(w), Phase::Release, 200);
        assert_eq!(d.seats[0].sample(201).forward, 0.);
    }
    #[test]
    fn follow_opening_cues_to_rail_by_both_routes() {
        for stairs in [false, true] {
            let mut g = crate::fresh(1);
            let mut boarded = false;
            let mut flights = 0;
            let mut last = 0;
            for _ in 0..4000 {
                let pos = g.players[0].pos;
                let floor = Floor::at(pos);
                let Some(Cue(name, waypoint)) = navigation(&g, 0, floor, stairs, None) else {
                    break;
                };
                let mut input = Input::default();
                if let Some(q) = waypoint {
                    g.players[0].yaw = (q.x - pos.x).atan2(q.z - pos.z);
                    input.forward = (pos.dist(q) * 30. / 3.1).min(1.);
                    if name == "Down" && last != 1 {
                        flights += 1;
                    }
                    last = if name == "Down" { 1 } else { 0 };
                } else if name.starts_with("E ") {
                    input.action = 'e';
                    boarded = true;
                }
                crate::advance(&mut g, &[input]);
            }
            let p = g.players[0].pos;
            assert!(
                p.x.abs() <= 9. && p.z.abs() <= 8. && p.y.abs() < 0.01,
                "stairs={stairs}: {p:?}"
            );
            assert_eq!(boarded, !stairs);
            assert_eq!(flights, if stairs { 5 } else { 0 });
        }
    }
    #[test]
    fn split_map_controls_are_independent() {
        let mut d = desk();
        for (t, k) in ['.', '[', ']'].into_iter().enumerate() {
            d.event(key(Key::Char(k)), Phase::Press, t as u64);
        }
        assert_eq!(d.seats[1].view.layer, atlas::Layer::Ground);
        assert_eq!(d.seats[1].view.guide, atlas::Guide::Bus);
        assert_eq!(d.seats[0].view.layer, atlas::Layer::Survey);
        assert_eq!(d.seats[0].view.guide, atlas::Guide::Off);
    }
    #[test]
    fn split_trip_selection_is_local_and_resets_on_mode_change() {
        let mut d = desk();
        for (t, k) in [Key::Char('.'), Key::Char(']'), Key::Right]
            .into_iter()
            .enumerate()
        {
            d.event(key(k), Phase::Press, t as u64);
        }
        assert_eq!(d.seats[1].view.stop, 1);
        assert_eq!(d.seats[0].view.stop, 0);
        d.event(key(Key::Char(']')), Phase::Press, 10);
        assert_eq!(d.seats[1].view.stop, 0);
        assert_eq!(d.seats[1].view.guide, atlas::Guide::Rail);
    }
    #[test]
    fn map_site_selection_is_local_and_wraps_through_off() {
        let mut d = desk();
        d.event(key(Key::Char('.')), Phase::Press, 0);
        d.event(key(Key::Left), Phase::Press, 1);
        assert_eq!(d.seats[1].view.site, crate::world::landmarks().len());
        assert_eq!(d.seats[0].view.site, 0);
        d.event(key(Key::Right), Phase::Press, 2);
        assert_eq!(d.seats[1].view.site, 0);
    }
    #[test]
    fn small_split_accessibility_is_seat_local() {
        let mut d = desk();
        for c in ['6', '7', '8', '9'] {
            d.event(key(Key::Char(c)), Phase::Press, 0);
        }
        let v = d.seats[1].view;
        assert!(v.contrast && v.calm && v.stairs && v.swap);
        assert!(!d.seats[0].view.calm);
        d.event(key(Key::Right), Phase::Press, 1);
        assert_eq!(d.seats[1].sample(1).strafe, 1.);
        let (tx, rx) = mpsc::channel();
        tx.send(Snapshot {
            resize_epoch: 0,
            size: Size::new(50, 10),
            game: crate::fresh(2),
            views: vec![View::default(), v],
            focused: true,
        })
        .unwrap();
        drop(tx);
        let mut bytes = Vec::new();
        present(&mut bytes, &[0, 1], rx).unwrap();
        let output = String::from_utf8_lossy(&bytes);
        for s in ["F6", "Door ahead S", "Tab help"] {
            assert!(output.contains(s), "missing {s}");
        }
    }
    #[test]
    fn hud_text_matches_scalar_paint_across_clips_and_control_holes() {
        fn encoded(batched: bool) -> Vec<u8> {
            let mut bytes = Vec::new();
            let mut terminal = Terminal::new(&mut bytes, Rect::new(0, 0, 44, 2));
            for line in [
                "plain HUD",
                "A  ·  B\tC\x7fD →  café  123456789",
                "\nÉ→XYZ",
                "",
            ] {
                terminal
                    .draw(|cx| {
                        cx.with_child(5, 1, LocalRect::new(0, 0, 22, 1), |cx| {
                            cx.replace_blanks(0, 0, 22, style(INK, GOLD));
                            if batched {
                                text(cx, 1, 0, line, PAPER, SLATE);
                            } else {
                                for (i, ch) in line.chars().take(22).enumerate() {
                                    if !ch.is_control() {
                                        cx.replace_cell(
                                            1 + i as i32,
                                            0,
                                            ch.encode_utf8(&mut [0; 4]),
                                            style(PAPER, SLATE),
                                        );
                                    }
                                }
                            }
                        });
                    })
                    .unwrap();
            }
            drop(terminal);
            bytes
        }
        assert_eq!(encoded(true), encoded(false));
    }

    #[test]
    fn seat_text_preserves_spacing_and_only_maps_whole_commands() {
        for legend in [Legend::Primary, Legend::SharedSecond, Legend::PairedSecond] {
            assert_eq!(
                seat_text("  Tab   E é E!  ", legend),
                format!(
                    "  {}   {} é E!  ",
                    label(legend, Key::Tab),
                    label(legend, Key::Char('e'))
                )
            );
        }
    }

    #[test]
    fn street_pictures_respect_split_hud_and_glyphs() {
        use bmux_tui::{
            buffer::Buffer,
            frame::Frame,
            image::{ImageContribution, ImagePayload},
            native_picture::PictureCapabilities,
        };
        let game = crate::fresh(2);
        let area = Rect::new(0, 0, 121, 40);
        for (pixels, glyph, count) in [(true, false, 2), (true, true, 1), (false, false, 0)] {
            let mut buf = Buffer::empty(area);
            let mut frame = Frame::new(&mut buf);
            frame.set_picture_capabilities(
                PictureCapabilities::CELLS_ONLY.with_pixel_fallback(pixels),
            );
            let mut cx = PaintCx::new(&mut frame);
            for local in 0..2 {
                let r = viewport(area, 2, local);
                cx.with_child(
                    r.x.into(),
                    r.y.into(),
                    LocalRect::new(0, 0, r.width, r.height),
                    |cx| {
                        draw(
                            cx,
                            Rect::new(0, 0, r.width, r.height),
                            &game,
                            1 - local,
                            local,
                            View {
                                glyph: glyph && local == 1,
                                ..Default::default()
                            },
                            true,
                        );
                    },
                );
            }
            assert_eq!(frame.images_declared(), pixels);
            assert_eq!(frame.images().len(), count);
            assert_eq!(frame.occlusions().len(), count);
            for (local, image) in frame.images().iter().enumerate() {
                let r = viewport(area, 2, local);
                let ImageContribution::Present(p) = image else {
                    panic!()
                };
                // The library numbers the views of one renderer: "/1-0".
                let key = p.key.as_str().trim_end_matches("-0");
                assert_eq!(key, format!("port-meridian/view/{}", 1 - local));
                assert_eq!(p.destination, Rect::new(r.x, 1, r.width, 37));
                assert_eq!(p.clip, p.destination);
                let (_, map) = frame.occlusions()[local];
                assert_eq!((map.x, map.y, map.height), (r.x + 1, 30, 7));
                let ImagePayload::Pixels {
                    width,
                    height,
                    bytes,
                    ..
                } = &p.payload
                else {
                    panic!()
                };
                assert_eq!((*width, *height), (u32::from(r.width) * 5, 370));
                assert!(
                    bytes
                        .as_chunks::<15>()
                        .0
                        .iter()
                        .any(|cell| cell[0..3] != cell[3..6])
                );
            }
        }
    }

    #[test]
    fn sparse_repaints_after_coalesced_resize_round_trip() {
        let mut d = desk();
        d.seats.truncate(1);
        d.seats[0].view.driving = true;
        d.size = Size::new(22, 4);
        let game = Game::default();
        let (tx, rx) = mpsc::channel();
        tx.send(Snapshot::capture(None, &game, &d)).unwrap();
        let spare = Snapshot::capture(None, &game, &d);
        for size in [Size::new(0, 0), d.size] {
            d.event(Event::Resize(size), Phase::Press, 0);
        }
        tx.send(Snapshot::capture(Some(spare), &game, &d)).unwrap();
        tx.send(Snapshot::capture(None, &game, &d)).unwrap();
        drop(tx);
        let mut bytes = Vec::new();
        present(&mut bytes, &[0], rx).unwrap();
        assert_eq!(String::from_utf8_lossy(&bytes).matches("Resize").count(), 2);
    }

    #[test]
    fn readable_split_or_resize_notice() {
        for (w, h, across) in [
            (48, 8, true),
            (24, 16, false),
            (47, 25, false),
            (80, 24, true),
            (120, 50, false),
        ] {
            let r = viewport(Rect::new(0, 0, w, h), 2, 1);
            assert_eq!(r.x > 0, across);
            assert!(r.width >= 24 && r.height >= 8);
        }
        let (tx, rx) = mpsc::channel();
        tx.send(Snapshot {
            resize_epoch: 0,
            size: Size {
                width: 22,
                height: 4,
            },
            game: crate::fresh(2),
            views: vec![View::default(); 2],
            focused: true,
        })
        .unwrap();
        drop(tx);
        let mut bytes = Vec::new();
        present(&mut bytes, &[0, 1], rx).unwrap();
        let output = String::from_utf8_lossy(&bytes);
        assert!(output.contains("Resize"), "{output:?}");
    }
    #[test]
    fn split_terminal_and_panels() {
        let (tx, rx) = mpsc::channel();
        for (w, h, panel) in [
            (101, 25, Panel::Street),
            (71, 39, Panel::Phone),
            (100, 21, Panel::Map),
        ] {
            let area = Rect::new(0, 0, w, h);
            let (a, b) = (viewport(area, 2, 0), viewport(area, 2, 1));
            assert!(a.intersection(b).is_empty());
            assert_eq!(a.width * a.height + b.width * b.height, w * h);
            tx.send(Snapshot {
                resize_epoch: 0,
                size: area.size(),
                game: crate::fresh(2),
                views: vec![
                    View {
                        panel,
                        ..Default::default()
                    },
                    View {
                        glyph: true,
                        camera: CameraMode::First,
                        ..Default::default()
                    },
                ],
                focused: true,
            })
            .unwrap();
        }
        drop(tx);
        let mut bytes = Vec::new();
        present(&mut bytes, &[1, 0], rx).unwrap();
        let output = String::from_utf8_lossy(&bytes);
        for label in ["P2", "P1", "MERIDIAN", "zoom"] {
            assert!(output.contains(label), "missing {label}");
        }
    }
}
