//! Per-fleet-handle continuation state. The base Car record carries mean
//! phase (interpolated by observers), not four independent wheels. Keep only
//! relative phase in the public fleet service; momentum is authority-only.
//! Old checkpoints start rolling without an artificial locked-wheel impulse.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) struct Dynamics {
    pub impact: f32, // peak wall impulse per mass this tick, not continuation state
    pub pitch_rate: f32,
    pub roll_rate: f32,
    pub phase: [f32; 4],
    pub tread: [f32; 4], // omega * radius, m/s
    #[cfg(test)]
    pub loads: [f32; 4],
    #[cfg(test)]
    pub slip: [f32; 4],
}

fn pair(x: f32, y: f32, scale: f32) -> i32 {
    let pack = |v: f32| (v * scale).round() as i16 as u16 as i32;
    pack(x) | (pack(y) << 16)
}
fn unpack(bits: i32, scale: f32) -> [f32; 2] {
    [bits as i16 as f32 / scale, (bits >> 16) as f32 / scale]
}

const BODY: &str = "drive/body/";
const AXLES: [&str; 2] = ["drive/0/", "drive/1/"];
const FRACTION: &str = "drive/fraction/";
const WHEELS: &str = "service/wheels/";

// Write the decimal handle once, leaving room to swap prefixes in place.
const KEY_LEN: usize = WHEELS.len() + usize::MAX.ilog10() as usize + 1;
struct FleetKey {
    bytes: [u8; KEY_LEN],
    suffix: usize,
}
impl FleetKey {
    fn new(mut id: usize) -> Self {
        let mut bytes = [0; KEY_LEN];
        let mut suffix = KEY_LEN;
        loop {
            suffix -= 1;
            bytes[suffix] = b'0' + (id % 10) as u8;
            id /= 10;
            if id == 0 {
                return Self { bytes, suffix };
            }
        }
    }
    fn key(&mut self, prefix: &str) -> &str {
        let start = self.suffix - prefix.len();
        self.bytes[start..self.suffix].copy_from_slice(prefix.as_bytes());
        std::str::from_utf8(&self.bytes[start..]).unwrap()
    }
}

#[test]
fn fleet_key_matches_decimal_handles() {
    for id in [0, 9, 10, usize::MAX] {
        let mut handle = FleetKey::new(id);
        for prefix in [
            BODY,
            AXLES[0],
            AXLES[1],
            WHEELS,
            FRACTION,
            "service/brake/",
            "drive/chord/",
        ] {
            assert_eq!(handle.key(prefix), format!("{prefix}{id}"));
        }
    }
}

// Report a rising edge by key presence, even if a restored value is zero.
// Only the first press needs an owned key.
pub(super) fn flag(
    changes: &mut std::collections::BTreeMap<String, i32>,
    id: usize,
    prefix: &str,
    active: bool,
) -> bool {
    let mut handle = FleetKey::new(id);
    let key = handle.key(prefix);
    if !active {
        changes.remove(key);
    } else if let Some(value) = changes.get_mut(key) {
        *value = 1;
    } else {
        changes.insert(key.to_owned(), 1);
        return true;
    }
    false
}

#[test]
fn flag_matches_owned_key_transitions() {
    let mut before = std::collections::BTreeMap::from([("drive/chord/12".to_owned(), 0)]);
    let mut after = before.clone();
    for active in [true, true, false, false, true, true, false] {
        let key = "drive/chord/12".to_owned();
        let pressed = if active {
            before.insert(key, 1).is_none()
        } else {
            before.remove(&key);
            false
        };
        assert_eq!(flag(&mut after, 12, "drive/chord/", active), pressed);
        assert_eq!(before, after);
    }
}

pub(super) fn package(g: &Game, id: usize, prefix: &str) -> i32 {
    g.changes
        .get(FleetKey::new(id).key(prefix))
        .copied()
        .unwrap_or(0)
}

pub(super) fn phases(g: &Game, id: usize, c: &Car) -> [f32; 4] {
    wheel_phases(g, &mut FleetKey::new(id), c)
}

fn wheel_phases(g: &Game, handle: &mut FleetKey, c: &Car) -> [f32; 4] {
    let offsets = g.changes.get(handle.key(WHEELS)).copied().unwrap_or(0);
    offsets
        .to_le_bytes()
        .map(|n| (c.spin + n as f32 * (TAU / 256.)).rem_euclid(TAU))
}

impl Dynamics {
    pub fn new(c: &Car) -> Self {
        Self {
            impact: 0.,
            pitch_rate: 0.,
            roll_rate: 0.,
            phase: [c.spin; 4],
            tread: [c.speed; 4],
            #[cfg(test)]
            loads: [0.; 4],
            #[cfg(test)]
            slip: [0.; 4],
        }
    }
    pub fn read(g: &Game, id: usize) -> Self {
        let c = &g.cars[id];
        let mut d = Self::new(c);
        let mut handle = FleetKey::new(id);
        if let Some(&bits) = g.changes.get(handle.key(BODY)) {
            [d.pitch_rate, d.roll_rate] = unpack(bits, 4096.);
            for (axle, prefix) in AXLES.into_iter().enumerate() {
                if let Some(&bits) = g.changes.get(handle.key(prefix)) {
                    d.tread[2 * axle..2 * axle + 2].copy_from_slice(&unpack(bits, 256.));
                }
            }
            d.phase = wheel_phases(g, &mut handle, c);
            if let Some(bits) = g.changes.get(handle.key(FRACTION)) {
                for (angle, byte) in d.phase.iter_mut().zip(bits.to_le_bytes()) {
                    *angle += byte as f32 * (TAU / 65536.);
                }
            }
        }
        d
    }
    pub fn save(self, g: &mut Game, id: usize, c: &Car) {
        let mut handle = FleetKey::new(id);
        let mut put = |prefix: &str, value| {
            let key = handle.key(prefix);
            if let Some(slot) = g.changes.get_mut(key) {
                *slot = value;
            } else {
                g.changes.insert(key.to_owned(), value);
            }
        };
        put(BODY, pair(self.pitch_rate, self.roll_rate, 4096.));
        for (axle, prefix) in AXLES.into_iter().enumerate() {
            put(
                prefix,
                pair(self.tread[2 * axle], self.tread[2 * axle + 1], 256.),
            );
        }
        // Retain fractional turns on the host: rounding a small difference
        // every tick would make inner and outer wheels turn in lockstep.
        let offsets = self
            .phase
            .map(|a| ((a - c.spin).rem_euclid(TAU) * (65536. / TAU)).round() as u32 as u16);
        let bytes = offsets.map(|a| (a >> 8) as u8);
        put(WHEELS, i32::from_le_bytes(bytes));
        put(FRACTION, i32::from_le_bytes(offsets.map(|a| a as u8)));
    }
}
