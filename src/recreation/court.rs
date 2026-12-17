//! First to five. A flight stores its launch and landing in centimetres; both
//! hit detection and rendering sample the same 30 Hz trajectory.
use super::*;

const PHASE: usize = 0;
const TIME: usize = 1;
const LENGTH: usize = 2;
const X: usize = 3;
const Y: usize = 4;
const Z: usize = 5;
const TARGET: usize = 6;
const DEPTH: usize = 7;
const RIVAL: usize = 8;
const SWING: usize = 9;
const US: usize = 10;
const THEM: usize = 11;
const RETURNS: usize = 12;
const SCORE: usize = 13;
const MOVING: usize = 14;
const RESULT: usize = 15;

const SERVE: i32 = 0;
const AWAY: i32 = 1;
const BACK: i32 = 2;
const SET: i32 = 3;
const BOUNCE: i32 = 18;

fn launch(p: &mut Play, phase: i32, from: Pos, x: i32, z: i32, ticks: i32) {
    p.v[PHASE] = phase;
    p.v[TIME] = 0;
    p.v[LENGTH] = ticks;
    p.v[X] = (from.x * 100.).round() as i32;
    p.v[Y] = (from.y * 100.).round() as i32;
    p.v[Z] = (from.z * 100.).round() as i32;
    p.v[TARGET] = x;
    p.v[DEPTH] = z;
}

fn ball(s: Sport, p: &Play) -> Pos {
    let v = &p.v;
    if v[PHASE] == SERVE {
        return Pos::new(
            p.x + 0.44,
            1.32 + 0.12 * (p.age as f32 * 0.18).sin(),
            p.z + 0.46,
        );
    }
    let x = v[TARGET] as f32 / 100.;
    let z = v[DEPTH] as f32 / 100.;
    let after = v[TIME] - v[LENGTH];
    if after > 0 {
        // Only tennis stays live after the first bounce.
        let t = after as f32 / BOUNCE as f32;
        let dir = if v[PHASE] == BACK { -1. } else { 1. };
        return Pos::new(x, 0.14 + 4.6 * t * (1. - t), z + dir * 2.2 * t);
    }
    let t = v[TIME] as f32 / v[LENGTH] as f32;
    let arc = if s == Sport::Tennis {
        2.
    } else if v[PHASE] == SET {
        3.
    } else {
        3.65
    };
    let lerp = |start: i32, end: f32| start as f32 / 100. * (1. - t) + end * t;
    Pos::new(
        lerp(v[X], x),
        lerp(v[Y], 0.14) + 4. * arc * t * (1. - t),
        lerp(v[Z], z),
    )
}

fn ready(s: Sport, p: &Play, b: Pos) -> bool {
    let reach = if s == Sport::Tennis { 1.65 } else { 1.35 };
    if p.v[SWING] > 0 || b.dist(Pos::new(p.x, 0., p.z)) > reach {
        return false;
    }
    let left = p.v[LENGTH] - p.v[TIME];
    match p.v[PHASE] {
        SET => (4..=12).contains(&left),
        BACK if s == Sport::Tennis => (-17..=9).contains(&left) && b.y > 0.22,
        BACK => (1..=10).contains(&left),
        _ => false,
    }
}

fn point(p: &mut Play, won: bool) {
    p.v[if won { US } else { THEM }] += 1;
    if won {
        p.v[SCORE] += 5;
    }
    p.best = p.best.max(p.v[SCORE]);
    p.v[RESULT] = if won { 1 } else { -1 };
    p.v[PHASE] = SERVE;
    p.v[RETURNS] = 0;
    p.v[SWING] = 0;
    p.x = 0.;
    p.z = 0.;
}

pub(super) fn step(s: Sport, p: &mut Play, input: Input) {
    let tennis = s == Sport::Tennis;
    let aim = (input.turn + input.strafe).clamp(-1., 1.);
    let hit = input.action == 'f';
    let phase = p.v[PHASE];
    let target = if phase == AWAY { p.v[TARGET] } else { 0 };
    // A defender can chase faster than they can recover to centre. Switching
    // corners on a quick drive beats them; a slow serve gives them time.
    let speed = if phase == AWAY { 8 } else { 4 };
    let dx = (target - p.v[RIVAL]).clamp(-speed, speed);
    p.v[RIVAL] += dx;
    p.v[MOVING] = dx;
    p.v[SWING] = (p.v[SWING] - 1).max(0);
    if phase == SERVE {
        if hit {
            if p.v[US] == 5 || p.v[THEM] == 5 {
                p.v = [0; 24];
            }
            p.v[RESULT] = 0;
            let b = ball(s, p);
            launch(p, AWAY, b, (aim * 350.) as i32, 1450, 50);
            p.v[SWING] = 10;
        }
        return;
    }
    p.x = (p.x + aim * 0.19).clamp(-4.5, 4.5);
    p.z = (p.z + input.forward.clamp(-1., 1.) * 0.17).clamp(-0.6, 5.5);
    p.v[TIME] += 1;
    let b = ball(s, p);
    let left = p.v[LENGTH] - p.v[TIME];
    if phase == AWAY {
        let contact = if tennis { -6 } else { 4 };
        if left == contact && (p.v[RIVAL] as f32 / 100. - b.x).abs() <= 1.05 {
            let n = p.v[RETURNS] + p.v[US] + p.v[THEM];
            let x = [-210, 310, -340, 120, 350, -80][n as usize % 6];
            let z = if n % 3 == 2 { 480 } else { 260 };
            let ticks = 54 - (p.v[RETURNS] * 2).min(14);
            launch(p, BACK, b, x, z, ticks);
            return;
        }
    } else if hit && p.v[SWING] == 0 {
        let contact = ready(s, p, b);
        p.v[SWING] = 12;
        if contact {
            if !tennis && phase == BACK {
                // A dig floats forward. Get under it, then time the spike.
                launch(
                    p,
                    SET,
                    b,
                    (b.x * 100.) as i32,
                    ((b.z + 1.7).min(5.5) * 100.) as i32,
                    37,
                );
            } else {
                let clean = if tennis {
                    (-12..=-4).contains(&left)
                } else {
                    (8..=12).contains(&left)
                };
                p.v[RETURNS] += 1;
                p.v[SCORE] += if clean { 2 } else { 1 };
                p.best = p.best.max(p.v[SCORE]);
                let ticks = if !clean {
                    49
                } else if tennis {
                    29
                } else {
                    28
                };
                launch(p, AWAY, b, (aim * 405.) as i32, 1450, ticks);
            }
            return;
        }
    }
    if left <= if tennis { -BOUNCE } else { 0 } {
        point(p, phase == AWAY);
    }
}

pub(super) fn hint(s: Sport, p: &Play) -> String {
    let v = &p.v;
    let cue = match v[PHASE] {
        SERVE if v[US] == 5 => "Won! F rematch",
        SERVE if v[THEM] == 5 => "Lost! F rematch",
        SERVE if v[RESULT] > 0 => "Your point! F serve",
        SERVE if v[RESULT] < 0 => "Their point! F serve",
        SERVE => "First to 5 · A/D + F serve",
        AWAY => "WASD move · A/D + F aim",
        SET if ready(s, p, ball(s, p)) => "A/D + F SPIKE!",
        SET => "Move under set · F spike high",
        _ if ready(s, p, ball(s, p)) && s == Sport::Tennis => "A/D + F SWING!",
        _ if ready(s, p, ball(s, p)) => "F DIG!",
        _ if s == Sport::Tennis => "WASD to mark · F after bounce",
        _ => "WASD to mark · F dig before drop",
    };
    format!("{}-{} · {} pts · {cue}", v[US], v[THEM], v[SCORE])
}

fn racket(out: &mut Vec<Block>, feet: Pos, direction: f32, swing: f32) {
    let x = feet.x + direction * (0.54 - swing * 0.85);
    let z = feet.z + direction * (0.24 + swing * 0.68);
    let y = feet.y + 0.92 + swing * 0.35;
    out.push(Block::new(Pos::new(x, y, z), 0.07, 0.51, 0.07, 0x29354b));
    out.push(
        Block::new(Pos::new(x, y + 0.43, z), 0.43, 0.54, 0.065, 0xff6747).shaped(Shape::Bevel),
    );
    out.push(
        Block::new(Pos::new(x, y + 0.43, z), 0.33, 0.44, 0.075, 0xd3f6ec).shaped(Shape::Bevel),
    );
}

pub(super) fn draw(s: Sport, p: Option<&Play>, out: &mut Vec<Block>) {
    let tennis = s == Sport::Tennis;
    let line = if tennis { 0xf4fff6 } else { 0x196394 };
    let top = if tennis { 1. } else { 2.25 };
    let mut slab =
        |x, y, z, w, h, d, color| out.push(Block::new(Pos::new(x, y, z), w, h, d, color));
    slab(
        0.,
        -0.04,
        8.5,
        12.,
        0.1,
        21.,
        if tennis { 0x227760 } else { 0xe2ba76 },
    );
    slab(
        0.,
        0.018,
        8.5,
        9.,
        0.016,
        17.,
        if tennis { 0x2877a5 } else { 0xf1d494 },
    );
    for side in [-1., 1.] {
        slab(4.5 * side, 0.035, 8.5, 0.09, 0.016, 17., line);
        slab(0., 0.035, 8.5 + 8.5 * side, 9., 0.016, 0.09, line);
        slab(
            0.,
            0.035,
            8.5 + side * if tennis { 5.6 } else { 3. },
            9.,
            0.016,
            0.08,
            line,
        );
        slab(4.86 * side, top / 2., 8.5, 0.14, top, 0.14, 0xf65938);
        if tennis {
            slab(3.7 * side, 0.035, 8.5, 0.07, 0.016, 17., line);
        }
    }
    if tennis {
        slab(0., 0.035, 8.5, 0.07, 0.016, 11.2, line);
    }
    slab(0., top, 8.5, 9.8, 0.075, 0.07, 0xffffff);
    for i in 1..=4 {
        slab(0., top - i as f32 * 0.2, 8.5, 9.72, 0.022, 0.022, 0x263b50);
    }
    for i in -11..=11 {
        slab(i as f32 * 0.41, top - 0.4, 8.5, 0.022, 0.8, 0.022, 0x263b50);
    }
    let idle = Play::default();
    let state = p.unwrap_or(&idle);
    let v = &state.v;
    let b = ball(s, state);
    if matches!(v[PHASE], BACK | SET) {
        let color = if ready(s, state, b) {
            0x5ffa80
        } else {
            0xff623c
        };
        for sign in [-1., 1.] {
            let x = v[TARGET] as f32 / 100.;
            let z = v[DEPTH] as f32 / 100.;
            slab(x + sign * 0.57, 0.06, z, 0.09, 0.02, 1.18, color);
            slab(x, 0.06, z + sign * 0.57, 1.18, 0.02, 0.09, color);
        }
    }
    let follow = if v[PHASE] == BACK {
        (1. - v[TIME] as f32 / 10.).max(0.)
    } else {
        0.
    };
    let jump = if !tennis && v[PHASE] == AWAY {
        (1. - (v[LENGTH] - v[TIME] - 4).abs() as f32 / 8.).max(0.) * 0.35
    } else if !tennis {
        follow * 0.35
    } else {
        0.
    };
    let rival = Pos::new(
        v[RIVAL] as f32 / 100.,
        0.04 + jump,
        if tennis { 15.7 } else { 13.35 },
    );
    crate::people::person(
        out,
        rival,
        std::f32::consts::PI,
        if tennis { 24 } else { 25 },
        state.age as f32 * 0.43,
        v[MOVING] != 0,
        true,
    );
    if tennis {
        racket(out, rival, -1., follow);
        if p.is_some() {
            racket(
                out,
                Pos::new(state.x, state.y, state.z),
                1.,
                v[SWING] as f32 / 12.,
            );
        }
    }
    out.push(Block::new(Pos::new(b.x, 0.08, b.z), 0.38, 0.016, 0.38, 0x394655).shaped(Shape::Drum));
    let d = if tennis { 0.28 } else { 0.42 };
    out.push(Block::new(b, d, d, d, if tennis { 0xedff27 } else { 0xfffcf1 }).shaped(Shape::Bevel));
    if !tennis {
        let mut band = Block::new(b, d + 0.01, 0.12, d + 0.01, 0xff7331).shaped(Shape::Bevel);
        band.roll = state.age as f32 * 0.21;
        out.push(band);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(s: Sport, p: &mut Play, ticks: usize, turn: f32, forward: f32, hit: bool) {
        for _ in 0..ticks {
            step(
                s,
                p,
                Input {
                    turn,
                    forward,
                    action: if hit { 'f' } else { '\0' },
                    ..Input::default()
                },
            );
            p.age += 1;
        }
    }

    #[test]
    fn tennis_clean_crosscourt_winner_after_one_bounce() {
        let s = Sport::Tennis;
        let mut p = Play::default();
        play(s, &mut p, 1, 0., 0., true);
        play(s, &mut p, 56, 0., 0., false);
        assert_eq!(p.v[PHASE], BACK);
        play(s, &mut p, 11, -1., 1., false);
        play(s, &mut p, 43, 0., 0., false);
        assert!(ball(s, &p).y < 0.2);
        play(s, &mut p, 6, 0., 0., false);
        assert!(ball(s, &p).y > 1.);
        play(s, &mut p, 1, 1., 0., true);
        assert_eq!(p.v[PHASE], AWAY);
        play(s, &mut p, 47, 0., 0., false);
        assert_eq!((p.v[US], p.best), (1, 7));
    }

    #[test]
    fn volleyball_needs_a_dig_then_a_timed_spike() {
        let s = Sport::Volleyball;
        let mut p = Play::default();
        play(s, &mut p, 1, 0., 0., true);
        play(s, &mut p, 46, 0., 0., false);
        play(s, &mut p, 10, -1., 1., false);
        play(s, &mut p, 11, 0., 1., false);
        play(s, &mut p, 27, 0., 0., false);
        play(s, &mut p, 1, 0., 0., true);
        assert_eq!((p.v[PHASE], p.best), (SET, 0));
        play(s, &mut p, 8, 0., 1., false);
        play(s, &mut p, 19, 0., 0., false);
        play(s, &mut p, 1, 1., 0., true);
        assert_eq!(p.v[PHASE], AWAY);
        play(s, &mut p, 28, 0., 0., false);
        assert_eq!((p.v[US], p.best), (1, 7));
    }

    #[test]
    fn unattended_serves_lose_and_rematch_keeps_record() {
        for s in [Sport::Tennis, Sport::Volleyball] {
            let mut p = Play {
                best: 18,
                ..Play::default()
            };
            for _ in 0..5 {
                play(s, &mut p, 1, 0., 0., true);
                play(s, &mut p, 150, 0., 0., false);
            }
            assert_eq!(p.v[THEM], 5);
            play(s, &mut p, 1, 0., 0., true);
            assert_eq!((p.v[THEM], p.best), (0, 18));
        }
    }
}
