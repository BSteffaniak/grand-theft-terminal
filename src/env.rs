//! Deterministic city calendar. A minute lasts 450 ticks at 30 Hz.
use std::f32::consts::TAU;

pub fn minutes(tick: u64) -> u32 {
    ((350 + tick / 450) % 1440) as u32
}
pub fn clock(tick: u64) -> String {
    let m = minutes(tick);
    format!("{:02}:{:02}", m / 60, m % 60)
}
pub fn light(tick: u64) -> f32 {
    let hour = minutes(tick) as f32 + (tick % 450) as f32 / 450.;
    (0.46 - 0.64 * (hour * TAU / 1440.).cos()).clamp(0.09, 1.)
}
// A front sweeps across the city from the estuary. A cell's history can be
// sampled after a reload without serializing a grid or simulating missed frames.
fn phase(tick: u64, x: f32, z: f32) -> i64 {
    (tick as i64 - (x * 2. + z * 0.7).round() as i64).rem_euclid(24300)
}
pub fn rain_at(tick: u64, x: f32, z: f32) -> bool {
    matches!(phase(tick,x,z),1350..=4780|14700..=16100)
}
#[cfg(test)]
fn rain(tick: u64) -> bool {
    rain_at(tick, 0., 0.)
}
pub fn wet(tick: u64, x: f32, z: f32) -> f32 {
    let p = phase(tick, x, z);
    if rain_at(tick, x, z) {
        1.
    } else {
        match p {
            4781..=8380 => (8380 - p) as f32 / 3600.,
            16101..=19700 => (19700 - p) as f32 / 3600.,
            _ => 0.,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tide_and_time() {
        assert_eq!(clock(0), "05:50");
        assert_eq!(clock(648000), clock(0));
        assert!(rain(2000));
        assert!(!rain_at(2000, 1000., 0.));
        assert!(wet(4800, 0., 0.) > 0.9);
        assert!(light(450 * 370) > light(0));
    }
}
