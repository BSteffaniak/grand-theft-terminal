//! Shared city calendar and weather. Physics and service dwell use ticks directly.
use std::f32::consts::TAU;

// 30 Hz, four calendar minutes per real minute. The timetable also uses this
// mapping; don't scale just the display or the sun for a private demo.
const MINUTE: u64 = 450;

/// A bounded calendar jump for private demos, not a new physics time step.
/// Keep the original one-hour wait until the player chooses another interval.
#[cfg(feature = "client")]
#[derive(Clone, Copy, Default)]
pub(crate) struct SoloWait(usize);

#[cfg(feature = "client")]
impl SoloWait {
    const OPTIONS: [u64; 5] = [60, 1, 5, 15, 30];

    pub fn cycle(&mut self, forward: bool) {
        let n = Self::OPTIONS.len();
        self.0 = (self.0 + if forward { 1 } else { n - 1 }) % n;
    }

    pub fn minutes(self) -> u64 {
        Self::OPTIONS[self.0]
    }

    pub fn ticks(self) -> u64 {
        self.minutes() * MINUTE
    }
}
pub fn minutes(tick: u64) -> u32 {
    ((350 + tick / MINUTE) % 1440) as u32
}
pub fn minute_of_day(tick: u64) -> f64 {
    minutes(tick) as f64 + (tick % MINUTE) as f64 / MINUTE as f64
}
pub fn clock(tick: u64) -> String {
    let m = minutes(tick);
    format!("{:02}:{:02}", m / 60, m % 60)
}
pub fn light(tick: u64) -> f32 {
    (0.46 - 0.64 * (minute_of_day(tick) as f32 * TAU / 1440.).cos()).clamp(0.09, 1.)
}

const PERIOD: i64 = 24_300;
const SHOWERS: [(i64, i64); 2] = [(1350, 4780), (14700, 16100)];

// Keep the established arrival and last wet tick for commuter diversions,
// forecasts and replay. The field travels east and south, not with the sun.
fn phase(tick: u64, x: f32, z: f32) -> i64 {
    // Reduce before converting to signed coordinates; this is also a
    // multiple of the grid spacing so even late replays retain tick precision.
    (tick % ((PERIOD as u64) << 32)) as i64 - (x * 2. + z * 0.7).round() as i64
}

pub fn rain_at(tick: u64, x: f32, z: f32) -> bool {
    let p = phase(tick, x, z).rem_euclid(PERIOD);
    SHOWERS
        .iter()
        .any(|&(start, end)| (start..=end).contains(&p))
}

/// Exposed surface saturation. Recover the history analytically even on a
/// cold join: soak over the first six seconds, drain for two real minutes.
pub fn wet(tick: u64, x: f32, z: f32) -> f32 {
    let p = phase(tick, x, z).rem_euclid(PERIOD);
    for (start, end) in SHOWERS {
        if (start..end + 3600).contains(&p) {
            return ((p - start + 1) as f32 / 180.)
                .min(1.)
                .min((end + 3600 - p) as f32 / 3600.);
        }
    }
    0.
}

pub fn covered(p: crate::model::Pos) -> bool {
    // Probe the upper support, not just the height field (Stonecut bore,
    // garages and bridge decks). Never dry a deck because of a road below.
    crate::world::inside(p) || crate::world::drive_height(p.x, p.z, p.y + 100.) > p.y + 1.6
}

#[cfg(any(feature = "client", test))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Front {
    pub cloud: f32,
    pub rain: f32,
    pub fog: f32,
    pub wind: [f32; 2],  // world X/Z, m/s
    pub visibility: f32, // metres
}

#[cfg(any(feature = "client", test))]
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// A fixed world seed makes the field identical on remote clients without
// replicating RNG state. Interpolate four independent channels on the moving
// grid (900 ticks along the front normal, 320 metres across it).
#[cfg(any(feature = "client", test))]
fn field(seed: u64, phase: i64, cross: f32) -> [f32; 4] {
    let i = phase.div_euclid(900);
    let j = cross.floor() as i64;
    let node = |i: i64, j: i64| {
        let mut h = seed
            ^ (i as u64).wrapping_mul(0x9e3779b97f4a7c15)
            ^ (j as u64).wrapping_mul(0xbf58476d1ce4e5b9);
        h = (h ^ (h >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94d049bb133111eb);
        h ^ (h >> 31)
    };
    let corners = [
        node(i, j),
        node(i + 1, j),
        node(i, j + 1),
        node(i + 1, j + 1),
    ];
    let u = smooth(phase.rem_euclid(900) as f32 / 900.);
    let v = smooth(cross - cross.floor());
    std::array::from_fn(|k| {
        let [a, b, c, d] = corners.map(|h| ((h >> (16 * k)) & 65535) as f32 / 65535.);
        (a + (b - a) * u) * (1. - v) + (c + (d - c) * u) * v
    })
}

#[cfg(any(feature = "client", test))]
pub fn front(tick: u64, x: f32, z: f32) -> Front {
    let along = phase(tick, x, z);
    let [cloud, moisture, east, south] = field(0x706f7274_6d657269, along, (z - 0.35 * x) / 320.);
    let p = along.rem_euclid(PERIOD) as f32;
    let mut bank = 0f32;
    let mut rain = 0.;
    for (start, end) in SHOWERS {
        let edge = (p - start as f32).min(end as f32 - p);
        bank = bank.max(smooth(1. + edge / 1250.));
        rain += smooth((edge + 1.) / 180.) * (0.55 + 0.45 * moisture);
    }
    let fog = smooth(1. - (p - 10600.).abs() / 2400.) * (0.6 + 0.4 * moisture);
    let cloud = (0.75 * cloud).max(bank * (0.84 + 0.16 * cloud)).max(fog);
    let visibility = 1. / (1. / 2600. + cloud / 1600. + rain / 240. + fog / 65.);
    Front {
        cloud,
        rain,
        fog,
        visibility,
        wind: [1. + east * 6. + rain * 4., south * 8. - 3.],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "client")]
    #[test]
    fn solo_wait_uses_calendar_minutes_across_midnight() {
        let mut wait = SoloWait::default();
        assert_eq!(wait.ticks(), 27_000);
        for minutes in [1, 5, 15, 30, 60] {
            wait.cycle(true);
            assert_eq!(wait.minutes(), minutes);
            assert_eq!(wait.ticks(), minutes * 15 * 30);
        }
        wait.cycle(false);
        let start = (1080 * MINUTE) + 17;
        assert_eq!(clock(start), "23:50");
        assert_eq!(clock(start + wait.ticks()), "00:20");
        assert_eq!(crate::places::day(start + wait.ticks()), 1);
    }
    #[test]
    fn tide_and_time() {
        assert_eq!(clock(0), "05:50");
        assert_eq!(clock(648000), clock(0));
        assert_eq!(clock(1090 * MINUTE - 1), "23:59");
        assert_eq!(minute_of_day(1090 * MINUTE), 0.);
        assert!(rain_at(2000, 0., 0.));
        assert!(!rain_at(2000, 1000., 0.));
        assert!(wet(4800, 0., 0.) > 0.9);
        assert!(light(450 * 370) > light(0));
    }
    #[test]
    fn advected_grid_and_replay() {
        assert_ne!(field(1, 0, 0.), field(2, 0, 0.));
        let dawn = front(2000, 0., 0.);
        assert_eq!(dawn, front(2449, 200., 70.)); // 400 + 49 ticks
        assert_ne!(dawn, front(26300, 0., 0.));
        assert!(dawn.cloud > 0.8 && dawn.rain > 0.5);
        for tick in 0..=24300 {
            let a = front(tick, -50., -320.);
            let b = front(tick + 1, -50., -320.);
            assert_eq!(a.rain > 0., rain_at(tick, -50., -320.));
            assert!((a.cloud - b.cloud).abs() < 0.01 && (a.rain - b.rain).abs() < 0.02);
            assert!((a.wind[0] - b.wind[0]).abs() < 0.1);
            assert!((0.0..=1.).contains(&wet(tick, -50., -320.)));
        }
        assert_eq!(dawn, front(2000, 0., 0.));
    }
}
