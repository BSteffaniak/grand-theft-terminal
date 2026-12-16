//! Per-fleet-handle continuation state. The base Car record carries mean
//! phase (interpolated by observers), not four independent wheels. Keep only
//! relative phase in the public fleet service; momentum is authority-only.
//! Old checkpoints start rolling without an artificial locked-wheel impulse.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) struct Dynamics {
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

pub(super) fn phases(g: &Game, id: usize, c: &Car) -> [f32; 4] {
    let offsets = g
        .changes
        .get(&format!("service/wheels/{id}"))
        .copied()
        .unwrap_or(0);
    offsets
        .to_le_bytes()
        .map(|n| (c.spin + n as f32 * (TAU / 256.)).rem_euclid(TAU))
}

impl Dynamics {
    pub fn new(c: &Car) -> Self {
        Self {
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
        if let Some(&bits) = g.changes.get(&format!("drive/body/{id}")) {
            [d.pitch_rate, d.roll_rate] = unpack(bits, 4096.);
            for axle in 0..2 {
                if let Some(&bits) = g.changes.get(&format!("drive/{axle}/{id}")) {
                    d.tread[2 * axle..2 * axle + 2].copy_from_slice(&unpack(bits, 256.));
                }
            }
            d.phase = phases(g, id, c);
            if let Some(bits) = g.changes.get(&format!("drive/fraction/{id}")) {
                for (angle, byte) in d.phase.iter_mut().zip(bits.to_le_bytes()) {
                    *angle += byte as f32 * (TAU / 65536.);
                }
            }
        }
        d
    }
    pub fn save(self, g: &mut Game, id: usize, c: &Car) {
        g.changes.insert(
            format!("drive/body/{id}"),
            pair(self.pitch_rate, self.roll_rate, 4096.),
        );
        for axle in 0..2 {
            g.changes.insert(
                format!("drive/{axle}/{id}"),
                pair(self.tread[2 * axle], self.tread[2 * axle + 1], 256.),
            );
        }
        // Retain fractional turns on the host: rounding a small difference
        // every tick would make inner and outer wheels turn in lockstep.
        let offsets = self
            .phase
            .map(|a| ((a - c.spin).rem_euclid(TAU) * (65536. / TAU)).round() as u32 as u16);
        let bytes = offsets.map(|a| (a >> 8) as u8);
        g.changes
            .insert(format!("service/wheels/{id}"), i32::from_le_bytes(bytes));
        g.changes.insert(
            format!("drive/fraction/{id}"),
            i32::from_le_bytes(offsets.map(|a| a as u8)),
        );
    }
}
