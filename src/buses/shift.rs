//! Player relief duty: a guided extra, never a takeover of another seat's
//! scheduled bus. The driver controls traction, braking and door timing.
use super::*;

const OWNER: &str = "service/bus/relief/driver";
const LINE: &str = "service/bus/relief/line";
const DIST: &str = "service/bus/relief/mm";
const SPEED: &str = "service/bus/relief/speed";
const OPEN: &str = "service/bus/relief/dwell";
const AGE: &str = "service/bus/relief/age";
const ROUGH: &str = "service/bus/relief/rough";
const LEG_INDEX: &str = "service/bus/relief/leg";
const CIRCUIT: &str = "service/bus/relief/circuit";
const TURN: &str = "service/bus/relief/turn";
const BYPASS: &str = "service/bus/relief/bypass";
const TURN_TIME: i32 = 180;
const BOARDED: &str = "service/bus/relief/boarded";
pub(super) const PARTY: usize = 3;
const DWELL_TIME: i32 = 90;

fn get(g: &Game, k: &str) -> i32 {
    g.changes.get(k).copied().unwrap_or(0)
}
pub(super) fn active(g: &Game, i: usize) -> bool {
    get(g, OWNER) == i as i32 + 1
}
fn line(g: &Game) -> Option<&'static Route> {
    route(get(g, LINE) as usize)
}
pub(super) fn leg(g: &Game, r: &Route) -> usize {
    get(g, LEG_INDEX) as usize % r.stops.len()
}
fn left(g: &Game, r: &Route) -> f32 {
    r.distance(leg(g, r)) - get(g, DIST) as f32 / 1000.
}

pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    if !active(g, i) {
        return None;
    }
    let r = line(g)?;
    let k = leg(g, r);
    let hint = if get(g, TURN) > 0 {
        "Turning · wait"
    } else if get(g, OPEN) > 0 {
        "Doors open · wait"
    } else if get(g, BOARDED) == 0 {
        "E board before moving"
    } else if stop_line(g, r).is_some() {
        "Red · automatic brake · wait for green"
    } else {
        "W power · S brake · E unload"
    };
    let score = if get(g, ROUGH) != 0 {
        "rough stop · no pay"
    } else {
        "smooth"
    };
    let seconds = (deadline(r, k) - get(g, AGE)).max(0) as u64;
    Some(format!(
        "{} relief {}/{} → {} · {:.1}m · {:.1}m/s · {hint} · {}s · {score} · J quit",
        r.name,
        k + 1,
        if get(g, CIRCUIT) != 0 {
            r.stops.len()
        } else {
            1
        },
        r.stops[r.next(k)].name,
        left(g, r),
        get(g, SPEED) as f32 / 1000.,
        seconds.div_ceil(30)
    ))
}

pub(super) fn available(g: &Game, r: &Route) -> bool {
    let wait = r.arrivals(0, g.tick)[0];
    get(g, OWNER) == 0 && wait >= 300 && g.tick % DAY + wait < DAY && g.tick % DAY >= r.boards[0][0]
}

pub(super) fn start(g: &mut Game, i: usize, r: &Route, circuit: bool) -> bool {
    if !available(g, r) {
        g.players[i].say(g.tick, "Bay occupied · try after departure");
        return true;
    }
    g.changes.insert(CIRCUIT.into(), i32::from(circuit));
    g.changes.insert(OWNER.into(), i as i32 + 1);
    g.changes.insert(LINE.into(), r.first as i32);
    g.players[i].say(
        g.tick,
        "Relief · E load · W accelerate · S brake · stop within 2m",
    );
    drive(g, i, Input::default())
}

pub(super) fn bus(g: &Game) -> Option<(&'static Route, Pose, bool, usize)> {
    if get(g, OWNER) == 0 {
        return None;
    }
    let r = line(g)?;
    let k = leg(g, r);
    let fraction = (get(g, DIST) as f32 / 1000. / r.distance(k)).clamp(0., 1.);
    // Invert the scheduled ease so manual speed is real distance per second.
    let u = 0.5 - ((1. - 2. * fraction).asin() / 3.).sin();
    let call = Call {
        k,
        start: 0,
        close: 0,
        end: 100000,
        delay: 0,
        last: false,
        bypass: get(g, BYPASS),
        hold: 0,
    };
    let mut n = get(g, BOARDED) as usize;
    if n == 0 && get(g, OPEN) > 0 {
        n = (DWELL_TIME - get(g, OPEN)) as usize * PARTY / DWELL_TIME as usize;
    }
    let t = if get(g, TURN) > 0 {
        call.end - get(g, TURN) as u64
    } else if get(g, OPEN) > 0 && get(g, BOARDED) > 0 {
        call.end
    } else {
        (u * (call.end - if r.turning(k) { TURN_TIME as u64 } else { 0 }) as f32) as u64
    };
    Some((r, r.pose(call, t), get(g, OPEN) > 0, n))
}

fn finish(g: &mut Game, i: usize, r: &Route, served: bool) {
    let from = leg(g, r);
    let pay = if served { 50 * (from as i32 + 1) } else { 0 };
    let k = if left(g, r) < r.distance(from) * 0.5 {
        r.next(from)
    } else {
        from
    };
    #[cfg(test)]
    eprintln!(
        "{} tick {} stop {from} exit {k} pay={pay} rough={}",
        r.name,
        g.tick,
        get(g, ROUGH)
    );
    g.players[i].pos = r.stops[k].p;
    g.players[i].cash = g.players[i].cash.saturating_add(pay);
    g.players[i].say(
        g.tick,
        if served {
            format!("On time · {} smooth stops · +${pay}", from + 1)
        } else {
            "Relief ended · no pay".to_owned()
        },
    );
    for key in [
        OWNER, LINE, DIST, SPEED, OPEN, AGE, ROUGH, BOARDED, TURN, LEG_INDEX, CIRCUIT, BYPASS,
    ] {
        g.changes.remove(key);
    }
}

fn stop_line(g: &Game, r: &Route) -> Option<f32> {
    let (d, north) = r.approach(leg(g, r))?;
    let gap = d - get(g, DIST) as f32 / 1000.;
    ((0.0..32.).contains(&gap) && (!green(g.tick, north) || reserved(g))).then_some(gap)
}

fn deadline(r: &Route, k: usize) -> i32 {
    450 + (r.distance(k) * 5.) as i32 + if r.turning(k) { TURN_TIME } else { 0 }
}

pub(super) fn drive(g: &mut Game, i: usize, input: Input) -> bool {
    let Some(r) = line(g) else {
        g.changes.remove(OWNER);
        return false;
    };
    let age = get(g, AGE) + 1;
    let k = leg(g, r);
    if input.action == 'j' || age > deadline(r, k) {
        #[cfg(test)]
        eprintln!(
            "{} leg {k} late={} ticks",
            r.name,
            (age - deadline(r, k)).max(0)
        );
        finish(g, i, r, false);
        return true;
    }
    g.changes.insert(AGE.into(), age);
    let v = get(g, SPEED);
    let dwell = get(g, OPEN);
    let turn = get(g, TURN);
    if turn > 0 {
        g.changes.insert(TURN.into(), turn - 1);
        if turn == 1 {
            g.changes.insert(OPEN.into(), DWELL_TIME);
        }
    } else if dwell > 0 {
        g.changes.insert(OPEN.into(), dwell - 1);
        if dwell == 1 {
            if get(g, BOARDED) > 0 {
                #[cfg(test)]
                {
                    let aboard = get(g, BOARDED);
                    let slack = deadline(r, k) - age;
                    let gap = left(g, r);
                    eprintln!(
                        "{} tick {} stop {k} aboard={aboard} gap={gap:.3}m slack={slack} ticks",
                        r.name, g.tick
                    );
                    assert_eq!(aboard, PARTY as i32);
                    assert!(v == 0 && (0.0..=2.).contains(&gap) && slack >= 0);
                }
                if get(g, CIRCUIT) == 0 || r.next(k) == 0 {
                    finish(g, i, r, get(g, ROUGH) == 0);
                    return true;
                }
                // Keep the score in escrow: abandoning a later bay forfeits the duty.
                g.changes.insert(LEG_INDEX.into(), r.next(k) as i32);
                for key in [DIST, AGE, BOARDED, BYPASS] {
                    g.changes.remove(key);
                }
            } else {
                g.changes.insert(BOARDED.into(), PARTY as i32);
            }
        }
    } else if input.action == 'e' && v == 0 {
        if (get(g, DIST) == 0 && get(g, BOARDED) == 0) || (left(g, r) <= 2. && get(g, BOARDED) > 0)
        {
            if r.turning(k) && get(g, BOARDED) > 0 {
                g.changes.insert(TURN.into(), TURN_TIME);
            } else {
                g.changes.insert(OPEN.into(), DWELL_TIME);
            }
        }
    } else {
        let dv = if input.handbrake {
            -300
        } else if input.forward < 0. {
            -100
        } else if input.forward > 0. {
            80
        } else {
            -8
        };
        if (input.handbrake && v > 500) || (v > 3000 && left(g, r) < 2.) {
            g.changes.insert(ROUGH.into(), 1);
        }
        let mut speed = (v + dv).clamp(0, 11500);
        if let Some(gap) = stop_line(g, r) {
            speed = speed.min(((6. * gap).sqrt() * 1000.) as i32);
            speed = speed.min((gap * 30000.) as i32);
            if speed < 30 {
                speed = 0;
                g.changes.insert(AGE.into(), age - 1);
            }
        }
        #[cfg(test)]
        if v > 0 && speed == 0 {
            eprintln!(
                "{} tick {} leg {k} stopped: last dv=-{v} mm/s handbrake={} gap={:.3}m",
                r.name,
                g.tick,
                input.handbrake,
                left(g, r)
            );
        }
        g.changes.insert(SPEED.into(), speed);
        *g.changes.entry(DIST.into()).or_default() += speed / 30;
        if left(g, r) < 0. || (get(g, DIST) > 0 && get(g, BOARDED) == 0) {
            finish(g, i, r, false);
            return true;
        }
    }
    if r.circular
        && k == 0
        && get(g, BYPASS) == 0
        && get(g, DIST) > 0
        && let Some((_, b, _, _)) = bus(g)
        && let Some(site) = meridian_bypass(g, b.p, b.yaw)
    {
        g.changes.insert(BYPASS.into(), site);
    }
    if let Some((_, b, _, _)) = bus(g) {
        g.players[i].pos = b.local(-0.6, 0.47, 4.);
        g.players[i].yaw = b.yaw;
    }
    true
}

#[test]
fn missed_boarding_and_late_duties_forfeit_every_line() {
    for r in ROUTES.iter() {
        let mut g = Game {
            tick: r.calls[0][0].close + 1,
            players: vec![Player {
                pos: r.stops[0].p,
                ..Default::default()
            }],
            ..Default::default()
        };
        let power = Input {
            forward: 1.,
            ..Default::default()
        };
        assert!(ride(
            &mut g,
            0,
            Input {
                action: 'j',
                ..power
            }
        ));
        assert!(active(&g, 0));
        let step = |g: &mut Game, cmd| {
            g.tick += 1;
            assert!(ride(g, 0, cmd));
        };
        let mut skip = g.clone();
        step(&mut skip, power);
        assert!(!active(&skip, 0) && skip.players[0].cash == 0);

        step(
            &mut g,
            Input {
                action: 'e',
                ..Default::default()
            },
        );
        for _ in 0..DWELL_TIME {
            step(&mut g, Input::default());
        }
        assert_eq!(bus(&g).unwrap().3, PARTY);
        let mut rough = g.clone();
        for _ in 0..10 {
            step(&mut rough, power);
        }
        step(
            &mut rough,
            Input {
                handbrake: true,
                ..Default::default()
            },
        );
        assert_eq!(get(&rough, ROUGH), 1);
        assert!(prompt(&rough, 0).unwrap().contains("no pay"));

        // A red signal can pause the duty clock. Count only charged ticks.
        let limit = deadline(r, 0);
        // Allow several complete red/green cycles even on short legs.
        for _ in 0..8 * limit {
            if get(&g, AGE) == limit {
                break;
            }
            step(&mut g, Input::default());
        }
        assert_eq!(get(&g, AGE), limit);
        assert!(active(&g, 0));
        step(&mut g, Input::default());
        assert!(!active(&g, 0) && g.players[0].cash == 0);
        assert_eq!(g.players[0].pos, r.stops[0].p);
    }
}
