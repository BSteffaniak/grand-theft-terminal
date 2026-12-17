//! Chimney Dash, First Rise. The job name is the next checkpoint; the clock
//! runs continuously from the chalk line, including time spent on the rail.
use super::*;
use crate::places::day;

const READY: &str = "Chimney Dash";
const LIMIT: u64 = 20 * HZ;

#[derive(Clone, Copy)]
enum Gate {
    Air,
    Deck,
    Rail,
}
use Gate::*;

// Clear of the west staircase and NE plant. The return line runs between
// the bakery stacks. Only the north parapet calls for a walking jump.
const COURSE: &[(&str, Gate, f32, f32, &str)] = &[
    ("Eave leap", Air, 21., 30., "Run + jump east through gold"),
    ("Eave pad", Deck, 24., 30., "Land on gold"),
    (
        "North lip",
        Rail,
        24.,
        36.,
        "Walk north • jump from blue onto rail",
    ),
    ("Backstep", Deck, 24., 32., "Step south off rail onto gold"),
    (
        "Stack leap",
        Air,
        24.,
        25.,
        "Run south • jump from blue between stacks",
    ),
    ("Dash finish", Deck, 24., 21., "Land past the stacks"),
];

fn index(job: &str) -> Option<usize> {
    COURSE.iter().position(|g| g.0 == job)
}
pub(super) fn active(job: &str) -> bool {
    job == READY || index(job).is_some()
}
fn line() -> Pos {
    Pos::new(
        18.,
        crate::world::roof(spawn()).expect("First Rise roof"),
        30.,
    )
}
fn target(n: usize) -> Pos {
    let (_, gate, x, z, _) = COURSE[n];
    Pos::new(
        x,
        line().y
            + match gate {
                Air => 1.2,
                Deck => 0.,
                Rail => 1.,
            },
        z,
    )
}
fn aim(p: &mut Player, n: usize, t: u64) {
    stage(p, COURSE[n].0, target(n), t);
    p.say(t, COURSE[n].4);
}

pub(super) fn start(g: &mut Game, i: usize) {
    let p = &mut g.players[i];
    p.job_start = 0;
    stage(p, READY, line(), g.tick);
    p.say(
        g.tick,
        "Chimney Dash • First Rise west stairs to roof • F at stripe",
    );
}

pub(super) fn interact(g: &mut Game, i: usize) {
    let p = &mut g.players[i];
    if p.job == READY && rounds::at(p, line()) {
        p.job_start = g.tick;
        aim(p, 0, g.tick);
    } else {
        let hint = prompt(g, i);
        g.players[i].say(g.tick, hint);
    }
}

fn paid(g: &Game, i: usize) -> bool {
    g.changes
        .get(&format!("jobs:{i}:dash"))
        .is_some_and(|&d| d >= day(g.tick))
}
fn finish(g: &mut Game, i: usize, ticks: i32) {
    let best = g
        .changes
        .entry(format!("jobs:{i}:dash:best"))
        .or_insert(ticks);
    *best = (*best).min(ticks);
    let time = format!(
        "{:.2}s • best {:.2}s",
        ticks as f32 / HZ as f32,
        *best as f32 / HZ as f32
    );
    if paid(g, i) {
        let p = &mut g.players[i];
        cancel(p);
        p.say(g.tick, format!("Practice • {time}"));
    } else {
        g.changes.insert(format!("jobs:{i}:dash"), day(g.tick));
        pay(g, i, 120);
        g.players[i].msg.push_str(&format!(" • {time}"));
    }
}

pub(super) fn advance(g: &mut Game, i: usize) {
    let p = &g.players[i];
    let Some(n) = index(&p.job) else { return };
    let age = g.tick.saturating_sub(p.job_start);
    let a = target(n);
    if age >= LIMIT
        || p.job_start > g.tick
        || p.car.is_some()
        || p.train.is_some()
        || p.pos.y < line().y - 0.3
        || p.pos.dist(line()) > 24.
    {
        start(g, i);
        return g.players[i].say(
            g.tick,
            if age >= LIMIT {
                "Time up • F at stripe to retry"
            } else {
                "Off course • F at stripe to retry"
            },
        );
    }
    // F is suppressed in flight and on perches. A fly-by of the rail
    // doesn't qualify; the jump solver must actually settle the feet.
    let hit = match COURSE[n].1 {
        Air => {
            p.gait.airborne
                && p.jump_floor.is_none()
                && p.pos.dist(a) < 1.2
                && (p.pos.y - a.y).abs() < 0.4
        }
        Deck => rounds::at(p, a),
        Rail => {
            p.perched && !p.gait.airborne && p.pos.dist(a) < 1.3 && (p.pos.y - a.y).abs() < 0.02
        }
    };
    if hit && p.hp > 0 {
        if n + 1 == COURSE.len() {
            finish(g, i, age as i32);
        } else {
            aim(&mut g.players[i], n + 1, g.tick);
        }
    }
}

pub(super) fn prompt(g: &Game, i: usize) -> String {
    let p = &g.players[i];
    if let Some(n) = index(&p.job) {
        let left = LIMIT.saturating_sub(g.tick.saturating_sub(p.job_start));
        format!(
            "Dash {}/{} • {:.1}s • {}",
            n + 1,
            COURSE.len(),
            left as f32 / HZ as f32,
            COURSE[n].4
        )
    } else {
        let prize = if paid(g, i) { "practice" } else { "$120 daily" };
        format!(
            "First Rise roof • west stairs • F at stripe • {}s • {prize}",
            LIMIT / HZ
        )
    }
}

pub(super) fn draw(g: &Game, i: usize, out: &mut Vec<Block>) {
    let p = &g.players[i];
    if !active(&p.job) || p.pos.dist(line()) > 100. {
        return;
    }
    let n = index(&p.job);
    let a = n.map_or_else(line, target);
    let east = n.is_none() || n == Some(0);
    let mut stripe = |mut pos: Pos, width, depth, color| {
        pos.y += 0.04;
        let (w, d) = if east { (depth, width) } else { (width, depth) };
        out.push(Block::new(pos, w, 0.08, d, color));
    };
    stripe(a, 2.4, 0.32, 0xffcc28);
    if let Some(n) = n {
        let z = match COURSE[n].1 {
            Air if east => line().z,
            Air => a.z + 3.,
            Rail => a.z - 2.3,
            Deck => return,
        };
        stripe(
            Pos::new(if east { line().x } else { a.x }, line().y, z),
            2.4,
            0.55,
            0x38bcff,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Input;

    fn ready() -> Game {
        let mut g = crate::fresh(1);
        for _ in 0..16 {
            act(&mut g, 0, 'j');
        }
        assert_eq!(g.players[0].job, common::RACE);
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, READY);
        g.players[0].pos = line();
        g.players[0].yaw = 0.;
        act(&mut g, 0, 'f');
        g
    }

    fn steps(g: &mut Game, count: usize, forward: f32, strafe: f32, run: bool, jump: bool) {
        for k in 0..count {
            crate::advance(
                g,
                &[Input {
                    forward,
                    strafe,
                    run,
                    handbrake: jump && k == 0,
                    ..Default::default()
                }],
            );
        }
    }

    #[test]
    fn run_the_roof_and_resume_on_the_parapet() {
        let mut g = ready();
        steps(&mut g, 30, 0., 1., true, true);
        assert_eq!(g.players[0].job, "North lip");
        steps(&mut g, 36, 1., 0., false, false);
        steps(&mut g, 22, 1., 0., false, true);
        assert!(g.players[0].perched);
        assert_eq!(g.players[0].job, "Backstep");
        g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        steps(&mut g, 39, -1., 0., false, false);
        assert_eq!(g.players[0].job, "Stack leap");
        steps(&mut g, 20, -1., 0., true, false);
        steps(&mut g, 29, -1., 0., true, true);
        assert!(g.players[0].job.is_empty());
        assert_eq!(g.players[0].score, 1);
        assert_eq!(g.changes["jobs:0:dash:best"], g.tick as i32);
        let cash = g.players[0].cash;
        let mut saved: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        assert!(paid(&saved, 0));
        assert!(!paid(&saved, 1));
        finish(&mut saved, 0, 165);
        assert_eq!(saved.players[0].cash, cash);
        assert_eq!(saved.changes["jobs:0:dash:best"], 165);
    }

    #[test]
    fn running_under_gate_and_expired_finish_do_not_count() {
        let mut g = ready();
        steps(&mut g, 30, 0., 1., true, false);
        assert_eq!(g.players[0].job, "Eave leap");
        let last = COURSE.len() - 1;
        aim(&mut g.players[0], last, g.tick);
        g.players[0].pos = target(last);
        g.tick = LIMIT;
        advance(&mut g, 0);
        assert_eq!(g.players[0].job, READY);
        assert_eq!(g.players[0].score, 0);
        assert!(!paid(&g, 0));
    }
}
