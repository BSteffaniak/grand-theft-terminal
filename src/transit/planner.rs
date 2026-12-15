//! Live rail edges. A platform is the exact point where E leaves the player.
use super::*;

#[derive(Clone, Debug)]
pub(crate) struct Ride {
    pub end: usize,
    pub board: u64,
    pub arrive: u64,
    pub line: String,
    pub cue: String,
}

// Atlas selects negative then positive *world* side. North's local side
// points west, so its first platform is the northbound one.
fn first_side(line: Line) -> f32 {
    if line == Line::North { 1. } else { -1. }
}

fn platforms() -> impl Iterator<Item = (Line, f32, f32)> {
    LINES.into_iter().flat_map(|line| {
        let first = first_side(line);
        (0..=line.legs()).flat_map(move |i| {
            let x = line.start() + i as f32 * SPACING;
            [first, -first].map(|side| (line, x, side))
        })
    })
}

pub(crate) fn stops() -> Vec<(&'static str, Pos)> {
    platforms()
        .map(|(line, x, side)| (line.name(x), line.platform(x, side)))
        .collect()
}

fn board_at(g: &Game, seat: usize, from: usize, ready: u64) -> Option<(Run, u64, String)> {
    let (line, x, side) = platforms().nth(from)?;
    let dir = line.outbound(x, side);
    let mut t = ready;
    let mut reason = "";
    // One call per slot. Try the fleet again after any bakery reservations
    // clear. Other players are assumed to stay aboard, not the transferring seat.
    for _ in 0..=4 * line.legs() {
        let run = line
            .ids()
            .map(|id| Run::at(t, id))
            .find(|r| r.x == x && r.dir == dir)?;
        if !run.open() {
            if t == ready {
                reason = "Missed · ";
            }
        } else if occupancy(g, run.id, t) - usize::from(g.players[seat].train == Some(run.id))
            >= CAPACITY
        {
            reason = "Full · ";
        } else {
            let cue = if t == ready {
                format!("E board{}", run.delay())
            } else {
                format!(
                    "{reason}Wait {}s · E board{}",
                    (t - ready).div_ceil(HZ),
                    run.delay()
                )
            };
            return Some((run, t, cue));
        }
        t = t.checked_add(LEG - run.elapsed)?;
    }
    None
}

pub(crate) fn rides(g: &Game, seat: usize, from: Option<usize>, ready: u64) -> Vec<Ride> {
    let Some(player) = g.players.get(seat) else {
        return vec![];
    };
    let ready = ready.max(g.tick.saturating_add(1));
    let (run, board, cue) = match from {
        Some(start) => {
            let Some(call) = board_at(g, seat, start, ready) else {
                return vec![];
            };
            call
        }
        None => {
            let Some(id) = player.train.filter(|&id| id < TRAIN_COUNT) else {
                return vec![];
            };
            let r = Run::at(ready, id);
            (r, ready, format!("Aboard · next {}{}", r.next(), r.delay()))
        }
    };
    let line = format!(
        "{} {}",
        run.line.label().trim_end_matches(" line"),
        run.direction()
    );
    // Holds extend the doors but recover before the next slot. Stay on the
    // same id through turnbacks; one circuit visits every possible exit once.
    let base = platforms()
        .position(|(l, _, _)| l == run.line)
        .expect("train line");
    let first = usize::from(from.is_some() || !run.open());
    let mut edges = Vec::with_capacity(2 * run.line.legs());
    for leg in first..first + 2 * run.line.legs() {
        let offset = (leg as u64 * LEG).saturating_sub(run.elapsed);
        let Some(arrive) = board.checked_add(offset) else {
            break;
        };
        let call = Run::at(arrive, run.id);
        let end =
            base + 2 * call.line.index(call.x) + usize::from(call.dir != first_side(call.line));
        if Some(end) != from {
            edges.push(Ride {
                end,
                board,
                arrive,
                line: line.clone(),
                cue: if offset == 0 {
                    "E exit".into()
                } else {
                    cue.clone()
                },
            });
        }
    }
    edges
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e() -> Input {
        Input {
            action: 'e',
            ..Default::default()
        }
    }

    #[test]
    fn every_platform_boards_and_exits_at_the_forecast_feet() {
        let nodes = stops();
        assert_eq!(nodes.len(), 72);
        assert_eq!(
            nodes[46],
            (
                "Switchback North",
                Pos::new(-486., crate::world::height(-486., 32.), 32.)
            )
        );
        let mut g = crate::fresh(1);
        g.tick = 40 * LEG - 1;
        for (start, &(_, feet)) in nodes.iter().enumerate() {
            g.players[0].pos = feet;
            let trip = rides(&g, 0, Some(start), g.tick + 1);
            let first = &trip[0];
            assert_eq!(first.board, g.tick + 1);
            crate::advance(&mut g, &[e()]);
            let id = g.players[0]
                .train
                .unwrap_or_else(|| panic!("{start} {feet:?} {:?}", g.players[0].msg));
            // Check every later call (including the other side after reversal)
            // against the very same train, not a new departure at each stop.
            for edge in &trip {
                let r = Run::at(edge.arrive, id);
                assert!(r.open());
                assert_eq!(nodes[edge.end].1, r.line.platform(r.x, r.dir));
            }
            g.tick = first.arrive - 1;
            crate::advance(&mut g, &[e()]);
            assert_eq!(g.players[0].train, None);
            assert_eq!(g.players[0].pos, nodes[first.end].1);
        }
    }

    #[test]
    fn last_delayed_board_tick_then_chime_then_actual_exit() {
        let mut g = crate::fresh(2);
        g.players[0].pos = stops()[23].1; // High Lantern east
        let close = LEG + DWELL + 2 * HZ;
        g.tick = close - 2;
        let trip = rides(&g, 0, Some(23), g.tick + 1);
        assert_eq!(trip[0].line, "Ridge East");
        assert!(trip[0].cue.contains("+3s"));
        assert_eq!((trip[0].board, trip[0].arrive), (close - 1, 2 * LEG));
        crate::advance(&mut g, &[e()]);
        assert_eq!(g.players[0].train, Some(0));
        assert!(rides(&g, 1, None, close).is_empty());
        let missed = rides(&g, 1, Some(23), close);
        assert!(missed[0].cue.contains("Missed"));
        assert_eq!(missed[0].board, 2 * LEG);
        let aboard = rides(&g, 0, None, close);
        assert!(aboard[0].cue.contains("Aboard"));
        assert_eq!(aboard[0].arrive, 2 * LEG);
        crate::advance(&mut g, &[e()]);
        assert_eq!(g.players[0].train, Some(0));
        g.tick = 2 * LEG - 1;
        let exit = rides(&g, 0, None, g.tick + 1);
        assert_eq!(exit[0].cue, "E exit");
        assert_eq!(exit[0].arrive, g.tick + 1);
        crate::advance(&mut g, &[e()]);
        assert_eq!(g.players[0].pos, stops()[exit[0].end].1);
    }

    #[test]
    fn full_westbound_waits_for_a_real_seat_not_the_opposite_train() {
        let mut g = Game {
            players: vec![
                crate::model::Player {
                    pos: stops()[20].1,
                    ..Default::default()
                };
                CAPACITY + 1
            ],
            ..Default::default()
        };
        for i in 0..CAPACITY {
            assert!(ride(&mut g, i, e()));
        }
        let next = rides(&g, CAPACITY, Some(20), 1);
        assert!(next[0].cue.contains("Full"));
        assert_eq!(next[0].line, "Ridge West");
        assert_eq!((next[0].board, next[0].end), (LEG, 18));
        g.tick = 1;
        assert!(!ride(&mut g, CAPACITY, e()));
        g.tick = LEG;
        assert!(ride(&mut g, CAPACITY, e()));
        assert_ne!(g.players[0].train, g.players[CAPACITY].train);
    }
}
