//! Private stamps for through walks and one-time field inspections.
use super::*;
use crate::jobs::keys::{STREET_RIDER, SeatKeys, store};

struct Walk {
    id: &'static str,
    name: &'static str,
    marks: Vec<Pos>,
}

// Keep both ends on the pedestrian layer. In particular, neither the garage
// excavation nor the crown above the creek is the floor of the shortcut.
static WALKS: LazyLock<Vec<Walk>> = LazyLock::new(|| {
    let mut walks = vec![Walk {
        id: "copper",
        name: "Copper Quay garage · Station Row",
        marks: (-74..=-24)
            .step_by(2)
            .map(|z| Pos::new(-84., 0., z as f32))
            .collect(),
    }];
    for (id, name, z) in [
        ("arch-s", "South towpath · under the arch", 226.),
        ("arch-n", "North towpath · under the arch", 254.),
    ] {
        walks.push(Walk {
            id,
            name,
            marks: (4534..=4554)
                .step_by(2)
                .map(|x| Pos::new(x as f32, 0., z))
                .collect(),
        });
    }
    if let Some(s) = SITES.iter().find(|s| s.kind == Marble) {
        // Cross behind the lunch tables, or enter between the two canopies
        // from the verge. Both meet the existing cafe aisle, even off-hours.
        walks.push(Walk {
            id: "marble-side",
            name: "Cafe crosswalk",
            marks: (-4..=4).map(|i| s.point(2. * i as f32, 3.55)).collect(),
        });
        walks.push(Walk {
            id: "marble-verge",
            name: "Verge to canopy",
            marks: (0..=3).map(|i| s.point(0., 7.55 - 2. * i as f32)).collect(),
        });
    }
    // Survey stakes on the open side of the rows, not on the raised strips.
    // These short inspections have a turnaround, unlike a through passage.
    for (id, name, (x, z), (dx, dz)) in [
        (
            "orchard",
            "Quarry Lane · check the crop",
            (-512.91, 454.98),
            (10.26, 12.28),
        ),
        (
            "slate",
            "Slate Gorge · survey spoil",
            (-2884.72, 160.33),
            (-3.62, 15.58),
        ),
        (
            "mine",
            "Old Mine Lane · check the high cut",
            (-2835.29, -2982.92),
            (-0.92, -15.97),
        ),
        (
            "vine",
            "Vineyard Run · check the vines",
            (2968.68, -165.37),
            (7.17, -14.30),
        ),
    ] {
        let marks = (0..=2 * TURN)
            .map(|j| {
                let t = (TURN - TURN.abs_diff(j)) as f32 / TURN as f32;
                ground(x + dx * t, z + dz * t)
            })
            .collect();
        walks.push(Walk { id, name, marks });
    }
    walks
});

const TURN: usize = 8;
const RETURNING: i32 = TURN as i32 + 1;
const STAMP: i32 = i32::MAX;

impl Walk {
    fn inspection(&self) -> bool {
        self.marks.first() == self.marks.last()
    }

    fn key(&self, seat: usize) -> String {
        format!("places:{seat}:walk:{}", self.id)
    }

    fn near(&self, p: Pos, radius: f32) -> bool {
        let mid = self.marks[self.marks.len() / 2];
        mid.dist(p) <= self.marks.len() as f32 + radius && (mid.y - p.y).abs() < radius + 1.
    }

    // Signed count from the chosen entrance. Check every two metres, not
    // just the endpoints: changing levels or cutting a corner loses the run.
    fn step(&self, p: Pos, count: i32) -> i32 {
        let n = self.marks.len();
        let at = |i: usize, radius| {
            let mark = self.marks[i];
            p.dist(mark) < radius && (p.y - mark.y).abs() < 0.45
        };
        let k = count.unsigned_abs() as usize;
        if k == 0 || k >= n {
            return if at(0, 1.) {
                1
            } else if at(n - 1, 1.) {
                -1
            } else {
                0
            };
        }
        let index = |i| if count > 0 { i } else { n - 1 - i };
        if at(index(k), 1.) {
            if k + 1 == n {
                STAMP
            } else {
                count + count.signum()
            }
        } else if at(index(k - 1), 1.55) {
            count
        } else {
            0
        }
    }
}

fn on_foot(g: &Game, i: usize) -> bool {
    let a = &g.players[i];
    a.car.is_none()
        && a.train.is_none()
        && !a.perched
        && !a.gait.airborne
        && !g.changes.contains_key(&format!("places:{i}:jade"))
        && !g.changes.contains_key(&format!("service/ferry/{i}"))
        && !g.changes.contains_key(STREET_RIDER.get(i).as_str())
        && g.changes.get("service/street/hail") != Some(&(i as i32 + 1))
        && g.changes.get("service/lookout/rider") != Some(&(i as i32 + 1))
}

pub(super) fn advance(g: &mut Game) {
    if !g.tick.is_multiple_of(3) {
        return;
    }
    static KEYS: SeatKeys<Vec<String>> =
        SeatKeys::new(|i| WALKS.iter().map(|w| w.key(i)).collect());
    for i in 0..g.players.len() {
        let pos = g.players[i].pos;
        let keys = KEYS.get(i);
        for (walk, key) in WALKS.iter().zip(keys.iter()) {
            let count = g.changes.get(key).copied().unwrap_or(0);
            if count == STAMP {
                continue;
            }
            let next = if walk.near(pos, 2.)
                && on_foot(g, i)
                && (!walk.inspection() || g.players[i].job.is_empty())
            {
                walk.step(pos, count)
            } else {
                0
            };
            if next == count {
                continue;
            }
            if next == 0 {
                g.changes.remove(key);
            } else {
                store(g, key, next);
                let a = &mut g.players[i];
                if walk.inspection() && next == STAMP {
                    a.score = a.score.saturating_add(1);
                    a.say(g.tick, format!("{} · checked · +1 point", walk.name));
                } else if walk.inspection() && next == RETURNING {
                    a.say(g.tick, "Checked · follow blue back to the first stake");
                } else if next == STAMP && (a.until <= g.tick || a.msg.starts_with("PORT MERIDIAN"))
                {
                    a.say(g.tick, format!("Walk discovered · {}", walk.name));
                }
            }
        }
    }
}

pub(super) fn hint(g: &Game, i: usize) -> Option<String> {
    let p = g.players[i].pos;
    let walk = WALKS
        .iter()
        .filter(|w| {
            w.near(p, 2.)
                && w.marks
                    .iter()
                    .any(|m| p.dist(*m) < 1.8 && (p.y - m.y).abs() < 0.45)
        })
        .max_by_key(|w| matches!(g.changes.get(&w.key(i)), Some(&n) if n != STAMP))?;
    if !on_foot(g, i) {
        return None;
    }
    if walk.inspection() && !g.players[i].job.is_empty() {
        return None;
    }
    let state = match g.changes.get(&walk.key(i)) {
        Some(&STAMP) if walk.inspection() => "inspection complete",
        Some(&STAMP) => "walk discovered",
        Some(&n) if walk.inspection() && n >= RETURNING => "return along blue · +1 point",
        None if walk.inspection() => "start at the brass stake · out and back",
        Some(&1) if walk.inspection() => "follow blue out and back · +1 point",
        Some(_) => "follow blue to the far tile",
        None => "start at either end",
    };
    Some(format!("{} · {state}", walk.name))
}

pub(super) fn draw(g: &Game, i: usize, out: &mut Vec<Block>) {
    let eye = g.players[i].pos;
    for w in WALKS.iter().filter(|w| w.near(eye, 36.)) {
        let progress = g.changes.get(&w.key(i)).copied().unwrap_or(0);
        let stamped = progress == STAMP;
        let inspection = w.inspection();
        for (j, &p) in w.marks.iter().enumerate() {
            if inspection && j > TURN {
                break;
            }
            if eye.dist(p) > 36. || (eye.y - p.y).abs() > 2. {
                continue;
            }
            if inspection && (j == 0 || j == TURN) {
                let checked = stamped || (j == TURN && progress >= RETURNING);
                let next = w.marks[1];
                let start = w.marks[0];
                let stake = ground(
                    p.x + (next.z - start.z) * 0.36,
                    p.z - (next.x - start.x) * 0.36,
                );
                for (h, size, paint) in [
                    (0.43, Pos::new(0.09, 0.86, 0.09), 0x755542),
                    (
                        0.86,
                        Pos::new(0.31, 0.27, 0.31),
                        if checked {
                            0x65cf88
                        } else if j == 0 {
                            0xe2bc75
                        } else {
                            0x54bcff
                        },
                    ),
                ] {
                    out.push(Block::part(
                        stake,
                        Pos::new(0., h, 0.),
                        size,
                        paint,
                        0.,
                        0.,
                        0.,
                    ));
                }
            }
            let size = if j == 0 || j + 1 == w.marks.len() {
                0.65
            } else {
                0.24
            };
            out.push(Block::part(
                p,
                Pos::new(0., 0.018, 0.),
                Pos::new(size, 0.012, size),
                if stamped { 0xe2bc75 } else { 0x54bcff },
                FRAC_PI_2 * 0.5,
                0.,
                0.,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Input;

    #[test]
    fn ordinary_controls_cross_each_walk_in_both_directions() {
        assert_eq!(WALKS.iter().filter(|w| !w.inspection()).count(), 5);
        for w in WALKS.iter().filter(|w| !w.inspection()) {
            let mut g = crate::fresh(2);
            let a = w.marks[0];
            let b = *w.marks.last().unwrap();
            for (player, (from, to)) in g.players.iter_mut().zip([(a, b), (b, a)]) {
                player.pos = from;
                player.yaw = (to.x - from.x).atan2(to.z - from.z);
            }
            let mut marks = Vec::new();
            draw(&g, 0, &mut marks);
            assert!(
                marks
                    .iter()
                    .any(|m| m.pos.dist(a) < 0.01 && m.color == 0x54bcff)
            );
            let ticks = (a.dist(b) * 5.).round() as usize;
            let run = Input {
                forward: 1.,
                run: true,
                ..Default::default()
            };
            for t in 0..ticks {
                crate::advance(&mut g, &[run, run]);
                if t == ticks / 2 {
                    assert!(g.changes[&w.key(0)] > 0 && g.changes[&w.key(1)] < 0);
                    g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
                }
            }
            for (i, exit) in [b, a].into_iter().enumerate() {
                let p = g.players[i].pos;
                assert!(
                    p.dist(exit) < 0.1 && (p.y - exit.y).abs() < 0.1,
                    "{} {p:?} → {exit:?}",
                    w.id
                );
                assert_eq!(g.changes.get(&w.key(i)), Some(&STAMP), "{} {i}", w.id);
            }
            marks.clear();
            draw(&g, 0, &mut marks);
            assert!(
                marks
                    .iter()
                    .any(|m| m.pos.dist(b) < 0.01 && m.color == 0xe2bc75)
            );
        }
    }

    #[test]
    fn stacked_parking_and_bridge_deck_are_not_shortcuts() {
        let mut g = crate::fresh(1);
        for x in [-92., -76.] {
            let deck = world::walk(Pos::new(x, 0., -74.), 0., 38., 0);
            let middle = world::walk(deck, -84. - x, 0., 0);
            assert!((middle.y.abs() - 4.).abs() < 0.01);
            assert!(world::walk(middle, 0., 12., 0).z < -28.);
            g.players[0].pos = middle;
            assert!(hint(&g, 0).is_none());
        }
        for z in [226., 254.] {
            let deck = world::walk(Pos::new(4544., 0., 155.), 0., z - 155., 0);
            assert!(deck.y > 3.5 && (deck.z - z).abs() < 0.1);
            assert!(world::walk(deck, 10., 0., 0).x < 4548.);
            assert!(world::solid(Pos::new(4544., 0.62, z)));
            g.players[0].pos = deck;
            assert!(hint(&g, 0).is_none());
        }
    }

    #[test]
    fn no_credit_for_skipping_tiles_riding_or_leaving_the_walk() {
        for w in WALKS.iter() {
            let mut g = crate::fresh(2);
            let key = w.key(0);
            g.players[0].pos = w.marks[0];
            advance(&mut g);
            assert_eq!(g.changes.get(&key), Some(&1));
            g.players[0].pos = w.marks[if w.inspection() {
                TURN
            } else {
                w.marks.len() - 1
            }];
            advance(&mut g);
            assert!(!g.changes.contains_key(&key));
            for (j, &p) in w.marks.iter().enumerate() {
                g.players[0].pos = p;
                g.players[0].gait.airborne = j == 1;
                g.players[1].pos = p;
                g.players[1].car = Some(0);
                advance(&mut g);
                if j == 1 {
                    assert!(!g.changes.contains_key(&key));
                }
            }
            assert_ne!(g.changes.get(&key), Some(&STAMP));
            assert!(!g.changes.contains_key(&w.key(1)));
        }
    }
}
