//! Frame SGR before BMUX's ordinary event conversion: its unsigned SGR decoder
//! rejects negatives and maps Cb=128 with positive coordinates to a left click.
use super::{Desk, Event, FocusEvent, Key, KeyStroke, Phase, mouse::Mode};
use bmux_tui::{
    event::{MouseButton, MouseEvent, MouseEventKind as Kind},
    geometry::Point,
};
use std::{
    io::{self, Read},
    time::{Duration, Instant},
};

// A separately opened, nonblocking tty does not alter stdin's file flags. Use
// the stdout tty just as BMUX does, including in a PTY without a controlling tty.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn open() -> io::Result<std::fs::File> {
    use std::{fs::OpenOptions, io::IsTerminal, os::unix::fs::OpenOptionsExt};
    #[cfg(target_os = "linux")]
    let (path, flags) = (std::path::Path::new("/proc/self/fd/1"), 0o4000 | 0o400); // O_NONBLOCK | O_NOCTTY
    #[cfg(target_os = "macos")]
    let mut name = [0u8; 1024];
    #[cfg(target_os = "macos")]
    let (path, flags) = {
        use std::os::unix::ffi::OsStrExt;
        unsafe extern "C" {
            fn ttyname_r(fd: i32, name: *mut std::ffi::c_char, len: usize) -> i32;
        }
        // SAFETY: the buffer is writable for len bytes; ttyname_r retains no pointer.
        let rc = unsafe { ttyname_r(1, name.as_mut_ptr().cast(), name.len()) };
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc));
        }
        let path = std::ffi::CStr::from_bytes_until_nul(&name)
            .map_err(|_| io::Error::other("unterminated tty name"))?;
        (
            std::path::Path::new(std::ffi::OsStr::from_bytes(path.to_bytes())),
            0x4 | 0x20000,
        ) // O_NONBLOCK | O_NOCTTY
    };
    let tty = OpenOptions::new()
        .read(true)
        .custom_flags(flags)
        .open(path)?;
    if !tty.is_terminal() {
        return Err(io::Error::other("stdout is not a tty"));
    }
    Ok(tty)
}

#[derive(Default)]
pub(super) struct Decoder {
    frame: Vec<u8>,
    since: Option<Instant>,
    paste: usize,
    string: bool,
    previous_esc: bool,
}
impl Decoder {
    pub(super) fn poll(
        &mut self,
        tty: &mut impl Read,
        desk: &mut Desk,
        tick: u64,
    ) -> io::Result<bool> {
        let mut bytes = [0; 4096];
        let n = match tty.read(&mut bytes) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "terminal closed",
                ));
            }
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                0
            }
            Err(e) => return Err(e),
        };
        self.feed(&bytes[..n], desk, tick, Instant::now())
    }
    fn feed(&mut self, bytes: &[u8], desk: &mut Desk, tick: u64, now: Instant) -> io::Result<bool> {
        // Never treat pasted data, OSC/DCS replies or partial reports as controls.
        const END: &[u8] = b"\x1b[201~";
        // A slow tick can delay the next read long past the Escape timeout.
        // Prefer a queued report continuation, but not an unrelated key.
        if !matches!(
            bytes.first(),
            Some(b'[' | b'O' | b']' | b'P' | b'_' | b'^' | b'X')
        ) && self.frame == b"\x1b"
            && self
                .since
                .is_some_and(|t| now.duration_since(t) >= Duration::from_millis(45))
        {
            self.frame.clear();
            self.since = None;
            if desk.event(
                Event::Key(KeyStroke::simple(Key::Escape)),
                Phase::Press,
                tick,
            ) {
                return Ok(true);
            }
        }
        for &b in bytes {
            if self.paste > 0 {
                self.paste = if b == END[self.paste - 1] {
                    self.paste + 1
                } else if b == 27 {
                    2
                } else {
                    1
                };
                if self.paste > END.len() {
                    self.paste = 0;
                }
                continue;
            }
            if self.string {
                self.string = !(b == 7 || self.previous_esc && b == b'\\');
                self.previous_esc = b == 27;
                continue;
            }
            if self.frame.is_empty() && b != 27 {
                if b.is_ascii()
                    && desk.event(
                        Event::Key(bmux_keyboard::legacy::decode_single(b).0),
                        Phase::Press,
                        tick,
                    )
                {
                    return Ok(true);
                }
                continue;
            }
            if b == 27 {
                // A second ESC starts a new packet (often motion while the user
                // releases capture). Do not swallow the preceding bare Escape.
                if self.frame == b"\x1b"
                    && desk.event(
                        Event::Key(KeyStroke::simple(Key::Escape)),
                        Phase::Press,
                        tick,
                    )
                {
                    return Ok(true);
                }
                self.frame.clear();
                self.since = Some(now);
                self.frame.push(b);
                continue;
            }
            self.frame.push(b);
            if self.frame.len() > 256 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "oversize terminal CSI",
                ));
            }
            match self.frame[1] {
                b']' | b'P' | b'_' | b'^' | b'X' => {
                    self.string = true;
                    self.previous_esc = false;
                }
                b'[' if self.frame.len() < 3 || !(0x40..=0x7e).contains(&b) => continue,
                b'O' if self.frame.len() < 3 => continue,
                _ if self.frame == b"\x1b[200~" => self.paste = 1,
                _ if report(&self.frame, desk, tick) => return Ok(true),
                _ => {}
            }
            self.frame.clear();
            self.since = None;
        }
        Ok(false)
    }
}
fn report(frame: &[u8], desk: &mut Desk, tick: u64) -> bool {
    match frame {
        b"\x1b[?20299;2$y" => desk.capability(Mode::Relative),
        b"\x1b[?1016;2$y" => desk.capability(Mode::Pixel),
        b"\x1b[I" => return desk.event(Event::Focus(FocusEvent::Gained), Phase::Press, tick),
        b"\x1b[O" => return desk.event(Event::Focus(FocusEvent::Lost), Phase::Press, tick),
        _ if frame.starts_with(b"\x1b[<") => sgr(frame, desk),
        _ => {
            if let Some(key) =
                bmux_keyboard::csi_u::decode(frame).filter(|k| k.consumed == frame.len())
            {
                return desk.event(Event::Key(key.stroke), key.kind, tick);
            }
            if let Some(key) =
                bmux_keyboard::legacy::decode_escape(frame).filter(|k| k.consumed == frame.len())
            {
                return desk.event(Event::Key(key.stroke), Phase::Press, tick);
            }
        }
    }
    false
}
fn sgr(frame: &[u8], desk: &mut Desk) {
    let Some(&end @ (b'M' | b'm')) = frame.last() else {
        return;
    };
    let Ok(body) = std::str::from_utf8(&frame[3..frame.len() - 1]) else {
        return;
    };
    let mut fields = body.split(';');
    let (Some(cb), Some(x), Some(y), None) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return;
    };
    if cb == "128" {
        if end == b'M'
            && let (Ok(dx), Ok(dy)) = (x.parse::<i32>(), y.parse::<i32>())
        {
            desk.relative(dx, dy);
        }
        return;
    }
    let (Ok(cb @ 0..=127), Ok(x), Ok(y)) = (cb.parse::<u8>(), x.parse::<u16>(), y.parse::<u16>())
    else {
        return;
    };
    if x == 0 || y == 0 {
        return;
    }
    let button = match cb & 3 {
        0 => MouseButton::Left,
        1 => MouseButton::Middle,
        2 => MouseButton::Right,
        _ => MouseButton::Other(3),
    };
    let kind = match cb & !28 {
        64 => Kind::ScrollUp,
        65 => Kind::ScrollDown,
        35 => Kind::Move,
        32..=34 => Kind::Drag(button),
        0..=3 if end == b'm' => Kind::Up(button),
        0..=3 => Kind::Down(button),
        _ => return,
    };
    desk.pointer(MouseEvent::new(kind, Point::new(x - 1, y - 1)));
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{Controls, Panel, mouse::OFF};
    use bmux_tui::geometry::Size;
    fn desk() -> Desk {
        let mut d = Desk {
            resize_epoch: 0,
            size: Size::new(80, 24),
            seats: vec![Controls::default(), Controls::default()],
            focused: true,
            exact: false,
            mouse: Default::default(),
        };
        d.mouse.raw = true;
        d
    }
    fn feed(d: &mut Desk, b: &[u8]) {
        let mut dec = Decoder::default();
        let now = Instant::now();
        for byte in b {
            assert!(!dec.feed(&[*byte], d, 0, now).unwrap());
        }
    }
    #[test]
    fn signed_reports_fragmented_negotiated_and_consumed_once() {
        let mut d = desk();
        let g = crate::fresh(2);
        feed(&mut d, b"\x1b[?20299;2$y\x1b[<128;3;4M");
        assert!(d.mouse.output.is_empty());
        feed(&mut d, b"5\x1b[?20299;0$y\x1b[<128;5;6M");
        assert_eq!(
            d.mouse.output,
            b"\x1b[?1003h\x1b[?1006h\x1b[?20299$p\x1b[?1016$p"
        );
        assert_eq!(d.seats[0].view.mouse, Mode::Cell);
        feed(&mut d, b"\x1b[?1016;2$y\x1b[<35;101;200M\x1b[<32;111;190M");
        assert!(d.mouse.output.ends_with(b"\x1b[?1016h"));
        assert!((d.inputs(0, &g, &[0, 1])[0].look_yaw - 0.04).abs() < 0.0001);
        feed(&mut d,b"\x1b[?20299;2$y\x1b[?1016;2$y\x1b[<128;10;20M\x1b[<128;-2;-9M\x1b[<128;0;-20M\x1b[<128;+1;0M\x1b[<0;44;44M\x1b[<35;2;2M");
        assert!(d.mouse.output.ends_with(b"\x1b[?1016l\x1b[?20299h"));
        assert_eq!(d.seats[0].view.mouse, Mode::Relative);
        assert!((d.seats[0].view.look.pitch - 0.076).abs() < 0.0001);
        let inputs = d.inputs(1, &g, &[0, 1]);
        assert!((inputs[0].look_yaw - 0.036).abs() < 0.0001);
        assert_eq!(inputs[1].look_yaw, 0.);
        assert_eq!(d.inputs(2, &g, &[0, 1])[0].look_yaw, 0.);
        feed(&mut d,b"\x1b[<128;1;3;7M\x1b[<128;5;7m\x1b[<128;99999999999;3M\x1b[200~5\x1b[<128;7;4M\x1b[201~");
        assert_eq!(d.inputs(3, &g, &[0, 1])[0].look_yaw, 0.);
    }
    #[test]
    fn drag_zoom_and_car_freelook_do_not_steer() {
        let mut d = desk();
        let mut g = crate::fresh(2);
        feed(
            &mut d,
            b"5d \x1b[<35;3;8M\x1b[<35;4;7M\x1b[<32;6;5M\x1b[<64;6;5M",
        );
        let input = d.inputs(0, &g, &[1, 0])[0];
        assert_eq!((input.turn, input.strafe, input.handbrake), (0., 1., true));
        assert!((input.look_yaw - 0.105).abs() < 0.0001);
        assert!(d.seats[0].view.look.zoom < 1. && d.seats[0].view.look.pitch > 0.);
        g.players[1].car = Some(0);
        feed(&mut d, b"\x1b[<35;10;5M\x1b[32;1:3u");
        let input = d.inputs(1, &g, &[1, 0])[0];
        assert_eq!(
            (input.turn, input.strafe, input.handbrake, input.look_yaw),
            (1., 0., false, 0.)
        );
        assert!(d.seats[0].view.look.yaw > 0.);
        g.players[1].car = None;
        d.inputs(2, &g, &[1, 0]);
        assert_eq!(d.seats[0].view.look.yaw, 0.);
    }
    #[test]
    fn handoff_preserves_forward_and_jump_until_release() {
        let mut d = desk();
        let g = crate::fresh(2);
        feed(&mut d, b"5W \x1b[A\\0\x1b[?20299;2$y\x1b[<128;10;0M");
        let inputs = d.inputs(0, &g, &[1, 0]);
        for input in &inputs {
            assert_eq!(input.forward, 1.);
            assert!(input.handbrake);
        }
        assert!(inputs[0].run);
        assert_eq!(inputs[0].look_yaw, 0.);
        assert!((inputs[1].look_yaw - 0.04).abs() < 0.0001);
        feed(&mut d, b"\x1b[92;1:3u");
        let inputs = d.inputs(1, &g, &[1, 0]);
        assert!(inputs[0].handbrake && !inputs[1].handbrake);
    }

    #[test]
    fn walking_swap_never_moves_steering_to_strafe_keys() {
        let mut d = desk();
        let mut g = crate::fresh(2);
        g.players[0].car = Some(0);
        feed(&mut d, b"59\x1b[C");
        let input = d.inputs(0, &g, &[1, 0])[1];
        assert_eq!((input.turn, input.strafe), (1., 0.));
        g.players[0].car = None;
        let input = d.inputs(1, &g, &[1, 0])[1];
        assert_eq!((input.turn, input.strafe), (0., 1.));
    }

    #[test]
    fn split_lift_selection_and_submit_stay_ordered_under_capture() {
        let mut d = desk();
        let g = crate::fresh(2);
        feed(&mut d, b"0\x1b[?1016;2$yl;\x1b[59;1:2u\r");
        let inputs = d.inputs(0, &g, &[1, 0]);
        assert_eq!((inputs[0].action, inputs[1].action), ('l', 'l'));
        let inputs = d.inputs(1, &g, &[1, 0]);
        assert_eq!((inputs[0].action, inputs[1].action), ('\0', 'e'));
    }

    #[test]
    fn redundant_focus_preserves_capture_and_movement() {
        let mut d = desk();
        feed(&mut d, b"5w\x1b[I");
        assert_eq!(d.seats[0].view.mouse, Mode::Cell);
        assert!(d.inputs(0, &crate::fresh(2), &[0, 1])[0].forward > 0.);
    }

    #[test]
    fn delayed_report_is_not_a_standalone_escape() {
        let mut d = desk();
        d.seats.truncate(1);
        let mut dec = Decoder::default();
        let now = Instant::now();
        let late = now + Duration::from_millis(100);
        assert!(!dec.feed(b"\x1b", &mut d, 0, now).unwrap());
        assert!(!dec.feed(b"[O", &mut d, 1, late).unwrap());
        assert!(!d.focused);
        for next in [b"".as_slice(), b"w"] {
            let mut d = desk();
            d.seats.truncate(1);
            let mut dec = Decoder::default();
            assert!(!dec.feed(b"\x1b", &mut d, 0, now).unwrap());
            assert!(dec.feed(next, &mut d, 1, late).unwrap());
        }
    }

    #[test]
    fn capture_ownership_panels_resize_focus_and_escape() {
        let mut d = desk();
        let g = crate::fresh(2);
        feed(&mut d, b"5z\x1b[<35;80;9M");
        assert!(d.inputs(0, &g, &[0, 1])[0].look_yaw > 0.);
        feed(&mut d, b"0\x1b[?20299;2$y\x1b[<128;40;3M\t");
        assert!(d.seats[0].view.panel == Panel::Phone);
        assert_eq!(d.seats[1].view.mouse, Mode::Relative);
        assert_eq!(d.seats[0].view.mouse, Mode::Off);
        feed(&mut d, b"\x1b[27u");
        assert!(d.seats[0].view.panel == Panel::Street);
        assert_eq!(d.seats[1].view.mouse, Mode::Relative);
        feed(&mut d, b"\x1b[3~");
        assert!(d.mouse.output.ends_with(OFF));
        assert_eq!(d.inputs(1, &g, &[0, 1])[1].look_yaw, 0.);
        d.capture(1);
        feed(&mut d, b".");
        assert!(d.mouse.output.ends_with(OFF));
        d.seats[1].panel(Panel::Street);
        d.capture(1);
        d.event(Event::Resize(Size::new(99, 20)), Phase::Press, 2);
        assert!(d.mouse.output.ends_with(OFF));
        d.capture(0);
        feed(&mut d, b"\x1b\x1b[<35;2;3M");
        assert_eq!(d.seats[0].view.mouse, Mode::Off);
        d.capture(1);
        feed(&mut d, b"\x1b[O\x1b[I");
        assert!(d.mouse.output.ends_with(OFF));
        assert_eq!(d.seats[1].view.mouse, Mode::Off);
    }
}
