//! Head Creek: cast into a moving shoal, strike on the dip, then fight the run.
use super::*;
const PHASE: usize = 0;
const SIDE: usize = 1;
const RANGE: usize = 2;
const TIME: usize = 3;
const SIZE: usize = 4;
const TENSION: usize = 5;
const AIM: i32 = 0;
const CAST: i32 = 1;
const BITE: i32 = 2;
const FIGHT: i32 = 3;
const LANDED: i32 = 4;
const LOST: i32 = 5;

fn shoal(age: i32) -> i32 {
    ((age % 240 - 120).abs() - 60) * 6
}
fn pull(t: i32) -> i32 {
    if t % 48 < 20 { 2 } else { -1 }
}
pub(super) fn step(_: Sport, p: &mut Play, input: Input) {
    let fire = input.action == 'f';
    let v = &mut p.v;
    v[TIME] += 1;
    match v[PHASE] {
        AIM => {
            v[SIDE] = (v[SIDE] + ((input.turn + input.strafe) * 12.) as i32).clamp(-420, 420);
            v[RANGE] = 700 + (p.age % 120 - 60).abs() * 16;
            if fire {
                v[PHASE] = CAST;
                v[TIME] = 0;
            }
        }
        CAST if v[TIME] >= 30 => {
            let error = (shoal(p.age) - v[SIDE]).abs() + (1200 - v[RANGE]).abs();
            v[SIZE] = (85 - error / 5).max(0);
            v[PHASE] = if error <= 240 { BITE } else { LOST };
            v[TIME] = 0;
        }
        BITE => {
            if fire && (12..30).contains(&v[TIME]) {
                v[PHASE] = FIGHT;
                v[TENSION] = 45;
                v[TIME] = 0;
            } else if fire || v[TIME] >= 30 {
                v[PHASE] = LOST;
            }
        }
        FIGHT => {
            let reel = input.forward > 0.25;
            v[TENSION] += pull(v[TIME]) + if reel { 2 } else { -2 };
            v[RANGE] += if reel { -16 } else { 4 };
            if !(1..100).contains(&v[TENSION]) || v[RANGE] > 2000 {
                v[PHASE] = LOST;
            } else if v[RANGE] <= 180 {
                v[PHASE] = LANDED;
                p.best = p.best.max(v[SIZE]);
            }
        }
        LANDED | LOST if fire => *v = [0; 24],
        _ => {}
    }
}
pub(super) fn hint(_: Sport, p: &Play) -> String {
    let v = &p.v;
    match v[PHASE] {
        AIM => format!("A/D lead shoal · F cast {:.1}/12m", v[RANGE] as f32 / 100.),
        CAST => "Casting…".into(),
        BITE if v[TIME] < 12 => "Nibble · wait for dip".into(),
        BITE => "DIP! F hook".into(),
        FIGHT => format!(
            "W reel · keep tension 1–99: {} · {:.1}m",
            v[TENSION],
            v[RANGE] as f32 / 100.
        ),
        LANDED => format!("Silverfin {} cm! · F again", v[SIZE]),
        _ => "Got away · F retry".into(),
    }
}
fn beam(out: &mut Vec<Block>, a: Pos, b: Pos, w: f32, color: u32) {
    let (dx, dy, dz) = (b.x - a.x, b.y - a.y, b.z - a.z);
    let mut part = Block::new(
        Pos::new(a.x + dx / 2., a.y + dy / 2., a.z + dz / 2.),
        w,
        w,
        dx.hypot(dz).hypot(dy),
        color,
    );
    part.yaw = dx.atan2(dz);
    part.pitch = dy.atan2(dx.hypot(dz));
    out.push(part);
}
pub(super) fn draw(_: Sport, play: Option<&Play>, out: &mut Vec<Block>) {
    let idle = Play::default();
    let p = play.unwrap_or(&idle);
    let v = &p.v;
    let mut add = |x, y, z, w, h, d, c| out.push(Block::new(Pos::new(x, y, z), w, h, d, c));
    for i in 0..6 {
        add(0., 0.02, i as f32 * 0.4 - 1., 3., 0.06, 0.38, 0xb57c4d);
    }
    add(-1., 0.32, 0., 0.7, 0.54, 0.5, 0x168b98);
    add(-1., 0.62, 0., 0.75, 0.1, 0.54, 0xffffff);
    let wave = (p.age as f32 * 0.24).sin();
    let tip = Pos::new(0.45, 2.45 + 0.18 * wave, 2.35);
    beam(out, Pos::new(0.4, 1., 0.4), tip, 0.075, 0xf69936);
    let mut target = Pos::new(v[SIDE] as f32 / 100., -0.13, v[RANGE] as f32 / 100.);
    if v[PHASE] <= CAST {
        for side in [-1., 1.] {
            out.push(Block::new(
                Pos::new(shoal(p.age) as f32 / 100. + side, 0.03, 12.),
                0.23,
                0.36,
                1.25,
                0x8cfce5,
            ));
        }
    }
    if play.is_none() {
        return;
    }
    match v[PHASE] {
        AIM => {
            out.push(Block::new(target, 0.85, 0.18, 0.85, 0xffc654).shaped(Shape::Drum));
            return;
        }
        CAST => {
            let t = v[TIME] as f32 / 30.;
            target.x *= t;
            target.y += 2.6 * (1. - t) + 9. * t * (1. - t);
            target.z = 2. + (target.z - 2.) * t;
        }
        BITE if v[TIME] >= 12 => target.y -= 0.35,
        FIGHT => {
            target.x = target.x * target.z / 14. + wave;
            target.y += 0.18 * wave;
        }
        LANDED => target = Pos::new(0.45, 1.32, 2.2),
        LOST => return,
        _ => {}
    }
    beam(out, tip, target, 0.028, 0xe7faff);
    out.push(Block::new(target, 0.25, 0.57, 0.25, 0xff493b).shaped(Shape::Drum));
    if matches!(v[PHASE], FIGHT | LANDED) {
        let length = v[SIZE] as f32 / 100.;
        let mut fish = Block::new(target, length, 0.28, 0.18, 0x67dbc9).shaped(Shape::Bevel);
        fish.roll = wave * 0.48;
        out.push(fish);
        out.push(Block::new(
            Pos::new(target.x - length / 2., target.y - wave * 0.14, target.z),
            0.16,
            0.3,
            0.1,
            0xffac51,
        ));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timed_hook_and_pulsed_reeling_land_a_record() {
        let mut p = Play {
            age: 29,
            ..Default::default()
        };
        let tick = |p: &mut Play, action, forward| {
            step(
                Sport::Fishing,
                p,
                Input {
                    action,
                    forward,
                    ..Default::default()
                },
            );
            p.age += 1;
        };
        tick(&mut p, 'f', 0.);
        for _ in 0..41 {
            tick(&mut p, '\0', 0.);
        }
        let mut early = p;
        early.v[TIME] = 0;
        tick(&mut early, 'f', 0.);
        assert_eq!(early.v[PHASE], LOST);
        tick(&mut p, 'f', 0.);
        assert_eq!(p.v[PHASE], FIGHT);
        let mut greedy = p;
        for _ in 0..300 {
            tick(&mut greedy, '\0', 1.);
            let reel = if p.v[TENSION] < 55 { 1. } else { 0. };
            tick(&mut p, '\0', reel);
        }
        assert_eq!(greedy.v[PHASE], LOST);
        assert_eq!(p.v[PHASE], LANDED);
        assert!(p.best > 75);
    }
}
