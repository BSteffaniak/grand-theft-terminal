//! Public roadside stops. Supplies are laid out at the scene, never carried
//! by a seat: anyone can finish a repair or take over first aid.
use super::*;
use std::f32::consts::FRAC_PI_2;

#[derive(Clone, Copy)]
struct Stop {
    key: &'static str,
    x: f32,
    z: f32,
    yaw: f32,
    period: u64,
    rescue: bool,
    cash: i32,
}

const STOPS: [Stop; 2] = [
    // Ridge Street, south curb, and Meridian Street, east curb.
    Stop {
        key: "service/enc/aid/ridge",
        x: 46.,
        z: -4.7,
        yaw: FRAC_PI_2,
        period: 135 * 30,
        rescue: false,
        cash: 60,
    },
    Stop {
        key: "service/enc/aid/meridian",
        x: 4.7,
        z: -46.,
        yaw: 0.,
        period: 165 * 30,
        rescue: true,
        cash: 85,
    },
];

impl Stop {
    fn at(self, right: f32, forward: f32) -> Pos {
        let d = Pos::new(right, 0., forward).rotated(self.yaw, 0., 0.);
        ground(self.x + d.x, self.z + d.z)
    }

    fn target(self, ready: bool) -> Pos {
        if !ready {
            self.at(0.7, -2.5)
        } else if self.rescue {
            self.at(2.5, 2.6)
        } else {
            self.at(1.4, 1.4)
        }
    }

    fn action(self, ready: bool) -> &'static str {
        match (self.rescue, ready) {
            (false, false) => "Flat tyre: unload spare at trunk",
            (false, true) => "Fit spare at front wheel",
            (true, false) => "Injured walker: open aid kit at trunk",
            (true, true) => "Bandage walker by hood",
        }
    }

    // Last 30 seconds are clear even if nobody stopped. One fixed key per
    // site: absent = untouched, -1 = supplies out, positive = paid at age+1.
    fn active(self, tick: u64) -> bool {
        tick % self.period < self.period - 30 * 30
    }
}

pub(super) fn advance(g: &mut Game) {
    for stop in STOPS {
        if !stop.active(g.tick) || g.tick.is_multiple_of(stop.period) {
            g.changes.remove(stop.key);
        }
    }
}

fn nearby(g: &Game, i: usize, radius: f32) -> Option<(Stop, bool, f32)> {
    let p = g.players.get(i)?;
    if p.car.is_some() || p.train.is_some() || p.perched || p.gait.airborne {
        return None;
    }
    for stop in STOPS {
        let state = g.changes.get(stop.key).copied().unwrap_or_default();
        if !stop.active(g.tick)
            || state > 0
            || (p.pos.x - stop.x).abs() > radius + 4.
            || (p.pos.z - stop.z).abs() > radius + 4.
        {
            continue;
        }
        let ready = state == -1;
        let target = stop.target(ready);
        if near(p.pos, target, radius) {
            return Some((stop, ready, p.pos.dist(target)));
        }
    }
    None
}

const REACH: f32 = 1.8;

pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    let (stop, ready, distance) = nearby(g, i, 9.)?;
    let action = stop.action(ready);
    let cash = stop.cash;
    Some(if distance < REACH {
        format!("E {action} · ${cash} on finish")
    } else {
        format!("{action} · {distance:.0}m · ${cash} on finish")
    })
}

pub(super) fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    if input.action != 'e' {
        return false;
    }
    let Some((stop, ready, _)) = nearby(g, i, REACH) else {
        return false;
    };
    if ready {
        g.changes
            .insert(stop.key.into(), (g.tick % stop.period) as i32 + 1);
        award(
            g,
            i,
            stop.cash,
            if stop.rescue {
                "Walker safe"
            } else {
                "Tyre changed"
            },
        );
    } else {
        g.changes.insert(stop.key.into(), -1);
        g.players[i].say(g.tick, format!("E {} · ${}", stop.action(true), stop.cash));
    }
    true
}

pub(super) fn blocks(g: &Game, i: usize, out: &mut Vec<Block>) {
    let eye = g.players[i].pos;
    for stop in STOPS {
        if !stop.active(g.tick) || eye.dist(Pos::new(stop.x, 0., stop.z)) > 100. {
            continue;
        }
        let state = g.changes.get(stop.key).copied().unwrap_or_default();
        let elapsed = (g.tick % stop.period) as i32 + 1 - state;
        if state > 0 && elapsed >= 5 * 30 {
            continue;
        }
        let car = stop.at(0., 0.);
        auto(
            out,
            car,
            stop.yaw,
            if stop.rescue { 0x287ca8 } else { 0xdd8531 },
        );
        let driver = stop.at(2.1, -0.7);
        person(out, driver, stop.yaw, 0xffc446);
        if stop.rescue {
            let walk = if state > 0 {
                (elapsed as f32 / 60.).clamp(0., 1.)
            } else {
                0.
            };
            person(
                out,
                stop.at(2.5 + walk, 2.6 - walk * 3.),
                stop.yaw + 2.8,
                0xdf5270,
            );
        }
        if state > 0 {
            continue;
        }
        // Flashing hazards and a bright case mark the current interaction.
        if g.tick % 30 < 15 {
            for x in [-0.72, 0.72] {
                out.push(Block::part(
                    car,
                    Pos::new(x, 0.78, -2.12),
                    Pos::new(0.33, 0.18, 0.16),
                    0xffa921,
                    stop.yaw,
                    0.,
                    0.,
                ));
            }
        }
        let mut kit = stop.target(state == -1);
        kit.y += 0.18;
        out.push(Block::new(
            kit,
            0.58,
            0.36,
            0.4,
            if stop.rescue { 0xf83545 } else { 0xffbf25 },
        ));
        kit.y += 0.19;
        out.push(Block::new(kit, 0.32, 0.04, 0.09, 0xffffff));
        if stop.rescue {
            out.push(Block::new(kit, 0.09, 0.04, 0.32, 0xffffff));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(stop: Stop) -> Game {
        let p = Player {
            pos: stop.target(false),
            hp: 100,
            ..Default::default()
        };
        Game {
            players: vec![p.clone(), p],
            tick: 1,
            ..Default::default()
        }
    }

    fn interact(g: &mut Game, i: usize) -> bool {
        ride(
            g,
            i,
            Input {
                action: 'e',
                ..Default::default()
            },
        )
    }

    #[test]
    fn both_stops_allow_handoff_and_pay_only_once() {
        for stop in STOPS {
            let mut g = scene(stop);
            assert!(prompt(&g, 0).unwrap().contains(&format!("${}", stop.cash)));
            assert!(!ride(&mut g, 0, Input::default()));
            assert!(interact(&mut g, 0));
            assert!(!interact(&mut g, 0));
            assert_eq!(g.players[0].cash, 0);
            g.players[0].pos = Pos::default();
            g.tick += 300;
            advance(&mut g);
            assert!(prompt(&g, 0).is_none());
            g.players[1].pos = stop.target(true);
            assert!(prompt(&g, 1).unwrap().contains(stop.action(true)));
            assert!(interact(&mut g, 1));
            g.players[0].pos = stop.target(true);
            assert!(!interact(&mut g, 0));
            assert_eq!(g.players[1].cash, stop.cash);
            assert!(prompt(&g, 1).is_none());
            assert!(
                g.players
                    .iter()
                    .all(|p| p.job.is_empty() && p.goal.is_none())
            );
        }
    }

    #[test]
    fn ignore_leave_and_rejoin_without_claiming_a_seat() {
        let stop = STOPS[0];
        let mut g = scene(stop);
        g.players[0].car = Some(0);
        assert!(!interact(&mut g, 0));
        g.players[0].car = None;
        g.players[0].pos.y += 8.;
        assert!(!interact(&mut g, 0));
        advance(&mut g);
        assert!(g.changes.is_empty());
        g.players[0].pos = stop.target(false);
        assert!(interact(&mut g, 0));
        g.players[0].pos = Pos::default();
        assert!(!interact(&mut g, 0));
        g.players[0].pos = stop.target(true);
        assert!(interact(&mut g, 0));
    }

    #[test]
    fn actors_clear_and_recur_with_bounded_state() {
        for stop in STOPS {
            let mut g = scene(stop);
            let mut out = Vec::new();
            blocks(&g, 0, &mut out);
            assert!(!out.is_empty());
            assert!(interact(&mut g, 0));
            g.tick = stop.period - 1;
            advance(&mut g);
            out.clear();
            blocks(&g, 0, &mut out);
            // The other scene may still be visible across the intersection.
            assert!(out.iter().all(|b| b.pos.dist(stop.at(0., 0.)) > 10.));
            assert!(g.changes.is_empty());
            assert!(!interact(&mut g, 0));
            g.tick += 1;
            advance(&mut g);
            assert!(interact(&mut g, 0));
            assert_eq!(g.changes.len(), 1);
        }
    }
}
