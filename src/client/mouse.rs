//! Per-seat mouse state. The single terminal pointer has at most one owner.
use super::{Desk, Panel};
use bmux_tui::event::{MouseEvent, MouseEventKind};
use std::{
    f32::consts::{PI, TAU},
    io::{self, Write},
};

pub(super) const OFF: &[u8] =
    b"\x1b[?20299l\x1b[?1016l\x1b[?1006l\x1b[?1015l\x1b[?1003l\x1b[?1002l\x1b[?1000l";
const ON: &[u8] = b"\x1b[?1003h\x1b[?1006h";
const QUERY: &[u8] = b"\x1b[?20299$p\x1b[?1016$p";

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Off,
    Cell,
    Pixel,
    Relative,
}
impl Mode {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Off => "",
            Self::Cell => "CELL",
            Self::Pixel => "PIXEL",
            Self::Relative => "REL",
        }
    }
}
#[derive(Default)]
pub(super) struct Mouse {
    owner: Option<usize>,
    origin: Option<(u16, u16)>,
    pending: f32,
    pixel: bool,
    relative: bool,
    // Ignore unsolicited capability reports. Only the unambiguous raw reader
    // advertises relative motion; BMUX loses bit 7 on positive button reports.
    pub(super) raw: bool,
    pub(super) output: Vec<u8>,
}
impl Mouse {
    pub(super) fn flush(&mut self) -> io::Result<()> {
        if !self.output.is_empty() {
            let mut out = io::stdout().lock();
            out.write_all(&self.output)?;
            out.flush()?;
            self.output.clear();
        }
        Ok(())
    }
}
impl super::Controls {
    fn change_pointer_mode(&mut self, mode: Mode) {
        self.view.mouse = mode;
        // Don't reinterpret held turn/strafe or look keys. Forward, reverse
        // and jump/brake keep their meaning even during a split-seat handoff.
        for axis in (2..6).chain(7..self.held.len()) {
            self.held[axis] = 0;
            self.tapped[axis] = false;
        }
    }
}
impl Desk {
    pub(super) fn uncapture(&mut self) -> bool {
        let Some(i) = self.mouse.owner.take() else {
            return false;
        };
        self.mouse.output.extend_from_slice(OFF);
        self.mouse.origin = None;
        self.mouse.pending = 0.;
        let s = &mut self.seats[i];
        s.change_pointer_mode(Mode::Off);
        s.view.look = Default::default();
        true
    }
    pub(super) fn capture(&mut self, i: usize) {
        if !self.focused
            || self
                .seats
                .get(i)
                .is_none_or(|s| s.view.panel != Panel::Street || s.view.calm)
        {
            return;
        }
        let same = self.mouse.owner == Some(i);
        self.uncapture();
        if same {
            return;
        }
        self.mouse.owner = Some(i);
        self.mouse.output.extend_from_slice(ON);
        self.mouse.relative = false;
        self.mouse.pixel = false;
        if self.mouse.raw {
            self.mouse.output.extend_from_slice(QUERY);
        }
        self.seats[i].change_pointer_mode(Mode::Cell);
    }
    pub(super) fn check_panel(&mut self) {
        if let Some(i) = self.mouse.owner {
            let v = self.seats[i].view;
            if v.panel != Panel::Street || v.calm {
                self.uncapture();
            }
        }
    }
    pub(super) fn capability(&mut self, mode: Mode) {
        let Some(i) = self.mouse.owner else {
            return;
        };
        if !self.mouse.raw || self.mouse.relative {
            return;
        }
        match mode {
            Mode::Relative => {
                if self.mouse.pixel {
                    self.mouse.output.extend_from_slice(b"\x1b[?1016l");
                }
                self.mouse.output.extend_from_slice(b"\x1b[?20299h");
                self.mouse.relative = true;
            }
            Mode::Pixel if !self.mouse.pixel => {
                self.mouse.output.extend_from_slice(b"\x1b[?1016h");
                self.mouse.pixel = true;
            }
            _ => return,
        }
        self.mouse.origin = None;
        self.seats[i].view.mouse = mode;
    }
    fn motion(&mut self, i: usize, dx: f32, dy: f32) {
        let look = &mut self.seats[i].view.look;
        self.mouse.pending = (self.mouse.pending + dx * look.zoom).clamp(-PI, PI);
        look.pitch = (look.pitch - dy * look.zoom).clamp(-1.25, 1.25);
    }
    #[cfg(feature = "native")]
    pub(super) fn native_motion(&mut self, x: f32, y: f32) {
        if self.mouse.owner == Some(0) {
            self.motion(0, x * 0.004, y * 0.004);
        }
    }
    pub(super) fn relative(&mut self, x: i32, y: i32) {
        if let Some(i) = self.mouse.owner
            && self.seats[i].view.mouse == Mode::Relative
        {
            self.motion(i, x as f32 * 0.004, y as f32 * 0.004);
        }
    }
    pub(super) fn pointer(&mut self, event: MouseEvent) {
        let Some(i) = self.mouse.owner else {
            return;
        };
        let view = &mut self.seats[i].view;
        let pos = (event.position.x, event.position.y);
        match event.kind {
            MouseEventKind::Move | MouseEventKind::Drag(_) if view.mouse != Mode::Relative => {
                let Some((x, y)) = self.mouse.origin.replace(pos) else {
                    return;
                };
                let (sx, sy) = if view.mouse == Mode::Pixel {
                    (0.004, 0.004)
                } else {
                    (0.035, 0.07)
                };
                self.motion(
                    i,
                    (f32::from(pos.0) - f32::from(x)) * sx,
                    (f32::from(pos.1) - f32::from(y)) * sy,
                );
            }
            MouseEventKind::Down(_) | MouseEventKind::Up(_) => self.mouse.origin = Some(pos),
            MouseEventKind::ScrollUp => view.look.zoom = (view.look.zoom / 1.12).max(0.6),
            MouseEventKind::ScrollDown => view.look.zoom = (view.look.zoom * 1.12).min(2.5),
            _ => {}
        }
    }
    pub(super) fn inputs(
        &mut self,
        tick: u64,
        game: &crate::model::Game,
        seats: &[usize],
    ) -> Vec<crate::model::Input> {
        let mut inputs: Vec<_> = self.seats.iter_mut().map(|s| s.sample(tick)).collect();
        if let Some(i) = self.mouse.owner {
            let delta = std::mem::take(&mut self.mouse.pending);
            let s = &mut self.seats[i];
            let input = &mut inputs[i];
            if game.players.get(seats[i]).is_some_and(|p| p.car.is_some()) {
                input.look_yaw += delta;
            } else {
                let edge = if s.view.edge && s.view.mouse == Mode::Cell {
                    match self.mouse.origin {
                        Some((0, _)) => -0.06,
                        Some((x, _)) if x.saturating_add(1) == self.size.width => 0.06,
                        _ => 0.,
                    }
                } else {
                    0.
                };
                input.look_yaw = (input.look_yaw + delta + edge).clamp(-PI, PI);
                if !s.view.swap {
                    std::mem::swap(&mut input.turn, &mut input.strafe);
                }
                input.run = s.sprint && (input.forward != 0. || input.strafe != 0.);
            }
        }
        for ((s, input), &id) in self.seats.iter_mut().zip(&mut inputs).zip(seats) {
            if game.players.get(id).is_some_and(|p| p.car.is_some()) {
                // The walking swap never changes steering, regardless of pointer ownership.
                if s.view.swap {
                    std::mem::swap(&mut input.turn, &mut input.strafe);
                }
                s.view.look.yaw = (s.view.look.yaw + input.look_yaw + PI).rem_euclid(TAU) - PI;
                input.look_yaw = 0.;
            } else {
                s.view.look.yaw = 0.;
            }
            s.confirm_action(tick, game, id, input);
        }
        inputs
    }
}
