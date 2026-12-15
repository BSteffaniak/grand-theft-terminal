//! Only raw keys carry a source keyboard on some winit backends. Never mix
//! those events with the window's (potentially aggregated) keyboard stream.
use super::{ElementState, KeyCode, KeyStroke, Modifiers, Phase};
use std::collections::HashSet;
use winit::keyboard::KeyCode as Code;

pub(super) struct Keyboards<D> {
    ids: Vec<D>,
    down: [HashSet<Code>; 2],
}

impl<D: Eq> Keyboards<D> {
    pub fn new() -> Self {
        Self {
            ids: Vec::new(),
            down: Default::default(),
        }
    }
    pub fn paired(&self) -> bool {
        self.ids.len() == 2
    }
    pub fn title(&self) -> &'static str {
        match self.ids.len() {
            0 => "GTT — shared keys · F9 on each keyboard to pair · click to capture",
            1 => "GTT — still shared · F9 on a different keyboard for seat 2 · F8 cancel",
            _ => "GTT — paired keyboards · F8 shared keys · click to capture",
        }
    }
    pub fn claim(&mut self, id: D) {
        if !self.paired() && !self.ids.contains(&id) {
            self.ids.push(id);
        }
    }
    pub fn removed(&self, id: D) -> bool {
        self.ids.contains(&id)
    }
    pub fn blur(&mut self) {
        for keys in &mut self.down {
            keys.clear();
        }
        if !self.paired() {
            self.ids.clear();
        }
    }
    pub fn key(
        &mut self,
        id: D,
        code: Code,
        state: ElementState,
    ) -> Option<(usize, KeyStroke, Phase)> {
        if !self.paired() {
            return None;
        }
        let seat = self.ids.iter().position(|d| *d == id)?;
        let down = &mut self.down[seat];
        let phase = match state {
            ElementState::Pressed if down.insert(code) => Phase::Press,
            ElementState::Pressed => Phase::Repeat,
            ElementState::Released if down.remove(&code) => Phase::Release,
            ElementState::Released => return None,
        };
        use Code::*;
        let held = |a, b| down.contains(&a) || down.contains(&b);
        let modifiers = Modifiers {
            shift: held(ShiftLeft, ShiftRight),
            ctrl: held(ControlLeft, ControlRight),
            alt: held(AltLeft, AltRight),
            super_key: held(SuperLeft, SuperRight),
            ..Default::default()
        };
        Some((
            seat,
            KeyStroke {
                key: physical(code)?,
                modifiers,
            },
            phase,
        ))
    }
}

// Raw events have physical positions, not localized text. Keep the same
// vocabulary as GTT_KEYS so a swap also works on key-up and in the HUD.
fn physical(code: Code) -> Option<KeyCode> {
    use Code::*;
    Some(match code {
        KeyA => KeyCode::Char('a'),
        KeyB => KeyCode::Char('b'),
        KeyC => KeyCode::Char('c'),
        KeyD => KeyCode::Char('d'),
        KeyE => KeyCode::Char('e'),
        KeyF => KeyCode::Char('f'),
        KeyG => KeyCode::Char('g'),
        KeyH => KeyCode::Char('h'),
        KeyI => KeyCode::Char('i'),
        KeyJ => KeyCode::Char('j'),
        KeyK => KeyCode::Char('k'),
        KeyL => KeyCode::Char('l'),
        KeyM => KeyCode::Char('m'),
        KeyN => KeyCode::Char('n'),
        KeyO => KeyCode::Char('o'),
        KeyP => KeyCode::Char('p'),
        KeyQ => KeyCode::Char('q'),
        KeyR => KeyCode::Char('r'),
        KeyS => KeyCode::Char('s'),
        KeyT => KeyCode::Char('t'),
        KeyU => KeyCode::Char('u'),
        KeyV => KeyCode::Char('v'),
        KeyW => KeyCode::Char('w'),
        KeyX => KeyCode::Char('x'),
        KeyY => KeyCode::Char('y'),
        KeyZ => KeyCode::Char('z'),
        Digit0 => KeyCode::Char('0'),
        Digit1 => KeyCode::Char('1'),
        Digit2 => KeyCode::Char('2'),
        Digit3 => KeyCode::Char('3'),
        Digit4 => KeyCode::Char('4'),
        Digit5 => KeyCode::Char('5'),
        Digit6 => KeyCode::Char('6'),
        Digit7 => KeyCode::Char('7'),
        Digit8 => KeyCode::Char('8'),
        Digit9 => KeyCode::Char('9'),
        Backquote => KeyCode::Char('`'),
        Minus => KeyCode::Char('-'),
        Equal => KeyCode::Char('='),
        BracketLeft => KeyCode::Char('['),
        BracketRight => KeyCode::Char(']'),
        Backslash => KeyCode::Char('\\'),
        Semicolon => KeyCode::Char(';'),
        Quote => KeyCode::Char('\''),
        Comma => KeyCode::Char(','),
        Period => KeyCode::Char('.'),
        Slash => KeyCode::Char('/'),
        Space => KeyCode::Space,
        Escape => KeyCode::Escape,
        Enter => KeyCode::Enter,
        Tab => KeyCode::Tab,
        Backspace => KeyCode::Backspace,
        Delete => KeyCode::Delete,
        Home => KeyCode::Home,
        End => KeyCode::End,
        PageUp => KeyCode::PageUp,
        PageDown => KeyCode::PageDown,
        Insert => KeyCode::Insert,
        ArrowUp => KeyCode::Up,
        ArrowDown => KeyCode::Down,
        ArrowLeft => KeyCode::Left,
        ArrowRight => KeyCode::Right,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Code::*;
    use ElementState::*;
    #[test]
    fn distinct_ids_required_and_modifiers_are_local() {
        let mut k = Keyboards::new();
        k.claim(8);
        k.claim(8);
        assert!(!k.paired());
        assert!(k.key(8, KeyW, Pressed).is_none());
        k.blur();
        k.claim(5);
        k.claim(8);
        k.claim(9);
        assert!(k.removed(5) && !k.removed(9));
        assert!(k.key(9, KeyW, Pressed).is_none());
        k.key(8, ShiftLeft, Pressed);
        for (id, seat) in [(5, 0), (8, 1)] {
            let (i, key, phase) = k.key(id, KeyW, Pressed).unwrap();
            assert_eq!(
                (i, key.modifiers.shift, phase),
                (seat, seat == 1, Phase::Press)
            );
            assert_eq!(k.key(id, KeyW, Pressed).unwrap().2, Phase::Repeat);
        }
        assert_eq!(k.key(5, KeyW, Released).unwrap().2, Phase::Release);
        k.blur();
        assert!(k.key(8, KeyW, Released).is_none());
        let (_, key, phase) = k.key(8, KeyW, Pressed).unwrap();
        assert!(!key.modifiers.shift && phase == Phase::Press);
    }
}
