//! Two downhill lines. Distances in metres; velocities in cm/s at 30 Hz.
use super::*;
use std::f32::consts::TAU;

const SPEED: usize = 0;
const LIFT: usize = 1;
const AIR: usize = 2;
const TRICK: usize = 3;
const LEFT: usize = 4;
const PENDING: usize = 5;
const LINE: usize = 6;
const BAIL: usize = 7;
const GRIND: usize = 8;
const BALANCE: usize = 9;
const FINISH: usize = 10;
const HELD: usize = 11;
const INK: u32 = 0x252637;
const MILK: u32 = 0xffefce;

#[derive(Clone, Copy)]
struct Bank {
    x: f32,
    lip: f32,
    run: f32,
    height: f32,
    width: f32,
}
impl Bank {
    fn top(self, x: f32, z: f32) -> f32 {
        if (x - self.x).abs() > self.width / 2. {
            return 0.;
        }
        self.height * (1. - (z - self.lip).abs() / self.run).max(0.)
    }
}

// The street course has pairs of low pyramids; the dirt course has a
// rhythm section and a taller step-up. The same profiles drive the mesh.
fn banks(s: Sport) -> [Bank; 5] {
    let bank = |x, lip, run, height, width| Bank {
        x,
        lip,
        run,
        height,
        width,
    };
    if s == Sport::Skate {
        [
            bank(0., 7., 3., 1.2, 5.),
            bank(6., 5., 2., 0.65, 4.),
            bank(6., 13., 3., 1.45, 4.),
            bank(-5., 21., 3., 1.1, 5.),
            bank(1., 20., 3., 1.55, 5.),
        ]
    } else {
        [
            bank(0., 8., 4., 2.1, 6.),
            bank(-6., 5., 2., 0.9, 4.),
            bank(-6., 11., 2., 0.95, 4.),
            bank(-6., 17., 2., 1.05, 4.),
            bank(2., 20., 4., 2.5, 7.),
        ]
    }
}
fn rail(s: Sport) -> (f32, f32, f32) {
    if s == Sport::Skate {
        (-5., 7., 16.)
    } else {
        (6., 9., 21.)
    }
}
fn accent(s: Sport) -> u32 {
    if s == Sport::Skate {
        0x19e1c2
    } else {
        0xffad23
    }
}
fn clearance(s: Sport) -> f32 {
    if s == Sport::Skate { 0.14 } else { 0.32 }
}
fn duration(trick: i32) -> i32 {
    if trick == 0 {
        0
    } else if trick == 1 {
        12
    } else {
        18
    }
}
fn name(s: Sport, trick: i32) -> &'static str {
    match (s, trick) {
        (Sport::Skate, 1) => "Kickflip",
        (Sport::Skate, _) => "360 shove-it",
        (_, 1) => "Barspin",
        _ => "Tailwhip",
    }
}

pub(super) fn step(s: Sport, p: &mut Play, input: Input) {
    if p.v[FINISH] > 0 {
        p.v[FINISH] -= 1;
        if p.v[FINISH] == 0 {
            *p = Play {
                age: p.age,
                best: p.best,
                ..Play::default()
            };
        }
        return;
    }
    if p.v[BAIL] > 0 {
        p.v[BAIL] -= 1;
        return;
    }
    let skate = s == Sport::Skate;
    let steer = (input.turn + input.strafe).clamp(-1., 1.);
    let tap = input.action == 'f' && p.v[HELD] == 0;
    p.v[HELD] = i32::from(input.action == 'f');
    let ground = |x: f32, z: f32| banks(s).iter().map(|b| b.top(x, z)).fold(0., f32::max);
    let (rx, start, end) = rail(s);
    let riding = p.v[GRIND] != 0;
    let air = p.v[AIR] != 0;
    let max_speed = if skate { 740 } else { 920 };
    if !air && !riding {
        let push = if input.forward > 0. {
            34
        } else if input.forward < 0. {
            -70
        } else {
            -6
        };
        p.v[SPEED] = (p.v[SPEED] + push).clamp(0, max_speed);
    }
    let dz = p.v[SPEED] as f32 / 3000.;
    let mut x = (p.x + steer * dz * if air { 0.38 } else { 0.86 }).clamp(-9., 9.);
    let z = (p.z + dz).min(28.);
    let old = ground(p.x, p.z);
    let mut h = ground(x, z);
    // The tall sides of a bank aren't takeoffs.
    if h > old + 0.22 && (!air || p.y - clearance(s) < h) {
        x = p.x;
        h = ground(x, z);
    }
    let mut y = if air || riding {
        p.y - clearance(s)
    } else {
        old
    };
    let mut bail = false;
    if riding {
        x = rx;
        p.v[GRIND] += 1;
        p.v[BALANCE] += p.v[BALANCE].signum() * 3 + (steer * 11.) as i32;
        p.v[PENDING] += 6;
        bail = p.v[BALANCE].abs() > 100;
        if tap || z > end {
            p.v[GRIND] = 0;
            p.v[AIR] = 1;
            p.v[LIFT] = if tap { 470 } else { 0 };
        }
    } else if air {
        p.v[AIR] += 1;
        if tap && p.v[LEFT] == 0 && p.v[SPEED] >= 200 {
            p.v[TRICK] = if steer.abs() < 0.3 {
                1
            } else if steer > 0. {
                2
            } else {
                -2
            };
            p.v[LEFT] = duration(p.v[TRICK]);
        }
        if p.v[LEFT] > 0 {
            p.v[LEFT] -= 1;
            if p.v[LEFT] == 0 {
                p.v[PENDING] += if p.v[TRICK] == 1 { 100 } else { 190 };
            }
        }
    } else {
        let crest = banks(s)
            .iter()
            .find(|b| b.top(x, z) > 0. && p.z < b.lip && z >= b.lip)
            .copied();
        let pop = old > 0.
            && banks(s)
                .iter()
                .any(|b| b.top(p.x, p.z) > 0. && (b.lip - p.z).abs() < 0.85);
        if tap || (crest.is_some() && p.v[SPEED] >= 350) || h < old - 0.22 {
            p.v[AIR] = 1;
            p.v[TRICK] = 0;
            p.v[LIFT] = if tap {
                if pop { 670 } else { 460 }
            } else if let Some(b) = crest {
                y = b.height;
                (p.v[SPEED] as f32 * b.height / b.run) as i32
            } else {
                0
            };
            if pop && tap && p.v[SPEED] >= 350 {
                p.v[PENDING] = 75;
            }
        } else {
            y = h;
        }
    }
    if p.v[AIR] > 0 {
        let prev = y;
        y += p.v[LIFT] as f32 / 3000.;
        p.v[LIFT] -= 54;
        let lock = p.v[SPEED] >= 200
            && (start..=end).contains(&z)
            && (x - rx).abs() < 0.55
            && prev >= 0.55
            && y <= 0.55;
        if lock || y <= h {
            bail |= p.v[LEFT] > 0;
            p.v[AIR] = 0;
            p.v[LIFT] = 0;
            if lock && !bail {
                p.v[GRIND] = 1;
                p.v[BALANCE] = if x < rx { -12 } else { 12 };
                x = rx;
                y = 0.55;
            } else {
                y = h;
            }
        }
    }
    if bail {
        p.v[BAIL] = 24;
        p.v[AIR] = 0;
        p.v[LIFT] = 0;
        p.v[GRIND] = 0;
        p.v[LEFT] = 0;
        p.v[SPEED] = 0;
        p.v[PENDING] = 0;
        p.v[LINE] = 0;
        y = h;
    } else if p.v[AIR] == 0 && p.v[GRIND] == 0 {
        p.v[LINE] += p.v[PENDING];
        p.v[PENDING] = 0;
        p.best = p.best.max(p.v[LINE]);
        if z >= 28. {
            p.v[FINISH] = 36;
        }
    }
    p.x = x;
    p.z = z;
    p.y = y + clearance(s);
    p.yaw = if p.v[GRIND] > 0 { 0. } else { 0.32 * steer };
}

pub(super) fn hint(s: Sport, p: &Play) -> String {
    let title = if s == Sport::Skate {
        "Mint St Skate"
    } else {
        "Ochre BMX"
    };
    let cue = if p.v[FINISH] > 0 {
        "Finish! Next run...".into()
    } else if p.v[BAIL] > 0 {
        "Bail! Finish tricks before landing".into()
    } else if p.v[GRIND] > 0 {
        format!("Grind {:+} A/D balance · F hop off", p.v[BALANCE])
    } else if p.v[LEFT] > 0 {
        format!("{} {}", name(s, p.v[TRICK]), p.v[LEFT])
    } else if p.v[AIR] > 0 {
        format!("F {} · A/D+F {}", name(s, 1), name(s, 2))
    } else {
        "W/S go/brake · A/D carve · F hop at lip / onto rail · F again trick".into()
    };
    format!("{title} {}+{} | {cue}", p.v[LINE], p.v[PENDING])
}

pub(super) fn draw(s: Sport, p: Option<&Play>, out: &mut Vec<Block>) {
    let skate = s == Sport::Skate;
    let paint = accent(s);
    let surface = if skate { 0x828ba2 } else { 0xac6043 };
    let mut slab = |x, y, z, w, h, d, c| out.push(Block::new(Pos::new(x, y, z), w, h, d, c));
    slab(
        0.,
        -0.09,
        13.5,
        20.,
        0.18,
        33.,
        if skate { 0x505873 } else { 0x80412f },
    );
    for side in [-1., 1.] {
        slab(side * 9.7, 0.15, 13.5, 0.5, 0.3, 33., INK);
        slab(side * 9.7, 0.32, 13.5, 0.5, 0.04, 33., paint);
    }
    for i in 0..18 {
        slab(
            i as f32 - 8.5,
            0.01,
            28.,
            1.,
            0.02,
            0.55,
            if i % 2 == 0 { MILK } else { INK },
        );
    }
    let (x, a, b) = rail(s);
    slab(x, 0.49, (a + b) / 2., 0.17, 0.12, b - a, paint);
    for z in [a + 0.2, (a + b) / 2., b - 0.2] {
        slab(x, 0.22, z, 0.14, 0.44, 0.14, INK);
    }
    slab(x, 0.01, a - 2., 1.1, 0.02, 0.24, paint);
    for bank in banks(s) {
        let Bank {
            x,
            lip,
            run,
            height,
            width,
        } = bank;
        for side in [-1., 1.] {
            let angle = -side * height.atan2(run);
            let length = run.hypot(height);
            let center = Pos::new(x, height / 2., lip + side * run / 2.);
            // Offset along the normal so the upper face follows top().
            out.push(Block::part(
                center,
                Pos::new(0., -0.09, 0.),
                Pos::new(width, 0.18, length),
                surface,
                0.,
                angle,
                0.,
            ));
            for edge in [-1., 1.] {
                out.push(Block::part(
                    center,
                    Pos::new(edge * (width / 2. - 0.1), 0.012, 0.),
                    Pos::new(0.18, 0.024, length),
                    MILK,
                    0.,
                    angle,
                    0.,
                ));
            }
        }
        out.push(Block::new(
            Pos::new(x, height, lip),
            width,
            0.07,
            0.23,
            paint,
        ));
        out.push(Block::new(
            Pos::new(x, height * 0.45, lip),
            width,
            0.9 * height,
            0.15,
            INK,
        ));
    }
    let parked = Play {
        x: -2.,
        z: -1.5,
        y: clearance(s),
        ..Play::default()
    };
    vehicle(s, p.unwrap_or(&parked), out);
}

fn vehicle(s: Sport, p: &Play, out: &mut Vec<Block>) {
    let pivot = Pos::new(p.x, p.y, p.z);
    let paint = accent(s);
    let spin = if p.v[LEFT] > 0 {
        TAU * (1. - p.v[LEFT] as f32 / duration(p.v[TRICK]) as f32)
    } else {
        0.
    };
    let flip = if p.v[TRICK] == 1 { spin } else { 0. };
    let whip = if p.v[TRICK] < 0 {
        -spin
    } else if p.v[TRICK] == 2 {
        spin
    } else {
        0.
    };
    let lean = if p.v[GRIND] > 0 {
        p.v[BALANCE] as f32 * 0.006
    } else if p.v[BAIL] > 0 {
        1.2
    } else {
        -p.yaw * 0.55
    };
    let pitch = if p.v[AIR] > 0 {
        p.v[LIFT] as f32 * 0.00055
    } else {
        banks(s)
            .iter()
            .find(|b| b.top(p.x, p.z) > 0.)
            .map_or(0., |b| (b.lip - p.z).signum() * b.height.atan2(b.run))
    };
    let yaw = p.yaw + whip;
    if s == Sport::Skate {
        let deck = |x, y, z, w, h, d, c| {
            Block::part(
                pivot,
                Pos::new(x, y, z),
                Pos::new(w, h, d),
                c,
                yaw,
                pitch,
                lean + flip,
            )
        };
        out.push(deck(0., -0.025, 0., 0.36, 0.055, 1.04, paint).shaped(Shape::Bevel));
        out.push(deck(0., 0.005, 0., 0.31, 0.015, 0.78, INK));
        for z in [-0.33, 0.33] {
            for x in [-0.14, 0.14] {
                let mut wheel = deck(x, -0.095, z, 0.065, 0.09, 0.09, MILK);
                wheel.wheel = true;
                out.push(wheel);
            }
        }
    } else {
        // The frame whips around the fork; the bar spins independently.
        let fork = Block::part(
            pivot,
            Pos::new(0., 0., 0.49),
            Pos::new(0.1, 0.1, 0.1),
            INK,
            p.yaw,
            pitch,
            lean,
        )
        .pos;
        let part = |z, y, w, h, d, c, heading| {
            Block::part(
                fork,
                Pos::new(0., y, z),
                Pos::new(w, h, d),
                c,
                heading,
                pitch,
                lean,
            )
        };
        for z in [0., -0.98] {
            for (w, r, c) in [(0.09, 0.57, INK), (0.095, 0.44, paint), (0.10, 0.36, INK)] {
                let mut wheel = part(
                    z,
                    -0.035,
                    w,
                    r,
                    r,
                    c,
                    if z == 0. { p.yaw + flip } else { yaw },
                );
                wheel.wheel = true;
                out.push(wheel);
            }
        }
        out.push(part(0., 0.34, 0.07, 0.76, 0.07, MILK, p.yaw));
        out.push(part(0., 0.73, 0.79, 0.07, 0.08, paint, p.yaw + flip));
        out.push(part(-0.49, 0., 0.08, 0.08, 0.98, paint, yaw));
        out.push(part(-0.35, 0.31, 0.08, 0.08, 0.7, paint, yaw));
        out.push(part(-0.69, 0.2, 0.08, 0.45, 0.08, MILK, yaw));
        out.push(part(-0.69, 0.44, 0.17, 0.07, 0.26, INK, yaw));
        out.push(part(-0.48, 0., 0.46, 0.06, 0.11, MILK, yaw));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ride(s: Sport, p: &mut Play, action: char) {
        step(
            s,
            p,
            Input {
                forward: 1.,
                action,
                ..Input::default()
            },
        );
        p.age += 1;
    }
    #[test]
    fn crest_trick_scores_only_after_landing_and_survives_restart() {
        for s in [Sport::Skate, Sport::Bmx] {
            let mut p = Play::default();
            for _ in 0..60 {
                if p.v[AIR] > 0 {
                    break;
                }
                ride(s, &mut p, ' ');
            }
            assert!(p.v[AIR] > 0);
            ride(s, &mut p, 'f');
            assert_eq!(p.best, 0);
            for _ in 0..11 {
                ride(s, &mut p, ' ');
            }
            assert_eq!(p.v[PENDING], 100);
            for _ in 0..200 {
                ride(s, &mut p, ' ');
                if p.z == 0. {
                    break;
                }
            }
            assert_eq!((p.best, p.v[LINE], p.z), (100, 0, 0.));
        }
    }
    #[test]
    fn late_trick_bails_instead_of_banking() {
        let mut p = Play {
            y: 0.17,
            ..Play::default()
        };
        p.v[AIR] = 10;
        p.v[LIFT] = -220;
        p.v[SPEED] = 600;
        p.v[LINE] = 90;
        ride(Sport::Skate, &mut p, 'f');
        assert!(p.v[BAIL] > 0);
        assert_eq!(p.v[LINE], 0);
    }
    #[test]
    fn hop_locks_rail_and_early_exit_banks() {
        let mut p = Play {
            x: -5.,
            z: 5.,
            ..Play::default()
        };
        p.v[SPEED] = 700;
        ride(Sport::Skate, &mut p, 'f');
        for _ in 0..29 {
            ride(Sport::Skate, &mut p, ' ');
        }
        assert!(p.v[GRIND] > 0);
        ride(Sport::Skate, &mut p, 'f');
        for _ in 0..24 {
            ride(Sport::Skate, &mut p, ' ');
        }
        assert!(p.best > 0);
    }
}
