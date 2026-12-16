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

impl Run {
    pub(super) fn onward(self, g: &Game) -> String {
        let mut hint = self.line.transfer(self.x).to_owned();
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
