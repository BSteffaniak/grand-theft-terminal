//! Shared keyboard swaps and optional second raw keyboard overrides. See CONTROLS.md.
use super::Key;
use std::{collections::BTreeMap, env, io, sync::OnceLock};

type Swaps = BTreeMap<Key, Key>;

fn physical(key: Key) -> Key {
    match key {
        Key::Char(' ') => Key::Space,
        Key::Char(c) => {
            // Some terminals send the shifted glyph instead of a Shift modifier.
            const SHIFTED: &str = "~!@#$%^&*()_+{}|:\"<>?";
            const BASE: &[u8] = b"`1234567890-=[]\\;',./";
            Key::Char(
                SHIFTED
                    .find(c)
                    .map_or(c.to_ascii_lowercase(), |i| BASE[i] as char),
            )
        }
        _ => key,
    }
}

fn parse_key(name: &str) -> Result<Key, &'static str> {
    use Key::*;
    let name = name.trim().to_ascii_lowercase();
    let key = match name.as_str() {
        "esc" | "escape" => Escape,
        "del" | "delete" => Delete,
        "enter" | "return" => Enter,
        "space" => Space,
        "tab" => Tab,
        "bs" | "backspace" => Backspace,
        "up" => Up,
        "down" => Down,
        "left" => Left,
        "right" => Right,
        "home" => Home,
        "end" => End,
        "pageup" => PageUp,
        "pagedown" => PageDown,
        "insert" => Insert,
        "comma" => Char(','),
        "=" => return Err("use equals for the = key"),
        "equals" => Char('='),
        "period" => Char('.'),
        "slash" => Char('/'),
        "backslash" => Char('\\'),
        "semicolon" => Char(';'),
        "lbracket" => Char('['),
        "rbracket" => Char(']'),
        "minus" => Char('-'),
        _ if name.len() == 1 && name.as_bytes()[0].is_ascii_graphic() => {
            Char(name.as_bytes()[0] as char)
        }
        _ => return Err("unknown or missing key (see src/client/CONTROLS.md)"),
    };
    match physical(key) {
        Char('5' | '0') => Err("5 and 0 are reserved for mouse capture"),
        k => Ok(k),
    }
}

fn parse(value: &str) -> Result<Swaps, String> {
    let mut swaps = Swaps::new();
    for (i, pair) in value.split(',').enumerate() {
        let error = |why: &str| format!("swap {}: {why}", i + 1);
        let (a, b) = pair
            .split_once('=')
            .ok_or_else(|| error("expected key=key"))?;
        let a = parse_key(a).map_err(error)?;
        let b = parse_key(b).map_err(error)?;
        if a == b || swaps.contains_key(&a) || swaps.contains_key(&b) {
            return Err(error("each physical key may occur only once"));
        }
        swaps.insert(a, b);
        swaps.insert(b, a);
    }
    Ok(swaps)
}

fn config(second: bool) -> &'static Result<Swaps, String> {
    static FIRST: OnceLock<Result<Swaps, String>> = OnceLock::new();
    static SECOND: OnceLock<Result<Swaps, String>> = OnceLock::new();
    let (name, cache) = if second {
        ("GTT_KEYS2", &SECOND)
    } else {
        ("GTT_KEYS", &FIRST)
    };
    cache.get_or_init(|| match env::var(name) {
        Ok(value) => parse(&value).map_err(|e| format!("{name} {e}")),
        Err(env::VarError::NotPresent) => Ok(Swaps::new()),
        Err(env::VarError::NotUnicode(_)) => Err(format!("{name} must be valid Unicode")),
    })
}

pub(super) fn validate() -> io::Result<()> {
    validate_config(false)
}

pub(super) fn validate_config(second: bool) -> io::Result<()> {
    config(second)
        .as_ref()
        .map(|_| ())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.clone()))
}

pub(super) fn map(key: Key) -> Key {
    mapped(key, false)
}

pub(super) fn mapped(key: Key, second: bool) -> Key {
    let key = physical(key);
    config(second)
        .as_ref()
        .ok()
        .and_then(|swaps| swaps.get(&key))
        .copied()
        .unwrap_or(key)
}

pub(super) fn label(default_physical: Key) -> String {
    // Disjoint swaps are their own inverse.
    display(map(default_physical))
}

pub(super) fn display(key: Key) -> String {
    match key {
        Key::Char(c) => c.to_ascii_uppercase().to_string(),
        Key::Escape => "Esc".into(),
        Key::Delete => "Del".into(),
        Key::Backspace => "BS".into(),
        Key::F(n) => format!("F{n}"),
        _ => format!("{key:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Key::*;

    #[test]
    fn swaps_work_in_both_directions_and_across_seats() {
        let swaps = parse("E=f, enter=U, space=up, esc=delete, comma=equals").unwrap();
        for (a, b) in [
            (Char('e'), Char('f')),
            (Enter, Char('u')),
            (Space, Up),
            (Escape, Delete),
            (Char(','), Char('=')),
        ] {
            assert_eq!(swaps[&a], b);
            assert_eq!(swaps[&b], a);
        }
        assert_eq!(display(swaps[&Up]), "Space");
        assert_eq!(display(swaps[&Enter]), "U");
    }

    #[test]
    fn press_and_release_share_a_physical_key() {
        assert_eq!(physical(Char('W')), Char('w'));
        assert_eq!(physical(Char(' ')), Space);
        for (shift, base) in "~!@#$%^&*()_+{}|:\"<>?"
            .chars()
            .zip("`1234567890-=[]\\;',./".chars())
        {
            assert_eq!(physical(Char(shift)), Char(base));
        }
    }

    #[test]
    fn rejects_invalid_or_ambiguous_swaps() {
        for value in [
            "",
            "e",
            "=e",
            "e=",
            "e=f,",
            "e=f=g",
            "e==",
            "ctrl+c=f",
            "e=é",
            "E=e",
            "e=f,F=u",
            "[=a,b={",
            "esc=escape",
            "5=e",
            "e=0",
            "%=f",
            "f=)",
        ] {
            assert!(parse(value).is_err(), "{value:?}");
        }
    }
}
