//! Two-frame postcards. The first exposure is recoverable from the second
//! goal and job_start: weather is a deterministic field, not a client report.
use super::{Game, Pos, cancel, common, pay, rounds::at};
use crate::{buses, env, ferry, places};
use std::sync::LazyLock;

pub(super) const OFFER: &str = "Postcard hunt";
const SECOND: &str = "Second frame";

// Append pairs only: each site's three weather bits are part of the save.
// Either end can open a pair; flipping the low bit gives the other view.
static VIEWS: LazyLock<[(&str, Pos); 6]> = LazyLock::new(|| {
    [
        ("Lantern Court", buses::lantern()),
        ("Switchback Common", common::start()),
        ("Market door", places::market_entrance()),
        ("Market roof", places::market_roof()),
        ("Basin Steps", ferry::landing()),
        ("Crane Quay", ferry::crane_quay()),
    ]
});
const SKY: [&str; 3] = ["dry", "rain", "after-rain"];

fn sky(t: u64, n: usize) -> usize {
    let (_, a) = VIEWS[n];
    if env::rain_at(t, a.x, a.z) {
        1
    } else if env::wet(t, a.x, a.z) >= 0.75 {
        // Only the first half minute of reflections after a shower.
        2
    } else {
        0
    }
}
fn stamp(n: usize, weather: usize) -> i32 {
    1 << (n * SKY.len() + weather)
}
fn album_key(i: usize) -> String {
    format!("jobs:{i}:postcards")
}
fn album(g: &Game, i: usize) -> i32 {
    g.changes.get(&album_key(i)).copied().unwrap_or_default()
}
fn receipt(i: usize, n: usize) -> String {
    format!("jobs:{i}:postcards:{}", n / 2)
}
fn paid(g: &Game, i: usize, n: usize) -> bool {
    g.changes
        .get(&receipt(i, n))
        .is_some_and(|&d| d >= places::day(g.tick))
}
fn view(a: Pos) -> Option<usize> {
    VIEWS.iter().position(|&(_, p)| a == p)
}

pub(super) fn active(job: &str) -> bool {
    matches!(job, OFFER | SECOND)
}

pub(super) fn start(g: &mut Game, i: usize) {
    let p = &g.players[i];
    let book = album(g, i);
    // Standing at a viewpoint overrides the suggestion, even for a rerun.
    let n = (0..VIEWS.len())
        .min_by_key(|&n| {
            let a = VIEWS[n].1;
            (
                !at(p, a),
                paid(g, i, n),
                book & stamp(n, sky(g.tick, n)) != 0,
                (p.pos.dist(a).hypot(p.pos.y - a.y) * 100.) as u32,
            )
        })
        .unwrap();
    let p = &mut g.players[i];
    p.job = OFFER.into();
    p.goal = Some(VIEWS[n].1);
    p.job_start = g.tick;
    p.say(
        g.tick,
        format!(
            "Postcards {}/18 • F at either end • {} ↔ {}",
            book.count_ones(),
            VIEWS[n].0,
            VIEWS[n ^ 1].0
        ),
    );
}

pub(super) fn advance(g: &mut Game, i: usize) {
    let p = &mut g.players[i];
    if p.job == OFFER {
        if let Some(&(_, a)) = VIEWS.iter().find(|&&(_, a)| at(p, a)) {
            p.goal = Some(a);
        }
    } else if p.job == SECOND && (p.job_start > g.tick || p.goal.and_then(view).is_none()) {
        cancel(p);
        p.say(g.tick, "Lost frame • J retake");
    }
}

pub(super) fn interact(g: &mut Game, i: usize) {
    advance(g, i);
    let p = &g.players[i];
    let Some(n) = p.goal.and_then(view) else {
        return;
    };
    if !active(&p.job) || p.hp <= 0 {
        return;
    }
    let (name, a) = VIEWS[n];
    if !at(p, a) {
        let hint = prompt(g, i, a);
        return g.players[i].say(g.tick, hint);
    }
    let now = sky(g.tick, n);
    let (other, b) = VIEWS[n ^ 1];
    if p.job == OFFER {
        let tip = if paid(g, i, n) {
            "album only"
        } else {
            "different sky +$35"
        };
        let p = &mut g.players[i];
        p.job = SECOND.into();
        p.job_start = g.tick;
        p.goal = Some(b);
        return p.say(g.tick, format!("{name} • {} → {other} • {tip}", SKY[now]));
    }

    // File both together. X, recovery and J cannot bank a half trip.
    let first = sky(p.job_start, n ^ 1);
    let before = album(g, i);
    let book = before | stamp(n ^ 1, first) | stamp(n, now);
    let fresh = (book ^ before).count_ones() as i32;
    g.changes.insert(album_key(i), book);
    let cash = g.players[i].cash;
    if paid(g, i, n) {
        cancel(&mut g.players[i]);
    } else {
        g.changes.insert(receipt(i, n), places::day(g.tick));
        pay(g, i, 65 + 25 * fresh + if first != now { 35 } else { 0 });
    }
    let p = &mut g.players[i];
    let reward = if p.cash == cash {
        "album only".into()
    } else {
        format!("+${}", p.cash - cash)
    };
    p.say(
        g.tick,
        format!(
            "{} + {} • {fresh} new • {}/18 • {reward}",
            SKY[first],
            SKY[now],
            book.count_ones()
        ),
    );
}

pub(super) fn prompt(g: &Game, i: usize, a: Pos) -> String {
    let Some(n) = view(a) else {
        return "J retake postcard".into();
    };
    let p = &g.players[i];
    let book = album(g, i);
    let now = sky(g.tick, n);
    let cue = if p.car.is_some() || p.train.is_some() {
        "Exit"
    } else {
        "Walk"
    };
    let status = if paid(g, i, n) {
        "album only"
    } else if p.job == SECOND && sky(p.job_start, n ^ 1) != now {
        "+$35 contrast"
    } else {
        "daily"
    };
    let new = if book & stamp(n, now) == 0 {
        "new "
    } else {
        ""
    };
    if at(p, a) {
        let missing = SKY
            .iter()
            .enumerate()
            .filter_map(|(k, &label)| (book & stamp(n, k) == 0).then_some(label))
            .collect::<Vec<_>>()
            .join("/");
        let progress = if missing.is_empty() {
            "set full".into()
        } else {
            format!("need {missing}")
        };
        return format!(
            "F snap {} • {new}{} • {status} • {progress}",
            VIEWS[n].0, SKY[now]
        );
    }
    format!(
        "{cue} {} • {new}{} • {status} • ΔX{:+.0} Z{:+.0} Y{:+.0}",
        VIEWS[n].0,
        SKY[now],
        a.x - p.pos.x,
        a.z - p.pos.z,
        a.y - p.pos.y
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Player;

    fn game(n: usize) -> Game {
        let mut g = Game {
            players: vec![
                Player {
                    hp: 100,
                    pos: VIEWS[n].1,
                    ..Player::default()
                };
                2
            ],
            ..Game::default()
        };
        start(&mut g, 0);
        g
    }

    #[test]
    fn choose_either_end_but_finish_on_the_right_floor() {
        let mut g = game(0);
        g.players[0].pos = places::market_entrance();
        advance(&mut g, 0);
        assert_eq!(g.players[0].goal, Some(places::market_entrance()));
        interact(&mut g, 0);
        let roof = places::market_roof();
        assert_eq!(g.players[0].goal, Some(roof));
        g.players[0].pos = Pos {
            y: places::market_entrance().y,
            ..roof
        };
        interact(&mut g, 0);
        g.players[0].pos = roof;
        g.players[0].car = Some(0);
        interact(&mut g, 0);
        assert_eq!(g.players[0].job, SECOND);
        cancel(&mut g.players[0]);
        assert!(g.changes.is_empty());
        g.players[0].car = None;
        start(&mut g, 0);
        interact(&mut g, 0);
        assert_eq!(g.players[0].goal, Some(places::market_entrance()));
    }

    #[test]
    fn weather_survives_reload_and_replays_fill_but_do_not_farm() {
        let mut g = game(0);
        assert_eq!(sky(0, 0), 0);
        interact(&mut g, 0);
        let bytes = serde_json::to_vec(&g).unwrap();
        let mut g: Game = serde_json::from_slice(&bytes).unwrap();
        g.tick = 3000;
        g.players[0].pos = VIEWS[1].1;
        assert!(prompt(&g, 0, VIEWS[1].1).contains("contrast"));
        interact(&mut g, 0);
        assert_eq!(album(&g, 0), stamp(0, 0) | stamp(1, 1));
        assert_eq!(album(&g, 1), 0);
        assert!(!paid(&g, 1, 0));
        assert_eq!(g.players[0].cash, 150);
        start(&mut g, 0);
        assert!(prompt(&g, 0, VIEWS[1].1).contains("album only"));
        interact(&mut g, 0);
        g.tick = 5000;
        g.players[0].pos = VIEWS[0].1;
        interact(&mut g, 0);
        assert_ne!(album(&g, 0) & stamp(0, 2), 0);
        assert_eq!(g.players[0].cash, 150);
        assert_eq!(g.players[0].score, 1);
        g.tick += 1440 * 450;
        start(&mut g, 0);
        interact(&mut g, 0);
        g.players[0].pos = VIEWS[1].1;
        interact(&mut g, 0);
        assert_eq!(g.players[0].score, 2);
    }

    #[test]
    fn all_routes_have_separate_receipts_and_complete_the_album() {
        let mut g = game(0);
        for n in [0, 2, 4] {
            for weather in 0..3 {
                for k in [n, n ^ 1] {
                    g.tick = (g.tick..g.tick + 25_000)
                        .find(|&t| sky(t, k) == weather)
                        .unwrap();
                    g.players[0].pos = VIEWS[k].1;
                    if k == n {
                        start(&mut g, 0);
                    }
                    interact(&mut g, 0);
                }
                assert!(g.players[0].job.is_empty());
                assert!(paid(&g, 0, n));
            }
        }
        assert_eq!(album(&g, 0).count_ones(), 18);
        assert_eq!(g.players[0].score, 3);
    }
}
