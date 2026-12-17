//! Outdoor wind atlas and one paid walk per landmark and player.
//! Indoor stops stand beside the joinery in grand_rooms, in metres from
//! the centre of each plate.
use super::*;

mod sights;

/// Call from world::blocks alongside terrain::works::emit.
pub(super) fn emit(g: &Game, seat: usize, out: &mut Vec<Block>) {
    sights::emit(g, seat, out);
}

struct Stop(i32, f32, f32, &'static str);

fn route(site: Landmark) -> (&'static [Stop], i32) {
    match site {
        Landmark::Crown => (
            &[
                Stop(0, 6., -18.2, "Collect reception brief"),
                Stop(3, 9.4, 14.7, "Deliver to glass suite"),
            ],
            45,
        ),
        Landmark::Works => (
            &[
                Stop(0, -15.4, -28., "Sign at dispatch desk"),
                Stop(0, 4.5, -8.7, "Lift jade crate"),
                Stop(0, 20., 27.2, "Stock rear rack"),
            ],
            35,
        ),
        Landmark::Guild => (
            &[
                Stop(0, 8., -10.2, "Take lectern request"),
                Stop(1, 19., 15.4, "Pull port ledger"),
                Stop(1, 21., -12., "File at reading table"),
            ],
            40,
        ),
        Landmark::Court => (
            &[
                Stop(0, 5.2, -20., "Scoop jasmine from jars"),
                Stop(0, 4., -22.2, "Brew at prep bench"),
                Stop(0, 22.6, -9., "Serve tea at table"),
            ],
            25,
        ),
        Landmark::Glass => (
            &[
                Stop(0, 5.5, -29., "Clip palm cutting"),
                Stop(0, 50., -13.4, "Root at potting table"),
                Stop(0, 43., 0., "Plant in tall grove"),
            ],
            30,
        ),
        Landmark::Hotel => (
            &[
                Stop(0, -10., -10.3, "Collect guest letter"),
                Stop(5, -38.6, 12.8, "Leave on suite ledge"),
            ],
            50,
        ),
    }
}

struct Visit {
    key: String,
    step: usize,
    stops: &'static [Stop],
    pay: i32,
    goal: Pos,
    here: bool,
    via_lift: bool,
}

fn visit(g: &Game, i: usize) -> Option<Visit> {
    let player = g.players.get(i)?;
    let p = player.pos;
    let h = nearby(p)?;
    let site = h.landmark()?;
    // Never mask a service, a lift door or the flight. Lights are the
    // whole-room default; only the small current stop borrows E from them.
    if player.car.is_some()
        || player.train.is_some()
        || !matches!(action(g, i), Some(Action::Light(_)))
    {
        return None;
    }
    let (x, z) = h.metric(p);
    let layout = h.layout();
    if layout.stair.is_some_and(|r| r.encloses(x, z, 0.)) {
        return None;
    }
    // places is saved and sent only to this seat by net's private snapshot.
    let key = format!("places:{i}:errand:{}", h.seed);
    let step = g.changes.get(&key).copied().unwrap_or_default() as usize;
    let (stops, pay) = route(site);
    let &Stop(f, x, z, _) = stops.get(step)?;
    let via_lift = f != h.floor(p.y);
    let goal = if via_lift {
        let Rect(cx, cz, _, d) = layout.lift?;
        h.point(cx, p.y, cz - d / 2. - 0.95)
    } else {
        h.point(x, h.y(f), z)
    };
    Some(Visit {
        key,
        step,
        stops,
        pay,
        goal,
        here: !via_lift && p.dist(goal) < 0.85,
        via_lift,
    })
}

const COMPASS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

fn bearing(p: Pos, goal: Pos) -> &'static str {
    let angle = (goal.x - p.x).atan2(goal.z - p.z);
    let sector = (angle / std::f32::consts::FRAC_PI_4).round() as i32;
    COMPASS[sector.rem_euclid(8) as usize]
}

pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    let Some(v) = visit(g, i) else {
        return sights::prompt(g, i);
    };
    let Stop(f, _, _, task) = v.stops[v.step];
    let progress = format!("{}/{}", v.step + 1, v.stops.len());
    if v.here {
        return Some(format!("E {task} • {progress} • ${}", v.pay));
    }
    let p = g.players[i].pos;
    let dir = bearing(p, v.goal);
    let via = if v.via_lift { "lift " } else { "" };
    Some(format!(
        "{progress} {task} • F{} {via}{dir}{:.0}m • E Lights",
        f + 1,
        p.dist(v.goal)
    ))
}

pub(super) fn interact(g: &mut Game, i: usize) -> bool {
    let Some(v) = visit(g, i).filter(|v| v.here) else {
        return sights::interact(g, i);
    };
    let next = v.step + 1;
    g.changes.insert(v.key, next as i32);
    let player = &mut g.players[i];
    if let Some(Stop(f, _, _, task)) = v.stops.get(next) {
        player.say(
            g.tick,
            format!("{next}/{} done • F{}: {task}", v.stops.len(), f + 1),
        );
    } else {
        player.cash = player.cash.saturating_add(v.pay);
        player.say(g.tick, format!("Errand complete • +${}", v.pay));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Player;

    fn go(g: &mut Game, h: House, x: f32, z: f32) {
        let p = g.players[0].pos;
        let q = h.point(x, p.y, z);
        let end = walk(p, q.x - p.x, q.z - p.z, g.tick);
        assert!(
            end.dist(q) < 0.08 && (end.y - q.y).abs() < 0.05,
            "{:?}: stopped at {:?}, wanted {x},{z}",
            h.landmark(),
            h.metric(end)
        );
        g.players[0].pos = end;
    }

    fn ride(g: &mut Game, h: House, f: i32) {
        let x = h.layout().lift.unwrap().0;
        go(g, h, x, -2.75);
        assert!(prompt(g, 0).is_none() && !interact(g, 0));
        assert!(super::super::interact(g, 0));
        g.tick = LEG * f as u64;
        g.players[0].pos = walk(g.players[0].pos, 0., 0., g.tick);
        assert!(prompt(g, 0).is_none() && !interact(g, 0));
        assert!(super::super::interact(g, 0));
        assert!((g.players[0].pos.y - h.y(f)).abs() < 0.05);
    }

    #[test]
    fn walk_all_errands_and_pay_once_per_seat() {
        use Landmark::*;
        assert_eq!(plan::sites().len(), 6);
        for &h in plan::sites() {
            let site = h.landmark().unwrap();
            let (stops, pay) = route(site);
            let (entry, front) = h.layout().service;
            let pos = h.point(entry, h.y(0), front);
            let mut g = Game {
                players: vec![
                    Player {
                        pos,
                        ..Default::default()
                    };
                    2
                ],
                ..Default::default()
            };
            assert!(prompt(&g, 0).is_none() && !interact(&mut g, 0));
            for (n, &Stop(f, x, z, task)) in stops.iter().enumerate() {
                // Walk from the public threshold via actual aisles and doors.
                let aisle: &[(f32, f32)] = match (site, n) {
                    (Crown, 0) => &[(0., -18.2)],
                    (Crown, 1) => &[(18.3, -18.2)],
                    (Works, 0) => &[(0., -24.), (-14., -24.), (-14., -28.)],
                    (Works, 1) => &[(-14., -28.), (-14., -21.), (0., -21.), (0., -8.7)],
                    (Works, 2) => &[(4.5, 0.), (15., 0.), (15., 19.), (20., 19.)],
                    (Guild, 0) => &[(0., -10.2)],
                    (Guild, 1) => &[(0., -10.2), (0., -20.), (30.3, -20.)],
                    (Guild, 2) => &[(22., 15.4), (22., -12.)],
                    (Court, 0) => &[(0., -14.), (2.3, -14.), (2.3, -20.)],
                    (Court, 2) => &[(2.3, -22.2), (2.3, -13.), (22.6, -13.)],
                    (Glass, 0) => &[(0., -29.)],
                    (Glass, 1) => &[(45., -29.), (45., -13.4)],
                    (Glass, 2) => &[(43., -13.4)],
                    (Hotel, 0) => &[(-10., -13.5)],
                    (Hotel, 1) => &[(-10., -14.), (-72.8, -14.)],
                    _ => &[],
                };
                for &(a, b) in aisle {
                    go(&mut g, h, a, b);
                }
                if f != h.floor(g.players[0].pos.y) {
                    assert!(prompt(&g, 0).unwrap().contains("lift"));
                    ride(&mut g, h, f);
                    match site {
                        Crown => {
                            go(&mut g, h, 9.5, -2.75);
                            go(&mut g, h, 9.5, 10.);
                        }
                        Guild => {
                            go(&mut g, h, 22., -2.75);
                            go(&mut g, h, 22., 15.4);
                        }
                        Hotel => {
                            go(&mut g, h, -69., -2.75);
                            go(&mut g, h, -69., 4.);
                            go(&mut g, h, -39.2, 4.);
                            go(&mut g, h, -39.2, 10.);
                        }
                        _ => unreachable!(),
                    }
                }
                go(&mut g, h, x, z);
                assert!(prompt(&g, 0).unwrap().starts_with(&format!("E {task}")));
                assert!(interact(&mut g, 0));
                g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
                assert!(!interact(&mut g, 0));
                assert_eq!(
                    g.players[0].cash,
                    if n + 1 == stops.len() { pay } else { 0 }
                );
            }
            assert!(prompt(&g, 0).is_none());
            let Stop(_, x, z, _) = stops[0];
            g.players[1].pos = h.point(x, h.y(0), z);
            assert!(interact(&mut g, 1));
            assert_eq!(g.players[1].cash, 0);
        }
    }
}
