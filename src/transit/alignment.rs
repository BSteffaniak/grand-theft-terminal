//! Survey in line coordinates. Rail heads are the reference surface; all
//! distances below are metres. Survey each running direction independently on bends.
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
    // Clear Ridge Street laterally before climbing, then return to grade
    // before the Kiln / Tramway junction. The earlier crest leaves a level
    // east crossing and keeps both approaches below 4 percent.
    if (0.0..SPACING).contains(&x) {
        return 6.13 * ramp((x - 56.).min(407.5 - x), 168., 14.);
    }
    original_ridge(x)
}

fn original_ridge(x: f32) -> f32 {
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
    fn arcs(self, reverse: bool) -> &'static [Arc] {
        static TABLE: OnceLock<[[Vec<Arc>; 2]; 3]> = OnceLock::new();
        &TABLE.get_or_init(|| {
            LINES.map(|line| {
                [1., -1.].map(|side| {
                    (0..line.legs())
                        .map(|n| Arc::survey(line, line.start() + n as f32 * SPACING, side))
                        .collect()
                })
            })
        })[self as usize][reverse as usize]
    }
}

// Cumulative 3D distance, in 2 m survey intervals. The fixed table avoids
// accumulating integration drift across saves, missed ticks and distant runs.
struct Arc {
    distance: [f64; 241],
    slope: [f64; 240], // signed rise per metre of 3D track
    // Indexed by signal hold. No integration state in saves.
    profiles: [OnceLock<Vec<f64>>; 2],
}
impl Arc {
    fn survey(line: Line, start: f32, side: f32) -> Self {
        Self::sample(start, |x| line.point(x, side))
    }
    fn sample(start: f32, point: impl Fn(f32) -> Pos) -> Self {
        let mut length = [0.; 241];
        let mut slope = [0.; 240];
        let mut last = point(start);
        for i in 1..length.len() {
            let next = point(start + i as f32 * 2.);
            let ds = distance(last, next) as f64;
            slope[i - 1] = f64::from(next.y - last.y) / ds;
            length[i] = length[i - 1] + ds;
            last = next;
        }
        Self {
            distance: length,
            slope,
            profiles: Default::default(),
        }
    }
    fn segment(&self, s: f64) -> usize {
        self.distance
            .partition_point(|v| *v <= s)
            .saturating_sub(1)
            .min(239)
    }
    fn along(&self, s: f64) -> f32 {
        let i = self.segment(s);
        2. * (i as f64 + (s - self.distance[i]) / (self.distance[i + 1] - self.distance[i])) as f32
    }

    // Plan a jerk-limited service run, then integrate the effort available at
    // the wheels. Distances are measured from the low-chainage end both ways.
    fn simulate(
        &self,
        reverse: bool,
        ticks: u64,
        limit: f64,
        mut sample: impl FnMut(f64, f64, f64),
    ) -> Option<Vec<f64>> {
        let length = self.distance[240];
        let dt = 1. / HZ as f64;
        let total = ticks as f64 * dt;
        // 18 s acceleration and mirrored stopping curve each cost 9 s
        // of cruise. Each acceleration trapezoid has 15 s effective area.
        let cruise = (length / (total - 18.)).min(65. / 3.6);
        let peak = (cruise / 15.).min(1.2);
        let ramp = |t: f64| peak * (t.min(18. - t) / 3.).clamp(0., 1.);
        let sign = if reverse { -1. } else { 1. };
        let mut s = if reverse { length } else { 0. };
        let mut speed = 0.;
        let mut accel = 0.;
        let mut path = Vec::with_capacity(ticks as usize + 1);
        path.push(s);
        for tick in 1..=ticks {
            let t = tick as f64 * dt;
            let target = ramp(t) - ramp(total - t);
            // Specific force (N/kg): rolling resistance, air drag and signed
            // gravity. Cruise can require service braking on a descent.
            let grade = sign * self.slope[self.segment(s)];
            let load = 0.015 + 0.0002 * speed * speed + 9.81 * grade;
            let effort = (target + load).clamp(-limit, limit);
            let next = effort - load;
            // Integrate linear acceleration exactly over this tick.
            s += sign * dt * (speed + dt * (2. * accel + next) / 6.);
            speed += dt * (accel + next) / 2.;
            accel = next;
            sample(speed, accel, effort);
            path.push(s);
        }
        let stop = if reverse { 0. } else { length };
        ((s - stop).abs() < 0.001 && speed.abs() < 0.001).then_some(path)
    }
}

const EFFORT: f64 = 1.65; // N/kg, traction or service braking

#[cfg(test)]
mod tests {
    use super::*;

    // Independent legacy oracle: old snapshots retain world feet, not local seats.
    fn saved_fraction(t: f64, total: f64) -> f64 {
        let u = t.min(total - t);
        let cube = |v: f64| v.max(0.).powi(3);
        let d = if u >= 18. {
            u - 9.
        } else {
            (cube(u) - cube(u - 3.) - cube(u - 15.)) / 270.
        } / (total - 18.);
        if t < total / 2. { d } else { 1. - d }
    }

    #[test]
    fn service_limits_and_saved_chainage() {
        let mut runs = 0;
        let mut speed = 0f64;
        let mut accel = 0f64;
        let mut jerk = 0f64;
        let mut traction = 0f64;
        let mut braking = 0f64;
        let mut error = 0f64;
        for line in LINES {
            for reverse in [false, true] {
                for arc in line.arcs(reverse) {
                    for ticks in [LEG - DWELL, LEG - DWELL - 3 * HZ] {
                        let mut last = 0.;
                        let path = arc
                            .simulate(reverse, ticks, EFFORT, |v, a, force| {
                                assert!(v >= -1e-8);
                                speed = speed.max(v);
                                accel = accel.max(a.abs());
                                jerk = jerk.max((a - last).abs() * HZ as f64);
                                last = a;
                                traction = traction.max(force);
                                braking = braking.max(-force);
                            })
                            .unwrap();
                        runs += 1;
                        for (tick, s) in path.into_iter().enumerate() {
                            let f =
                                saved_fraction(tick as f64 / HZ as f64, ticks as f64 / HZ as f64);
                            let expected = arc.distance[240] * if reverse { 1. - f } else { f };
                            error = error.max((s - expected).abs());
                        }
                    }
                }
            }
        }
        println!(
            "{runs} runs: peak {speed:.3} m/s, {accel:.3} m/s², {jerk:.3} m/s³, traction/brake {traction:.3}/{braking:.3} N/kg, saved chainage error {error:.3e} m"
        );
        assert!(speed <= 65. / 3.6 && accel < 1.2 && jerk < 0.4);
        assert!(traction < EFFORT && braking < EFFORT && error < 1e-6);
    }

    #[test]
    fn signed_grade_changes_effort_and_limits_recovery() {
        // Constant rise per arc metre isolates the sign from vertical curvature.
        let mut arc = Arc::survey(Line::Ridge, 0., 1.);
        arc.slope.fill(0.02);
        let ticks = LEG - DWELL;
        let [up, down] = [false, true].map(|reverse| {
            let mut cruise = 0.;
            arc.simulate(reverse, ticks, EFFORT, |v, a, force| {
                if v > 10. && a.abs() < 1e-9 {
                    cruise = force;
                }
            })
            .unwrap();
            cruise
        });
        // A reduced motor can make the normal slot but cannot recover a hold.
        let limit = 1.23;
        assert!(arc.simulate(false, ticks, limit, |_, _, _| {}).is_some());
        let late = arc.simulate(false, ticks - 3 * HZ, limit, |_, _, _| {});
        println!(
            "cruise uphill {up:.4}, downhill {down:.4} N/kg; recovery rejected at {limit} N/kg: {}",
            late.is_none()
        );
        assert!(up > 0. && down < 0. && (up - down - 2. * 9.81 * 0.02).abs() < 1e-8);
        assert!(late.is_none());
    }
}

impl Run {
    pub(super) fn along(self) -> f32 {
        if self.elapsed <= self.departure() {
            return self.x;
        }
        let reverse = self.dir < 0.;
        let start = if reverse { self.x - SPACING } else { self.x };
        let arc = &self.line.arcs(reverse)[self.line.index(start)];
        self.position(arc, start)
    }
    fn position(self, arc: &Arc, start: f32) -> f32 {
        let reverse = self.dir < 0.;
        let profile = arc.profiles[usize::from(self.hold != 0)].get_or_init(|| {
            arc.simulate(reverse, LEG - self.departure(), EFFORT, |_, _, _| {})
                .expect("infeasible rail timetable")
        });
        start + arc.along(profile[(self.elapsed - self.departure()) as usize])
    }
    // Solve for a fixed physical chord rather than assuming horizontal pivot
    // spacing. Positive local Z always faces increasing chainage, even in reverse.
    pub(super) fn chord(self, x: f32, half: f32) -> (Frame, [f32; 2]) {
        Self::solve(x, half, |a| self.line.point(a, self.dir))
    }
    fn solve(x: f32, half: f32, point: impl Fn(f32) -> Pos + Copy) -> (Frame, [f32; 2]) {
        let mut dx = half;
        let mut ends = [x - dx, x + dx];
        let mut points = ends.map(point);
        for _ in 0..2 {
            let length = distance(points[0], points[1]);
            if (length - 2. * half).abs() < 0.0002 {
                break;
            }
            dx *= 2. * half / length;
            ends = [x - dx, x + dx];
            points = ends.map(point);
        }
        (Frame::between(points[0], points[1]), ends)
    }
    // Old saves did not carry a layout version. Only try the straight survey
    // when feet cannot belong to the current cabin. In the overlapping area
    // current placements must win, or a save/reload could move a rider twice.
    pub(super) fn cabin_local(self, frame: Frame, feet: Pos) -> Pos {
        let q = frame.rider(feet);
        let inside = |q: Pos| q.x.abs() <= 1.202 && q.z.abs() <= 8.402 && q.y.abs() < 0.002;
        if inside(q) || self.elapsed <= self.departure() {
            return q;
        }
        let start = if self.dir < 0. {
            self.x - SPACING
        } else {
            self.x
        };
        let point = |a| {
            self.line.straight(
                a,
                if self.line == Line::Ridge {
                    HEAD + original_ridge(a)
                } else {
                    self.line.head(a)
                },
                self.dir * self.line.track(a),
            )
        };
        let arc = Arc::sample(start, point);
        let (mut old, _) = Self::solve(self.position(&arc, start), PIVOT, point);
        old.origin = old.world(Pos::new(0., FLOOR, 0.));
        let saved = old.local(feet);
        if inside(saved) { saved } else { q }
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
    // At the map edge, f32 world-space feet have ~0.49 mm spacing.
    // Recover on a millimetre lattice so repeated yaw transforms cannot
    // accumulate a one-sided rounding error while a rider stands still.
    pub fn rider(self, feet: Pos) -> Pos {
        let mut q = self.local(feet);
        q.x = (q.x * 1000.).round() / 1000.;
        q.z = (q.z * 1000.).round() / 1000.;
        q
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
