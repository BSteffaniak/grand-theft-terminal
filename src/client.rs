//! Input and simulation stay on the caller's clock. Only immutable snapshots cross
//! to the BMUX presenter; a blocked terminal can never accumulate a frame queue.
mod mouse;
#[cfg(feature = "native")]
#[path = "native_ui.rs"]
mod native_ui;
#[cfg(feature = "native")]
pub(crate) use native_ui::NativeUi;
#[cfg(any(target_os = "macos", target_os = "linux", test))]
mod wire;
use crate::model::{Game, Input, Pos};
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
    sync::mpsc,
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
    look: crate::model::Look,
    mouse: mouse::Mode,
    edge: bool,
    glyph: bool,
    first: bool,
    panel: Panel,
    wide: bool,
    contrast: bool,
    calm: bool,
    stairs: bool,
    swap: bool,
    scroll: usize,
}

// In binding order: forward, reverse, left, right, sidestep left/right.
#[derive(Default)]
struct Controls {
    view: View,
    held: [u64; 7],
    tapped: [bool; 7],
    sprint: bool,
    actions: VecDeque<char>,
    last: Option<(Key, u64)>,
}

// Convert the other keyboard half to the same command vocabulary. Never copy
// the focused player's movement or menu state to a second seat.
fn binding(key: Key) -> (usize, Key) {
    use Key::*;
    let command = match key {
        Up => Char('w'),
        Down => Char('s'),
        Left => Char('a'),
        Right => Char('d'),
        Char('[' | '{') => Char('q'),
        Char(']' | '}') => Char('r'),
        Enter => Char('e'),
        Char('u') => Char('f'),
        Char(';' | ':') => Char('l'),
        Char('i') => Char('j'),
        Char('o') => Char('b'),
        Char('p') => Char('h'),
        Char('n') => Char('x'),
        Char('y') => Char('k'),
        Char('t') => Char('c'),
        Char(c @ '6'..='9') => Char((c as u8 - 5) as char),
        Char('-' | '_') => Char('z'),
        Char('0') => Char('5'),
        Char('\\' | '|') => Space,
        Backspace => Tab,
        Char('.' | '>') => Char('m'),
        Char(',' | '<') => Char('v'),
        Char('/' | '?') => Char('g'),
        _ => return (0, key),
    };
    (1, command)
}
impl Controls {
    fn panel(&mut self, panel: Panel) {
        self.view.panel = if self.view.panel == panel {
            Panel::Street
        } else {
            panel
        };
        self.view.scroll = 0;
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
        if let Key::Char(ch) = key
            && let Some(i) = "wsadqr ".find(ch)
        {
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
                if i != 6 {
                    self.sprint = shift;
                }
            } else if self.view.panel == Panel::Map && i < 2 {
                self.view.wide = i == 1;
            } else if self.view.panel == Panel::Phone && i < 2 {
                self.view.scroll = if i == 0 {
                    self.view.scroll.saturating_sub(1)
                } else {
                    (self.view.scroll + 1).min(24)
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
            Key::Char('2') => self.view.calm ^= true,
            Key::Char('3') => self.view.stairs ^= true,
            Key::Char('4') => self.view.swap ^= true,
            Key::Char('z') => self.view.edge ^= true,
            Key::Char('g') => self.view.glyph ^= true,
            Key::Char('v') => self.view.first ^= true,
            Key::Char(c) if "efjbhxkcl".contains(c) && self.view.panel != Panel::Map => {
                if self.view.panel == Panel::Phone {
                    self.panel(Panel::Street);
                }
                if self.actions.len() < 8 {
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
        let mut input = Input {
            forward: axis(0, 1),
            turn: axis(3, 2),
            strafe: axis(5, 4),
            run: false,
            action: self.actions.pop_front().unwrap_or_default(),
            handbrake: self.tapped[6] || self.held[6] > tick,
            look_yaw: 0.,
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
    seats: Vec<Controls>,
    exact: bool,
    focused: bool,
}
impl Desk {
    fn event(&mut self, event: Event, phase: Phase, tick: u64) -> bool {
        match event {
            Event::Mouse(event) if self.focused => self.pointer(event),
            Event::Resize(size) => {
                if size != self.size {
                    self.uncapture();
                }
                self.size = size;
            }
            Event::Focus(focus) => {
                self.uncapture();
                self.focused = focus == FocusEvent::Gained;
                for seat in &mut self.seats {
                    *seat = Controls {
                        view: seat.view,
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
                if key == Key::Escape && phase == Phase::Press {
                    if self.uncapture() {
                        return false;
                    }
                    if let Some(seat) = self
                        .seats
                        .iter_mut()
                        .find(|s| s.view.panel != Panel::Street)
                    {
                        seat.panel(Panel::Street);
                    } else {
                        return true;
                    }
                } else if phase == Phase::Release
                    || !(m.ctrl || m.alt || m.super_key || m.meta || m.hyper)
                {
                    let (index, command) = binding(key);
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

struct Snapshot {
    size: Size,
    game: Game,
    views: Vec<View>,
    focused: bool,
}
fn present(
    writer: &mut impl Write,
    seats: &[usize],
    frames: mpsc::Receiver<Snapshot>,
) -> io::Result<()> {
    let mut area = Rect::new(0, 0, 0, 0);
    let mut terminal = Terminal::new(writer, area);
    for frame in frames {
        let Size { width, height } = frame.size;
        if width == 0 || height == 0 {
            continue;
        }
        if area.size() != frame.size {
            area = Rect::new(0, 0, width, height);
            terminal.resize(area);
        }
        terminal.draw(|cx| {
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
        })?;
    }
    Ok(())
}
fn viewport(area: Rect, count: usize, index: usize) -> Rect {
    if count == 1 {
        return area;
    }
    let (w, h) = (area.width, area.height);
    if w >= h.saturating_mul(3) || h < 30 {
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
fn drive(mut session: crate::Session, frames: mpsc::SyncSender<Snapshot>) -> io::Result<()> {
    let mut desk = Desk {
        mouse: Default::default(),
        size: terminal_size()?,
        seats: session.seats.iter().map(|_| Controls::default()).collect(),
        exact: false,
        focused: true,
    };
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let (mut tty, mut decoder) = {
        desk.mouse.raw = true;
        (wire::open()?, wire::Decoder::default())
    };
    #[cfg(all(unix, not(any(target_os = "macos", target_os = "linux"))))]
    let mut reader = bmux_tui::terminal_io::input::RawInput::open_stdout_tty()?;
    let mut next = Instant::now();
    let mut tick = 0;
    loop {
        // Budget the drain even during a paste/mouse flood. read_ready also
        // checks tty size and resolves a pending standalone Escape on timeout.
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            if Instant::now() >= next {
                desk.event(Event::Resize(terminal_size()?), Phase::Press, tick);
            }
            if decoder.poll(&mut tty, &mut desk, tick)? {
                return Ok(());
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        for _ in 0..128 {
            #[cfg(unix)]
            let (event, phase) = {
                use bmux_tui::terminal_io::input::RawInputPacket as Packet;
                match reader.read_ready(Instant::now())? {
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
                return Ok(());
            }
        }
        desk.mouse.flush()?;
        let now = Instant::now();
        if now < next {
            thread::sleep((next - now).min(Duration::from_millis(6)));
            continue;
        }
        session.step(desk.inputs(tick, &session.game, &session.seats))?;
        tick += 1;
        next += STEP;
        // Don't replay seconds of stale movement after suspension or time skip.
        let now = Instant::now();
        if now.saturating_duration_since(next) > STEP * 4 {
            next = now + STEP;
        }
        if next <= now {
            continue;
        }
        let frame = Snapshot {
            size: desk.size,
            game: session.game.clone(),
            views: desk.seats.iter().map(|s| s.view).collect(),
            focused: desk.focused,
        };
        if let Err(mpsc::TrySendError::Disconnected(_)) = frames.try_send(frame) {
            return Ok(());
        }
    }
}
pub fn run(session: crate::Session) -> io::Result<()> {
    let seats = session.seats.clone();
    if !(1..=2).contains(&seats.len()) {
        return Err(io::Error::other("expected one or two local seats"));
    }
    let mut guard = TerminalGuard::enter(io::stdout())?;
    let writer = guard.writer_mut().expect("terminal owns stdout");
    let result = writer
        .write_all(mouse::OFF)
        .and_then(|()| writer.write_all(b"\x1b[?1004h"))
        .and_then(|()| writer.flush())
        .and_then(|()| {
            thread::scope(|scope| {
                // Rendezvous only: if the terminal is still painting, skip this frame.
                let (tx, rx) = mpsc::sync_channel(0);
                let presenter = scope.spawn(|| present(writer, &seats, rx));
                let simulation = drive(session, tx);
                let displayed = presenter
                    .join()
                    .map_err(|_| io::Error::other("presenter panicked"))?;
                simulation.and(displayed)
            })
        });
    let shown = writer
        .write_all(mouse::OFF)
        .and_then(|()| writer.write_all(b"\x1b[?1004l\x1b[?25h"))
        .and_then(|()| writer.flush());
    let restored = guard.leave().map(|_| ());
    result.and(shown).and(restored)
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
    for (i, ch) in s.chars().take(cx.clip().width as usize).enumerate() {
        if !ch.is_control() {
            cx.replace_cell(
                i32::from(x) + i as i32,
                y.into(),
                ch.encode_utf8(&mut [0; 4]),
                style(fg, bg),
            );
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
fn seat_text(s: &str, local: usize) -> String {
    if local == 0 {
        return s.into();
    }
    s.split(' ')
        .map(|word| match word {
            "E" => "Enter",
            "F" => "U",
            "L" => ";",
            "J" => "I",
            "B" => "O",
            "H" => "P",
            "X" => "N",
            "K" => "Y",
            "Tab" => "BS",
            "M" => ".",
            _ => word,
        })
        .collect::<Vec<_>>()
        .join(" ")
}
// Building-local waypoints follow world::support and the walking route in journey.rs.
// Only infer the parcel after the world confirms a footprint (some lots are vacant).
#[derive(Clone, Copy)]
struct Floor {
    center: Pos,
    level: i32,
    roof: bool,
}
impl Floor {
    fn at(p: Pos) -> Option<Self> {
        let top = crate::world::roof(p)?;
        let axis = |v: f32, offset: f32| {
            (v / 80.).floor() * 80.
                + if v.rem_euclid(80.) < 40. {
                    offset
                } else {
                    80. - offset
                }
        };
        let (x, z) = (axis(p.x, 24.), axis(p.z, 27.));
        let ground = crate::world::height(x, z);
        let roof = p.y >= top - 0.001;
        let level = (((p.y - ground) / 3.6).round() as i32)
            .clamp(0, ((top - ground) / 3.6).round() as i32 - 1);
        Some(Self {
            center: Pos::new(
                x,
                if roof {
                    top
                } else {
                    ground + 3.6 * level as f32
                },
                z,
            ),
            level: level + 1,
            roof,
        })
    }
    fn label(self) -> String {
        if self.roof {
            "ROOF".into()
        } else {
            format!("F{}", self.level)
        }
    }
    fn point(self, x: f32, z: f32) -> Pos {
        Pos::new(self.center.x + x, self.center.y, self.center.z + z)
    }
}
#[derive(Clone, Copy)]
struct Cue(&'static str, Option<Pos>);
impl Cue {
    fn describe(self, p: Pos, yaw: f32, local: usize) -> String {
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
fn navigation(g: &Game, id: usize, floor: Option<Floor>, stairs: bool) -> Option<Cue> {
    let p = &g.players[id];
    let pos = p.pos;
    if p.train.is_some() || p.car.is_some() {
        return None;
    }
    let Some(f) = floor else {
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
    let (x, z) = (pos.x - f.center.x, pos.z - f.center.z);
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

// Draw the current horizontal slice of the actual world meshes. Leave out
// floor slabs, ceiling and adjacent storeys; low furnishings remain visible.
fn floor_plan(cx: &mut PaintCx<'_, '_>, r: Rect, g: &Game, id: usize, f: Floor, cue: Option<Cue>) {
    let p = &g.players[id];
    let sx = ((r.width - 1) as f32 / 24.).min(3.);
    let sz = ((r.height - 1) as f32 / 18.).min(sx);
    let project = |q: Pos| {
        (
            (r.width as f32 / 2. - 0.5 + (q.x - f.center.x) * sx).round() as i32,
            (r.height as f32 / 2. - 0.5 - (q.z - f.center.z) * sz).round() as i32,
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
    let mut blocks = Vec::new();
    crate::world::blocks(g, id, &mut blocks);
    for b in blocks {
        if (b.pos.x - f.center.x).abs() > 12.1
            || (b.pos.z - f.center.z).abs() > 9.1
            || b.pos.y - b.size.y / 2. > f.center.y + 1.7
            || b.pos.y + b.size.y / 2. < f.center.y + 0.4
        {
            continue;
        }
        let (left, bottom) = project(Pos::new(
            b.pos.x - b.size.x / 2.,
            0.,
            b.pos.z - b.size.z / 2.,
        ));
        let (right, top) = project(Pos::new(
            b.pos.x + b.size.x / 2.,
            0.,
            b.pos.z + b.size.z / 2.,
        ));
        for y in top..=bottom {
            for x in left..=right {
                put(x, y, if b.size.y >= 2. { "#" } else { "·" }, BLUE, SLATE);
            }
        }
    }
    let mut mark = |q, s, fg| {
        let (x, y) = project(q);
        put(x, y, s, INK, fg);
    };
    mark(f.point(-10., 5.), "S", MINT);
    if !f.roof {
        mark(f.point(9., -1.), "L", BLUE);
    }
    if !f.roof && f.level == 1 {
        mark(f.point(0., -9.), "X", MINT);
    }
    for (i, q) in g.players.iter().enumerate() {
        if i != id
            && (q.pos.y - f.center.y).abs() < 1.8
            && (q.pos.x - f.center.x).abs() < 12.
            && (q.pos.z - f.center.z).abs() < 9.
        {
            mark(q.pos, "+", ROSE);
        }
    }
    if let Some(Cue(_, Some(mut q))) = cue {
        q.z = q.z.max(f.center.z - 9.);
        mark(q, "*", GOLD);
    }
    mark(
        p.pos,
        ["↑", "↗", "→", "↘", "↓", "↙", "←", "↖"][compass(p.yaw)],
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
    let cue = navigation(g, id, floor, v.stairs);
    let instructions = cue.map(|c| c.describe(p.pos, p.yaw, local));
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
    let district = crate::world::district(p.pos);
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
        district,
        heading,
        crate::env::clock(g.tick),
        weather,
        mode
    );
    if header.chars().count() + 2 > w as usize {
        header = format!(
            "P{} {} {} {}",
            id + 1,
            heading,
            crate::env::clock(g.tick),
            mode
        );
    }
    let mouse_key = if local == 0 { "5" } else { "0" };
    if v.mouse != mouse::Mode::Off {
        header = format!(
            "P{} {} {} {:.1}x Esc free  {} {}",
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
    } else if v.panel == Panel::Street && header.chars().count() + 11 <= usize::from(w) {
        header.push_str(&format!("  {mouse_key} mouse"));
    }
    let status = format!("${}  HP {}  HEAT {}", p.cash, p.hp, p.heat);
    let help = if local == 0 {
        "Tab phone   M map   V camera   G style"
    } else {
        "BS phone   . map   , camera   / style"
    };
    match v.panel {
        Panel::Street => {
            let scene = Rect::new(0, 1, w, h - 3);
            if v.calm {
                if let Some(f) = floor {
                    floor_plan(cx, scene, g, id, f, cue);
                } else {
                    map(cx, scene, g, id, 2.);
                }
            } else {
                crate::render::draw_look(cx, scene, g, id, v.glyph || v.contrast, v.first, v.look);
                if w >= 44 && h >= 15 {
                    if let Some(f) = floor {
                        floor_plan(cx, Rect::new(1, h - 10, 19, 7), g, id, f, cue);
                    } else {
                        map(cx, Rect::new(1, h - 10, 15, 7), g, id, 10.);
                    }
                }
            }
            let prompt = seat_text(&crate::prompt(g, id), local);
            let reminder = if local == 0 {
                "WASD · Tab help · M map"
            } else {
                "Arrows · BS help · . map"
            };
            let prompt = if prompt.contains("Room light") {
                format!(
                    "{reminder}  ·  {} light",
                    if local == 0 { "E" } else { "Enter" }
                )
            } else {
                prompt
            };
            if let Some(route) = &instructions {
                let other = if v.stairs { "lift" } else { "stairs" };
                let switch = if local == 0 { 3 } else { 8 };
                let extra = if floor.is_some_and(|f| f.level > 1 && !f.roof) {
                    format!("  ·  {switch} for {other}")
                } else {
                    String::new()
                };
                bar(cx, w, h - 2, &format!("{route}{extra}"), GOLD, SLATE);
            } else {
                bar(cx, w, h - 2, &prompt, PAPER, SLATE);
            }
            let notice = if g.tick < p.until && !p.msg.is_empty() {
                seat_text(&p.msg, local)
            } else if let Some(goal) = p.goal {
                format!("{}  {}  ·  {}", p.job, bearing(p.pos, goal), help)
            } else {
                help.into()
            };
            let footer = if instructions.is_some() {
                if g.tick < p.until && !p.msg.is_empty() && !p.msg.starts_with("PORT MERIDIAN") {
                    format!("{}  ·  {prompt}", seat_text(&p.msg, local))
                } else if floor.is_some() && crate::world::prompt(g, id).is_none() {
                    format!("{reminder}  ·  {prompt}")
                } else {
                    prompt
                }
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
        Panel::Phone => phone(cx, area, g, id, local, accent, v),
        Panel::Map => {
            let scale = if v.wide { 80. } else { 10. };
            let plan = floor.filter(|_| !v.wide);
            if let Some(f) = plan {
                floor_plan(cx, Rect::new(0, 1, w, h - 3), g, id, f, cue);
            } else {
                map(cx, Rect::new(0, 1, w, h - 3), g, id, scale);
            }
            let zoom = if local == 0 {
                "W/S zoom"
            } else {
                "Up/Down zoom"
            };
            bar(
                cx,
                w,
                h - 2,
                &if plan.is_some() {
                    format!("N up  {zoom}  S stairs  L lift  X exit  * next")
                } else {
                    format!("N up  {zoom}  T rail  * goal  H home  + crew  Esc back")
                },
                PAPER,
                SLATE,
            );
            let route = p
                .goal
                .or(p.home)
                .map(|q| format!("{} {}", crate::world::district(q), bearing(p.pos, q)))
                .unwrap_or_default();
            bar(
                cx,
                w,
                h - 1,
                &if let Some(f) = plan {
                    format!(
                        "{}  {}  ·  Esc back",
                        f.label(),
                        instructions.unwrap_or_default()
                    )
                } else {
                    format!("X{:+.0} Z{:+.0}  {}m/col  {route}", p.pos.x, p.pos.z, scale)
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

fn phone(
    cx: &mut PaintCx<'_, '_>,
    area: Rect,
    g: &Game,
    id: usize,
    local: usize,
    accent: Color,
    v: View,
) {
    let p = &g.players[id];
    let (w, h) = (area.width, area.height);
    let (station, station_name) = crate::transit::stations()
        .min_by(|(a, _), (b, _)| p.pos.dist(*a).total_cmp(&p.pos.dist(*b)))
        .expect("rail network");
    let route = match p.goal {
        Some(q) => format!(
            "{}  {}  {}",
            p.job,
            crate::world::district(q),
            bearing(p.pos, q)
        ),
        None if !p.job.is_empty() => p.job.clone(),
        _ => "Free roam".into(),
    };
    let home = p
        .home
        .map(|q| bearing(p.pos, q))
        .unwrap_or_else(|| "no deed".into());
    let keys = if local == 0 {
        [
            "WASD move/turn  Q R strafe  Shift run",
            "E interact  F action  J job  X cancel",
            "B buy  H home  K garage  C wait (solo)",
            "M map  L places  V camera  G style  Tab back",
        ]
    } else {
        [
            "Arrows move/turn  [ ] strafe  Shift run",
            "Enter interact  U action  I job  N cancel",
            "O buy  P home  Y garage  T wait (solo)",
            ". map  ; places  , camera  / style  BS back",
        ]
    };
    let base = if local == 0 { 1 } else { 6 };
    let on = |flag| if flag { "on" } else { "off" };
    let rows = [
        format!("MERIDIAN  /  P{}   ${}   HP {}", id + 1, p.cash, p.hp),
        if local == 0 {
            "5 mouse · Space handbrake"
        } else {
            "0 mouse · \\ handbrake"
        }
        .into(),
        "Mouse: A/D or arrows strafe · wheel zoom · Esc release".into(),
        format!(
            "{} edge turn {} (cell, on foot)",
            if local == 0 { "Z" } else { "-" },
            on(v.edge)
        ),
        "Driving: mouse looks · keys steer".into(),
        format!("PLACES  {}", seat_text(&crate::places::guide(g, id), local)),
        format!(
            "{base} contrast {}  {} calm {}",
            on(v.contrast),
            base + 1,
            on(v.calm)
        ),
        format!(
            "{} via {}  {} swap {}",
            base + 2,
            if v.stairs { "stairs" } else { "lift" },
            base + 3,
            on(v.swap)
        ),
        if v.swap {
            if local == 0 {
                "A D strafe  Q R turn"
            } else {
                "Left/Right strafe  [ ] turn"
            }
        } else {
            keys[0]
        }
        .into(),
        keys[1].into(),
        keys[2].into(),
        keys[3].into(),
        format!("JOB    {route}"),
        format!("RAIL   {}  {}", station_name, bearing(p.pos, station)),
        format!("HOME   {home}  ·  {} cars", p.owned.len()),
        format!("CITY   {} visited  ·  score {}", p.visited.len(), p.score),
        format!("INBOX  {}", seat_text(&p.msg, local)),
        seat_text(&crate::prompt(g, id), local),
    ];
    let mut lines = Vec::new();
    let width = usize::from(w - 2);
    for (i, row) in rows.iter().enumerate() {
        let fg = match i {
            0 => accent,
            1..=3 => GOLD,
            _ => PAPER,
        };
        let mut part = String::new();
        for word in row.split_whitespace() {
            if !part.is_empty() && part.chars().count() + 1 + word.chars().count() > width {
                lines.push((std::mem::take(&mut part), fg));
            }
            if !part.is_empty() {
                part.push(' ');
            }
            part.push_str(word);
        }
        lines.push((part, fg));
    }
    let start = 1 + h.saturating_sub(lines.len() as u16 + 2) / 2;
    let overflow = lines.len().saturating_sub(usize::from(h - 2));
    let scroll = v.scroll.min(overflow);
    for y in 1..h - 1 {
        bar(cx, w, y, "", PAPER, INK);
    }
    for (i, (line, fg)) in lines
        .iter()
        .skip(scroll)
        .take(usize::from(h - 2))
        .enumerate()
    {
        text(
            cx,
            1 + w.saturating_sub(60) / 2,
            start + i as u16,
            line,
            *fg,
            INK,
        );
    }
    let back = if overflow == 0 {
        "Esc back  ·  world live"
    } else if local == 0 {
        "W/S scroll · Esc back"
    } else {
        "Up/Dn scroll · Esc back"
    };
    bar(cx, w, h - 1, back, PAPER, SLATE);
}

// North is +Z. Snap the map centre to the sampling lattice so roads stay
// connected around the origin and on both sides of negative coordinates.
fn map(cx: &mut PaintCx<'_, '_>, r: Rect, g: &Game, id: usize, scale: f32) {
    let p = &g.players[id];
    let x0 = (p.pos.x / scale).round() as i32 - i32::from(r.width / 2);
    let z0 = (p.pos.z / (scale * 2.)).round() as i32 + i32::from(r.height / 2);
    for y in 0..r.height {
        for x in 0..r.width {
            let wx = (x0 + i32::from(x)) * scale as i32;
            let wz = (z0 - i32::from(y)) * 2 * scale as i32;
            let (s, fg, bg) = if wx == -480 && (-928..=1472).contains(&wz) {
                ("║", MINT, SLATE)
            } else if wz == -960 && wx.abs() <= 1920 {
                ("═", MINT, SLATE)
            } else if wz == 0 && wx.abs() <= 4800 {
                if wx % 480 == 0 {
                    ("T", INK, BLUE)
                } else {
                    ("═", BLUE, SLATE)
                }
            } else if scale >= 80. {
                ("·", SLATE, INK)
            } else if (wx % 80 == 0 || wz % 80 == 0)
                && crate::world::road_distance(wx as f32, wz as f32) > 7.
            {
                ("·", MINT, INK)
            } else {
                match (wx % 80 == 0, wz % 80 == 0) {
                    (true, true) => ("┼", BLUE, SLATE),
                    (true, false) => ("│", BLUE, SLATE),
                    (false, true) => ("─", BLUE, SLATE),
                    _ => (" ", PAPER, INK),
                }
            };
            cx.replace_cell((r.x + x).into(), (r.y + y).into(), s, style(fg, bg));
        }
    }
    let mut mark = |q: Pos, s: &str, color: Color| {
        let x = (q.x / scale).round() as i32 - x0;
        let y = z0 - (q.z / (scale * 2.)).round() as i32;
        if (0..r.width as i32).contains(&x) && (0..r.height as i32).contains(&y) {
            cx.replace_cell(
                i32::from(r.x) + x,
                i64::from(r.y) + i64::from(y),
                s,
                style(INK, color),
            );
        }
    };
    for (name, points) in crate::world::road_routes() {
        if name != "Lantern Drive" {
            for &pt in points {
                mark(pt, "·", MINT);
            }
        }
    }
    for pt in crate::world::lantern_route() {
        mark(pt, "·", GOLD);
    }
    for (stop, _) in crate::transit::stations() {
        mark(stop, "T", BLUE);
    }
    for (i, q) in g.players.iter().enumerate() {
        if i != id {
            mark(q.pos, "+", ROSE);
        }
    }
    if let Some(home) = p.home {
        mark(home, "H", MINT);
    }
    if let Some(goal) = p.goal {
        mark(goal, "*", GOLD);
    }
    mark(
        p.pos,
        ["↑", "↗", "→", "↘", "↓", "↙", "←", "↖"][compass(p.yaw)],
        PAPER,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    fn desk() -> Desk {
        Desk {
            mouse: Default::default(),
            size: Size::new(100, 30),
            seats: vec![Controls::default(), Controls::default()],
            exact: false,
            focused: true,
        }
    }
    fn key(k: Key) -> Event {
        Event::Key(KeyStroke::simple(k))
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
        assert!(a.run && a.forward == 1. && d.seats[0].view.glyph && !d.seats[0].view.first);
        assert!(d.seats[1].view.first && !d.seats[1].view.glyph);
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
                let Some(Cue(name, waypoint)) = navigation(&g, 0, floor, stairs) else {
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
                size: area.size(),
                game: crate::fresh(2),
                views: vec![
                    View {
                        panel,
                        ..Default::default()
                    },
                    View {
                        glyph: true,
                        first: true,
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
