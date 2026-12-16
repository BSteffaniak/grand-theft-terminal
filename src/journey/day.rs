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

const LIMIT: u64 = 30 * 450;

// Keep spatial order across frames. Most cars move less than a metre,
// so insertion sort and the narrow X sweep avoid a quadratic fleet scan.
struct Alarms {
    order: Vec<usize>,
    last: Vec<Pos>,
    blocked: Vec<bool>,
    samples: u64,
    overlaps: u64,
    clips: u64,
    jumps: u64,
    relocations: u64,
}

impl Alarms {
    fn new(g: &Game) -> Self {
        Self {
            order: (0..g.cars.len()).collect(),
            last: g.cars.iter().map(|c| c.pos).collect(),
            blocked: vec![false; g.cars.len()],
            samples: 0,
            overlaps: 0,
            clips: 0,
            jumps: 0,
            relocations: 0,
        }
    }

    fn tick(&mut self, g: &Game) {
        for i in 0..self.order.len() {
            let id = self.order[i];
            let p = g.cars[id].pos;
            let old = self.last[id];
            if self.samples == 0 || old != p {
                let blocked = crate::world::solid(Pos::new(p.x, p.y + 0.6, p.z));
                if blocked && !self.blocked[id] {
                    eprintln!(
                        "K04 solid entry tick={} car={id} at {p:?} from {old:?}",
                        g.tick
                    );
                }
                self.blocked[id] = blocked;
                if (p.x - old.x).abs().max((p.z - old.z).abs()) > 4. {
                    self.relocations += 1;
                } else if (p.y - old.y).abs() > 2.5 {
                    self.jumps += 1;
                }
                self.last[id] = p;
            }
            self.clips += u64::from(self.blocked[id]);
            let mut j = i;
            while j > 0 && g.cars[self.order[j - 1]].pos.x > p.x {
                self.order[j] = self.order[j - 1];
                j -= 1;
            }
            self.order[j] = id;
        }
        for (i, &id) in self.order.iter().enumerate() {
            let p = self.last[id];
            for &other in &self.order[i + 1..] {
                let q = self.last[other];
                if q.x - p.x >= 1.5 {
                    break;
                }
                if (p.y - q.y).abs() < 2. && (p.x - q.x).powi(2) + (p.z - q.z).powi(2) < 2.25 {
                    self.overlaps += 1;
                }
            }
        }
        self.samples += g.cars.len() as u64;
    }
}

#[derive(Default, Debug, PartialEq)]
struct Ledger {
    road_ticks: u64,
    // Completion ticks, not offers or retries. Comparing the ledgers catches
    // observer-dependent timing even when both days end at the same totals.
    parking_exits: [Vec<u64>; 3],
    service_exits: [Vec<u64>; 4],
    stocked_benches: Vec<String>,
    spawned: usize,
    boarded: usize,
    alighted: usize,
    walked: usize,
    finished: usize,
    peak_queue: usize,
    max_age: u64,
    stuck: usize,
    overdue: usize,
    cleared: Option<u64>,
    resumed: Option<u64>,
    queue_ticks: u64,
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
    log.overdue = 0;
    let mut slots = 0;
    let mut seats = Vec::new();
    for i in 0..g.players.len() {
        let bus = g.changes.get(&format!("places:{i}:jade"));
        let seat = g.changes.get(&format!("places:{i}:bus:seat"));
        assert_eq!(
            bus.is_some(),
            seat.is_some(),
            "stale passenger at {}",
            g.tick
        );
        if let (Some(&id), Some(&n)) = (bus, seat) {
            assert!((0..12).contains(&n) && !seats.contains(&(id, n)));
            assert!(!g.changes.contains_key(&format!("places:{i}:bus:queue")));
            seats.push((id, n));
        }
    }
    // Public load excludes rail transfers; compare private riders separately.
    let players = seats.len();
    let mut reported = 0;
    for (key, &state) in &g.changes {
        if let Some(id) = key
            .strip_prefix("service/bus/")
            .and_then(|s| s.strip_suffix("/load"))
        {
            let bus = id.parse::<i32>().unwrap();
            assert_eq!(
                state as usize,
                seats[..players].iter().filter(|(b, _)| *b == bus).count()
            );
            reported += state as usize;
        }
        slots += usize::from(key.starts_with("service/bus/slot/"));
        let Some(slot) = key.strip_prefix("service/bus/rail/") else {
            continue;
        };
        let start = slot.parse::<u64>().unwrap();
        let age = g.tick - start;
        log.max_age = log.max_age.max(age);
        queue += usize::from(state == -2);
        aboard += usize::from(state >= 0);
        if age > LIMIT {
            log.overdue += 1;
            log.stuck += usize::from(age == LIMIT + 1);
        }
        if state >= 0 {
            let seat = g.changes[&format!("service/bus/slot/{start}")];
            assert!((0..12).contains(&seat));
            assert!(!seats.contains(&(state, seat)), "duplicate at {}", g.tick);
            seats.push((state, seat));
        }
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
        log.stuck += usize::from(g.tick - start == LIMIT + 1);
        log.transitions.push((g.tick, start, None));
    }
    assert_eq!(slots, aboard, "orphan rail seat at {}", g.tick);
    assert_eq!(reported + aboard, seats.len(), "missing load at {}", g.tick);
    log.queue_ticks += queue as u64;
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
    let mut alarms = Alarms::new(&g);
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
        let bypass = g.changes.iter().any(|(key, &value)| {
            key.starts_with("service/bus/") && key.ends_with("/movement") && value & 63 == 48
        });
        if bypass && !detouring {
            assert!(g.changes.contains_key(INCIDENT));
            log.detours += 1;
        }
        if detouring && !bypass {
            log.resumed = Some(t);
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
        // Audit after all claims and releases, before next tick's load repair.
        transfers(&g, &mut roster, &mut log);
        open = doors;
        if t.is_multiple_of(1800) {
            let mut blocks = Vec::new();
            buses::blocks(&g, 2, &mut blocks);
            if near {
                assert!(!blocks.is_empty());
            }
        }
        crate::city::tick(&mut g, &[]);
        for (exits, key) in log
            .parking_exits
            .iter_mut()
            .chain(&mut log.service_exits)
            .zip([
                "service/street/completed",
                "service/street/court-done",
                "service/copper/done",
                "service/street/parcel-done",
                "service/street/recycle-done",
                "service/street/maintain-done",
                "service/street/sweep-done",
            ])
        {
            let total = g.changes.get(key).copied().unwrap_or_default();
            if total != exits.len() as i32 {
                assert_eq!(total, exits.len() as i32 + 1, "{key} at {t}");
                exits.push(t);
            }
        }
        if log.incidents > 0 && !g.changes.contains_key(INCIDENT) && !g.changes.contains_key(SITE) {
            log.cleared.get_or_insert(t);
        }
        alarms.tick(&g);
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
    let exits = log
        .parking_exits
        .each_ref()
        .map(|ticks| ticks.partition_point(|&t| t < DAY));
    eprintln!("near={near} first service day exits [Meridian, courts, Copper]={exits:?}");
    assert!(exits.into_iter().all(|n| n > 0));
    // Nobody unpacks freight in this replay. A blocked return can leave
    // a delivered kit without a completed round, never the reverse.
    for (key, &count) in &g.changes {
        if key.starts_with("service/bench/") && key.ends_with("/supplies") {
            assert_eq!(count, 1, "duplicate consignment at {key}");
            log.stocked_benches.push(key.clone());
        }
    }
    let rounds = log.service_exits.each_ref().map(Vec::len);
    eprintln!(
        "near={near} exits [parcel, recycling, maintenance, sweep]={rounds:?} stocked={}",
        log.stocked_benches.len()
    );
    assert!(rounds[0] > 0 && log.stocked_benches.len() >= rounds[0]);
    assert_eq!(alarms.samples, log.road_ticks * fleet as u64);
    eprintln!(
        "near={near} car_ticks={} close_pairs={} solid_centres={} layer_jumps={} relocations={} queue_ticks={} cleared={:?} resumed={:?}",
        alarms.samples,
        alarms.overlaps,
        alarms.clips,
        alarms.jumps,
        alarms.relocations,
        log.queue_ticks,
        log.cleared,
        log.resumed
    );
    assert_eq!((alarms.overlaps, alarms.clips, alarms.jumps), (0, 0, 0));
    assert_eq!(log.road_ticks, DAY + 9001);
    assert!(moving_ticks > DAY);
    assert!(!detouring && !g.changes.contains_key(INCIDENT) && !g.changes.contains_key(SITE));
    assert!(queued.is_none() && !g.changes.contains_key(RIDER));
    assert!(roster.keys().all(|&start| start >= DAY));
    log
}

#[test]
fn moving_split_seats_survive_host_reload_and_observer_crossings() {
    // Authority-side complement to the TLS reconnect test. Both households
    // board the same two services; neither seat may be handed out twice.
    let mut g = fresh(4);
    let board = Input {
        action: 'e',
        ..Default::default()
    };
    for pair in g.players.as_chunks_mut::<2>().0 {
        pair[0].pos = Pos::new(25., crate::world::height(25., 87.6), 87.6);
        pair[1].pos = crate::ferry::landing();
    }
    crate::advance(&mut g, &[board; 4]);
    let tickets = |g: &Game| {
        [
            "places:0:jade",
            "places:2:jade",
            "places:0:bus:seat",
            "places:2:bus:seat",
            "service/ferry/1",
            "service/ferry/3",
        ]
        .map(|key| g.changes[key])
    };
    let ids = tickets(&g);
    assert_eq!(ids[0], ids[1]);
    assert_ne!(ids[2], ids[3]);
    assert_ne!(ids[4], ids[5]);
    let load = format!("service/bus/{}/load", ids[0]);
    for _ in 0..330 {
        crate::advance(&mut g, &[]);
    }
    g.changes.insert(INCIDENT.into(), 630);
    g.changes.insert(SITE.into(), 48);
    let mut restored: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    let before = [g.players[0].pos, g.players[1].pos];
    let mut blocks = Vec::new();
    for tick in 0..90 {
        blocks.clear();
        buses::blocks(&restored, (tick / 15) % 2, &mut blocks);
        crate::city::blocks(&restored, (tick / 15) % 2, &mut blocks);
        for state in [&mut g, &mut restored] {
            crate::advance(state, &[]);
            assert_eq!(tickets(state), ids);
            assert_eq!(state.changes[&load], 2);
            assert_eq!(state.changes[SITE], 48);
        }
        assert_eq!(crate::hash(&restored), crate::hash(&g));
        assert_eq!(restored.changes, g.changes);
        for (a, b) in restored.players.iter().zip(&g.players) {
            assert_eq!(a.pos, b.pos);
        }
    }
    for (p, player) in before.into_iter().zip(&g.players) {
        assert!(p.dist(player.pos) > 0.1);
    }
}

#[test]
fn split_seats_balance_with_rail_transfers_before_load_repair() {
    let mut g = fresh(2);
    let mut roster = BTreeMap::new();
    let mut log = Ledger::default();
    for p in &mut g.players {
        p.pos = Pos::new(25., crate::world::height(25., 87.6), 87.6);
    }
    for tick in 1..=9_000 {
        g.tick = tick;
        buses::advance(&mut g);
        for i in 0..2 {
            let exit = tick > 300 && buses::prompt(&g, i).is_some_and(|s| s.starts_with("E leave"));
            let input = Input {
                action: if tick == 1 || exit { 'e' } else { '\0' },
                ..Default::default()
            };
            buses::ride(&mut g, i, input);
        }
        transfers(&g, &mut roster, &mut log);
        if tick == 1 {
            assert!(g.changes.contains_key(RIDER) && g.changes.contains_key("places:0:jade"));
        }
    }
    assert!(!g.changes.contains_key(RIDER) && !g.changes.contains_key("places:0:jade"));
    assert!(log.boarded > 0 && log.alighted > 0);
}

#[test]
fn fleet_alarms_distinguish_bridge_clip_and_contact() {
    let mut g = fresh(0);
    g.cars.truncate(2);
    g.cars[0].pos = Pos::new(4680., 0., 100.);
    g.cars[1].pos = Pos::new(4679.5, 6., 100.);
    let mut alarms = Alarms::new(&g);
    alarms.tick(&g);
    assert_eq!((alarms.overlaps, alarms.jumps), (0, 0));
    g.cars[1].pos = Pos::new(4680.5, 0., 100.);
    alarms.tick(&g);
    assert_eq!((alarms.overlaps, alarms.jumps), (1, 1));
    let clips = alarms.clips;
    g.cars[0].pos = Pos::new(10.25, 0., 120.); // inside the west/east bridge abutment
    alarms.tick(&g);
    assert!(alarms.clips > clips);
    assert_eq!(
        (alarms.samples, alarms.relocations, alarms.overlaps),
        (6, 1, 1)
    );
}

#[test]
fn stalled_transfer_alarms_before_retirement_then_recovers_on_foot() {
    // Freeze a platform waiter at the deadline. Let normal dispatch,
    // not test-side removal, choose the fallback and retire the walk.
    let mut g = fresh(0);
    let mut roster = BTreeMap::from([(0, -2)]);
    let mut log = Ledger {
        spawned: 1,
        ..Default::default()
    };
    let key = "service/bus/rail/0";
    g.changes.insert(key.into(), -2);
    g.tick = LIMIT;
    transfers(&g, &mut roster, &mut log);
    assert_eq!((log.stuck, log.overdue), (0, 0));
    g.tick += 1;
    transfers(&g, &mut roster, &mut log);
    assert_eq!((log.stuck, log.overdue, log.finished), (1, 1, 0));
    for _ in 0..LIMIT {
        g.tick += 1;
        buses::advance(&mut g);
        transfers(&g, &mut roster, &mut log);
        if !roster.contains_key(&0) {
            break;
        }
    }
    assert!(log.transitions.contains(&(LIMIT + 2, 0, Some(-3))));
    assert!(!g.changes.contains_key(key));
    assert_eq!((log.stuck, log.overdue), (1, 0));
}

#[test]
#[ignore = "K04 service day and near/far replay; run serially in release"]
fn actual_service_day() {
    // Each replay owns a fresh game. Parallelize observers, never ticks.
    let log = std::thread::scope(|scope| {
        let far = scope.spawn(|| replay(false));
        let near = replay(true);
        assert_eq!(near, far.join().unwrap());
        near
    });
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
    assert_eq!((log.stuck, log.overdue, bunches), (0, 0, 0));
    let cleared = log.cleared.expect("incident never cleared");
    let resumed = log.resumed.expect("detour never ended");
    assert!((NIGHT + 496..DAY).contains(&cleared));
    assert!((NIGHT + 496..DAY).contains(&resumed));
    assert!(log.transitions.iter().any(|&(t, start, state)| {
        t > resumed.max(cleared) && start >= DAY && matches!(state, Some(..=-4))
    }));
    assert_eq!(log.missed, 1);
    assert_eq!(log.player_waits.len(), 2);
    assert!(log.player_waits[1] > 36_000 && log.riding_samples > 0);
    assert!(*log.openings.last().unwrap() > DAY);
    assert_eq!(log.eta_errors, 0);
    assert_eq!(log.detours, 1);
    assert_eq!(
        (log.conflict_samples, log.door_obstructions, log.layer_jumps),
        (0, 0, 0)
    );
}
