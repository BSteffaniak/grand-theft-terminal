//! Ridge Street flag raids. Each end of the street backs its own runners.
//! The goal and the stage identify both sides, even after a save mid-raid.
use super::{Block, Game, HZ, Pos, cancel, district, pay, rounds::at, stage, street};

const BOARD: &str = "Flag board";
const TAKE: &str = "Recover flag";
const HOME: &str = "Fly flag";

#[derive(Clone, Copy, PartialEq)]
enum Club {
    Sparks,
    Kites,
}
impl Club {
    fn local(a: Pos) -> Self {
        if a.x < 240. {
            Self::Sparks
        } else {
            Self::Kites
        }
    }
    fn rival(self) -> Self {
        match self {
            Self::Sparks => Self::Kites,
            Self::Kites => Self::Sparks,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Sparks => "Sparks",
            Self::Kites => "Kites",
        }
    }
    fn base(self) -> Pos {
        street(
            match self {
                Self::Sparks => 192.,
                Self::Kites => 288.,
            },
            3.,
        )
    }
    fn key(self, i: usize) -> String {
        format!("jobs:{i}:flags:{}", self.name())
    }
    fn rep(self, g: &Game, i: usize) -> i32 {
        g.changes
            .get(&self.key(i))
            .copied()
            .unwrap_or(0)
            .clamp(-3, 5)
    }
    fn change(self, g: &mut Game, i: usize, by: i32) {
        let next = (self.rep(g, i) + by).clamp(-3, 5);
        g.changes.insert(self.key(i), next);
    }
    fn limit(self, g: &Game, i: usize) -> u64 {
        (55 - 3 * self.rep(g, i)) as u64 * HZ
    }
}

pub(super) fn active(job: &str) -> bool {
    matches!(job, BOARD | TAKE | HOME)
}
fn sponsor(g: &Game, i: usize) -> Option<Club> {
    let p = &g.players[i];
    let a = p.goal?;
    let club = Club::local(a);
    (club.base() == a).then_some(if p.job == TAKE { club.rival() } else { club })
}

pub(super) fn start(g: &mut Game, i: usize) {
    let p = &mut g.players[i];
    let a = Club::local(p.pos).base();
    stage(p, BOARD, a, g.tick);
    p.say(
        g.tick,
        format!(
            "{} • F sign at flag • cross X240 for rival offer",
            district(a)
        ),
    );
}

pub(super) fn advance(g: &mut Game, i: usize) {
    let p = &g.players[i];
    let Some(team) = sponsor(g, i) else {
        return cancel(&mut g.players[i]);
    };
    if p.job == BOARD {
        if Club::local(p.pos) != team {
            start(g, i);
        }
        return;
    }
    if p.car.is_some()
        || p.train.is_some()
        || p.heat > 0
        || p.job_start > g.tick
        || g.changes.contains_key(&format!("places:{i}:jade"))
        || g.changes.contains_key(&format!("service/ferry/{i}"))
        || g.tick - p.job_start >= team.limit(g, i)
    {
        team.change(g, i, -1);
        let p = &mut g.players[i];
        cancel(p);
        p.say(
            g.tick,
            format!(
                "{} lost the flag • rep down • J Boost to recover",
                team.name()
            ),
        );
    }
}

pub(super) fn interact(g: &mut Game, i: usize) {
    let Some(team) = sponsor(g, i) else { return };
    let p = &g.players[i];
    if !at(p, p.goal.unwrap()) || p.heat > 0 {
        let hint = prompt(g, i);
        return g.players[i].say(g.tick, hint);
    }
    let rival = team.rival();
    let p = &mut g.players[i];
    match p.job.as_str() {
        BOARD => {
            p.job_start = g.tick;
            stage(p, TAKE, rival.base(), g.tick);
            p.say(
                g.tick,
                format!("Run to {} • F take our flag • stay on foot!", rival.name()),
            );
        }
        TAKE => {
            stage(p, HOME, team.base(), g.tick);
            p.say(
                g.tick,
                "Flag secured! Sprint back • F plant before time runs out",
            );
        }
        HOME => {
            let prize = 95 + 15 * team.rep(g, i).max(0);
            team.change(g, i, 1);
            rival.change(g, i, -1);
            pay(g, i, prize);
            let standings = standings(g, i, team);
            let p = &mut g.players[i];
            p.say(g.tick, format!("Flag home! {standings} • base ${prize}"));
        }
        _ => (),
    }
}
fn standings(g: &Game, i: usize, team: Club) -> String {
    let rival = team.rival();
    format!(
        "{} {:+} vs {} {:+}",
        team.name(),
        team.rep(g, i),
        rival.name(),
        rival.rep(g, i)
    )
}
pub(super) fn prompt(g: &Game, i: usize) -> String {
    let Some(team) = sponsor(g, i) else {
        return String::new();
    };
    let p = &g.players[i];
    let a = p.goal.unwrap();
    let limit = team.limit(g, i);
    let cue = match p.job.as_str() {
        BOARD if p.heat > 0 => "Lose heat".into(),
        BOARD => format!(
            "F sign • {}s on foot • {}",
            limit / HZ,
            standings(g, i, team)
        ),
        _ => format!(
            "F {} • {:.1}s",
            p.job,
            limit.saturating_sub(g.tick.saturating_sub(p.job_start)) as f32 / HZ as f32
        ),
    };
    format!("{cue} • ΔX{:+.0} Z{:+.0}", a.x - p.pos.x, a.z - p.pos.z)
}

pub(super) fn draw(g: &Game, i: usize, out: &mut Vec<Block>) {
    let Some(team) = sponsor(g, i) else { return };
    let p = &g.players[i];
    let a = if p.job == HOME {
        p.pos
    } else {
        p.goal.unwrap()
    };
    let tint = match team {
        Club::Sparks => 0xff6633,
        Club::Kites => 0x3ad7ff,
    };
    out.push(Block::new(
        Pos::new(a.x, a.y + 1.3, a.z),
        0.06,
        2.6,
        0.06,
        0xffffff,
    ));
    for n in 0..6 {
        let x = n as f32 * 0.16;
        let wave = (g.tick as f32 * 0.25 - x * 6.).sin() * x * 0.18;
        out.push(Block::new(
            Pos::new(a.x + x, a.y + 2.32, a.z + wave),
            0.17,
            0.54 - x * 0.4,
            0.08,
            tint,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Input, Player};
    fn step(g: &mut Game, action: char, strafe: f32) {
        crate::advance(
            g,
            &[Input {
                action,
                run: true,
                strafe,
                ..Default::default()
            }],
        );
    }
    fn signed() -> Game {
        let mut g = Game {
            players: vec![Player {
                pos: Club::Sparks.base(),
                hp: 100,
                ..Default::default()
            }],
            ..Default::default()
        };
        for _ in 0..4 {
            step(&mut g, 'j', 0.);
        }
        assert_eq!(g.players[0].job, "Boost");
        step(&mut g, 'f', 0.);
        assert_eq!(g.players[0].job, BOARD);
        step(&mut g, 'f', 0.);
        assert_eq!(g.players[0].job, TAKE);
        g
    }
    #[test]
    fn sprint_over_district_line_and_recover_after_reload() {
        let mut g = signed();
        for (direction, stage) in [(1., HOME), (-1., "")] {
            for _ in 0..480 {
                step(&mut g, '\0', direction);
            }
            step(&mut g, 'f', 0.);
            assert_eq!(g.players[0].job, stage, "{:?}", g.players[0].pos);
            g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        }
        step(&mut g, 'f', 0.);
        assert_eq!((g.players[0].cash, g.players[0].score), (95, 1));
        assert_eq!(Club::Sparks.rep(&g, 0), 1);
        assert_eq!(Club::Kites.rep(&g, 0), -1);
        assert_eq!(Club::Kites.rep(&g, 1), 0);
        assert_eq!(Club::Sparks.limit(&g, 0), 52 * HZ);
    }
    #[test]
    fn losing_a_flag_costs_rep_once_but_leaving_is_free() {
        for action in ['x', '\0'] {
            let mut g = signed();
            if action != 'x' {
                g.tick += 55 * HZ;
            }
            step(&mut g, action, 0.);
            step(&mut g, '\0', 0.);
            assert_eq!(Club::Sparks.rep(&g, 0), if action == 'x' { 0 } else { -1 });
            assert!(g.players[0].job.is_empty());
            assert_eq!(g.players[0].cash, 0);
        }
    }
}
