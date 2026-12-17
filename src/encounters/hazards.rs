//! A family of ducks walks across Meridian. Rain on Ridge backs up a
//! kerb drain; the opposite lane stays dry enough to drive around it.
use super::*;
use std::f32::consts::{FRAC_PI_2, PI};

const CROSS: &str = "service/enc/crossing";
const DRAIN: &str = "service/enc/drain";
const PERIOD: u64 = 75 * 30;
const Z: f32 = 203.;
const X: f32 = 356.;
const KERB: f32 = -5.;

fn crossing(t: u64) -> bool {
    t % PERIOD < 600
}
fn flooded(g: &Game) -> bool {
    !g.changes.contains_key(DRAIN) && crate::env::wet(g.tick, X, KERB) >= 0.55
}

pub(super) fn advance(g: &mut Game) {
    if !crossing(g.tick) || g.tick.is_multiple_of(PERIOD) {
        g.changes.remove(CROSS);
    }
    if crate::env::wet(g.tick, X, KERB) < 0.55 {
        g.changes.remove(DRAIN);
    } else if !g.changes.contains_key(DRAIN) {
        for car in &mut g.cars {
            if !car.traffic
                && (car.pos.x - X).abs() < 4.
                && (-5.5..-0.5).contains(&car.pos.z)
                && (car.pos.y - world::height(car.pos.x, car.pos.z)).abs() < 1.
            {
                car.speed *= 0.97;
            }
        }
    }
}

fn action(g: &Game, i: usize) -> Option<(&'static str, &'static str, i32)> {
    let p = &g.players[i];
    if p.car.is_some() {
        return None;
    }
    if crossing(g.tick)
        && !g.changes.contains_key(CROSS)
        && (p.pos.z - Z).abs() < 3.
        && near(p.pos, ground(5.8, Z), 2.5)
    {
        return Some((CROSS, "Switch on duck crossing lights", 25));
    }
    if (p.pos.x - X).abs() < 3. && flooded(g) && near(p.pos, ground(X, KERB), 2.5) {
        return Some((DRAIN, "Clear leaves from storm drain", 40));
    }
    None
}

pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    if let Some((_, title, cash)) = action(g, i) {
        return Some(format!("E {title} · ${cash}"));
    }
    let p = g.players[i].pos;
    if crossing(g.tick) && (p.z - Z).abs() < 25. && near(p, ground(0., Z), 25.) {
        return Some(
            if g.changes.contains_key(CROSS) {
                "Ducks crossing · yield at lights"
            } else {
                "Ducks crossing · walk to east beacon · $25"
            }
            .into(),
        );
    }
    if flooded(g) && (p.x - X).abs() < 25. && near(p, ground(X, KERB), 25.) {
        return Some("Flooded lane · pass north or clear south drain on foot · $40".into());
    }
    None
}

pub(super) fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    if input.action != 'e' {
        return false;
    }
    let Some((key, title, cash)) = action(g, i) else {
        return false;
    };
    g.changes.insert(key.into(), 1);
    award(g, i, cash, title);
    true
}

fn duck(out: &mut Vec<Block>, p: Pos, yaw: f32, adult: bool) {
    let s: f32 = if adult { 1. } else { 0.65 };
    let mut part = |y, z, w, h, d, color| {
        out.push(
            Block::part(
                p,
                Pos::new(0., s * y, s * z),
                Pos::new(s * w, s * h, s * d),
                color,
                yaw,
                0.,
                0.,
            )
            .shaped(Shape::Bevel),
        )
    };
    part(0.09, 0., 0.23, 0.18, 0.22, 0xff872b);
    part(
        0.29,
        0.,
        0.42,
        0.36,
        0.68,
        if adult { 0xaf8053 } else { 0xffdb48 },
    );
    part(
        0.54,
        0.23,
        0.29,
        0.31,
        0.30,
        if adult { 0x13826c } else { 0xffe360 },
    );
    part(0.52, 0.44, 0.19, 0.07, 0.18, 0xff8c15);
}

pub(super) fn blocks(g: &Game, i: usize, out: &mut Vec<Block>) {
    let eye = g.players[i].pos;
    if crossing(g.tick) && eye.dist(Pos::new(0., 0., Z)) < 90. {
        let dir = if (g.tick / PERIOD).is_multiple_of(2) {
            1.
        } else {
            -1.
        };
        let age = (g.tick % PERIOD) as f32;
        for n in 0..5 {
            let x = dir * ((age - 300.) / 38. + 1.5 - n as f32 * 0.75);
            duck(
                out,
                ground(x, Z + 0.22 * (age * PI / 28. + n as f32).sin()),
                dir * FRAC_PI_2,
                n == 0,
            );
        }
        let lamp = ground(5.8, Z);
        let lit = g.changes.contains_key(CROSS) && g.tick % 20 < 10;
        out.push(Block::new(
            Pos::new(lamp.x, lamp.y + 0.8, Z),
            0.10,
            1.6,
            0.10,
            0x465066,
        ));
        out.push(
            Block::new(
                Pos::new(lamp.x, lamp.y + 1.65, Z),
                0.60,
                0.60,
                0.32,
                if lit { 0xffed62 } else { 0xca641a },
            )
            .shaped(Shape::Bevel),
        );
    }
    if eye.dist(Pos::new(X, 0., KERB)) < 90. && flooded(g) {
        for n in -4..=4 {
            let p = ground(X + n as f32 * 0.9, -3.);
            out.push(Block::new(
                Pos::new(p.x, p.y + 0.04, p.z),
                0.91,
                0.06,
                5. - 0.10 * (n * n) as f32,
                0x487995,
            ));
        }
        for n in 0..7 {
            let p = ground(X - 0.6 + n as f32 * 0.2, KERB);
            out.push(
                Block::new(
                    Pos::new(p.x, p.y + 0.15, p.z),
                    0.24,
                    0.21,
                    0.58,
                    if n % 2 == 0 { 0x9d5426 } else { 0xe59437 },
                )
                .shaped(Shape::Bevel),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const E: Input = Input {
        action: 'e',
        forward: 0.,
        turn: 0.,
        strafe: 0.,
        run: false,
        look_yaw: 0.,
        handbrake: false,
    };
    #[test]
    fn pool_follows_local_rain_and_clearing_restores_lane() {
        let mut g = Game {
            players: vec![Player {
                pos: ground(X, KERB),
                ..Default::default()
            }],
            cars: vec![Car {
                pos: ground(X, -3.),
                speed: 12.,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(!ride(&mut g, 0, E));
        g.tick = 2500;
        advance(&mut g);
        let speed = g.cars[0].speed;
        assert!(speed < 12.);
        assert!(ride(&mut g, 0, E));
        advance(&mut g);
        assert_eq!(speed, g.cars[0].speed);
        assert!(!ride(&mut g, 0, E));
        assert_eq!(g.players[0].cash, 40);
        g.tick = 10000;
        advance(&mut g);
        assert!(!g.changes.contains_key(DRAIN));
    }
    #[test]
    fn family_crosses_even_if_ignored_and_lights_reset() {
        let mut g = Game {
            players: vec![Player {
                pos: ground(5.8, Z),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut a = vec![];
        blocks(&g, 0, &mut a);
        g.tick = 300;
        let mut b = vec![];
        blocks(&g, 0, &mut b);
        assert!(a[0].pos.x < b[0].pos.x);
        assert!(ride(&mut g, 0, E));
        assert!(!ride(&mut g, 0, E));
        g.tick = 600;
        advance(&mut g);
        assert!(prompt(&g, 0).is_none());
        g.tick = PERIOD;
        assert!(ride(&mut g, 0, E));
    }
}
