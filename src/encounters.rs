//! Clock-driven street encounters; no separate session or job ownership.
//! Call `advance` once after incrementing the tick. Offer `ride` to both
//! drivers and walkers before normal E handling; keep steering/motion live.
use crate::{model::*, world};

mod aid;
mod arts;
mod hazards;
mod race;
mod response;

pub fn advance(g: &mut Game) {
    race::advance(g);
    aid::advance(g);
    arts::advance(g);
    response::advance(g);
    hazards::advance(g);
}

fn available(g: &Game, i: usize) -> bool {
    let Some(p) = g.players.get(i) else {
        return false;
    };
    let seat = i as i32 + 1;
    p.train.is_none()
        && !p.perched
        && !p.gait.airborne
        && !g.changes.contains_key(&format!("service/street/rider/{i}"))
        && !g.changes.contains_key(&format!("service/ferry/{i}"))
        && !g.changes.contains_key(&format!("places:{i}:jade"))
        && g.changes.get("service/bus/relief/driver") != Some(&seat)
        && g.changes.get("service/lookout/rider") != Some(&seat)
}

pub fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    if input.action != 'e' || !available(g, i) {
        return false;
    }
    // A passing pursuit can overlap the Jade festival. Don't let an E
    // press on an already-lit lantern silently file a plate report.
    if arts::prompt(g, i).is_some() {
        return arts::ride(g, i, input);
    }
    race::ride(g, i, input)
        || aid::ride(g, i, input)
        || response::ride(g, i, input)
        || hazards::ride(g, i, input)
}

pub fn prompt(g: &Game, i: usize) -> Option<String> {
    if !available(g, i) {
        return None;
    }
    race::prompt(g, i)
        .or_else(|| arts::prompt(g, i))
        .or_else(|| aid::prompt(g, i))
        .or_else(|| response::prompt(g, i))
        .or_else(|| hazards::prompt(g, i))
}

pub fn blocks(g: &Game, i: usize, out: &mut Vec<Block>) {
    if i >= g.players.len() {
        return;
    }
    race::blocks(g, i, out);
    arts::blocks(g, i, out);
    aid::blocks(g, i, out);
    response::blocks(g, i, out);
    hazards::blocks(g, i, out);
}

fn ground(x: f32, z: f32) -> Pos {
    Pos::new(x, world::height(x, z), z)
}
fn near(a: Pos, b: Pos, r: f32) -> bool {
    (a.y - b.y).abs() < 1.8 && a.dist(b) < r
}
fn award(g: &mut Game, i: usize, cash: i32, title: &str) {
    let p = &mut g.players[i];
    p.cash = p.cash.saturating_add(cash);
    p.say(g.tick, format!("{title} · +${cash}"));
}

fn person(out: &mut Vec<Block>, p: Pos, yaw: f32, color: u32) {
    let start = out.len();
    crate::people::person(out, p, yaw, color % 10000, 0., false, true);
    for part in &mut out[start..] {
        if matches!(part.shape, Shape::Jacket | Shape::Coat | Shape::Sleeve) {
            part.color = color;
        }
    }
}

// Ambient cars have no fleet index: do not add phantom seats to Game.cars.
fn auto(out: &mut Vec<Block>, p: Pos, yaw: f32, color: u32) {
    let part =
        |x, y, z, w, h, d, c| Block::part(p, Pos::new(x, y, z), Pos::new(w, h, d), c, yaw, 0., 0.);
    out.push(part(0., 0.68, 0., 1.88, 0.63, 4.3, color).shaped(Shape::Chassis));
    out.push(part(0., 1.21, -0.14, 1.75, 0.48, 2.64, 0x29445b).shaped(Shape::Glass));
    out.push(part(0., 1.48, -0.14, 1.58, 0.13, 2.08, color).shaped(Shape::Roof));
    for side in [-1., 1.] {
        out.push(part(0.64 * side, 0.79, 2.15, 0.44, 0.18, 0.06, 0xfff1bd));
        out.push(part(0.64 * side, 0.79, -2.15, 0.44, 0.18, 0.06, 0xf33629));
        for axle in [-1.38, 1.38] {
            let mut tire = part(0.88 * side, 0.36, axle, 0.3, 0.72, 0.72, 0x1b1b24);
            tire.wheel = true;
            out.push(tire);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn press(g: &mut Game) {
        crate::advance(
            g,
            &[Input {
                action: 'e',
                ..Default::default()
            }],
        );
    }

    #[test]
    fn ordinary_use_follows_the_advertised_prompt() {
        let base = crate::fresh(1);
        for (x, z, tick, hint, prize) in [
            (-7., 45., 0, "Give first aid", 35),
            (135., 87., 0, "Radio red car plate", 45),
            (7., 31., 0, "catch the gold", 25),
            (5.8, 203., 300, "duck crossing", 25),
            (356., -5., 2500, "storm drain", 40),
        ] {
            let mut g = base.clone();
            g.tick = tick;
            g.players[0].pos = ground(x, z);
            let text = crate::prompt(&g, 0);
            assert!(text.contains(hint), "{hint}: {text}");
            press(&mut g);
            assert_eq!(g.players[0].cash, base.players[0].cash + prize, "{hint}");
            assert!(g.players[0].job.is_empty() && g.players[0].car.is_none());
        }
    }

    #[test]
    fn ordinary_use_advances_meet_parade_and_rescue() {
        for (x, z, hint, key) in [
            (401., 6.7, "E admire paint", "service/enc/race/meet/0"),
            (121., -5.7, "E cheer this flag", "service/enc/arts/ridge/0"),
            (5.4, -48.5, "E Injured walker", "service/enc/aid/meridian"),
        ] {
            let mut g = crate::fresh(1);
            g.players[0].pos = ground(x, z);
            let text = crate::prompt(&g, 0);
            assert!(text.contains(hint), "{hint}: {text}");
            press(&mut g);
            assert!(g.changes.contains_key(key), "{key}");
            assert!(g.players[0].car.is_none() && g.players[0].job.is_empty());
        }
    }

    #[test]
    fn visible_lantern_reminder_does_not_report_a_passing_car() {
        let mut g = crate::fresh(1);
        g.tick = 294;
        g.players[0].pos = ground(37., 87.);
        assert!(crate::prompt(&g, 0).contains("light this lantern"));
        press(&mut g);
        assert!(crate::prompt(&g, 0).contains("Find a dim lantern"));
        let cash = g.players[0].cash;
        press(&mut g);
        assert_eq!(g.players[0].cash, cash);
        assert!(!g.changes.contains_key("service/enc/response/plate"));
    }

    #[test]
    fn walk_from_trunk_to_wheel_with_normal_controls() {
        let mut g = crate::fresh(1);
        g.players[0].pos = ground(43.5, -5.4);
        g.players[0].yaw = std::f32::consts::FRAC_PI_2;
        let cash = g.players[0].cash;
        assert!(crate::prompt(&g, 0).contains("E Flat tyre"));
        press(&mut g);
        for _ in 0..35 {
            crate::advance(
                &mut g,
                &[Input {
                    forward: 1.,
                    ..Default::default()
                }],
            );
        }
        assert!(
            crate::prompt(&g, 0).contains("E Fit spare"),
            "{:?}",
            g.players[0].pos
        );
        press(&mut g);
        assert_eq!(g.players[0].cash, cash + 60);
    }

    #[test]
    fn saved_intervention_is_shared_without_taking_a_job_or_blocking_travel() {
        let mut g = Game {
            players: vec![
                Player {
                    pos: ground(-7., 45.),
                    job: "ongoing".into(),
                    ..Default::default()
                };
                2
            ],
            ..Default::default()
        };
        let press = Input {
            action: 'e',
            ..Default::default()
        };
        g.changes.insert("places:0:jade".into(), 0);
        assert!(prompt(&g, 0).is_none());
        assert!(!ride(&mut g, 0, press));
        g.changes.clear();
        assert!(prompt(&g, 0).unwrap().contains("$35"));
        assert!(ride(&mut g, 0, press));
        let mut saved: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        saved.tick += 1;
        advance(&mut saved);
        assert!(!ride(&mut saved, 1, press));
        assert_eq!(saved.players[0].cash, 35);
        assert_eq!(saved.players[0].job, "ongoing");
        let mut out = Vec::new();
        blocks(&saved, 0, &mut out);
        assert!(!out.is_empty());
    }
}
