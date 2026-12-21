//! BMUX UTF-8 cell output, not a terminal emulator. Count whole escape sequences
//! (including introducers); cursor means movement and visibility, not erase/sync.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Bytes {
    pub sgr: usize,
    pub cursor: usize,
    pub text: usize,
    pub other: usize,
}

impl Bytes {
    pub fn total(self) -> usize {
        self.sgr + self.cursor + self.text + self.other
    }
}

pub(super) fn classify(data: &[u8]) -> Bytes {
    let mut counts = Bytes::default();
    let mut i = 0;
    while i < data.len() {
        let start = i;
        let byte = data[i];
        i += 1;
        match byte {
            0x1b if data.get(i) == Some(&b'[') => {
                i += 1;
                let params = i;
                while matches!(data.get(i), Some(0x20..=0x3f)) {
                    i += 1;
                }
                let args = &data[params..i];
                let Some(&end @ 0x40..=0x7e) = data.get(i) else {
                    counts.other += i - start;
                    continue;
                };
                i += 1;
                let len = i - start;
                let numeric = args.iter().all(|b| matches!(b, b'0'..=b'9' | b';' | b':'));
                match end {
                    b'm' if numeric => counts.sgr += len,
                    b'A'..=b'H' | b'f' | b'd' | b'`' | b'a' | b'e' if numeric => {
                        counts.cursor += len
                    }
                    b'h' | b'l' if args == b"?25" => counts.cursor += len,
                    _ => counts.other += len,
                }
            }
            0x1b => {
                // OSC (BEL or ST), DCS, SOS, PM and APC (ST). Never count
                // embedded text or escape sequences as cell output.
                if matches!(data.get(i), Some(b']' | b'P' | b'X' | b'^' | b'_')) {
                    let osc = data[i] == b']';
                    i += 1;
                    while i < data.len() {
                        if data[i..].starts_with(b"\x1b\\") {
                            i += 2;
                            break;
                        }
                        i += 1;
                        if osc && data[i - 1] == 7 {
                            break;
                        }
                    }
                } else {
                    while matches!(data.get(i), Some(0x20..=0x2f)) {
                        i += 1;
                    }
                    if matches!(data.get(i), Some(0x30..=0x7e)) {
                        i += 1;
                    }
                }
                counts.other += i - start;
            }
            b'\r' | b'\n' | b'\t' | 8 => counts.cursor += 1,
            0..=31 | 127 => counts.other += 1,
            _ => counts.text += 1,
        }
    }
    assert_eq!(counts.total(), data.len());
    counts
}

#[test]
fn classes_count_bytes_not_cells_or_commands() {
    let sgr = "\x1b[38;2;1;2;3m\x1b[48:5:12m\x1b[m";
    let cursor = "\x1b[?25l\x1b[1;20H\r\x1b[2C\x1b[?25h";
    let text = " ▀界";
    let other = "\x1b[?2026h\x1b[K\x1b]8;;link\x07\x1bP\x1b[1m\x1b\\\x1b[?2026l";
    let data = format!("{cursor}{sgr}{text}{other}");
    assert_eq!(
        classify(data.as_bytes()),
        Bytes {
            sgr: sgr.len(),
            cursor: cursor.len(),
            text: text.len(),
            other: other.len()
        }
    );
    for end in 0..=data.len() {
        assert_eq!(classify(&data.as_bytes()[..end]).total(), end);
    }
}

#[test]
fn private_and_truncated_controls_are_other() {
    for control in [
        "\x1b[>4;1m",
        "\x1b[1 q",
        "\x1b[",
        "\x1b[31",
        "\x1b",
        "\x1b]unfinished",
    ] {
        assert_eq!(classify(control.as_bytes()).other, control.len());
    }
}
