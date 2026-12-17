//! Five spots, three darts, and the Slipgate cabinet. All clocks are 30 Hz ticks.
use super::*;
use std::f32::consts::{FRAC_PI_2, TAU};

const SCORE: usize = 0;
const COUNT: usize = 1;
const CLOCK: usize = 2;
const X: usize = 3;
const Y: usize = 4;
const RESULT: usize = 5;
const HITS: usize = 6; // pairs of dart impact coordinates
const DAMAGE: usize = 6; // cabinet only
const PHASE: usize = 7;
const INK: u32 = 0x142034;
const RED: u32 = 0xff4355;
const GOLD: u32 = 0xffcd48;
const ICE: u32 = 0x46ffe4;
const WHITE: u32 = 0xfff4d7;

// Shooter x, distance from baseline, target power.
const SPOTS: [(f32, f32, i32); 5] = [
    (-1.6, 3., 55),
    (2.4, 2., 68),
    (-2.4, 2., 68),
    (1., 0., 80),
    (-1., 0., 80),
];
fn spot(p: &Play) -> (f32, f32, i32) {
    SPOTS[(p.v[COUNT] as usize).min(4)]
}
fn power(p: &Play) -> i32 {
    100 - (p.age * 2 % 200 - 100).abs()
}
fn sway(p: &Play) -> (i32, i32) {
    let t = p.age as f32;
    (
        p.v[X] + (32. * (t * 0.094).cos()) as i32,
        p.v[Y] + (24. * (t * 0.13).sin()) as i32,
    )
}
// Radius in centimetres, value, paint. Outside in for drawing.
const RINGS: [(i32, i32, u32); 5] = [
    (120, 5, RED),
    (93, 10, WHITE),
    (63, 20, 0x14876e),
    (36, 30, INK),
    (15, 50, GOLD),
];
fn points(s: Sport, p: &Play) -> i32 {
    let x = p.v[X];
    let y = p.v[Y];
    if s == Sport::Basketball {
        if x * x + y * y <= 25 * 25 {
            if p.v[COUNT] >= 3 { 3 } else { 2 }
        } else {
            0
        }
    } else {
        RINGS
            .iter()
            .rev()
            .find(|&&(r, _, _)| x * x + y * y <= r * r)
            .map_or(0, |ring| ring.1)
    }
}
fn award(p: &mut Play, n: i32) {
    p.v[RESULT] = n;
    p.v[SCORE] += n;
    p.best = p.best.max(p.v[SCORE]);
}
fn reset(p: &mut Play) {
    p.v = [0; 24];
}
fn lateral(input: Input) -> i32 {
    (input.turn + input.strafe).round().clamp(-1., 1.) as i32
}

pub(super) fn step(s: Sport, p: &mut Play, input: Input) {
    if s == Sport::Arcade {
        return cabinet(p, input);
    }
    let hoops = s == Sport::Basketball;
    let (limit, impact, end) = if hoops { (5, 36, 52) } else { (3, 14, 26) };
    if p.v[CLOCK] > 0 {
        p.v[CLOCK] += 1;
        if p.v[CLOCK] == impact {
            let n = points(s, p);
            award(p, n);
            if !hoops {
                let i = HITS + 2 * p.v[COUNT] as usize;
                p.v[i] = p.v[X];
                p.v[i + 1] = p.v[Y];
            }
        }
        if p.v[CLOCK] < end {
            return;
        }
        p.v[COUNT] += 1;
        p.v[CLOCK] = 0;
        p.v[X] = 0;
        p.v[Y] = 0;
    }
    if p.v[COUNT] == limit {
        if input.action != 'f' {
            return;
        }
        reset(p);
        if hoops {
            (p.x, p.z, _) = spot(p);
            p.v[X] = (100. * p.x) as i32;
        }
        return;
    }
    if hoops {
        let (x, z, target) = spot(p);
        if p.x != x {
            p.v[X] = (100. * x) as i32;
        }
        p.x = x;
        p.z = z;
        p.v[X] = (p.v[X] + 10 * lateral(input)).clamp(-290, 290);
        p.v[Y] = (power(p) - target) * 4;
    } else {
        p.v[X] = (p.v[X] + 5 * lateral(input)).clamp(-120, 120);
        p.v[Y] = (p.v[Y] + 5 * input.forward.round() as i32).clamp(-120, 120);
    }
    if input.action == 'f' {
        if !hoops {
            (p.v[X], p.v[Y]) = sway(p);
        }
        p.v[CLOCK] = 1;
    }
}

// Slide through the opening or spend a short phase charge to cross a wall.
fn gap(p: &Play) -> i32 {
    const ROUTE: [i32; 13] = [-2, 1, -1, 2, 0, 1, -2, 2, -1, 0, -2, 1, 2];
    ROUTE[p.v[COUNT] as usize % ROUTE.len()]
}
fn period(p: &Play) -> i32 {
    (54 - p.v[COUNT] * 2).max(23)
}
fn cabinet(p: &mut Play, input: Input) {
    if p.v[DAMAGE] == 3 {
        if input.action == 'f' {
            reset(p)
        }
        return;
    }
    let dx = lateral(input);
    if p.v[CLOCK] == 0 && p.v[COUNT] == 0 && dx == 0 && input.action != 'f' {
        return;
    }
    p.v[X] = (p.v[X] + dx).clamp(-10, 10);
    p.v[PHASE] = (p.v[PHASE] - 1).max(0);
    if input.action == 'f' && p.v[PHASE] == 0 {
        p.v[PHASE] = 120;
    }
    p.v[CLOCK] += 1;
    if p.v[CLOCK] >= period(p) {
        let n = if (p.v[X] - gap(p) * 5).abs() <= 2 {
            2
        } else if p.v[PHASE] > 108 {
            1
        } else {
            p.v[DAMAGE] += 1;
            0
        };
        award(p, n);
        p.v[COUNT] += 1;
        p.v[CLOCK] = 0;
    }
}

pub(super) fn hint(s: Sport, p: &Play) -> String {
    let score = p.v[SCORE];
    let done = p.v[COUNT];
    let last = p.v[RESULT];
    match s {
        Sport::Arcade if p.v[DAMAGE] == 3 => format!("Slipgate {score} • F retry"),
        Sport::Arcade => {
            let charge = match p.v[PHASE] {
                0 => "F phase".to_owned(),
                109.. => "phasing".to_owned(),
                t => format!("phase {}s", (t + 29) / 30),
            };
            format!(
                "Slipgate {score} • {} lives • A/D dodge red • {charge}",
                3 - p.v[DAMAGE]
            )
        }
        Sport::Basketball if done == 5 => format!("Hoops {score}/12 • F replay"),
        Sport::Basketball if p.v[CLOCK] == 0 => format!(
            "Hoops {}: {score} • A/D aim {:+} • F shoot {}/{}",
            done + 1,
            p.v[X],
            power(p),
            spot(p).2
        ),
        Sport::Basketball if p.v[CLOCK] < 36 => format!("Hoops {score} • in flight"),
        Sport::Basketball => {
            let call = if last > 0 {
                "Swish!"
            } else if p.v[X].abs() > 25 {
                "Wide"
            } else if p.v[Y] < 0 {
                "Short"
            } else {
                "Long"
            };
            format!("Hoops {score} • {call} +{last}")
        }
        _ if done == 3 => format!("Darts {score}/150 • F replay"),
        _ if p.v[CLOCK] == 0 => {
            format!("Dart {}: {score} (+{last}) • WASD aim • F throw", done + 1)
        }
        _ if p.v[CLOCK] < 14 => format!("Darts {score} • in flight"),
        _ => format!("Darts {score} • +{last}"),
    }
}

fn block(x: f32, y: f32, z: f32, w: f32, h: f32, d: f32, color: u32) -> Block {
    Block::new(Pos::new(x, y, z), w, h, d, color)
}
pub(super) fn draw(s: Sport, p: Option<&Play>, out: &mut Vec<Block>) {
    let floor = match s {
        Sport::Basketball => 0xba7546,
        Sport::Darts => 0x285551,
        _ => 0x302047,
    };
    out.push(block(0., 0.015, 5., 8., 0.03, 12., floor));
    let idle = Play::default();
    let active = p.is_some();
    let p = p.unwrap_or(&idle);
    match s {
        Sport::Basketball => court(p, active, out),
        Sport::Darts => board(p, active, out),
        Sport::Arcade => screen(p, out),
        _ => unreachable!(),
    }
}
fn court(p: &Play, active: bool, out: &mut Vec<Block>) {
    out.push(block(0., 0.04, 7.4, 3.6, 0.02, 5.8, 0x205574));
    for side in [-1., 1.] {
        out.push(block(side * 1.8, 0.06, 7.4, 0.09, 0.02, 5.8, WHITE));
        out.push(block(side * 3.75, 0.05, 5., 0.09, 0.02, 11., WHITE));
    }
    out.push(block(0., 0.06, 4.5, 3.6, 0.02, 0.09, WHITE));
    for (x, z, _) in SPOTS {
        out.push(block(x, 0.055, z, 0.72, 0.04, 0.72, GOLD).shaped(Shape::Drum));
    }
    out.push(block(0., 1.9, 10., 0.26, 3.8, 0.26, INK));
    out.push(block(0., 3.58, 9.55, 2.6, 1.48, 0.18, WHITE));
    out.push(block(0., 3.43, 9.44, 1.04, 0.8, 0.04, RED));
    out.push(block(0., 3.43, 9.4, 0.88, 0.64, 0.04, INK));
    for i in 0..12 {
        let a = i as f32 * TAU / 12.;
        let (x, z) = a.sin_cos();
        let mut ring = block(0.42 * x, 3.05, 9. + 0.42 * z, 0.24, 0.08, 0.08, RED);
        ring.yaw = a;
        out.push(ring);
        if i % 2 == 0 {
            out.push(block(
                0.34 * x,
                2.81,
                9. + 0.34 * z,
                0.045,
                0.46,
                0.045,
                WHITE,
            ));
        }
    }
    let mut ball = Pos::new(-1.1, 0.22, 3.);
    if active && p.v[COUNT] < 5 {
        let (x, z, target) = spot(p);
        let dx = p.v[X] as f32 / 100.;
        let dz = p.v[Y] as f32 / 100.;
        if p.v[CLOCK] == 0 {
            out.push(block(dx, 3.05, 8.45, 0.16, 0.16, 0.12, ICE));
            out.push(block(0., 4.56, 9.5, 3., 0.24, 0.16, INK));
            out.push(block(
                target as f32 * 0.03 - 1.5,
                4.56,
                9.38,
                0.36,
                0.24,
                0.1,
                ICE,
            ));
            out.push(block(
                power(p) as f32 * 0.03 - 1.5,
                4.56,
                9.27,
                0.11,
                0.44,
                0.1,
                GOLD,
            ));
            ball = Pos::new(
                x + 0.43,
                0.24 + 1.05 * (p.age as f32 * 0.19).sin().abs(),
                z + 0.42,
            );
        } else {
            let t = p.v[CLOCK] as f32 / 36.;
            // Reflect long shots off the backboard, drop makes through the net.
            let depth = z + (9. + dz - z) * t;
            let depth = if t >= 1. && p.v[RESULT] > 0 {
                9.
            } else {
                9.25 - (depth - 9.25).abs()
            };
            ball = Pos::new(
                x + (dx - x) * t.min(1.),
                (1.85 + 1.2 * t + 7. * t * (1. - t)).max(0.22),
                depth,
            );
        }
    }
    for sign in [-1., 1.] {
        let mut half = block(
            ball.x,
            ball.y + sign * 0.095,
            ball.z,
            0.4,
            0.19,
            0.4,
            0xff7824,
        )
        .shaped(Shape::Dome);
        if sign < 0. {
            half.roll = 2. * FRAC_PI_2;
        }
        out.push(half);
    }
    out.push(Block::new(ball, 0.41, 0.035, 0.41, INK).shaped(Shape::Drum));
}
fn board(p: &Play, active: bool, out: &mut Vec<Block>) {
    out.push(block(0., 2., 7.7, 4., 4., 0.24, INK));
    out.push(block(0., 0.05, 0.55, 3., 0.03, 0.13, GOLD));
    for (i, (radius, _, color)) in RINGS.into_iter().enumerate() {
        let d = radius as f32 / 50.;
        let mut ring =
            block(0., 2.35, 7.52 - i as f32 * 0.055, d, 0.09, d, color).shaped(Shape::Drum);
        ring.pitch = FRAC_PI_2;
        out.push(ring);
    }
    for i in 0..p.v[COUNT] as usize {
        dart(p.v[HITS + i * 2], p.v[HITS + i * 2 + 1], 1., out);
    }
    if active && p.v[COUNT] < 3 {
        if p.v[CLOCK] > 0 {
            dart(p.v[X], p.v[Y], (p.v[CLOCK] as f32 / 14.).min(1.), out);
        } else {
            let (x, y) = sway(p);
            let x = x as f32 / 100.;
            let y = 2.35 + y as f32 / 100.;
            for side in [-0.17, 0.17] {
                out.push(block(x + side, y, 7.02, 0.21, 0.07, 0.07, ICE));
                out.push(block(x, y + side, 7.02, 0.07, 0.21, 0.07, ICE));
            }
        }
    }
}
fn dart(x: i32, y: i32, t: f32, out: &mut Vec<Block>) {
    let x = 0.4 * (1. - t) + x as f32 * t / 100.;
    let y = 1.6 + (0.75 + y as f32 / 100.) * t + 1.7 * t * (1. - t);
    let z = 0.7 + 6.54 * t;
    out.push(block(x, y, z, 0.055, 0.055, 0.68, INK));
    out.push(block(x, y, z - 0.31, 0.14, 0.17, 0.18, 0xff58bd));
}
fn screen(p: &Play, out: &mut Vec<Block>) {
    out.push(block(0., 2.4, 5.6, 5., 4.8, 1.5, 0x542585));
    out.push(block(0., 2.88, 4.8, 4.55, 3.18, 0.16, INK));
    out.push(block(0., 1.12, 4.42, 5., 0.28, 1.04, 0x9246cc));
    out.push(block(-1., 1.47, 4.21, 0.11, 0.48, 0.11, WHITE));
    out.push(block(-1., 1.72, 4.21, 0.28, 0.27, 0.28, RED).shaped(Shape::Bevel));
    for x in [0.85, 1.3] {
        out.push(block(x, 1.29, 4.21, 0.31, 0.14, 0.31, GOLD).shaped(Shape::Drum));
    }
    for i in 0..3 {
        out.push(block(
            (i - 1) as f32 * 0.55,
            4.63,
            4.79,
            0.38,
            0.18,
            0.18,
            if i < 3 - p.v[DAMAGE] { GOLD } else { INK },
        ));
    }
    for i in -2..=2 {
        let x = i as f32 * 0.86;
        out.push(block(x, 2.87, 4.68, 0.035, 2.94, 0.04, 0x44446b));
        if i != gap(p) {
            out.push(block(
                x,
                4.21 - 2.48 * p.v[CLOCK] as f32 / period(p) as f32,
                4.59,
                0.83,
                0.27,
                0.12,
                RED,
            ));
        }
    }
    let x = p.v[X] as f32 * 0.172;
    let tint = if p.v[DAMAGE] == 3 {
        RED
    } else if p.v[PHASE] > 108 {
        WHITE
    } else {
        ICE
    };
    out.push(block(x, 1.69, 4.45, 0.52, 0.21, 0.12, tint));
    out.push(block(x, 1.87, 4.45, 0.2, 0.19, 0.12, tint));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tick(s: Sport, p: &mut Play, turn: f32, fire: bool) {
        step(
            s,
            p,
            Input {
                turn,
                action: if fire { 'f' } else { '\0' },
                ..Input::default()
            },
        );
        p.age += 1;
    }
    #[test]
    fn five_spots_require_alignment_and_timing() {
        let mut p = Play::default();
        let s = Sport::Basketball;
        tick(s, &mut p, 0., false);
        for (i, (_, _, target)) in SPOTS.into_iter().enumerate() {
            for _ in 0..120 {
                let dx = -p.v[X].signum();
                if dx == 0 && (power(&p) - target).abs() <= 1 {
                    break;
                }
                tick(s, &mut p, dx as f32, false);
            }
            tick(s, &mut p, 0., true);
            for _ in 0..51 {
                tick(s, &mut p, 0., false);
            }
            assert_eq!(p.v[COUNT], i as i32 + 1);
        }
        assert_eq!(p.best, 12);
        tick(s, &mut p, 0., true);
        tick(s, &mut p, 0., true);
        for _ in 0..51 {
            tick(s, &mut p, 0., false);
        }
        assert_eq!((p.v[SCORE], p.best), (0, 12));
    }
    #[test]
    fn dart_freezes_at_release_and_scores_once() {
        let mut p = Play::default();
        let s = Sport::Darts;
        tick(s, &mut p, 0., true);
        for _ in 0..12 {
            tick(s, &mut p, 1., true);
        }
        assert_eq!(p.best, 0);
        for _ in 0..13 {
            tick(s, &mut p, -1., false);
        }
        assert_eq!((p.v[HITS], p.v[HITS + 1], p.best), (32, 0, 30));
        for (x, expected) in [(0, 50), (15, 50), (16, 30), (120, 5), (121, 0)] {
            p.v[X] = x;
            assert_eq!(points(s, &p), expected);
        }
    }
    #[test]
    fn slipgate_rewards_steering_and_timed_phase_then_preserves_record() {
        let mut p = Play::default();
        let s = Sport::Arcade;
        for _ in 0..54 {
            tick(s, &mut p, -1., false);
        }
        assert_eq!(p.best, 2);
        for _ in 0..51 {
            tick(s, &mut p, 0., false);
        }
        tick(s, &mut p, 0., true);
        assert_eq!((p.best, p.v[DAMAGE]), (3, 0));
        for _ in 0..160 {
            tick(s, &mut p, 0., false);
        }
        assert_eq!(p.v[DAMAGE], 3);
        tick(s, &mut p, 0., true);
        assert_eq!((p.best, p.v[SCORE], p.v[DAMAGE]), (3, 0, 0));
    }
}
