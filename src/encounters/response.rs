//! Two public street scenes. The city clock drives both routes, even with no
//! seats connected. Only interventions need saving; nobody owns a call.
use super::*;
use std::f32::consts::{FRAC_PI_2, PI};

const TIP: &str = "service/enc/response/plate";
const AID: &str = "service/enc/response/aid";
const PATROL: u32 = 0x21468c;
const RESCUE: u32 = 0xf5f5ea;
const RED: u32 = 0xff3535;
const MINT: u32 = 0x37eaca;

// Seconds at 30 Hz. Different periods keep the two calls out of lockstep.
const CHASE: u64 = 54 * 30;
const CALL: u64 = 71 * 30;

// Save the low tick word. The elapsed time is unambiguous within one
// incident, including across a word rollover. Expire on the quiet stretch.
fn intervention(g: &Game, key: &str, age: u64) -> Option<u64> {
    let elapsed = (g.tick as u32).wrapping_sub(*g.changes.get(key)? as u32);
    age.checked_sub(u64::from(elapsed))
}

pub(super) fn advance(g: &mut Game) {
    for (key, period, end) in [(TIP, CHASE, 36 * 30), (AID, CALL, 44 * 30)] {
        let age = g.tick % period;
        if g.changes.contains_key(key) && (age >= end || intervention(g, key, age).is_none()) {
            g.changes.remove(key);
        }
    }
}

struct Pursuit {
    target: Pos,
    patrol: Pos,
    officer: Option<Pos>,
    can_report: bool,
}

// Westbound on Jade. Reading the plate lets the patrol intercept early;
// otherwise they catch up at the west end of the run on their own.
fn pursuit(g: &Game) -> Option<Pursuit> {
    let age = g.tick % CHASE;
    let tip = intervention(g, TIP, age);
    let brake = tip.unwrap_or(27 * 30) as f32 / 30.;
    let t = age as f32 / 30.;
    let since = t - brake;
    if since >= 9. {
        return None;
    }
    let x = 135. - 10. * t.min(brake + 1.);
    let gap = 16. - 10. * (since - 1.).clamp(0., 1.);
    Some(Pursuit {
        target: ground(x, 82.5),
        patrol: ground(x + gap, 82.5),
        officer: (since >= 2.).then(|| ground(x + 6. - 2. * (since - 2.).min(2.5), 84.)),
        can_report: tip.is_none() && since < 0.,
    })
}

struct Rescue {
    unit: Pos,
    medic: Option<Pos>,
    patient: Option<Pos>,
    helped: bool,
}

// Meridian west curb: approach, walk out, treat, escort back, drive south.
// First aid shortens treatment, never skips the walk to or from the patient.
fn rescue(g: &Game) -> Option<Rescue> {
    let age = g.tick % CALL;
    let aid = intervention(g, AID, age);
    let t = age as f32 / 30.;
    let leave = aid.map_or(26., |tick| (tick as f32 / 30. + 2.).clamp(16., 26.));
    let boarded = leave + 3.;
    if t >= boarded + 15. {
        return None;
    }
    let z = 44. + 8. * ((12. - t).max(0.) - (t - boarded).max(0.));
    let back = ((t - leave) / 3.).clamp(0., 1.);
    let walk = ((t - 12.) / 3.).clamp(0., 1.) - back;
    Some(Rescue {
        unit: ground(-3., z),
        medic: (12. ..boarded)
            .contains(&t)
            .then(|| ground(-4.4 - 2.6 * walk, 44.)),
        patient: (t < boarded).then(|| ground(-7. + 2.6 * back, 45.)),
        helped: aid.is_some(),
    })
}

struct Action {
    key: &'static str,
    title: &'static str,
    cash: i32,
}

fn action(g: &Game, i: usize) -> Option<Action> {
    let p = g.players.get(i)?;
    if p.car.is_some() || p.train.is_some() || p.perched || p.gait.airborne {
        return None;
    }
    if let Some(chase) = pursuit(g)
        && chase.can_report
        && near(p.pos, chase.target, 12.)
    {
        return Some(Action {
            key: TIP,
            title: "Radio red car plate",
            cash: 45,
        });
    }
    if g.tick % CALL < 26 * 30
        && let Some(call) = rescue(g)
        && !call.helped
        && near(p.pos, call.patient?, 3.)
    {
        return Some(Action {
            key: AID,
            title: "Give first aid",
            cash: 35,
        });
    }
    None
}

pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    let a = action(g, i)?;
    Some(format!("E {} · ${}", a.title, a.cash))
}

pub(super) fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    if input.action != 'e' {
        return false;
    }
    let Some(a) = action(g, i) else {
        return false;
    };
    g.changes.insert(a.key.into(), g.tick as i32);
    award(g, i, a.cash, a.title);
    true
}

fn beacon(out: &mut Vec<Block>, p: Pos, yaw: f32, tick: u64) {
    for (x, color) in [(-0.35, RED), (0.35, 0x298aff)] {
        let lit = (tick % 18 < 9) == (x < 0.);
        out.push(Block::part(
            p,
            Pos::new(x, 1.65, 0.),
            Pos::new(0.7, 0.22, 0.34),
            if lit { color } else { 0x343952 },
            yaw,
            0.,
            0.,
        ));
    }
}

pub(super) fn blocks(g: &Game, i: usize, out: &mut Vec<Block>) {
    let eye = g.players[i].pos;
    if let Some(c) = pursuit(g)
        && eye.dist(c.target) < 110.
    {
        auto(out, c.target, -FRAC_PI_2, RED);
        auto(out, c.patrol, -FRAC_PI_2, PATROL);
        beacon(out, c.patrol, -FRAC_PI_2, g.tick);
        if let Some(p) = c.officer {
            person(out, p, -FRAC_PI_2, PATROL);
        }
    }
    if let Some(r) = rescue(g) {
        if eye.dist(r.unit) < 110. {
            auto(out, r.unit, PI, RESCUE);
            beacon(out, r.unit, PI, g.tick);
        }
        if let Some(p) = r.patient
            && eye.dist(p) < 90.
        {
            person(out, p, FRAC_PI_2, 0xffb13d);
            let color = if r.helped { MINT } else { RED };
            for (w, h) in [(0.8, 0.24), (0.24, 0.8)] {
                out.push(Block::new(
                    Pos::new(p.x, p.y + 2.35, p.z),
                    w,
                    h,
                    0.24,
                    color,
                ));
            }
        }
        if let Some(p) = r.medic
            && eye.dist(p) < 90.
        {
            person(out, p, 0., MINT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(pos: Pos) -> Game {
        Game {
            players: vec![
                Player {
                    pos,
                    hp: 100,
                    ..Default::default()
                };
                2
            ],
            ..Default::default()
        }
    }
    fn press(g: &mut Game, i: usize, action: char) -> bool {
        ride(
            g,
            i,
            Input {
                action,
                ..Default::default()
            },
        )
    }

    #[test]
    fn unattended_calls_move_resolve_and_recur() {
        let mut g = Game::default();
        let start = pursuit(&g).unwrap();
        let unit = rescue(&g).unwrap().unit;
        g.tick = 30;
        advance(&mut g);
        assert!(pursuit(&g).unwrap().patrol.x < start.patrol.x);
        assert!(rescue(&g).unwrap().unit.z < unit.z);
        g.tick = 30 * 30;
        assert!(pursuit(&g).unwrap().officer.is_some());
        assert!(rescue(&g).unwrap().patient.is_none());
        g.tick = 45 * 30;
        assert!(pursuit(&g).is_none() && rescue(&g).is_none());
        g.tick = CHASE;
        assert_eq!(pursuit(&g).unwrap().target, start.target);
        g.tick = CALL;
        assert_eq!(rescue(&g).unwrap().unit, unit);
        assert!(g.changes.is_empty());
    }

    #[test]
    fn plate_tip_stops_visible_chase_early_and_pays_once() {
        let mut g = at(ground(135., 87.));
        let mut out = Vec::new();
        blocks(&g, 0, &mut out);
        assert!(!out.is_empty());
        assert!(prompt(&g, 0).unwrap().contains("$45"));
        assert!(!press(&mut g, 0, 'f'));
        assert!(press(&mut g, 0, 'e'));
        assert!(!press(&mut g, 1, 'e'));
        assert_eq!(g.players[0].cash, 45);
        assert_eq!(g.players[1].cash, 0);
        g.tick = 90;
        let chase = pursuit(&g).unwrap();
        assert_eq!(chase.target.x, 125.);
        assert!(chase.officer.is_some());
        g.tick = CHASE;
        advance(&mut g);
        assert!(g.changes.is_empty());
        assert!(press(&mut g, 1, 'e'));
    }

    #[test]
    fn leave_and_rejoin_before_the_medic_finishes() {
        let curb = ground(-7., 45.);
        let mut g = at(curb);
        assert!(prompt(&g, 0).unwrap().contains("$35"));
        g.players[0].pos = ground(60., 45.);
        g.tick = 13 * 30;
        advance(&mut g);
        assert!(!press(&mut g, 0, 'e'));
        let walking = rescue(&g).unwrap().medic.unwrap();
        g.tick = 15 * 30;
        assert!(rescue(&g).unwrap().medic.unwrap().x < walking.x);
        g.players[0].pos = curb;
        assert!(press(&mut g, 0, 'e'));
        assert_eq!(g.players[0].cash, 35);
        let mut saved = g.clone();
        assert!(!press(&mut saved, 1, 'e'));
        saved.tick = 21 * 30;
        assert!(rescue(&saved).unwrap().unit.z < 44.);
        saved.tick = CALL;
        advance(&mut saved);
        assert!(saved.changes.is_empty());
        assert!(press(&mut saved, 1, 'e'));
    }
}
