//! Survey in line coordinates. Rail heads are the reference surface; all
//! distances below are metres. Both tracks have the same arc length by symmetry.
use super::*;
use std::sync::OnceLock;

pub(super) const FLOOR: f32 = 0.92; // height above rail head
pub(super) const HEAD: f32 = 0.12; // rail above platform approach pavement
pub(super) const GAUGE: f32 = 1.435;
const PIVOT: f32 = 6.5;
pub(super) const AXLE: f32 = 1.1;
pub(super) const RADIUS: f32 = 0.30;

// Symmetric parabolic vertical curves joined by a constant gradient. The
// integral of the two linear grade transitions is one ramp length.
fn ramp(x: f32, length: f32, transition: f32) -> f32 {
    let t = x.clamp(0., length);
    let d = t.min(length - t);
    let rise = if d < transition {
        d * d / (2. * transition)
    } else {
        d - transition / 2.
    };
    let fraction = rise / (length - transition);
    if t < length / 2. {
        fraction
    } else {
        1. - fraction
    }
}

pub(super) fn ridge(x: f32) -> f32 {
    let d = x.rem_euclid(SPACING);
    let rise = match (x / SPACING).floor() as i32 {
        -8 | -4 | 0 | 4 | 8 => 6.4,
        -9 | -5 | -1 | 1 | 5 => -6.4,
        _ => 0.,
    };
    rise * ramp(d.min(SPACING - d) - 20., 212., 48.)
}
impl Line {
    pub(super) fn head(self, x: f32) -> f32 {
        if self == Self::Ridge {
            return HEAD + ridge(x);
        }
        let index = ((x - self.start()) / SPACING)
            .floor()
            .clamp(0., self.legs() as f32 - 1.);
        let a = self.start() + index * SPACING;
        let low = self.ground(a, 0.);
        let high = self.ground(a + SPACING, 0.);
        HEAD + low + (high - low) * ramp(x - a - 18., SPACING - 36., 44.)
    }
    fn point(self, x: f32, side: f32) -> Pos {
        self.world(x, self.head(x), self.track(x) * side)
    }
    fn arcs(self) -> &'static [Arc] {
        static TABLE: OnceLock<[Vec<Arc>; 3]> = OnceLock::new();
        &TABLE.get_or_init(|| {
            LINES.map(|line| {
                (0..line.legs())
                    .map(|n| Arc::survey(line, line.start() + n as f32 * SPACING))
                    .collect()
            })
        })[self as usize]
    }
}

// Cumulative 3D distance, in 2 m survey intervals. The fixed table avoids
// accumulating integration drift across saves, missed ticks and distant runs.
struct Arc([f64; 241]);
impl Arc {
    fn survey(line: Line, start: f32) -> Self {
        let mut length = [0.; 241];
        let mut last = line.point(start, 1.);
        for i in 1..length.len() {
            let next = line.point(start + i as f32 * 2., 1.);
            length[i] = length[i - 1] + distance(last, next) as f64;
            last = next;
        }
        Self(length)
    }
    fn along(&self, fraction: f64) -> f32 {
        let s = self.0[240] * fraction.clamp(0., 1.);
        let i = self
            .0
            .partition_point(|v| *v <= s)
            .saturating_sub(1)
            .min(239);
        2. * (i as f64 + (s - self.0[i]) / (self.0[i + 1] - self.0[i])) as f32
    }
}

// Closed-form integral of a jerk-limited acceleration trapezoid (3 s
// ramps, 12 s constant acceleration), cruise and mirrored service brake.
// Normalise by peak speed, so distance at the end is exactly T - 18.
pub(super) fn progress(t: f64, total: f64) -> f64 {
    let u = t.min(total - t).max(0.);
    let distance = if u >= 18. {
        u - 9.
    } else {
        let cube = |v: f64| v.max(0.).powi(3);
        (cube(u) - cube(u - 3.) - cube(u - 15.)) / (6. * 3. * 15.)
    };
    if t < total / 2. {
        distance / (total - 18.)
    } else {
        1. - distance / (total - 18.)
    }
}
impl Run {
    pub(super) fn along(self) -> f32 {
        if self.elapsed <= self.departure() {
            return self.x;
        }
        let f = progress(
            (self.elapsed - self.departure()) as f64 / HZ as f64,
            (LEG - self.departure()) as f64 / HZ as f64,
        );
        let start = if self.dir > 0. {
            self.x
        } else {
            self.x - SPACING
        };
        let arc = &self.line.arcs()[self.line.index(start)];
        start + arc.along(if self.dir > 0. { f } else { 1. - f })
    }
    // Solve for a fixed physical chord rather than assuming horizontal pivot
    // spacing. Positive local Z always faces increasing chainage, even in reverse.
    pub(super) fn chord(self, x: f32, half: f32) -> (Frame, [f32; 2]) {
        let mut dx = half;
        let mut ends = [x - dx, x + dx];
        let mut points = ends.map(|a| self.line.point(a, self.dir));
        for _ in 0..2 {
            let length = distance(points[0], points[1]);
            if (length - 2. * half).abs() < 0.0002 {
                break;
            }
            dx *= 2. * half / length;
            ends = [x - dx, x + dx];
            points = ends.map(|a| self.line.point(a, self.dir));
        }
        (Frame::between(points[0], points[1]), ends)
    }
    pub(super) fn body(self) -> (Frame, [f32; 2]) {
        let (mut f, pivots) = self.chord(self.along(), PIVOT);
        f.origin = f.world(Pos::new(0., FLOOR, 0.));
        (f, pivots)
    }
}
fn distance(a: Pos, b: Pos) -> f32 {
    a.dist(b).hypot(b.y - a.y)
}
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub origin: Pos,
    pub yaw: f32,
    pub pitch: f32,
}
impl Frame {
    pub fn between(a: Pos, b: Pos) -> Self {
        Self {
            origin: Pos::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5, (a.z + b.z) * 0.5),
            yaw: (b.x - a.x).atan2(b.z - a.z),
            pitch: (b.y - a.y).atan2(a.dist(b)),
        }
    }
    pub fn world(self, p: Pos) -> Pos {
        let v = p.rotated(self.yaw, self.pitch, 0.);
        Pos::new(
            self.origin.x + v.x,
            self.origin.y + v.y,
            self.origin.z + v.z,
        )
    }
    pub fn local(self, p: Pos) -> Pos {
        Pos::new(
            p.x - self.origin.x,
            p.y - self.origin.y,
            p.z - self.origin.z,
        )
        .unrotated(self.yaw, self.pitch, 0.)
    }
    pub fn part(self, local: Pos, size: Pos, color: u32) -> Block {
        Block::part(self.origin, local, size, color, self.yaw, self.pitch, 0.)
    }
}
