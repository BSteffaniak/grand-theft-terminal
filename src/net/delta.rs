//! Only public_frame bytes enter this codec. TLS authenticates the wire; the
//! SHA-256 identifies the exact prior body, including changes within a tick.
use super::{SNAPSHOT, invalid, sha256};
use std::io;

const FULL: u8 = 0;
pub(super) const DELTA: u8 = 1;
const COPY: u8 = 0x80;
const HEADER: usize = 1 + 32 + 4;

fn append_full(wire: &mut Vec<u8>, current: &[u8]) {
    wire.push(FULL);
    wire.extend_from_slice(current);
}

#[cfg(test)]
pub(super) fn encode(base: Option<&[u8]>, current: &[u8]) -> io::Result<Vec<u8>> {
    let mut wire = Vec::new();
    append(&mut wire, base, current)?;
    Ok(wire)
}

// Same-offset runs suit the fixed-width car records. Each control encodes
// 1..=128 bytes: high bit copies from base, otherwise literal bytes follow.
pub(super) fn append(wire: &mut Vec<u8>, base: Option<&[u8]>, current: &[u8]) -> io::Result<()> {
    if current.len() > SNAPSHOT || base.is_some_and(|b| b.len() > SNAPSHOT) {
        return Err(invalid());
    }
    let Some(base) = base.filter(|_| current.len() > HEADER) else {
        append_full(wire, current);
        return Ok(());
    };
    // Exclude the caller's length prefix from the delta/full decision.
    let offset = wire.len();
    wire.resize(offset + HEADER, 0);
    let mut start = 0;
    while start < current.len() {
        let matches = |i: usize| base.get(i) == Some(&current[i]);
        let copy = matches(start);
        let limit = current.len().min(start + 128);
        let mut end = start + 1;
        if copy && base.get(start..limit) == Some(&current[start..limit]) {
            end = limit;
        } else {
            while end < limit {
                if matches(end) == copy {
                    end += 1;
                } else if !copy && end + 1 < limit && !matches(end + 1) {
                    // A lone equal byte between edits costs two extra controls
                    // if split out, but only one byte inside this literal.
                    end += 2;
                } else {
                    break;
                }
            }
        }
        let len = end - start;
        if wire.len() - offset + 1 + if copy { 0 } else { len } > current.len() {
            wire.truncate(offset);
            append_full(wire, current);
            return Ok(());
        }
        wire.push((len - 1) as u8 | if copy { COPY } else { 0 });
        if !copy {
            wire.extend_from_slice(&current[start..end]);
        }
        start = end;
    }
    let wire = &mut wire[offset..];
    wire[0] = DELTA;
    wire[1..33].copy_from_slice(&sha256(base));
    wire[33..HEADER].copy_from_slice(&(current.len() as u32).to_be_bytes());
    Ok(())
}

#[cfg(any(feature = "client", test))]
pub(super) fn decode(base: Option<&[u8]>, wire: &[u8]) -> io::Result<Option<Vec<u8>>> {
    if wire.len() > SNAPSHOT + 1 || base.is_some_and(|b| b.len() > SNAPSHOT) {
        return Err(invalid());
    }
    let (&tag, payload) = wire.split_first().ok_or_else(invalid)?;
    match tag {
        FULL => return Ok(Some(payload.to_vec())),
        DELTA => (),
        _ => return Err(invalid()),
    }
    let (id, rest) = payload.split_first_chunk::<32>().ok_or_else(invalid)?;
    let (size, mut runs) = rest.split_first_chunk::<4>().ok_or_else(invalid)?;
    let size = u32::from_be_bytes(*size) as usize;
    if size > SNAPSHOT || wire.len() > size || runs.is_empty() {
        return Err(invalid());
    }
    let Some(base) = base.filter(|b| sha256(b) == *id) else {
        return Ok(None);
    };
    let mut body = Vec::with_capacity(size);
    while let Some((&control, rest)) = runs.split_first() {
        let len = usize::from(control & !COPY) + 1;
        let end = body.len() + len;
        if end > size {
            return Err(invalid());
        }
        runs = rest;
        if control & COPY != 0 {
            body.extend_from_slice(base.get(body.len()..end).ok_or_else(invalid)?);
        } else {
            let (literal, tail) = rest.split_at_checked(len).ok_or_else(invalid)?;
            body.extend_from_slice(literal);
            runs = tail;
        }
    }
    if body.len() != size {
        return Err(invalid());
    }
    Ok(Some(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full(current: &[u8]) -> Vec<u8> {
        let mut wire = vec![FULL];
        wire.extend_from_slice(current);
        wire
    }

    #[test]
    fn v9_accepts_split_runs_and_emits_one_literal_across_an_equal_byte() -> io::Result<()> {
        let base = [0; 256];
        let mut current = base;
        current[128] = 7;
        current[130] = 9;
        let old = Some(base.as_slice());
        let mut wire = vec![DELTA];
        wire.extend_from_slice(&sha256(&base));
        wire.extend_from_slice(&256u32.to_be_bytes());
        wire.extend_from_slice(&[COPY | 127, 0, 7, COPY, 0, 9, COPY | 124]);
        assert_eq!(decode(old, &wire)?.unwrap(), current);
        wire.truncate(HEADER);
        wire.extend_from_slice(&[COPY | 127, 2, 7, 0, 9, COPY | 124]);
        assert_eq!(encode(old, &current)?, wire);
        assert_eq!(decode(old, &wire)?.unwrap(), current);
        Ok(())
    }

    #[test]
    fn fragmented_edits_fit_a_delta_without_overrunning_literal_controls() -> io::Result<()> {
        let base = [0; 384];
        let mut current = base;
        for i in (128..384).step_by(2) {
            current[i] = 1;
        }
        let wire = encode(Some(&base), &current)?;
        assert_eq!(wire[0], DELTA);
        assert!(wire.len() <= HEADER + 1 + 2 * 129);
        assert_eq!(decode(Some(&base), &wire)?.unwrap(), current);
        Ok(())
    }

    #[test]
    fn lost_update_requires_full_before_deltas_resume() -> io::Result<()> {
        let first = [0; 512];
        let mut lost = first;
        lost[127] = 1;
        let mut latest = lost;
        latest[128] = 2;
        let wire = encode(Some(&lost), &latest)?;
        assert!(wire.len() < 64);
        assert_eq!(decode(None, &wire)?, None);
        assert_eq!(decode(Some(&first), &wire)?, None);
        let reset = decode(Some(&first), &encode(None, &latest)?)?.unwrap();
        assert_eq!(reset, latest);
        let next = encode(Some(&latest), &first)?;
        assert_eq!(decode(Some(&reset), &next)?.unwrap(), first);
        Ok(())
    }

    #[test]
    fn bounded_growth_shrink_and_full_fallback() -> io::Result<()> {
        let base = vec![0; SNAPSHOT];
        for (before, after) in [(128, 257), (257, 128), (SNAPSHOT, SNAPSHOT)] {
            let old = Some(&base[..before]);
            let wire = encode(old, &base[..after])?;
            assert_eq!(wire[0], DELTA);
            assert!(wire.len() <= after);
            assert_eq!(decode(old, &wire)?.unwrap(), base[..after]);
        }
        let tie = &base[..HEADER];
        assert_eq!(encode(Some(tie), tie)?, full(tie));
        let mut dense = vec![255; SNAPSHOT];
        let wire = encode(Some(&base), &dense)?;
        assert_eq!(wire.len(), SNAPSHOT + 1);
        assert_eq!(decode(None, &wire)?.unwrap(), dense);
        dense.push(1);
        assert!(encode(None, &dense).is_err());
        assert!(decode(None, &full(&dense)).is_err());
        Ok(())
    }

    #[test]
    fn rejects_bad_tags_lengths_truncation_and_copy_overrun() -> io::Result<()> {
        let base = [0; 64];
        let mut current = [1; 96];
        current[..64].copy_from_slice(&base);
        let wire = encode(Some(&base), &current)?;
        assert_eq!(wire[0], DELTA);
        let old = Some(base.as_slice());
        for end in 0..wire.len() {
            assert!(decode(old, &wire[..end]).is_err());
        }
        for (offset, byte) in [(0, 99), (33, 255), (HEADER, COPY | 64), (HEADER, 255)] {
            let mut bad = wire.clone();
            bad[offset] = byte;
            assert!(decode(old, &bad).is_err());
        }
        let mut trailing = wire;
        trailing.push(COPY);
        assert!(decode(old, &trailing).is_err());
        Ok(())
    }

    #[test]
    fn private_changes_leave_public_baseline_and_delta_identical() -> io::Result<()> {
        use super::super::public_frame;
        let mut game = crate::fresh(2);
        let before = public_frame(&game)?;
        game.players[0].msg = "private seat message".into();
        game.changes.insert("jobs:0:secret".into(), 1);
        game.changes.insert("places:1:secret".into(), 2);
        game.changes.insert("net:v1:secret".into(), 3);
        let after = public_frame(&game)?;
        assert_eq!(encode(None, &before)?, encode(None, &after)?);
        let wire = encode(Some(&before), &after)?;
        assert_eq!(wire[0], DELTA);
        assert_eq!(wire, encode(Some(&before), &before)?);
        Ok(())
    }
}
