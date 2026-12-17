//! Skyhook: one live baton. The escort opts in with a fresh jump after
//! the toss signal, not by merely being paired or standing in the ring.
use super::*;

const RUN: &str = "Skyhook run";
const WIND: &str = "Skyhook windup";
const TOSS: &str = "Skyhook toss";
const HOME: &str = "Skyhook anchor";

pub(super) fn active(job: &str) -> bool {
    matches!(job, RUN | WIND | TOSS | HOME)
}

fn escort(g: &Game, i: usize) -> Option<usize> {
    crew::partner(g, i).filter(|&s| crew::compatible(g, i, s) && crew::eligible(g, s))
}

fn on_foot(g: &Game, i: usize) -> bool {
    let p = &g.players[i];
    p.hp > 0
        && p.train.is_none()
        && p.car.is_none()
        && !p.perched
        && !g.changes.contains_key(&format!("places:{i}:jade"))
        && !g.changes.contains_key(&format!("service/ferry/{i}"))
}

fn next_gate(p: &Player, a: Pos) -> Pos {
    leg(a, if p.score.is_multiple_of(2) { 80. } else { -80. })
}

pub(super) fn start(g: &mut Game, i: usize) {
    let t = g.tick;
    let p = &g.players[i];
    let Some(a) = p.goal.filter(|&a| p.job == "Relay" && near(p.pos, a, 8.)) else {
        return;
    };
    let Some(s) = escort(g, i) else { return };
    if !on_foot(g, i)
        || p.gait.airborne
        || !on_foot(g, s)
        || g.players[s].gait.airborne
        || !near(g.players[s].pos, a, 8.)
    {
        return g.players[i].say(t, "Skyhook • both on foot within 8m to start");
    }
    let gate = next_gate(p, a);
    if near(a, gate, 16.) {
        return g.players[i].say(t, "Short road • J retry on a through street");
    }
    g.players[i].job_start = t;
    stage(&mut g.players[i], RUN, gate, t);
    g.players[s].say(
        t,
        "Skyhook • follow gold • jump only on signal to take baton",
    );
}

fn remaining(p: &Player, t: u64) -> u64 {
    let seconds = if matches!(p.job.as_str(), WIND | TOSS) {
        5
    } else {
        90
    };
    (seconds * HZ).saturating_sub(t.saturating_sub(p.job_start))
}

fn end(g: &mut Game, i: usize) {
    cancel(&mut g.players[i]);
    g.players[i].say(g.tick, "Skyhook ended • J retry");
}

pub(super) fn advance(g: &mut Game, i: usize) {
    let t = g.tick;
    let p = &g.players[i];
    if !active(&p.job) {
        return;
    }
    let (Some(s), Some(a)) = (escort(g, i), p.goal) else {
        return end(g, i);
    };
    let q = &g.players[s];
    if remaining(p, t) == 0 || !on_foot(g, i) || !on_foot(g, s) || q.job_start > p.job_start {
        return end(g, i);
    }
    if !matches!(p.job.as_str(), WIND | TOSS) {
        return;
    }
    if !near(p.pos, a, 4.) || !near(q.pos, a, 4.) {
        return end(g, i);
    }
    // Wait for a neutral receiver after the countdown. A jump in progress
    // when F was pressed (including the other seat's same tick) cannot count.
    if p.job == WIND {
        if t.saturating_sub(p.job_start) >= HZ && !q.gait.airborne && !q.jump_held {
            g.players[i].job = TOSS.into();
            g.players[s].say(t, "Jump now to accept Skyhook anchor • X decline");
        }
        return;
    }
    if !q.jump_held || !q.gait.airborne || q.vertical_speed <= 0. {
        return;
    }
    let finish = next_gate(p, a);
    if near(a, finish, 16.) {
        return end(g, i);
    }
    let passer = &mut g.players[i];
    passer.job = "Crew".into();
    passer.goal = Some(finish);
    passer.job_start = t;
    passer.say(t, "Caught! Escort to gold for half pay");
    g.players[s].job_start = t;
    stage(&mut g.players[s], HOME, finish, t);
}

pub(super) fn interact(g: &mut Game, i: usize) {
    let t = g.tick;
    let p = &g.players[i];
    if !matches!(p.job.as_str(), RUN | HOME) {
        return;
    }
    let (Some(s), Some(a)) = (escort(g, i), p.goal) else {
        return end(g, i);
    };
    let q = &g.players[s];
    let finish = p.job == HOME;
    let radius = if finish { 6. } else { 4. };
    if !near(p.pos, a, radius) || !near(q.pos, a, radius) || p.gait.airborne || q.gait.airborne {
        let hint = prompt(g, i);
        return g.players[i].say(t, hint);
    }
    if finish {
        // Both within 6m guarantees the regular 12m escort cut on level
        // ground. Check the deck too so the runner can never claim solo.
        if near(p.pos, q.pos, 12.) {
            pay(g, i, 360);
        }
        return;
    }
    g.players[i].job_start = t;
    stage(&mut g.players[i], WIND, a, t);
    g.players[s].say(t, "Release jump • wait for signal • X decline");
}

pub(super) fn prompt(g: &Game, i: usize) -> String {
    let p = &g.players[i];
    let Some(a) = p.goal else {
        return String::new();
    };
    let cue = match p.job.as_str() {
        RUN => "Both 4m • F toss & escort",
        WIND => "Stay 4m • winding up",
        TOSS => "Stay 4m • Crew jump to catch",
        HOME => "Both 6m • F finish",
        _ => return String::new(),
    };
    format!(
        "{cue} • ΔX{:+.0} Z{:+.0} • {}s",
        a.x - p.pos.x,
        a.z - p.pos.z,
        remaining(p, g.tick).div_ceil(HZ)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch() -> Game {
        let mut g = Game {
            players: vec![
                Player {
                    pos: street(0., 0.),
                    hp: 100,
                    job: "Crew".into(),
                    ..Default::default()
                };
                3
            ],
            ..Default::default()
        };
        act(&mut g, 0, 'k');
        act(&mut g, 1, 'k');
        assert_eq!(crew::partner(&g, 0), Some(1));
        for _ in MENU {
            act(&mut g, 0, 'j');
            if g.players[0].job == "Relay" {
                break;
            }
        }
        let mut regular = g.clone();
        act(&mut regular, 0, 'f');
        assert_eq!(regular.players[0].job, "Exchange");
        assert_eq!(regular.players[1].job, "Crew");

        act(&mut g, 0, 'k');
        assert_eq!(g.players[0].job, RUN);
        assert_eq!(g.players[1].job, "Crew");
        assert_eq!(g.players[1].goal, g.players[0].goal);
        g
    }

    fn windup() -> Game {
        let mut g = launch();
        let gate = g.players[0].goal.unwrap();
        g.players[0].pos = gate;
        g.players[2].pos = gate;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, RUN, "a stranger cannot receive");
        g.players[1].pos = gate;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, WIND);
        g
    }

    #[test]
    fn fresh_jump_transfers_once_and_finish_requires_the_original_pair() {
        let mut g = windup();
        g.players[1].jump_held = true;
        g.tick += HZ;
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, WIND);
        g.players[1].jump_held = false;
        act(&mut g, 0, '\0');
        assert_eq!(g.players[0].job, TOSS);
        assert_eq!(g.players[1].job, "Crew");
        let jump = crate::model::Input {
            handbrake: true,
            ..Default::default()
        };
        crate::advance(&mut g, &[Default::default(), jump]);
        // Seat zero sees seat one's jump on its next dispatch.
        crate::advance(&mut g, &[]);
        assert_eq!(g.players[0].job, "Crew");
        assert_eq!(g.players[1].job, HOME);
        let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        let finish = g.players[1].goal.unwrap();
        assert_eq!(g.players[0].goal, Some(finish));
        for _ in 0..40 {
            crate::advance(&mut g, &[]);
        }
        g.players[1].pos = finish;
        g.players[2].pos = finish;
        act(&mut g, 1, 'f');
        assert!(g.players.iter().all(|p| p.cash == 0));
        g.players[0].pos = finish;
        act(&mut g, 1, 'f');
        act(&mut g, 1, 'f');
        assert_eq!(
            g.players
                .iter()
                .map(|p| (p.cash, p.score))
                .collect::<Vec<_>>(),
            [(180, 1), (400, 1), (0, 0)]
        );
        assert_eq!(g.players[0].goal, None);
        assert_eq!(crew::partner(&g, 1), Some(0));
    }

    #[test]
    fn missed_signal_or_withdrawal_never_takes_the_escort_job() {
        for key in ['\0', 'x', 'j'] {
            let mut g = windup();
            g.tick += HZ;
            act(&mut g, 0, '\0');
            act(&mut g, 1, key);
            let job = g.players[1].job.clone();
            if key == '\0' {
                g.tick += 4 * HZ;
            }
            act(&mut g, 0, '\0');
            assert!(g.players[0].job.is_empty());
            assert_eq!(g.players[1].job, job);
            assert!(g.players.iter().all(|p| p.score == 0));
        }
    }
}
