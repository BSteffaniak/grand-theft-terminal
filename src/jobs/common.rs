//! Switchback Common: a practice court and a daily timed shuttle run.
//! The markers are chalk, not obstacles; each seat keeps its own rally.
use super::{Block, Game, HZ, Pos, cancel, pay, rounds::at, stage, street};
use crate::{env::minutes, places::day};

pub(super) const COURT: &str = "Court volley";
pub(super) const RACE: &str = "Park sprint";
const LEFT: &str = "Left volley";
const RIGHT: &str = "Right volley";
const MATCH: &str = "Match point";
const TURN: &str = "Sprint turn";
const FINISH: &str = "Sprint home";
const FLIGHT: u64 = 2 * HZ;
const LIMIT: u64 = 10 * HZ;

pub(super) fn start() -> Pos {
    street(-80., 400.)
}
fn mark(job: &str) -> Pos {
    match job {
        LEFT => street(-82., 400.),
        RIGHT => street(-78., 400.),
        TURN => street(-80., 420.),
        _ => start(),
    }
}
pub(super) fn active(job: &str) -> bool {
    matches!(job, COURT | LEFT | RIGHT | MATCH | RACE | TURN | FINISH)
}
fn open(t: u64) -> bool {
    (960..1080).contains(&minutes(t))
}
fn receipt(i: usize, job: &str) -> String {
    let sport = if matches!(job, RACE | TURN | FINISH) {
        "sprint"
    } else {
        "volley"
    };
    format!("jobs:{i}:{sport}")
}
fn won(g: &Game, i: usize) -> bool {
    g.changes
        .get(&receipt(i, &g.players[i].job))
        .is_some_and(|&d| d >= day(g.tick))
}

pub(super) fn advance(g: &mut Game, i: usize) {
    let t = g.tick;
    let p = &mut g.players[i];
    let age = t.saturating_sub(p.job_start);
    let (reset, reason) = match p.job.as_str() {
        LEFT | RIGHT | MATCH if age >= FLIGHT => (COURT, "Miss • F serve again"),
        TURN | FINISH if !open(t) || day(t) != day(p.job_start) => {
            (RACE, "Sprint closed • back at 16:00")
        }
        TURN | FINISH if age >= LIMIT || p.car.is_some() || p.train.is_some() => {
            (RACE, "Run ended • F restart on foot")
        }
        _ => return,
    };
    stage(p, reset, start(), t);
    p.say(t, reason);
}

pub(super) fn interact(g: &mut Game, i: usize) {
    let p = &g.players[i];
    let t = g.tick;
    let job = p.job.as_str();
    let target = mark(job);
    if !at(p, target) || (job == RACE && !open(t)) {
        let hint = prompt(g, i, target);
        return g.players[i].say(t, hint);
    }
    if matches!(job, LEFT | RIGHT | MATCH) && t.saturating_sub(p.job_start) < HZ {
        let p = &mut g.players[i];
        stage(p, COURT, start(), t);
        return p.say(t, "Too early • wait for gold • F serve again");
    }
    let next = match job {
        COURT => LEFT,
        LEFT => RIGHT,
        RIGHT => MATCH,
        RACE => TURN,
        TURN => FINISH,
        MATCH | FINISH => {
            let practice = won(g, i);
            let key = receipt(i, job);
            let sprint = job == FINISH;
            let result = if sprint {
                let ticks = t.saturating_sub(p.job_start) as i32;
                let best = g.changes.entry(format!("{key}:best")).or_insert(ticks);
                *best = (*best).min(ticks);
                format!(
                    "{:.2}s • best {:.2}s",
                    ticks as f32 / HZ as f32,
                    *best as f32 / HZ as f32
                )
            } else {
                "3 returns".into()
            };
            if practice {
                let p = &mut g.players[i];
                cancel(p);
                return p.say(t, format!("Practice • {result} • J retry"));
            }
            g.changes.insert(key, day(t));
            pay(g, i, if sprint { 95 } else { 65 });
            if sprint {
                g.players[i].msg.push_str(&format!(" • {result}"));
            }
            return;
        }
        _ => return,
    };
    let p = &mut g.players[i];
    if next != FINISH {
        p.job_start = t;
    }
    stage(p, next, mark(next), t);
    p.say(
        t,
        match next {
            TURN => "Run north (+Z) • F turn • 10s total",
            FINISH => "Run back (−Z) • F finish",
            LEFT => "West (−X) • F on gold",
            RIGHT => "East (+X) • F on gold",
            _ => "Centre • F on gold",
        },
    );
}

pub(super) fn prompt(g: &Game, i: usize, a: Pos) -> String {
    let p = &g.players[i];
    let age = g.tick.saturating_sub(p.job_start);
    let practice = if matches!(p.job.as_str(), COURT | RACE) && won(g, i) {
        "Practice only • "
    } else {
        ""
    };
    let cue = match p.job.as_str() {
        RACE if !open(g.tick) => return "Switchback sprint • 16:00–18:00 • J next".into(),
        RACE => "F start 10s sprint".into(),
        COURT => "F serve • return 3 on gold".into(),
        TURN | FINISH => format!(
            "F {} • {:.1}s",
            p.job,
            LIMIT.saturating_sub(age) as f32 / HZ as f32
        ),
        _ if age < HZ => format!("{} • wait", p.job),
        _ => format!("{} • F now!", p.job),
    };
    format!(
        "{practice}{cue} • ΔX{:+.0} Z{:+.0}",
        a.x - p.pos.x,
        a.z - p.pos.z
    )
}

pub(super) fn blocks(g: &Game, i: usize, out: &mut Vec<Block>) {
    let p = &g.players[i];
    if (p.pos.x + 80.).abs() > 90. || (p.pos.z - 400.).abs() > 110. {
        return;
    }
    for x in [-83., -80., -77.] {
        for z in [399., 401., 406.] {
            let mut a = street(x, z);
            a.y += 0.04;
            out.push(Block::new(a, 0.45, 0.06, 0.45, 0xffffff));
        }
    }
    if open(g.tick) {
        for z in [400., 420.] {
            for x in [-81.7, -78.3] {
                let mut a = street(x, z);
                a.y += 0.23;
                out.push(Block::new(a, 0.32, 0.46, 0.32, 0xff6030));
            }
        }
    }
    if matches!(p.job.as_str(), LEFT | RIGHT | MATCH) {
        let age = g.tick.saturating_sub(p.job_start);
        let u = (age as f32 / HZ as f32).min(1.);
        let goal = mark(&p.job);
        let mut ball = street(-80. + (goal.x + 80.) * u, 406. - 6. * u);
        ball.y += 1.2 + 6. * u * (1. - u);
        let color = if age < HZ { 0x62ccff } else { 0xffdd45 };
        out.push(Block::new(ball, 0.38, 0.38, 0.38, color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        jobs::{MENU, act},
        model::Player,
        world,
    };

    fn enter(job: &str, minute: u64) -> Game {
        let mut g = Game {
            tick: (minute - 350) * 450,
            players: vec![Player {
                pos: start(),
                hp: 100,
                ..Default::default()
            }],
            ..Default::default()
        };
        for _ in MENU {
            act(&mut g, 0, 'j');
            if g.players[0].job == job {
                return g;
            }
        }
        panic!("missing {job}");
    }

    fn run(g: &mut Game, frames: usize, dx: f32, dz: f32) {
        for _ in 0..frames {
            g.tick += 1;
            world::motion(&mut g.players[0], dx, dz, false, g.tick);
            act(g, 0, '\0');
        }
    }

    #[test]
    fn volley_requires_position_and_timing() {
        let mut g = enter(COURT, 600);
        act(&mut g, 0, 'f');
        let mut missed = g.clone();
        missed.tick += FLIGHT;
        act(&mut missed, 0, '\0');
        assert_eq!(missed.players[0].job, COURT);
        run(&mut g, 10, -0.2, 0.);
        let mut early = g.clone();
        act(&mut early, 0, 'f');
        assert_eq!(early.players[0].job, COURT);
        run(&mut g, 20, 0., 0.);
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, RIGHT);
        run(&mut g, 30, 4. / 30., 0.);
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, MATCH);
        run(&mut g, 30, -2. / 30., 0.);
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].cash, 65);
        assert!(g.changes.contains_key(&receipt(0, COURT)));
    }

    #[test]
    fn sprint_practice_improves_best_without_another_purse() {
        use crate::model::Input;
        let mut g = enter(RACE, 960);
        let key = |action| Input {
            action,
            ..Input::default()
        };
        for (delay, best, prizes) in [(15, 217, 1), (0, 202, 1), (10, 202, 2)] {
            if prizes == 2 {
                g.tick += 1440 * 450;
            }
            for _ in 0..64 {
                if g.players[0].job == RACE {
                    break;
                }
                crate::advance(&mut g, &[key('j')]);
            }
            assert_eq!(crate::jobs::prompt(&g, 0).contains("Practice"), delay == 0);
            crate::advance(&mut g, &[key('f')]);
            for _ in 0..delay {
                crate::advance(&mut g, &[]);
            }
            for forward in [1., -1.] {
                for _ in 0..100 {
                    crate::advance(
                        &mut g,
                        &[Input {
                            forward,
                            run: true,
                            ..Input::default()
                        }],
                    );
                }
                crate::advance(&mut g, &[key('f')]);
            }
            assert!(g.players[0].job.is_empty());
            assert_eq!(g.players[0].cash, 95 * prizes);
            assert_eq!(g.players[0].score, prizes as u32);
            assert_eq!(g.changes["jobs:0:sprint:best"], best);
        }
    }

    #[test]
    fn sprint_runs_both_legs_on_one_clock_and_closes() {
        let mut g = enter(RACE, 959);
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, RACE);
        g.tick += 450;
        act(&mut g, 0, 'f');
        run(&mut g, 100, 0., 0.2);
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, FINISH);
        let mut slow = g.clone();
        slow.tick += 200;
        act(&mut slow, 0, '\0');
        assert_eq!(slow.players[0].job, RACE);
        let mut closed = g.clone();
        closed.tick = (1080 - 350) * 450;
        act(&mut closed, 0, '\0');
        assert_eq!(closed.players[0].job, RACE);
        run(&mut g, 100, 0., -0.2);
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].cash, 95);
        assert!(g.changes.contains_key(&receipt(0, RACE)));
    }
}
