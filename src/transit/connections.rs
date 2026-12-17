//! Ridge interchanges use the same door deadlines as a passenger pressing E.
use super::*;

// Arrival times are not enough: a passenger can catch a train already
// dwelling, including during its signal extension but not the closing chime.
#[cfg(test)]
pub(crate) fn ridge_doors(ready: u64, x: f32, dir: f32) -> (usize, u64) {
    let next = ready - ready % LEG + LEG;
    for t in [ready, next] {
        for id in Line::Ridge.ids() {
            let run = Run::at(t, id);
            if run.x == x && run.dir == dir && run.open() {
                return (id, t);
            }
        }
    }
    unreachable!("one Ridge train in each direction per slot at interior stations")
}

pub(crate) fn ridge_connection(g: &Game, x: f32, walk: u64) -> String {
    let wait = |dir| match forecast(g, Line::Ridge, x, dir, g.tick + walk, None) {
        Some((_, at, _)) => format!("{}s", (at - g.tick).div_ceil(HZ)),
        None => "full".to_owned(),
    };
    format!(
        "Rail · {} ~{}m · West {} / East {} · E at platform",
        Line::Ridge.name(x),
        walk.div_ceil(10),
        wait(-1.),
        wait(1.)
    )
}

// Crane Quay approaches the north side of the terminal. Both sides serve
// the same westbound train, but the access walks are not interchangeable.
pub(crate) fn east_ridge_board(g: &Game, path: &[Pos]) -> String {
    if path.windows(2).any(|w| disrupted(g, w[0], w[1])) {
        return "East Ridge walk closed · check map".into();
    }
    let metres: f32 = path.windows(2).map(|w| w[0].dist(w[1])).sum();
    let ready = g.tick + (metres * 10.).ceil() as u64 + 1;
    let status = match forecast(g, Line::Ridge, END, -1., ready, None) {
        Some((_, at, _)) => format!("train {}s", (at - g.tick).div_ceil(HZ)),
        None => "trains full".to_owned(),
    };
    format!("East Ridge {metres:.0}m via east end · {status}")
}

// Closures are snapshot advisories: do not promise a reopening time or
// strand passengers on a train. Opposite platforms can remain in service.
pub(super) fn disrupted(g: &Game, a: Pos, b: Pos) -> bool {
    crate::buses::regional_closures(g).any(|(c, _)| {
        let (dx, dz) = (b.x - a.x, b.z - a.z);
        let t =
            (((c.x - a.x) * dx + (c.z - a.z) * dz) / (dx * dx + dz * dz).max(1e-9)).clamp(0., 1.);
        let q = Pos::new(a.x + t * dx, a.y + t * (b.y - a.y), a.z + t * dz);
        q.dist(c) < 4. && (q.y - c.y).abs() < 1.8
    })
}

impl Run {
    // Project an ordinary 3 m/s change from the actual exit, not station
    // centres. Count one more input for boarding. Times are relative to now.
    pub(super) fn interchange(self, g: &Game, exit: u64) -> String {
        let Some((line, x, heading)) = self.line.transfer(self.x) else {
            return String::new();
        };
        let a = self.line.platform(self.x, self.dir);
        let mut hint = format!(" | {} 32m {heading}", line.label());
        for dir in [-1., 1.] {
            if line.outbound(x, dir) != dir {
                continue;
            }
            let b = line.platform(x, dir);
            let label = match (line, dir > 0.) {
                (Line::North, true) => "N",
                (Line::North, false) => "S",
                (_, true) => "East",
                (_, false) => "West",
            };
            let ready = exit + (a.dist(b) * 10.).ceil() as u64 + 1;
            let status = if disrupted(g, a, b) {
                "walk closed".to_owned()
            } else {
                match forecast(g, line, x, dir, ready, None) {
                    Some((_, at, reason)) => format!("{reason}~{}s", (at - g.tick).div_ceil(HZ)),
                    None => "full".to_owned(),
                }
            };
            hint += &format!(" · {label} {status}");
        }
        hint
    }

    pub(super) fn onward(self, g: &Game) -> String {
        let mut hint = self.interchange(g, g.tick);
        if self.line == Line::Ridge
            && let Some(bus) = crate::buses::ridge_board(g, self.x, self.dir)
        {
            hint += " | ";
            hint += &bus;
        }
        hint
    }
}

#[test]
fn missed_ridge_chime_points_to_a_real_next_train() {
    for x in [-480., 0., 480.] {
        for dir in [-1., 1.] {
            let (id, _) = ridge_doors(0, x, dir);
            let close = Run::at(0, id).departure() - HZ;
            assert_eq!(ridge_doors(close - 1, x, dir), (id, close - 1));
            let (next, t) = ridge_doors(close, x, dir);
            assert_eq!(t, LEG);
            let mut g = Game {
                tick: t,
                players: vec![crate::model::Player {
                    pos: Line::Ridge.world(x, Line::Ridge.ground(x, dir * 6.), dir * 6.),
                    ..Default::default()
                }],
                ..Default::default()
            };
            assert!(ride(
                &mut g,
                0,
                Input {
                    action: 'e',
                    ..Default::default()
                }
            ));
            assert_eq!(g.players[0].train, Some(next));
        }
    }
}

#[test]
fn bus_exit_forecast_skips_full_pulses_only_in_the_affected_direction() {
    let mut g = Game::default();
    let x = 0.;
    let ready = LEG;
    let before = ridge_connection(&g, x, ready);
    assert!(before.contains("West 60s / East 60s"));
    for t in [ready, ready + LEG] {
        let (id, _) = ridge_doors(t, x, -1.);
        g.players.extend(vec![
            crate::model::Player {
                train: Some(id),
                ..Default::default()
            };
            CAPACITY
        ]);
    }
    let after = ridge_connection(&g, x, ready);
    assert!(after.contains("West 180s / East 60s"), "{after}");
    g.players.clear();
    assert_eq!(ridge_connection(&g, x, ready), before);
}
