//! Walk-up shows. Actors follow the city clock; only audience participation
//! needs a save slot. An unfinished set survives as many encores as you miss.
use super::*;
use std::f32::consts::{PI, TAU};

const PREFIX: &str = "service/enc/arts/";
const ENCORE: u64 = 30 * 180;
const GOLD: u32 = 0xffc330;
const COLORS: [u32; 3] = [0xff526d, 0x24d4ce, 0xb779ff];

#[derive(Clone, Copy)]
enum Show {
    Lanterns,
    Juggler,
    Parade,
}
use Show::*;
const SHOWS: [Show; 3] = [Lanterns, Juggler, Parade];

impl Show {
    fn center(self) -> (f32, f32) {
        match self {
            Lanterns => (42., 87.), // Jade Street
            Juggler => (7., 31.),   // Meridian Street
            Parade => (121., -7.),  // Ridge Street
        }
    }

    fn prize(self) -> (&'static str, i32) {
        match self {
            Lanterns => ("Jade lantern festival", 60),
            Juggler => ("Meridian juggling duo", 25),
            Parade => ("Ridge flag parade", 75),
        }
    }

    fn key(self, i: usize) -> String {
        let name = match self {
            Lanterns => "jade",
            Juggler => "duo",
            Parade => "ridge",
        };
        format!("{PREFIX}{name}/{i}")
    }

    fn count(self) -> usize {
        if matches!(self, Juggler) { 1 } else { 3 }
    }

    fn close(self, p: Pos, radius: f32) -> bool {
        let (x, z) = self.center();
        let extent = match self {
            Lanterns => 7.,
            Juggler => 2.,
            Parade => 24.,
        };
        (p.x - x).abs() <= extent + radius && (p.z - z).abs() <= 2. + radius
    }

    // The very same feet are used for drawing, prompts and E hit tests.
    fn actor(self, tick: u64, n: usize) -> (Pos, f32) {
        let (x, z) = self.center();
        let beat = phase(tick, 120);
        match self {
            Lanterns => {
                let a = beat + n as f32 * TAU / 3.;
                (
                    ground(x + 5. * (n as f32 - 1.) + a.sin(), z + 0.7 * a.cos()),
                    PI + a.sin(),
                )
            }
            Juggler => (ground(x, z + 1.2 * beat.sin()), -PI / 2.),
            Parade => {
                // A narrow procession circuit on the south pavement. Stagger
                // the turns so the standard bearers never reverse in a pile.
                let a = phase(tick, 1800) - n as f32 * 0.55;
                let (s, c) = a.sin_cos();
                (ground(x + 24. * s, z + 1.3 * c), (24. * c).atan2(-1.3 * s))
            }
        }
    }
}

fn phase(tick: u64, period: u64) -> f32 {
    TAU * (tick % period) as f32 / period as f32
}

// Positive values are a bit per participant already visited. Only paid
// receipts expire; no timer, seat ownership or job to cancel on departure.
const PAID: i32 = -1;
pub(super) fn advance(g: &mut Game) {
    if g.tick.is_multiple_of(ENCORE) {
        g.changes
            .retain(|k, v| *v != PAID || !k.starts_with(PREFIX));
    }
}

struct Action {
    show: Show,
    key: String,
    seen: i32,
    bit: i32,
    hint: &'static str,
}

fn action(g: &Game, i: usize) -> Option<Action> {
    let p = g.players.get(i)?;
    if p.car.is_some() || p.train.is_some() || p.perched || p.gait.airborne {
        return None;
    }
    for show in SHOWS {
        if !show.close(p.pos, 3.) {
            continue;
        }
        // The duo's moving catch radius reaches into the Meridian Post
        // and washroom queues. Keep the fixed street interaction available
        // there, for both the displayed prompt and the subsequent E press.
        if matches!(show, Juggler) && crate::city::street_prompt(g, i).is_some() {
            continue;
        }
        let key = show.key(i);
        let seen = g.changes.get(&key).copied().unwrap_or(0);
        if seen == PAID {
            continue;
        }
        let mut reminder = None;
        for n in 0..show.count() {
            if !near(p.pos, show.actor(g.tick, n).0, 2.6) {
                continue;
            }
            let fresh = seen & (1 << n) == 0;
            let hint = match show {
                Lanterns if fresh => "E light this lantern",
                Lanterns => "Find a dim lantern",
                Juggler if phase(g.tick, 90).cos() > 0.45 => "E catch the gold ball!",
                Juggler => {
                    return Some(Action {
                        show,
                        key,
                        seen,
                        bit: 0,
                        hint: "Catch gold with E when low",
                    });
                }
                Parade if fresh => "E cheer this flag",
                Parade => "Cheer a different flag",
            };
            if fresh {
                return Some(Action {
                    show,
                    key,
                    seen,
                    bit: 1 << n,
                    hint,
                });
            }
            reminder = Some(hint);
        }
        if let Some(hint) = reminder {
            return Some(Action {
                show,
                key,
                seen,
                bit: 0,
                hint,
            });
        }
    }
    None
}

pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    let a = action(g, i)?;
    let (title, cash) = a.show.prize();
    Some(format!(
        "{title} • {} • {}/{} • ${cash}",
        a.hint,
        a.seen.count_ones(),
        a.show.count()
    ))
}

pub(super) fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    if input.action != 'e' {
        return false;
    }
    let Some(a) = action(g, i) else {
        return false;
    };
    if a.bit == 0 {
        return false;
    }
    let seen = a.seen | a.bit;
    let count = seen.count_ones() as usize;
    let (title, cash) = a.show.prize();
    if count == a.show.count() {
        g.changes.insert(a.key, PAID);
        award(g, i, cash, title);
    } else {
        g.changes.insert(a.key, seen);
        let next = match a.show {
            Parade => "Cheer another flag",
            _ => "Light another lantern",
        };
        g.players[i].say(g.tick, format!("{count}/3 • {next} • ${cash}"));
    }
    true
}

pub(super) fn blocks(g: &Game, i: usize, out: &mut Vec<Block>) {
    let eye = g.players[i].pos;
    for show in SHOWS {
        if !show.close(eye, 90.) {
            continue;
        }
        let seen = g.changes.get(&show.key(i)).copied().unwrap_or(0);
        for (n, color) in COLORS.into_iter().take(show.count()).enumerate() {
            let (p, yaw) = show.actor(g.tick, n);
            let done = seen & (1 << n) != 0;
            person(out, p, yaw, color);
            let mut prop = |x, y, z, w, h, d, c| {
                out.push(Block::part(
                    p,
                    Pos::new(x, y, z),
                    Pos::new(w, h, d),
                    c,
                    yaw,
                    0.,
                    0.,
                ))
            };
            match show {
                Lanterns => {
                    prop(0.45, 1.7, 0., 0.06, 1.6, 0.06, 0x80432d);
                    prop(
                        0.45,
                        2.45,
                        0.,
                        0.55,
                        0.65,
                        0.55,
                        if done { GOLD } else { 0x693e54 },
                    );
                    for y in [2.1, 2.8] {
                        prop(0.45, y, 0., 0.42, 0.09, 0.42, color);
                    }
                }
                Juggler => {
                    for (j, ball) in [GOLD, COLORS[1], COLORS[2]].into_iter().enumerate() {
                        let a = phase(g.tick, 90) + j as f32 * TAU / 3.;
                        prop(0.65 * a.sin(), 2.35 - a.cos(), 0.52, 0.25, 0.25, 0.25, ball);
                    }
                }
                Parade => {
                    prop(0.4, 1.9, 0., 0.07, 2.8, 0.07, 0xffedcf);
                    prop(0.4, 2.85, -0.65, 0.08, 0.85, 1.3, color);
                    prop(
                        0.4,
                        3.35,
                        0.,
                        0.21,
                        0.21,
                        0.21,
                        if done { GOLD } else { 0xffffff },
                    );
                    for side in [-1., 1.] {
                        let q = ground(p.x, p.z + side * 0.75);
                        person(out, q, yaw, color);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scene() -> Game {
        Game {
            players: vec![Player::default(); 2],
            ..Default::default()
        }
    }
    fn press(g: &mut Game, i: usize) -> bool {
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
    fn sets_survive_walking_away_and_pay_once_per_seat() {
        for show in [Lanterns, Parade] {
            let mut g = scene();
            for n in 0..3 {
                g.players[0].pos = show.actor(g.tick, n).0;
                assert!(
                    prompt(&g, 0)
                        .unwrap()
                        .contains(&format!("${}", show.prize().1))
                );
                assert!(press(&mut g, 0));
                assert!(!press(&mut g, 0));
                g.players[0].pos = Pos::default();
                assert!(prompt(&g, 0).is_none());
                if n < 2 {
                    assert_eq!(g.players[0].cash, 0);
                    g.tick += ENCORE;
                    advance(&mut g);
                }
            }
            assert_eq!(g.players[0].cash, show.prize().1);
            assert!(g.players[0].job.is_empty() && g.players[0].goal.is_none());
            assert_eq!(g.changes.len(), 1);
            g.players[1].pos = show.actor(g.tick, 0).0;
            assert!(press(&mut g, 1));
            g.tick += ENCORE;
            advance(&mut g);
            assert_eq!(g.changes.get(&show.key(1)), Some(&1));
            assert!(!g.changes.contains_key(&show.key(0)));
        }
    }

    #[test]
    fn only_a_low_catch_on_foot_consumes_e() {
        let mut g = scene();
        g.players[0].pos = Juggler.actor(0, 0).0;
        g.tick = 45;
        assert!(prompt(&g, 0).unwrap().contains("when low"));
        assert!(!press(&mut g, 0));
        g.tick = 90;
        g.players[0].car = Some(0);
        assert!(!press(&mut g, 0));
        g.players[0].car = None;
        assert!(!ride(&mut g, 0, Input::default()));
        assert!(g.changes.is_empty());
        assert!(press(&mut g, 0));
        assert_eq!(g.players[0].cash, 25);
        assert!(!press(&mut g, 0));
    }

    #[test]
    fn shows_move_without_audience_input_and_cull_at_distance() {
        for show in SHOWS {
            let mut g = scene();
            g.players[0].pos = show.actor(0, 0).0;
            let mut before = vec![];
            blocks(&g, 0, &mut before);
            assert!(!before.is_empty());
            g.tick = 30;
            advance(&mut g);
            let mut after = vec![];
            blocks(&g, 0, &mut after);
            assert_ne!(before[0].pos, after[0].pos);
            assert!(g.changes.is_empty());
            g.players[0].pos = Pos::new(1000., 0., 1000.);
            after.clear();
            blocks(&g, 0, &mut after);
            assert!(after.is_empty());
        }
    }
}
