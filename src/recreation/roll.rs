//! One-frame tenpin, three-ball clearance and a bank-shot putting green.
use super::*;
#[cfg(test)]
use Sport::Golf;
use Sport::{Bowling, Pool};

// Eleven bodies (ball + full pin rack), each with one millimetre pair for
// position and another for velocity in mm/s. Zero position is off the field.
const POWER: usize = 22;
const SHOTS: usize = 23;
const CUP: (f32, f32) = (1.7, 14.5);
const BUMPERS: [(f32, f32); 3] = [(0.35, 6.), (-2.1, 10.), (2.1, 10.)];
const POCKETS: [(f32, f32); 6] = [
    (-3., 1.),
    (3., 1.),
    (-3., 7.),
    (3., 7.),
    (-3., 13.),
    (3., 13.),
];

fn pack(x: f32, z: f32) -> i32 {
    let mm = |n: f32| (n * 1000.).round() as i16 as u16 as i32;
    (mm(x) << 16) | mm(z)
}
fn unpack(pair: i32) -> (f32, f32) {
    ((pair >> 16) as f32 / 1000., pair as i16 as f32 / 1000.)
}

fn rack(s: Sport, p: &mut Play) {
    p.v = [0; 24];
    p.yaw = 0.;
    p.x = 0.;
    p.z = 0.;
    p.v[POWER] = 75;
    p.v[0] = pack(0., 1.6);
    match s {
        Bowling => {
            let mut i = 2;
            for row in 0..4 {
                for col in 0..=row {
                    p.v[i] = pack(
                        (col as f32 - row as f32 * 0.5) * 0.8,
                        12.5 + row as f32 * 0.7,
                    );
                    i += 2;
                }
            }
        }
        Pool => {
            p.v[0] = pack(0., 3.);
            p.v[2] = pack(0., 9.);
            p.v[4] = pack(-0.23, 9.4);
            p.v[6] = pack(0.23, 9.4);
        }
        _ => {}
    }
}

fn rolling(p: &Play) -> bool {
    p.v[1..POWER].iter().step_by(2).any(|&v| v != 0)
}
fn remaining(p: &Play) -> i32 {
    p.v[2..POWER].iter().step_by(2).filter(|&&v| v != 0).count() as i32
}
fn done(s: Sport, p: &Play) -> bool {
    match s {
        Bowling => remaining(p) == 0 || p.v[SHOTS] >= 2,
        Pool => remaining(p) == 0,
        _ => p.v[0] == 0,
    }
}
fn score(s: Sport, p: &Play) -> i32 {
    match s {
        Bowling => {
            10 - remaining(p)
                + if remaining(p) == 0 && p.v[SHOTS] == 1 {
                    5
                } else {
                    0
                }
        }
        Pool => {
            (3 - remaining(p)) * 10
                + (if remaining(p) == 0 {
                    (30 - p.v[SHOTS]).max(0)
                } else {
                    0
                })
        }
        _ => {
            if done(s, p) {
                (101 - p.v[SHOTS]).max(1)
            } else {
                0
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Body {
    x: f32,
    z: f32,
    dx: f32,
    dz: f32,
}
impl Body {
    fn speed(self) -> f32 {
        self.dx.hypot(self.dz)
    }
    fn distance(self, (x, z): (f32, f32)) -> f32 {
        (self.x - x).hypot(self.z - z)
    }
    fn rail(x: &mut f32, v: &mut f32, min: f32, max: f32) {
        if *x < min {
            *x = min;
            *v = v.abs() * 0.8;
        }
        if *x > max {
            *x = max;
            *v = -v.abs() * 0.8;
        }
    }
    // Returns false when the body has left play.
    fn advance(&mut self, s: Sport, pin: bool) -> bool {
        let speed = self.speed();
        if speed == 0. {
            return true;
        }
        self.x += self.dx / 90.;
        self.z += self.dz / 90.;
        match s {
            Bowling => {
                if self.x.abs() > 1.95 || self.z > 16.25 || self.z < 0.5 {
                    return false;
                }
            }
            Pool => {
                if POCKETS.iter().any(|&hole| self.distance(hole) < 0.49) {
                    return false;
                }
                Self::rail(&mut self.x, &mut self.dx, -2.78, 2.78);
                Self::rail(&mut self.z, &mut self.dz, 1.22, 12.78);
            }
            _ => {
                if self.distance(CUP) < 0.35 && speed < 3.5 {
                    return false;
                }
                Self::rail(&mut self.x, &mut self.dx, -3.32, 3.32);
                Self::rail(&mut self.z, &mut self.dz, 0.68, 15.82);
                for (x, z) in BUMPERS {
                    let d = self.distance((x, z));
                    if d < 1.08 && d > 0. {
                        let (nx, nz) = ((self.x - x) / d, (self.z - z) / d);
                        let impulse = -1.85 * (nx * self.dx + nz * self.dz).min(0.);
                        self.dx += nx * impulse;
                        self.dz += nz * impulse;
                        self.x = x + nx * 1.08;
                        self.z = z + nz * 1.08;
                    }
                }
            }
        }
        let drag = if pin {
            6.
        } else if s == Bowling {
            1.
        } else {
            2.
        };
        let scale = (1. - drag / (90. * self.speed())).max(0.);
        self.dx *= scale;
        self.dz *= scale;
        !(pin || s == Bowling) || self.speed() > 0.01
    }

    fn collide(&mut self, b: &mut Body, diameter: f32, mass: f32) {
        let d = self.distance((b.x, b.z));
        if d == 0. || d >= diameter {
            return;
        }
        let (nx, nz) = ((b.x - self.x) / d, (b.z - self.z) / d);
        let closing = (self.dx - b.dx) * nx + (self.dz - b.dz) * nz;
        if closing <= 0. {
            return;
        }
        let impulse = 1.91 * closing / (mass + 1.);
        self.dx -= impulse * nx;
        self.dz -= impulse * nz;
        b.dx += mass * impulse * nx;
        b.dz += mass * impulse * nz;
    }
}

fn simulate(s: Sport, p: &mut Play) {
    let mut bodies = [Body::default(); 11];
    let count = match s {
        Bowling => 11,
        Pool => 4,
        _ => 1,
    };
    let bodies = &mut bodies[..count];
    for (i, b) in bodies.iter_mut().enumerate() {
        (b.x, b.z) = unpack(p.v[2 * i]);
        (b.dx, b.dz) = unpack(p.v[2 * i + 1]);
    }
    // Resolve contacts at 90 Hz to reduce tunnelling on hard breaks.
    for _ in 0..3 {
        for (i, b) in bodies.iter_mut().enumerate() {
            if b.z != 0. && !b.advance(s, s == Bowling && i != 0) {
                *b = Body::default();
            }
        }
        for i in 0..count {
            let (left, right) = bodies.split_at_mut(i + 1);
            let a = &mut left[i];
            if a.z == 0. {
                continue;
            }
            for b in right.iter_mut().filter(|b| b.z != 0.) {
                match (s, i) {
                    (Bowling, 0) => a.collide(b, 0.56, 4.),
                    (Bowling, _) => a.collide(b, 0.48, 1.),
                    _ => a.collide(b, 0.44, 1.),
                }
            }
        }
    }
    for (i, b) in bodies.iter().enumerate() {
        p.v[2 * i] = pack(b.x, b.z);
        p.v[2 * i + 1] = pack(b.dx, b.dz);
    }
    if rolling(p) {
        return;
    }
    if s == Pool && p.v[0] == 0 {
        p.v[SHOTS] += 1; // Scratch costs a stroke; find a vacant spot on the baulk line.
        for x in [0., -1., 1., -2., 2.] {
            if bodies[1..].iter().all(|b| b.distance((x, 3.)) > 0.45) {
                p.v[0] = pack(x, 3.);
                break;
            }
        }
    }
    p.best = p.best.max(score(s, p));
    if s == Bowling && !done(s, p) {
        p.v[0] = pack(0., 1.6);
    }
}

pub(super) fn step(s: Sport, p: &mut Play, input: Input) {
    if p.v[POWER] == 0 {
        rack(s, p);
    }
    if rolling(p) {
        simulate(s, p);
        return;
    }
    if done(s, p) {
        if input.action == 'f' {
            rack(s, p);
        }
        return;
    }
    p.v[POWER] = (p.v[POWER] + (input.forward * 2.).round() as i32).clamp(5, 100);
    let (mut x, z) = unpack(p.v[0]);
    if s == Bowling {
        p.yaw = (p.yaw + input.turn * 0.006).clamp(-0.32, 0.32);
        x = (x + input.strafe * 0.06).clamp(-1.6, 1.6);
        p.v[0] = pack(x, z);
        p.x = x;
    } else {
        p.yaw += input.turn * 0.045 + input.strafe * 0.009;
        if s == Pool {
            // Stand on the perimeter, looking straight along the cue line.
            let (dx, dz) = p.yaw.sin_cos();
            let edge = |offset: f32, direction: f32, half: f32| {
                if direction == 0. {
                    f32::INFINITY
                } else {
                    (half + offset * direction.signum()) / direction.abs()
                }
            };
            let distance = edge(x, dx, 3.65).min(edge(z - 7., dz, 6.7));
            p.x = x - dx * distance;
            p.z = z - dz * distance;
        } else {
            p.x = (x - 1.25 * p.yaw.sin()).clamp(-3.5, 3.5);
            p.z = (z - 1.25 * p.yaw.cos()).clamp(-0.6, 16.5);
        }
    }
    if input.action == 'f' {
        let power = p.v[POWER] as f32 / 100.;
        let speed = match s {
            Bowling => 6. + 9. * power,
            Pool => 11. * power,
            _ => 10. * power,
        };
        p.v[1] = pack(speed * p.yaw.sin(), speed * p.yaw.cos());
        p.v[SHOTS] += 1;
    }
}

pub(super) fn hint(s: Sport, p: &Play) -> String {
    let mut state = *p;
    if state.v[POWER] == 0 {
        rack(s, &mut state);
    }
    let p = &state;
    let shots = p.v[SHOTS];
    let label = match s {
        Bowling => format!("{} down · {shots}/2", 10 - remaining(p)),
        Pool => format!("{}/3 sunk · {shots} strokes", 3 - remaining(p)),
        _ => format!("{shots} putts · {:.1}m", {
            let (x, z) = unpack(p.v[0]);
            (x - CUP.0).hypot(z - CUP.1)
        }),
    };
    if rolling(p) {
        return format!("{label} · rolling");
    }
    if done(s, p) {
        let result = match s {
            Bowling if remaining(p) > 0 => "Frame",
            Bowling if shots == 1 => "Strike!",
            Bowling => "Spare!",
            Pool => "Cleared!",
            _ => "Holed!",
        };
        return format!("{result} {shots} shots · {} pts · F again", score(s, p));
    }
    let adjust = if s == Bowling { "slide" } else { "fine" };
    format!("{label} · A/D aim Q/R {adjust} W/S {}% F shoot", p.v[POWER])
}

fn block(x: f32, y: f32, z: f32, w: f32, h: f32, d: f32, color: u32) -> Block {
    Block::new(Pos::new(x, y, z), w, h, d, color)
}
fn disc(x: f32, y: f32, z: f32, w: f32, h: f32, color: u32) -> Block {
    block(x, y, z, w, h, w, color).shaped(Shape::Drum)
}
fn ball(out: &mut Vec<Block>, x: f32, y: f32, z: f32, r: f32, color: u32) {
    for pitch in [0., std::f32::consts::PI] {
        let mut half = block(x, y + r, z, 2. * r, r, 2. * r, color).shaped(Shape::Dome);
        half.pitch = pitch;
        out.push(half);
    }
}

pub(super) fn draw(s: Sport, play: Option<&Play>, out: &mut Vec<Block>) {
    let mut p = play.copied().unwrap_or_default();
    if p.v[POWER] == 0 {
        rack(s, &mut p);
    }
    let base = match s {
        Bowling => 0x333454,
        Pool => 0x563b38,
        _ => 0x347955,
    };
    out.push(block(0., -0.04, 8., 8., 0.16, 18., base));
    let surface = match s {
        Bowling => {
            out.push(block(0., 0.10, 8.5, 4.4, 0.12, 16., 0xd69956));
            for x in [-1.6, -0.8, 0., 0.8, 1.6] {
                out.push(block(x, 0.165, 8.5, 0.4, 0.012, 16., 0xe5b870));
                out.push(disc(x, 0.18, 5. - x.abs(), 0.17, 0.02, 0x643443));
            }
            for side in [-1., 1.] {
                out.push(block(side * 2.55, 0.17, 8.5, 0.2, 0.26, 16., 0x52dfef));
            }
            out.push(block(0., 0.18, 2.5, 4.4, 0.02, 0.1, 0xe54c53));
            out.push(block(0., 0.7, 16.7, 5.3, 1.32, 0.4, 0x792b56));
            out.push(block(0., 1.36, 16.7, 5.3, 0.1, 0.45, 0xffaf41));
            0.18
        }
        Pool => {
            out.push(block(0., 0.42, 7., 6.5, 0.76, 12.5, 0x472539).shaped(Shape::Bevel));
            out.push(block(0., 0.84, 7., 6., 0.08, 12., 0x137565));
            for side in [-1., 1.] {
                out.push(block(side * 3.13, 0.91, 7., 0.26, 0.23, 12.5, 0xae6041));
                out.push(block(0., 0.91, 7. + side * 6.13, 6., 0.23, 0.26, 0xae6041));
            }
            for (x, z) in POCKETS {
                out.push(disc(x, 1.03, z, 0.97, 0.03, 0x171625));
            }
            out.push(block(0., 0.887, 3., 6., 0.012, 0.04, 0x92d2ba));
            0.88
        }
        _ => {
            for i in 0..10 {
                out.push(block(
                    0.,
                    0.07,
                    1.275 + i as f32 * 1.55,
                    7.,
                    0.06,
                    1.55,
                    if i % 2 == 0 { 0x6ab956 } else { 0x55a552 },
                ));
            }
            for side in [-1., 1.] {
                out.push(block(3.65 * side, 0.2, 8.25, 0.3, 0.32, 16., 0xf3d7a2));
                out.push(block(0., 0.2, 8.25 + side * 7.9, 7., 0.32, 0.3, 0xf3d7a2));
            }
            for (x, z) in BUMPERS {
                out.push(disc(x, 0.36, z, 1.8, 0.52, 0x154d58));
                out.push(disc(x, 0.63, z, 1.72, 0.06, 0xffb135));
            }
            let (x, z) = CUP;
            out.push(disc(x, 0.115, z, 0.7, 0.03, 0x172029));
            out.push(block(x, 1.25, z, 0.07, 2.3, 0.07, 0xffffff));
            out.push(block(x + 0.45, 2.15, z, 0.9, 0.5, 0.06, 0xff343f));
            0.1
        }
    };
    for (i, pair) in p.v[..POWER].as_chunks::<2>().0.iter().enumerate() {
        if pair[0] == 0 {
            continue;
        }
        let (x, z) = unpack(pair[0]);
        match s {
            Bowling if i > 0 => {
                if pair[1] != 0 {
                    let (vx, vz) = unpack(pair[1]);
                    let mut fallen = block(x, surface + 0.19, z, 0.38, 0.38, 0.93, 0xfff4cf)
                        .shaped(Shape::Bevel);
                    fallen.yaw = vx.atan2(vz);
                    out.push(fallen);
                } else {
                    out.push(
                        block(x, surface + 0.32, z, 0.48, 0.64, 0.48, 0xfff4cf)
                            .shaped(Shape::Crown),
                    );
                    out.push(disc(x, surface + 0.68, z, 0.22, 0.16, 0xe33149));
                    ball(out, x, surface + 0.73, z, 0.16, 0xfff4cf);
                }
            }
            Bowling => ball(out, x, surface, z, 0.32, 0x6129bf),
            Pool => ball(
                out,
                x,
                surface,
                z,
                0.22,
                [0xfffbea, 0xffbb1c, 0xeb3f4e, 0x4786ff][i],
            ),
            _ => ball(out, x, surface, z, 0.18, 0xffffff),
        }
    }
    if play.is_some() && !rolling(&p) && !done(s, &p) {
        let (x, z) = unpack(p.v[0]);
        let (dx, dz) = p.yaw.sin_cos();
        for i in 1..=12 {
            let d = i as f32 * 0.5;
            let (tx, tz) = (x + d * dx, z + d * dz);
            if tx.abs() > 3.7 || !(0.1..16.5).contains(&tz) {
                break;
            }
            out.push(disc(
                tx,
                surface + 0.05,
                tz,
                0.13,
                0.06,
                if i * 100 <= 12 * p.v[POWER] {
                    0xfff042
                } else {
                    0x525870
                },
            ));
        }
        if s == Pool {
            let mut cue = block(
                x - dx * 0.86,
                surface + 0.22,
                z - dz * 0.86,
                0.065,
                0.065,
                1.2,
                0xffd28a,
            );
            cue.yaw = p.yaw;
            if cue.pos.x.abs() < 3.4 && (0.0..16.).contains(&cue.pos.z) {
                out.push(cue);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shoot(s: Sport, p: &mut Play) {
        step(
            s,
            p,
            Input {
                action: 'f',
                ..Input::default()
            },
        );
        assert!(rolling(p));
        for _ in 0..240 {
            step(s, p, Input::default());
            if !rolling(p) {
                return;
            }
        }
        panic!("shot failed to settle");
    }
    #[test]
    fn gutter_then_center_hit() {
        let mut p = Play::default();
        rack(Bowling, &mut p);
        p.yaw = -0.3;
        shoot(Bowling, &mut p);
        assert_eq!(remaining(&p), 10);
        p.yaw = 0.;
        shoot(Bowling, &mut p);
        assert!(done(Bowling, &p));
        assert!(p.best > 0);
        assert_eq!(p.best, 10 - remaining(&p));
    }
    #[test]
    fn cue_transfers_momentum_and_scratch_respawns() {
        let mut p = Play::default();
        rack(Pool, &mut p);
        let initial = p.v;
        shoot(Pool, &mut p);
        assert_ne!(p.v[2..8], initial[2..8]);
        rack(Pool, &mut p);
        p.v[0] = pack(-2.4, 7.);
        p.yaw = -std::f32::consts::FRAC_PI_2;
        shoot(Pool, &mut p);
        assert_eq!(unpack(p.v[0]).1, 3.);
        assert_eq!(p.v[SHOTS], 2);
    }
    #[test]
    fn putt_bounces_and_finish_preserves_best() {
        let mut p = Play::default();
        rack(Golf, &mut p);
        p.v[0] = pack(0.35, 4.8);
        p.v[1] = pack(0., 5.);
        step(Golf, &mut p, Input::default());
        assert!(unpack(p.v[1]).1 < 0.);
        rack(Golf, &mut p);
        p.v[0] = pack(CUP.0, CUP.1 - 1.);
        p.v[POWER] = 20;
        shoot(Golf, &mut p);
        assert!(done(Golf, &p));
        step(
            Golf,
            &mut p,
            Input {
                action: 'f',
                ..Input::default()
            },
        );
        assert!(!done(Golf, &p));
        assert_eq!(p.best, 100);
    }
    #[test]
    fn grounds_visible_before_entry() {
        for s in [Bowling, Pool, Golf] {
            let mut blocks = Vec::new();
            draw(s, None, &mut blocks);
            assert!(blocks.len() > 10);
            for b in blocks {
                assert!(b.pos.x.abs() + b.size.x / 2. <= 4.);
                assert!(b.pos.z - b.size.z / 2. >= -1. && b.pos.z + b.size.z / 2. <= 17.);
            }
        }
    }
}
