//! Switchback Park: flying laps around a rounded infield.
use super::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const SPEED: usize = 0; // mm/s
const STEER: usize = 1; // thousandths of full lock
const SPIN: usize = 2; // milliradians
const CLOCK: usize = 3;
const GATE: usize = 4;
const LAST: usize = 5;
const HIT: usize = 6;
const READY: usize = 7;
const PAR: i32 = 18_000; // encode faster times as higher scores
const INNER: f32 = 4.;
const OUTER: f32 = 11.;
const MID: f32 = (INNER + OUTER) / 2.;
const GRID: Pos = Pos {
    x: 6. - MID,
    y: 0.,
    z: 15.,
};
// Clockwise gate centers and heading. Gate 3 doubles as the starting grid.
const GATES: [(f32, f32, f32); 4] = [
    (12.5, 26. + MID, FRAC_PI_2),
    (19. + MID, 15., PI),
    (12.5, 4. - MID, -FRAC_PI_2),
    (GRID.x, GRID.z, 0.),
];

fn constrain(p: &mut Play) {
    // Both walls are offsets of the same rectangle. Even at top speed a
    // single tick travels less than the clearance reserved for the kart.
    let cx = p.x.clamp(6., 19.);
    let cz = p.z.clamp(4., 26.);
    let dx = p.x - cx;
    let dz = p.z - cz;
    let r = dx.hypot(dz);
    let safe = r.clamp(INNER + 1.3, OUTER - 1.3);
    if r != safe {
        p.x = cx + dx * safe / r;
        p.z = cz + dz * safe / r;
        // Glancing contact scrubs less speed than a head-on impact.
        let impact = (dx * p.yaw.sin() + dz * p.yaw.cos()).abs() / r;
        p.v[SPEED] = (p.v[SPEED] as f32 * (0.85 - 0.65 * impact)) as i32;
        p.v[HIT] = 12;
    }
}

fn timing(p: &mut Play, old: Pos) {
    for (i, &(x, z, yaw)) in GATES.iter().enumerate() {
        if (p.x - x).hypot(p.z - z) > 3.5 {
            continue;
        }
        let (s, c) = yaw.sin_cos();
        let before = (old.x - x) * s + (old.z - z) * c;
        let after = (p.x - x) * s + (p.z - z) * c;
        if before < 0. && after >= 0. && i as i32 == p.v[GATE] {
            p.v[GATE] += 1;
            if p.v[GATE] == 4 {
                p.v[LAST] = p.v[CLOCK];
                p.best = p.best.max(PAR - p.v[LAST]);
                p.v[CLOCK] = 0;
                p.v[GATE] = 0;
            }
        } else if before >= 0. && after < 0. && i as i32 + 1 == p.v[GATE] {
            p.v[GATE] -= 1;
        }
    }
}

pub(super) fn step(_: Sport, p: &mut Play, input: Input) {
    if p.v[READY] == 0 || input.action == 'f' {
        p.v = [0; 24];
        p.v[READY] = 1;
        p.x = GRID.x;
        p.z = GRID.z;
        p.y = GRID.y;
        p.yaw = 0.;
        if input.action == 'f' {
            return;
        }
    }
    let gas = input.forward.clamp(-1., 1.);
    let wheel = (input.turn + input.strafe).clamp(-1., 1.);
    let mut speed = p.v[SPEED];
    if input.handbrake || gas == 0. {
        let drag = if input.handbrake { 500 } else { 65 };
        speed -= speed.clamp(-drag, drag);
    } else {
        let accel = if speed as f32 * gas < 0. { 480. } else { 240. };
        speed = (speed + (gas * accel) as i32).clamp(-4000, 15000);
    }
    p.v[SPEED] = speed;
    p.v[STEER] += ((wheel * 1000.) as i32 - p.v[STEER]).clamp(-250, 250);
    p.v[HIT] = (p.v[HIT] - 1).max(0);
    if speed == 0 && p.v[CLOCK] == 0 && p.v[LAST] == 0 {
        return;
    }
    p.v[CLOCK] = p.v[CLOCK].saturating_add(1);
    let old = Pos::new(p.x, p.y, p.z);
    let distance = speed as f32 / 30_000.;
    // Limited lateral grip: lift or brake to tighten the line at speed.
    let curvature = 0.21 / (1. + (speed as f32 / 13000.).powi(2));
    p.yaw = (p.yaw + distance * curvature * p.v[STEER] as f32 / 1000.).rem_euclid(TAU);
    p.x += p.yaw.sin() * distance;
    p.z += p.yaw.cos() * distance;
    p.v[SPIN] = (p.v[SPIN] + (distance / 0.23 * 1000.) as i32).rem_euclid(6283);
    constrain(p);
    timing(p, old);
}

pub(super) fn hint(_: Sport, p: &Play) -> String {
    let mut text = format!(
        "Kart {:.2}s • {}/3 • {} km/h",
        p.v[CLOCK] as f32 / 30.,
        p.v[GATE],
        p.v[SPEED] * 36 / 10000
    );
    if p.v[HIT] > 0 {
        text.push_str(" • BARRIER");
    }
    if p.v[LAST] > 0 {
        text.push_str(&format!(" • last {:.2}s", p.v[LAST] as f32 / 30.));
    }
    text + " • W gas S brake/reverse A/D steer F reset"
}

pub(super) fn record(score: i32) -> String {
    format!("{:.2}s", (PAR - score) as f32 / 30.)
}

const BLACK: u32 = 0x182034;
const RED: u32 = 0xf0423b;
const WHITE: u32 = 0xfff5da;
const GOLD: u32 = 0xffb51a;

fn rails(out: &mut Vec<Block>, r: f32) {
    let mut segment = |x, z, yaw, length, index: i32| {
        let mut b = Block::new(
            Pos::new(x, 0.31, z),
            0.38,
            0.62,
            length,
            if index % 2 == 0 { RED } else { WHITE },
        );
        b.yaw = yaw;
        out.push(b);
    };
    for side in [-1., 1.] {
        for i in 0..10 {
            segment(12.5 + side * (6.5 + r), 5.1 + 2.2 * i as f32, 0., 2.21, i);
        }
        for i in 0..6 {
            segment(
                19. - (i as f32 + 0.5) * 13. / 6.,
                15. + side * (11. + r),
                FRAC_PI_2,
                13. / 6. + 0.01,
                i,
            );
        }
        for end in [-1., 1.] {
            let arc = FRAC_PI_2 / 8.;
            for i in 0..8 {
                let a = (i as f32 + 0.5) * arc;
                segment(
                    12.5 + side * (6.5 + r * a.cos()),
                    15. + end * (11. + r * a.sin()),
                    -side * end * a,
                    2. * (r + 0.2) * (arc / 2.).tan(),
                    i,
                );
            }
        }
    }
}

fn vehicle(out: &mut Vec<Block>, p: Option<&Play>) {
    let (origin, yaw, steer, spin) = match p {
        Some(p) if p.v[READY] != 0 => (
            Pos::new(p.x, 0., p.z),
            p.yaw,
            p.v[STEER] as f32 * 0.00046,
            p.v[SPIN] as f32 / 1000.,
        ),
        _ => (GRID, 0., 0., 0.),
    };
    let part = |x, y, z, w, h, d, color| {
        Block::part(
            origin,
            Pos::new(x, y, z),
            Pos::new(w, h, d),
            color,
            yaw,
            0.,
            0.,
        )
    };
    out.push(part(0., 0.21, 0., 1.03, 0.18, 1.85, BLACK).shaped(Shape::Bevel));
    out.push(part(0., 0.42, 0.62, 0.74, 0.33, 0.68, GOLD).shaped(Shape::Bevel));
    out.push(part(0., 0.59, 0.62, 0.16, 0.03, 0.6, BLACK));
    out.push(part(0., 0.58, -0.38, 0.74, 0.64, 0.16, BLACK).shaped(Shape::Bevel));
    out.push(part(0., 0.32, -0.86, 1.2, 0.18, 0.2, GOLD));
    out.push(part(0., 0.49, -0.68, 0.67, 0.3, 0.38, RED).shaped(Shape::Bevel));
    for side in [-1., 1.] {
        out.push(part(side * 0.57, 0.35, 0., 0.32, 0.28, 0.68, GOLD).shaped(Shape::Bevel));
        for z in [-0.62, 0.62] {
            let mut tire = part(side * 0.6, 0.23, z, 0.26, 0.46, 0.46, BLACK);
            if z > 0. {
                tire.yaw += steer;
            }
            tire.pitch = -spin;
            tire.wheel = true;
            out.push(tire);
            out.push(Block::part(
                tire.pos,
                Pos::new(side * 0.135, 0., 0.),
                Pos::new(0.025, 0.31, 0.07),
                WHITE,
                tire.yaw,
                tire.pitch,
                0.,
            ));
        }
    }
}

pub(super) fn draw(_: Sport, p: Option<&Play>, out: &mut Vec<Block>) {
    out.push(Block::new(
        Pos::new(12.5, -0.07, 15.),
        37.,
        0.16,
        46.,
        0x414956,
    ));
    out.push(
        Block::new(Pos::new(12.5, 0.04, 15.), 20.8, 0.06, 29.8, 0x318869).shaped(Shape::Bevel),
    );
    rails(out, INNER);
    rails(out, OUTER);
    for (i, &(x, z, yaw)) in GATES.iter().enumerate() {
        let center = Pos::new(x, 0.03, z);
        let color = if p.is_some_and(|p| p.v[GATE] == i as i32) {
            0x3dffca
        } else {
            GOLD
        };
        for side in [-1., 1.] {
            let mut arrow = Block::part(
                center,
                Pos::new(side * 0.48, 0., 1.5),
                Pos::new(0.22, 0.03, 1.5),
                color,
                yaw,
                0.,
                0.,
            );
            arrow.yaw -= side * 0.75;
            out.push(arrow);
            out.push(Block::part(
                center,
                Pos::new(side * 3.5, 0.95, 0.),
                Pos::new(0.24, 1.9, 0.24),
                color,
                yaw,
                0.,
                0.,
            ));
        }
        if i == 3 {
            for col in 0..14 {
                for row in 0..2 {
                    out.push(Block::new(
                        Pos::new(
                            x - 3.25 + col as f32 * 0.5,
                            0.03,
                            z - 0.25 + row as f32 * 0.5,
                        ),
                        0.5,
                        0.03,
                        0.5,
                        if (col + row) % 2 == 0 { WHITE } else { BLACK },
                    ));
                }
            }
        } else {
            out.push(Block::part(
                center,
                Pos::default(),
                Pos::new(6.6, 0.03, 0.14),
                color,
                yaw,
                0.,
                0.,
            ));
        }
    }
    vehicle(out, p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_grid_then_drive_into_outer_wall() {
        let mut p = Play::default();
        step(Sport::Kart, &mut p, Input::default());
        assert_eq!(p.v[CLOCK], 0);
        let mut parked = Vec::new();
        draw(Sport::Kart, None, &mut parked);
        assert_eq!(parked.iter().filter(|b| b.wheel).count(), 4);
        let gas = Input {
            forward: 1.,
            ..Default::default()
        };
        for _ in 0..120 {
            step(Sport::Kart, &mut p, gas);
        }
        assert!(p.z > 26. && (p.x - 6.).hypot(p.z - 26.) < OUTER - 1.);
        assert!(p.v[HIT] > 0 && p.v[SPEED] < 5000);
        assert_eq!(p.best, 0);
    }

    #[test]
    fn steering_rotates_front_wheels_and_changes_line() {
        let mut p = Play::default();
        for _ in 0..18 {
            step(
                Sport::Kart,
                &mut p,
                Input {
                    forward: 1.,
                    strafe: 1.,
                    ..Default::default()
                },
            );
        }
        assert!(p.x > GRID.x && p.z > GRID.z && p.yaw > 0.);
        let mut blocks = Vec::new();
        vehicle(&mut blocks, Some(&p));
        assert_eq!(
            blocks
                .iter()
                .filter(|b| b.wheel && b.yaw > p.yaw && b.pitch != 0.)
                .count(),
            2
        );
    }

    #[test]
    fn require_ordered_crossings_and_keep_fastest_across_reset() {
        let mut p = Play::default();
        let cross = |p: &mut Play, i: usize, dir: f32| {
            let (x, z, yaw) = GATES[i];
            let dx = dir * yaw.sin() * 0.1;
            let dz = dir * yaw.cos() * 0.1;
            p.x = x + dx;
            p.z = z + dz;
            timing(p, Pos::new(x - dx, 0., z - dz));
        };
        p.v[CLOCK] = 30;
        cross(&mut p, 3, 1.);
        cross(&mut p, 0, 1.);
        cross(&mut p, 0, -1.);
        assert_eq!((p.best, p.v[GATE]), (0, 0));
        for ticks in [420, 390, 450] {
            p.v[CLOCK] = ticks;
            for i in 0..4 {
                cross(&mut p, i, 1.);
            }
            assert_eq!((p.v[LAST], p.v[CLOCK]), (ticks, 0));
        }
        step(
            Sport::Kart,
            &mut p,
            Input {
                action: 'f',
                ..Default::default()
            },
        );
        assert_eq!(p.best, PAR - 390);
        assert_eq!(record(p.best), "13.00s");
    }
}
