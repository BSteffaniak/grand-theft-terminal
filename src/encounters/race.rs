//! Ridge lights run with or without entrants. Stop beside the coupe during
//! red to stage; only the car that actually staged can win this green.
use super::*;
use crate::jobs::keys::{SeatKeys, store};
use std::f32::consts::FRAC_PI_2;
const START: f32 = 184.;
const LENGTH: f32 = 100.;
const RED: u64 = 360;
const PERIOD: u64 = 840;
const MEET: &str = "service/enc/race/meet/";
const GRID: &str = "service/enc/race/grid/";
static GRID_KEYS: SeatKeys<String> = SeatKeys::new(|i| format!("{GRID}{i}"));
const COLORS: [u32; 3] = [0xe54638, 0x29adb9, 0xf9b333];
fn rival(t: u64) -> f32 {
    let seconds = (t % PERIOD).saturating_sub(RED) as f32 / 30.;
    START + 2.2 * seconds * seconds
}
fn staged(c: &Car) -> bool {
    near(c.pos, ground(START, -2.4), 1.8)
        && c.yaw.sin() > 0.9
        && c.speed.abs() < 0.6
        && c.lateral.abs() < 0.6
}
fn entry(g: &Game, i: usize) -> Option<(usize, &Car)> {
    let id = g.players[i].car?;
    Some((id, g.cars.get(id)?))
}
pub(super) fn advance(g: &mut Game) {
    let t = g.tick % PERIOD;
    if t == 0 {
        g.changes.retain(|k, _| !k.starts_with(GRID));
    }
    if g.tick.is_multiple_of(5400) {
        g.changes.retain(|k, v| !k.starts_with(MEET) || *v != 7);
    }
    if t > RED + 210 {
        return;
    }
    for i in 0..g.players.len() {
        let key = GRID_KEYS.get(i);
        let Some((id, c)) = entry(g, i) else {
            g.changes.remove(key.as_str());
            continue;
        };
        if t < RED {
            if staged(c) {
                store(g, &key, id as i32);
            } else {
                g.changes.remove(key.as_str());
            }
            continue;
        }
        if g.changes.get(key.as_str()) != Some(&(id as i32)) {
            continue;
        }
        let p = c.pos;
        if p.x < START - 3.
            || !(-5.6..0.5).contains(&p.z)
            || (p.y - world::height(p.x, p.z)).abs() > 1.8
        {
            g.changes.remove(key.as_str());
        } else if rival(t) >= START + LENGTH {
            g.changes.remove(key.as_str());
            g.players[i].say(g.tick, "Coupe won · try the next red");
        } else if p.x >= START + LENGTH {
            g.changes.remove(key.as_str());
            award(g, i, 120, "Ridge sprint won");
        }
    }
}
fn show(n: usize) -> Pos {
    ground(401. + n as f32 * 6., 5.)
}
fn meet(g: &Game, i: usize) -> Option<(usize, i32)> {
    let p = &g.players[i];
    if p.car.is_some() || (p.pos.x - 407.).abs() > 10. {
        return None;
    }
    let seen = g
        .changes
        .get(&format!("{MEET}{i}"))
        .copied()
        .unwrap_or_default();
    (0..3)
        .find(|&n| seen & (1 << n) == 0 && near(p.pos, show(n), 2.9))
        .map(|n| (n, seen))
}
pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    if let Some((_, seen)) = meet(g, i) {
        return Some(format!(
            "Car meet · E admire paint · {}/3 · $55",
            seen.count_ones()
        ));
    }
    let (id, c) = entry(g, i)?;
    let t = g.tick % PERIOD;
    if t < RED && near(c.pos, ground(START, -2.4), 24.) {
        return Some(if staged(c) {
            format!(
                "Hold for green · {}s · 100m east · $120",
                (RED - t).div_ceil(30)
            )
        } else {
            "Sprint $120 · stop facing east beside coupe on red".into()
        });
    }
    (g.changes.get(GRID_KEYS.get(i).as_str()) == Some(&(id as i32))).then(|| {
        format!(
            "GO east · stay right · {:.0}m left · $120",
            (START + LENGTH - c.pos.x).max(0.)
        )
    })
}
pub(super) fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    if input.action != 'e' {
        return false;
    }
    let Some((n, seen)) = meet(g, i) else {
        return false;
    };
    let seen = seen | (1 << n);
    g.changes.insert(format!("{MEET}{i}"), seen);
    if seen == 7 {
        award(g, i, 55, "Car meet collector");
    } else {
        g.players[i].say(
            g.tick,
            format!("Paint {}/3 · see another car for $55", seen.count_ones()),
        );
    }
    true
}
pub(super) fn blocks(g: &Game, i: usize, out: &mut Vec<Block>) {
    let eye = g.players[i].pos;
    if eye.dist(show(1)) < 100. {
        for (n, color) in COLORS.into_iter().enumerate() {
            let p = show(n);
            auto(out, p, FRAC_PI_2, color);
            person(out, ground(p.x, p.z + 1.7), std::f32::consts::PI, color);
        }
    }
    let x = rival(g.tick);
    if x < 372. && eye.dist(Pos::new(x, 0., 2.4)) < 130. {
        auto(out, ground(x, 2.4), FRAC_PI_2, 0xab52ed);
    }
    if eye.dist(Pos::new(START + 50., 0., 0.)) > 165. {
        return;
    }
    let red = g.tick % PERIOD < RED;
    let p = ground(START + 3., -5.6);
    out.push(Block::new(
        Pos::new(p.x, p.y + 1.8, p.z),
        0.22,
        3.6,
        0.22,
        0x253044,
    ));
    for (y, color) in [
        (3.6, if red { 0xff2525 } else { 0x452324 }),
        (3., if red { 0x15382c } else { 0x27ff6a }),
    ] {
        out.push(Block::new(
            Pos::new(p.x, p.y + y, p.z),
            0.45,
            0.55,
            0.55,
            color,
        ));
    }
    for x in [START + 2.2, START + LENGTH] {
        let mut p = ground(x, 0.);
        p.y += 0.055;
        out.push(Block::new(p, 0.32, 0.05, 10., 0xfffbee));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordinary_throttle_launches_against_the_coupe() {
        let mut g = crate::fresh(1);
        g.tick = RED - 2;
        g.players[0].car = Some(2);
        g.players[0].pos = ground(START, -2.4);
        g.cars[2] = Car {
            pos: g.players[0].pos,
            yaw: FRAC_PI_2,
            ..Default::default()
        };
        crate::advance(&mut g, &[Input::default()]);
        assert!(crate::prompt(&g, 0).contains("Hold for green"));
        let throttle = Input {
            forward: 1.,
            ..Default::default()
        };
        crate::advance(&mut g, &[throttle]);
        assert!(crate::prompt(&g, 0).contains("GO east"));
        for _ in 0..30 {
            crate::advance(&mut g, &[throttle]);
        }
        assert!(g.cars[2].pos.x > START + 0.5);
        assert!(rival(g.tick) > START);
        assert!(g.players[0].job.is_empty());
    }

    #[test]
    fn red_can_be_left_and_rejoined_green_pays_once() {
        let mut g = Game {
            players: vec![Player {
                car: Some(0),
                ..Default::default()
            }],
            cars: vec![Car {
                pos: ground(START, -2.4),
                yaw: FRAC_PI_2,
                ..Default::default()
            }],
            ..Default::default()
        };
        advance(&mut g);
        assert_eq!(g.changes.get("service/enc/race/grid/0"), Some(&0));
        g.tick = 10;
        g.cars[0].pos.x -= 10.;
        advance(&mut g);
        assert!(g.changes.is_empty());
        g.tick = RED - 1;
        g.cars[0].pos.x = START;
        advance(&mut g);
        g.tick = RED + 170;
        assert!(rival(g.tick) > START);
        g.cars[0].pos = ground(START + LENGTH, -2.4);
        advance(&mut g);
        advance(&mut g);
        assert_eq!(g.players[0].cash, 120);
    }
    #[test]
    fn meet_requires_three_distinct_cars() {
        let mut g = Game {
            players: vec![Player::default()],
            ..Default::default()
        };
        let press = Input {
            action: 'e',
            ..Default::default()
        };
        for n in 0..3 {
            g.players[0].pos = show(n);
            assert!(ride(&mut g, 0, press));
            assert!(!ride(&mut g, 0, press));
        }
        assert_eq!(g.players[0].cash, 55);
    }
}
