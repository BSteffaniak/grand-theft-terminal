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
fn left(g: &Game, r: &Route) -> f32 {
    r.distance(0) - get(g, DIST) as f32 / 1000.
}

pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    if !active(g, i) {
        return None;
    }
    let r = line(g)?;
    let hint = if get(g, OPEN) > 0 {
        "Doors open · wait"
    } else if get(g, BOARDED) == 0 {
        "E board before moving"
    } else if stop_line(g, r).is_some() {
        "Red · automatic brake · wait for green"
    } else {
        "W power · S brake · E unload"
    };
    Some(format!(
        "{} relief → {} · {:.1}m · {:.1}m/s · {hint} · J quit",
        r.name,
        r.stops[1].name,
        left(g, r),
        get(g, SPEED) as f32 / 1000.
    ))
}

pub(super) fn available(g: &Game, r: &Route) -> bool {
    if r.quay() {
        return false;
    }
    let wait = r.arrivals(0, g.tick)[0];
    get(g, OWNER) == 0 && wait >= 300 && g.tick % DAY + wait < DAY && g.tick % DAY >= r.boards[0][0]
}

pub(super) fn start(g: &mut Game, i: usize, r: &Route) -> bool {
    if !available(g, r) {
        g.players[i].say(g.tick, "Bay occupied · try after departure");
        return true;
    }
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
    let fraction = (get(g, DIST) as f32 / 1000. / r.distance(0)).clamp(0., 1.);
    // Invert the scheduled ease so manual speed is real distance per second.
    let u = 0.5 - ((1. - 2. * fraction).asin() / 3.).sin();
    let call = Call {
        k: 0,
        start: 0,
        close: 0,
        end: 100000,
        delay: 0,
        last: false,
        bypass: 0,
        hold: 0,
    };
    let mut n = get(g, BOARDED) as usize;
    if n == 0 && get(g, OPEN) > 0 {
        n = (DWELL_TIME - get(g, OPEN)) as usize * PARTY / DWELL_TIME as usize;
    }
    Some((r, r.pose(call, (u * 100000.) as u64), get(g, OPEN) > 0, n))
}

fn finish(g: &mut Game, i: usize, r: &Route, served: bool) {
    let pay = if served { 50 } else { 0 };
    let k = usize::from(left(g, r) < r.distance(0) * 0.5);
    g.players[i].pos = r.stops[k].p;
    g.players[i].cash = g.players[i].cash.saturating_add(pay);
    g.players[i].say(
        g.tick,
        if served {
            "On time · smooth stop · +$50"
        } else {
            "Relief ended · no pay"
        },
    );
    for key in [OWNER, LINE, DIST, SPEED, OPEN, AGE, ROUGH, BOARDED] {
        g.changes.remove(key);
    }
}

fn stop_line(g: &Game, r: &Route) -> Option<f32> {
    let (d, north) = r.approach(0)?;
    let gap = d - get(g, DIST) as f32 / 1000.;
    ((0.0..32.).contains(&gap) && (!green(g.tick, north) || reserved(g))).then_some(gap)
}

pub(super) fn drive(g: &mut Game, i: usize, input: Input) -> bool {
    let Some(r) = line(g) else {
        g.changes.remove(OWNER);
        return false;
    };
    let age = get(g, AGE) + 1;
    let deadline = 450 + (r.distance(0) * 5.) as i32;
    if input.action == 'j' || age > deadline {
        finish(g, i, r, false);
        return true;
    }
    g.changes.insert(AGE.into(), age);
    let v = get(g, SPEED);
    let dwell = get(g, OPEN);
    if dwell > 0 {
        g.changes.insert(OPEN.into(), dwell - 1);
        if dwell == 1 {
            if get(g, BOARDED) > 0 {
                let smooth = get(g, ROUGH) == 0;
                finish(g, i, r, smooth);
                return true;
            }
            g.changes.insert(BOARDED.into(), PARTY as i32);
        }
    } else if input.action == 'e' && v == 0 {
        if (get(g, DIST) == 0 && get(g, BOARDED) == 0) || (left(g, r) <= 2. && get(g, BOARDED) > 0)
        {
            g.changes.insert(OPEN.into(), DWELL_TIME);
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
        g.changes.insert(SPEED.into(), speed);
        *g.changes.entry(DIST.into()).or_default() += speed / 30;
        if left(g, r) < 0. || (get(g, DIST) > 0 && get(g, BOARDED) == 0) {
            finish(g, i, r, false);
            return true;
        }
    }
    if let Some((_, b, _, _)) = bus(g) {
        g.players[i].pos = b.local(-0.6, 0.47, 4.);
        g.players[i].yaw = b.yaw;
    }
    true
}
