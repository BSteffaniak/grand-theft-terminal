//! Input and simulation stay on the caller's clock. Only immutable snapshots cross
//! to the BMUX presenter; a blocked terminal can never accumulate a frame queue.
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
    glyph: bool,
    first: bool,
    panel: Panel,
    wide: bool,
}

// In binding order: forward, reverse, left, right, sidestep left/right.
#[derive(Default)]
struct Controls {
    view: View,
    held: [u64; 6],
    tapped: [bool; 6],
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
        self.held.fill(0);
        self.tapped.fill(false);
        self.actions.clear();
        self.sprint = false;
    }
    fn key(&mut self, key: Key, shift: bool, phase: Phase, tick: u64, exact: bool) {
        if phase == Phase::Release && self.last.is_some_and(|(k, _)| k == key) {
            self.last = None;
        }
        if let Key::Char(ch) = key
            && let Some(i) = "wsadqr".find(ch)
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
                self.sprint = shift;
            } else if self.view.panel == Panel::Map && i < 2 {
                self.view.wide = i == 1;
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
        };
        input.run = self.sprint && (input.forward != 0. || input.strafe != 0.);
        self.tapped.fill(false);
        input
    }
}
struct Desk {
    size: Size,
    seats: Vec<Controls>,
    exact: bool,
    focused: bool,
}
impl Desk {
    fn event(&mut self, event: Event, phase: Phase, tick: u64) -> bool {
        match event {
            Event::Resize(size) => self.size = size,
            Event::Focus(focus) => {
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
                        seat.key(command, m.shift, phase, tick, self.exact);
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
        size: terminal_size()?,
        seats: session.seats.iter().map(|_| Controls::default()).collect(),
        exact: false,
        focused: true,
    };
    #[cfg(unix)]
    let mut reader = bmux_tui::terminal_io::input::RawInput::open_stdout_tty()?;
    let mut next = Instant::now();
    let mut tick = 0;
    loop {
        // Budget the drain even during a paste/mouse flood. read_ready also
        // checks tty size and resolves a pending standalone Escape on timeout.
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
        let now = Instant::now();
        if now < next {
            thread::sleep((next - now).min(Duration::from_millis(6)));
            continue;
        }
        session.step(desk.seats.iter_mut().map(|s| s.sample(tick)).collect())?;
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
        .write_all(b"\x1b[?1004h")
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
        .write_all(b"\x1b[?1004l\x1b[?25h")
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
    let accent = if local == 0 { MINT } else { BLUE };
    let weather = if crate::env::rain(g.tick) {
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
    } else if crate::world::inside(p.pos) {
        format!("INDOOR {:+.0}m", p.pos.y)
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
    let status = format!("${}  HP {}  HEAT {}", p.cash, p.hp, p.heat);
    let help = if local == 0 {
        "Tab phone   M map   V camera   G style"
    } else {
        "BS phone   . map   , camera   / style"
    };
    match v.panel {
        Panel::Street => {
            crate::render::draw(cx, Rect::new(0, 1, w, h - 3), g, id, v.glyph, v.first);
            if w >= 44 && h >= 15 {
                map(cx, Rect::new(1, h - 10, 15, 7), g, id, 10.);
            }
            let prompt = seat_text(&crate::prompt(g, id), local);
            bar(cx, w, h - 2, &prompt, PAPER, SLATE);
            let notice = if g.tick < p.until && !p.msg.is_empty() {
                seat_text(&p.msg, local)
            } else if let Some(goal) = p.goal {
                format!("{}  {}  ·  {}", p.job, bearing(p.pos, goal), help)
            } else {
                help.into()
            };
            let footer = if w as usize > header.chars().count() + status.len() + 5 {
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
        Panel::Phone => phone(cx, area, g, id, local, accent),
        Panel::Map => {
            let scale = if v.wide { 80. } else { 10. };
            map(cx, Rect::new(0, 1, w, h - 3), g, id, scale);
            let zoom = if local == 0 {
                "W/S zoom"
            } else {
                "Up/Down zoom"
            };
            bar(
                cx,
                w,
                h - 2,
                &format!("N up  {zoom}  T rail  * goal  H home  + crew  Esc back"),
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
                &format!("X{:+.0} Z{:+.0}  {}m/col  {route}", p.pos.x, p.pos.z, scale),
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
}

fn phone(cx: &mut PaintCx<'_, '_>, area: Rect, g: &Game, id: usize, local: usize, accent: Color) {
    let p = &g.players[id];
    let (w, h) = (area.width, area.height);
    let station = Pos::new((p.pos.x / 480.).round().clamp(-10., 10.) * 480., 0., 0.);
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
    let rows = [
        format!("MERIDIAN  /  P{}   ${}   HP {}", id + 1, p.cash, p.hp),
        keys[0].into(),
        keys[1].into(),
        keys[2].into(),
        keys[3].into(),
        format!("JOB    {route}"),
        format!(
            "RAIL   {}  {}",
            crate::transit::station(station.x),
            bearing(p.pos, station)
        ),
        format!("HOME   {home}  ·  {} cars", p.owned.len()),
        format!("CITY   {} visited  ·  score {}", p.visited.len(), p.score),
        format!("INBOX  {}", seat_text(&p.msg, local)),
        seat_text(&crate::prompt(g, id), local),
    ];
    let start = 1 + (h.saturating_sub(rows.len() as u16 + 2)) / 2;
    for y in 1..h - 1 {
        bar(cx, w, y, "", PAPER, INK);
    }
    for (i, row) in rows.iter().enumerate() {
        let y = start + i as u16;
        if y >= h - 1 {
            break;
        }
        let fg = match i {
            0 => accent,
            5 | 9 => GOLD,
            _ => PAPER,
        };
        text(cx, 1 + w.saturating_sub(52) / 2, y, row, fg, INK);
    }
    bar(cx, w, h - 1, "Esc back  ·  world live", PAPER, SLATE);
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
            let (s, fg, bg) = if wz == 0 && wx.abs() <= 4800 {
                if wx % 480 == 0 {
                    ("T", INK, BLUE)
                } else {
                    ("═", BLUE, SLATE)
                }
            } else if scale >= 80. {
                ("·", SLATE, INK)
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
