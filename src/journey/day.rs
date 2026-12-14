//! K04: replay bus service and the road fleet every tick to next morning.
//! This exercises the service subsystems, not the whole host or renderer.
use crate::{
    buses, fresh,
    model::{Game, Input, Pos},
};
use std::collections::BTreeMap;

const DAY: u64 = 1440 * 450;
const NIGHT: u64 = (23 * 60 - 350) * 450 - 9000;
const INCIDENT: &str = "service/street/incident";
const SITE: &str = "service/street/site";
const TICKET: &str = "places:1:bus:queue";
const RIDER: &str = "places:1:jade";

#[derive(Default, Debug, PartialEq)]
struct Ledger {
    road_ticks: u64,
    spawned: usize,
    boarded: usize,
    alighted: usize,
    walked: usize,
    finished: usize,
    peak_queue: usize,
    max_age: u64,
    stuck: usize,
    missed: usize,
    incidents: usize,
    detours: usize,
    conflict_samples: usize,
    door_obstructions: usize,
    layer_jumps: usize,
    riding_samples: usize,
    eta_errors: usize,
    waits: Vec<u64>,
    player_waits: Vec<u64>,
    openings: Vec<u64>,
    transitions: Vec<(u64, u64, Option<i32>)>,
}

// Decode the public roster written by buses/transfers. Only retire a person
// from a final walk; a vanished waiter or passenger is not a completion.
fn transfers(g: &Game, old: &mut BTreeMap<u64, i32>, log: &mut Ledger) {
    let mut now = BTreeMap::new();
    let mut queue = 0;
    let mut aboard = 0;
    for (key, &state) in &g.changes {
        let Some(slot) = key.strip_prefix("service/bus/rail/") else {
            continue;
        };
        let start = slot.parse::<u64>().unwrap();
        let age = g.tick - start;
        log.max_age = log.max_age.max(age);
        queue += usize::from(state == -2);
        aboard += usize::from(state >= 0);
        now.insert(start, state);
        let previous = old.remove(&start);
        if previous == Some(state) {
            continue;
        }
        log.transitions.push((g.tick, start, Some(state)));
        match (previous, state) {
            (None, -1) => {
                assert_eq!(start, g.tick);
                log.spawned += 1;
            }
            (Some(-1), -2) => assert_eq!(age, 1350),
            (Some(-1 | -2), -3) => log.walked += 1,
            (Some(-2), 0..) => {
                log.boarded += 1;
                log.waits.push(age - 1350);
            }
            (Some(0..), ..=-4) => {
                assert_eq!(-4 - state, age as i32);
                log.alighted += 1;
            }
            _ => panic!(
                "unexpected transfer {start} at {}: {previous:?} -> {state}",
                g.tick
            ),
        }
    }
    for (&start, &state) in old.iter() {
        assert!(state <= -3, "lost transfer {start} at {}", g.tick);
        log.finished += 1;
        log.stuck += usize::from(g.tick - start > 30 * 450);
        log.transitions.push((g.tick, start, None));
    }
    log.peak_queue = log.peak_queue.max(queue);
    assert_eq!(log.spawned, log.finished + now.len());
    assert_eq!(log.boarded, log.alighted + aboard);
    *old = now;
}

fn interact(g: &mut Game) {
    let input = Input {
        action: 'e',
        ..Input::default()
    };
    assert!(buses::ride(g, 1, input));
}

fn replay(near: bool) -> Ledger {
    let mut g = fresh(3);
    let bay = buses::lantern();
    g.players[0].pos = bay; // passive door monitor
    g.players[1].pos = bay;
    g.players[2].pos = if near {
        bay
    } else {
        Pos::new(1800., 0., 1800.)
    };
    let mut log = Ledger::default();
    let mut roster = BTreeMap::new();
    let mut open = false;
    let mut departed = false;
    let mut queued = None;
    let mut detouring = false;
    let fleet = g.cars.len();
    let mut moving_ticks = 0;
    let mut t = 0;
    // Include next morning's first pickup and drop-off. Track yesterday's
    // cohort separately so new arrivals are never labelled stranded.
    while t <= DAY + 9000 {
        g.tick = t;
        // Night 4 has a 360-tick layover and 150 ticks of boarding.
        // Trigger the normal incident lifetime just before departure;
        // the medic must clear it without test-side removal.
        if t == NIGHT + 495 {
            g.changes.insert(INCIDENT.into(), 630);
            g.changes.insert(SITE.into(), 48);
            log.incidents += 1;
        }
        buses::advance(&mut g);
        transfers(&g, &mut roster, &mut log);
        let bypass = g.changes.iter().any(|(key, &value)| {
            key.starts_with("service/bus/") && key.ends_with("/movement") && value & 63 == 48
        });
        if bypass && !detouring {
            assert!(g.changes.contains_key(INCIDENT));
            log.detours += 1;
        }
        detouring = bypass;
        // A queued rider has priority over the monitor, which will see
        // "Queue ahead" even when the coach is accepting passengers.
        let monitor = usize::from(queued.is_some());
        let doors = buses::prompt(&g, monitor).unwrap().starts_with("E board");
        if doors && !open {
            log.openings.push(t);
            log.eta_errors += usize::from(!buses::board(t, bay).contains(" · 0s /"));
        }
        // Deliberately let the first coach go. E immediately after closure
        // must issue a ticket, not board a departing vehicle. Repeat in the
        // night gap and keep that ticket across the service-day boundary.
        if (open && !doors && log.missed == 0) || t == DAY - 36_000 {
            assert!(!doors);
            g.players[1].pos = bay;
            interact(&mut g);
            assert!(g.changes.contains_key(TICKET));
            assert!(!g.changes.contains_key(RIDER));
            log.missed += usize::from(open);
            queued = Some(t);
        } else if let Some(start) = queued {
            assert!(g.changes.contains_key(TICKET));
            if doors {
                interact(&mut g);
                assert!(g.changes.contains_key(RIDER));
                assert!(!g.changes.contains_key(TICKET));
                log.player_waits.push(t - start);
                queued = None;
                departed = false;
            }
        } else if g.changes.contains_key(RIDER) {
            let before = g.players[1].pos;
            let at_stop = buses::prompt(&g, 1).unwrap().starts_with("E leave");
            if departed && at_stop {
                interact(&mut g);
                assert!(!g.changes.contains_key(RIDER));
            } else {
                departed |= !at_stop;
                buses::ride(&mut g, 1, Input::default());
            }
            let p = g.players[1].pos;
            log.riding_samples += 1;
            log.layer_jumps += usize::from((p.y - before.y).abs() > 2.5);
            // Passenger/car centre proximity and occupied landing points
            // are clearance alarms, not exact mesh intersection tests.
            if g.cars
                .iter()
                .any(|car| car.pos.dist(p) < 1.5 && (car.pos.y - p.y).abs() < 2.)
            {
                log.conflict_samples += 1;
                log.door_obstructions += usize::from(!g.changes.contains_key(RIDER));
            }
        }
        open = doors;
        if t.is_multiple_of(1800) {
            let mut blocks = Vec::new();
            buses::blocks(&g, 2, &mut blocks);
            if near {
                assert!(!blocks.is_empty());
            }
        }
        crate::city::tick(&mut g, &[]);
        log.road_ticks += 1;
        assert_eq!(g.cars.len(), fleet, "fleet at tick {t}");
        let mut moving = false;
        for car in &g.cars {
            let p = car.pos;
            assert!(
                p.x.is_finite() && p.y.is_finite() && p.z.is_finite() && car.speed.is_finite(),
                "car at {t}: {p:?}"
            );
            moving |= car.traffic && car.speed.abs() > 0.01;
        }
        moving_ticks += u64::from(moving);
        t += 1;
    }
    eprintln!(
        "near={near} fleet={fleet} road_ticks={} moving_ticks={moving_ticks}",
        log.road_ticks
    );
    assert_eq!(log.road_ticks, DAY + 9001);
    assert!(moving_ticks > DAY);
    assert!(!detouring && !g.changes.contains_key(INCIDENT) && !g.changes.contains_key(SITE));
    assert!(queued.is_none() && !g.changes.contains_key(RIDER));
    assert!(roster.keys().all(|&start| start >= DAY));
    log
}

#[test]
#[ignore = "K04 service day and near/far replay; run serially in release"]
fn actual_service_day() {
    let log = replay(true);
    assert_eq!(log, replay(false));
    let mut gaps: Vec<_> = log.openings.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_unstable();
    let median = gaps[gaps.len() / 2];
    let bunches = gaps.iter().filter(|&&gap| gap * 2 < median).count();
    eprintln!(
        "K04 ticks: rail spawned={} board={} alight={} walk={} finished={} peak_queue={} max_wait={:?} max_age={} stuck_over_30min={} player_waits={:?} missed={} Lantern gaps min/median/max={}/{}/{} bunches={} board_now_errors={} incidents={} detours={} riding_samples={} car_proximity={} obstructed_landings={} vertical_jumps={}",
        log.spawned,
        log.boarded,
        log.alighted,
        log.walked,
        log.finished,
        log.peak_queue,
        log.waits.iter().max(),
        log.max_age,
        log.stuck,
        log.player_waits,
        log.missed,
        gaps[0],
        median,
        gaps.last().unwrap(),
        bunches,
        log.eta_errors,
        log.incidents,
        log.detours,
        log.riding_samples,
        log.conflict_samples,
        log.door_obstructions,
        log.layer_jumps
    );
    assert!(log.boarded > 0 && log.alighted > 0 && log.peak_queue > 0);
    assert!(log.walked > 0 && log.finished > 0);
    assert_eq!(log.stuck, 0);
    assert_eq!(log.missed, 1);
    assert_eq!(log.player_waits.len(), 2);
    assert!(log.player_waits[1] > 36_000 && log.riding_samples > 0);
    assert!(*log.openings.last().unwrap() > DAY);
    assert_eq!(log.eta_errors, 0);
    assert_eq!(log.detours, 1);
    assert_eq!((log.door_obstructions, log.layer_jumps), (0, 0));
}
