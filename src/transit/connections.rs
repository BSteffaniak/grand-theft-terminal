//! Ridge interchanges use the same door deadlines as a passenger pressing E.
use super::*;

// Arrival times are not enough: a passenger can catch a train already
// dwelling, including during its signal extension but not the closing chime.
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

pub(crate) fn ridge_connection(tick: u64, x: f32, walk: u64) -> String {
    let wait = |dir| (ridge_doors(tick + walk, x, dir).1 - tick).div_ceil(HZ);
    format!(
        "Rail · {} ~{}m · West {}s / East {}s · E at platform",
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
            && let Some(bus) = if self.open() {
                crate::buses::ridge_board(g.tick, self.x, Some((g, self.dir)))
            } else {
                crate::buses::from_ridge(g.tick, self.x)
            }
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
