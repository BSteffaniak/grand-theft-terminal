//! Southbound Meridian services. Progress lives in the authority snapshot;
//! neither the camera nor a blocked tick advances a vehicle or earns a receipt.
use super::*;

pub(super) const MEDIC: &str = "service/street/medic";
const CLEARED: &str = "service/street/assisted";
const COLLECTION: &str = "service/street/collection";
const EMPTIED: &str = "service/street/emptied";
const ENTRY: i32 = 68;
const EXIT: i32 = 12;
const DWELL: i32 = 150;
const LIFT: i32 = 90;
const STOP: i32 = 60;

// Five progress units per metre, including a stationary service interval.
fn vehicle(n: i32, stop: i32, dwell: i32, x: f32, color: u32) -> Option<Car> {
    if !(1..=(ENTRY - EXIT) * 5 + dwell).contains(&n) {
        return None;
    }
    let hold = (n - (ENTRY - stop) * 5).clamp(0, dwell);
    let z = ENTRY as f32 - (n - hold) as f32 / 5.;
    Some(Car {
        pos: ground(x, z),
        yaw: PI,
        spin: (n - hold) as f32 / 1.7,
        color,
        ..Default::default()
    })
}

pub(super) fn medic(g: &Game) -> Option<Car> {
    let site = get(g, SITE);
    if !(22..=58).contains(&site) {
        return None;
    }
    vehicle(get(g, MEDIC), site, DWELL, -2.2, 0xf7f1da)
}

pub(super) fn collector(g: &Game) -> Option<Car> {
    vehicle(get(g, COLLECTION), STOP, LIFT, -4.7, 0x247968)
}

pub(super) fn lifting(g: &Game) -> f32 {
    let t = (get(g, COLLECTION) - (ENTRY - STOP) * 5).clamp(0, LIFT);
    t.min(LIFT - t) as f32 / (LIFT / 2) as f32
}

pub(super) fn treating(g: &Game) -> bool {
    let t = get(g, MEDIC) - (ENTRY - get(g, SITE)) * 5;
    (0..DWELL).contains(&t) && get(g, MEDIC) > 0
}

// Lateral clearance permits a pass beside a parked car, not through the
// swept nose of a car pulling into the bay. The west curb has no eastbound
// cab or flour stops; the only competing scheduled movement is parking.
fn conflict(a: Pos, b: Pos) -> bool {
    (a.y - b.y).abs() < 1.8 && (a.x - b.x).abs() < 2.35 && (a.z - b.z).abs() < 5.6
}

pub(super) fn reserved_lane(g: &Game, p: Pos) -> bool {
    [medic(g), collector(g)]
        .into_iter()
        .flatten()
        .any(|c| conflict(p, c.pos))
}

fn blocked(g: &Game, p: Pos) -> bool {
    let n = get(g, PARK);
    (n > 0 && conflict(p, parking(g, n).pos))
        || g.cars.iter().any(|c| {
            (p.y - c.pos.y).abs() < 1.8
                && (p.x - c.pos.x).abs() < 2.2 + 2.4 * c.yaw.sin().abs()
                && (p.z - c.pos.z).abs() < 5.6
        })
}

pub(super) fn dispatch(g: &mut Game) {
    let age = get(g, INCIDENT);
    let site = get(g, SITE);
    let n = get(g, MEDIC);
    if (n > 0 || age > 0) && !(22..=58).contains(&site) {
        set(g, MEDIC, 0);
        set(g, INCIDENT, 0);
        set(g, SITE, 0);
    } else if n > 0 || age > 0 {
        // Keep the stop while the unit drives out, even if the warning
        // timed out behind a player blockade. No second dispatch on reload.
        let next = n.saturating_add(1);
        if let Some(c) = vehicle(next, site, DWELL, -2.2, 0xf7f1da) {
            if !blocked(g, c.pos) {
                set(g, MEDIC, next);
                if next == (ENTRY - site) * 5 + DWELL {
                    let total = get(g, CLEARED).saturating_add(1);
                    set(g, CLEARED, total);
                    set(g, INCIDENT, 0);
                }
            }
        } else {
            set(g, MEDIC, 0);
            set(g, SITE, 0);
        }
    } else if site != 0 {
        set(g, SITE, 0);
    }
}

pub(super) fn collect(g: &mut Game) {
    let n = get(g, COLLECTION);
    let day = (g.tick / DAY) as i32 + 1;
    if n == 0
        && (get(g, EMPTIED) >= day
            || !(380..395).contains(&env::minutes(g.tick))
            || get(g, INCIDENT) > 0
            || get(g, PARK) > 0)
    {
        return;
    }
    let next = n.saturating_add(1);
    if let Some(c) = vehicle(next, STOP, LIFT, -4.7, 0x247968) {
        if !blocked(g, c.pos) {
            set(g, COLLECTION, next);
            if next == (ENTRY - STOP) * 5 + LIFT {
                set(g, EMPTIED, day);
            }
        }
    } else {
        set(g, COLLECTION, 0);
    }
}
