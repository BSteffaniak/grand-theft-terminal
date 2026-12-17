//! Inputs only after fixture placement. No map, HUD or prompt-driven steering.
use super::*;
use crate::{buses, model::Pos};

// A04: compare authored identities *and* physical locations. Freeze at cm
// precision so trigonometry noise is not a relocation. Include the region
// outside the four reservations too: diverting a loss there isn't a fix.
#[test]
fn reserved_addresses_and_services() {
    use crate::{ferry, places};
    let mut rows = Vec::new();
    let mut counts = [0; 5];
    let mut record = |id: String, p: Pos| {
        let mask = [
            (-180., -20., 80., 190.),
            (-940., -260., -700., -60.),
            (4600., 0., 4900., 400.),
            (-5000., 2600., 5000., 4000.),
        ]
        .into_iter()
        .position(|(x, z, u, v)| (x..=u).contains(&p.x) && (z..=v).contains(&p.z))
        .unwrap_or(4);
        counts[mask] += 1;
        rows.push((mask, id, [p.x, p.y, p.z].map(|v| (v * 100.).round() as i32)));
    };
    // A04 predates the numbered regional towns and the 0xd70a downtown
    // infill series. New plots must neither count as losses nor replace a
    // missing original. All 1,601 original thresholds are inside this box
    // (survey 3cf8319: |x| <= 4824, |z| <= 3725.67 metres).
    let mut keys = Vec::new();
    for (id, door) in world::urban::door_inventory() {
        if id >> 16 == 0xd70a || door.x.abs() > 4900. || door.z.abs() > 3900. {
            continue;
        }
        keys.push(id);
        record(format!("door/{id}"), door);
    }
    for (i, (stop, name)) in transit::stations().enumerate() {
        record(format!("rail/{i}/{name}"), stop);
    }
    for (name, p) in [
        ("bakery", places::bakery()),
        ("roof", places::market_roof()),
        ("market", places::market_entrance()),
        ("tea", buses::lantern()),
        ("steps", ferry::landing()),
        ("crane", ferry::crane_quay()),
    ] {
        record(format!("order/{name}"), p);
    }
    rows.sort_unstable();
    // Distinguish erased/replaced titles from a moved landing. This is
    // the same sorted key fingerprint as regional_address_census.
    keys.sort_unstable();
    let titles = keys
        .iter()
        .fold(0u64, |h, &n| h.wrapping_mul(16777619) ^ u64::from(n));
    let signature = |rows: &[_]| {
        serde_json::to_vec(rows)
            .unwrap()
            .iter()
            .fold(0xcbf29ce484222325u64, |h, &b| {
                (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
            })
    };
    eprintln!(
        "A04 corridor/works/water/country/other {counts:?}, signature {}",
        signature(&rows)
    );
    assert_ne!(signature(&rows), signature(&rows[1..]));
    assert_eq!(
        (keys.len(), titles),
        (1601, 0xca9b_6bed_1696_32fe),
        "historical door inventory changed"
    );
    assert_eq!(counts, [20, 7, 4, 251, 1361]);
    // Compare both surveys without blessing a new aggregate hash. Check the
    // exact destination of every road easement and every regraded landing
    // before reconstructing its original centimetres for the A04 signature.
    // Rail, services, reservation masks and every other coordinate stay live.
    let moves: [(u32, [i32; 3], [i32; 3], &str); 13] = include!("../world/settlement/crossings.in");
    let grades: [(u32, i32, i32); 463] = include!("../world/settlement/grades.in");
    let mut changed = std::collections::BTreeSet::new();
    let mut doors: std::collections::BTreeMap<_, _> = rows
        .iter_mut()
        .filter_map(|(_, name, point)| {
            Some((name.strip_prefix("door/")?.parse::<u32>().unwrap(), point))
        })
        .collect();
    assert_eq!(doors.len(), keys.len());
    for (id, old, new, road) in moves {
        assert!(changed.insert(id));
        let point = doors.get_mut(&id).unwrap();
        assert_eq!(**point, new, "{road} easement {id:08x}");
        **point = old;
    }
    for (id, old, new) in grades {
        assert!(changed.insert(id));
        let point = doors.get_mut(&id).unwrap();
        assert_eq!(point[1], new, "approach grade {id:08x}");
        point[1] = old;
    }
    assert_eq!(signature(&rows), 18_145_347_738_528_871_517);
}

impl Trip {
    fn idle(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.step(Input::default());
        }
    }

    // Replay from the original state without checkpoints, navigation feedback or
    // reloads. A renderer watching a different seat must not change the outcome.
    fn replay(&self, mut initial: Game) {
        for input in &self.script {
            advance(&mut initial, &[*input]);
            if initial.tick.is_multiple_of(90) {
                assert!(!scene::blocks(&initial, 1).is_empty());
            }
        }
        assert_eq!(crate::hash(&initial), crate::hash(&self.game));
        println!(
            "{} inputs, tick {}, end {:?}, hash {:016x}",
            self.script.len(),
            initial.tick,
            initial.players[0].pos,
            crate::hash(&initial)
        );
    }
}

#[test]
fn plaza_fair_from_news_to_rings_and_back() {
    let mut initial = fresh(2);
    initial.tick = (720 - 350) * 450;
    let p = &mut initial.players[0];
    p.pos = Pos::new(8.5, 0., 29.);
    p.hp = 80;
    let (cash, score) = (p.cash, p.score);
    let mut t = Trip {
        game: initial.clone(),
        script: vec![],
    };
    let use_at = |t: &mut Trip, z, expected: &str| {
        t.walk_to(8.5, z);
        let cue = crate::prompt(&t.game, 0);
        assert!(cue.contains(expected), "{cue} at {z}");
        t.interact();
    };
    use_at(&mut t, 29., "Post");
    use_at(&mut t, 32., "toilet");
    assert_eq!(t.game.players[0].hp, 85);
    use_at(&mut t, 37., "fair kiosk");
    assert_eq!(t.game.players[0].cash, cash - 1);
    t.game = round_trip(&t.game);
    use_at(&mut t, 48., "sit");
    t.interact();
    // Standing leaves us facing west. Turn back south before walking.
    t.step(Input {
        look_yaw: -std::f32::consts::FRAC_PI_2,
        ..Default::default()
    });
    t.walk_to(8.5, 56.);
    t.idle(90 - t.game.tick % 90);
    use_at(&mut t, 56., "toss");
    assert_eq!(t.game.players[0].score, score + 1);
    t.walk_to(8.5, 29.);
    t.replay(initial);
}

#[test]
fn harbor_post_needs_the_actual_sailing_and_survives_reload() {
    let mut initial = fresh(2);
    initial.players[0].pos = crate::ferry::landing();
    initial.players[0].job = "Roof to quay".into();
    let mut t = Trip {
        game: initial.clone(),
        script: vec![],
    };
    let key = |action| Input {
        action,
        ..Default::default()
    };
    t.step(key('j'));
    assert_eq!(t.game.players[0].job, "Harbor post");
    let cash = t.game.players[0].cash;
    t.step(key('f'));
    assert_eq!(t.game.players[0].job, "Quay mail");
    let mut shortcut = t.game.clone();
    shortcut.players[0].pos = crate::ferry::crane_quay();
    advance(&mut shortcut, &[key('f')]);
    assert_eq!(shortcut.players[0].cash, cash);
    t.interact();
    assert_eq!(t.game.players[0].job, "Mail aboard");
    t.idle(600);
    t.game = round_trip(&t.game);
    t.interact(); // at sea
    assert_eq!(t.game.players[0].job, "Mail aboard");
    t.idle(600);
    t.interact();
    assert_eq!(t.game.players[0].job, "Quay receipt");
    t.step(key('f'));
    assert_eq!(t.game.players[0].cash, cash + 145);
    t.step(key('f'));
    assert_eq!(t.game.players[0].cash, cash + 145);
    t.replay(initial);
}

#[test]
fn bakery_before_work_and_home_after_reload() {
    let mut t = downstairs(0);
    let cash = t.game.players[0].cash;
    t.walk_to(24., 21.);
    t.idle(30);
    assert_eq!(t.game.players[0].cash, cash);
    t.game = round_trip(&t.game);
    t.idle(60);
    let worker = &t.game.players[0];
    assert!(worker.visited.iter().any(|v| v == "First Rise Bakery"));
    assert!(worker.cash > cash);
    let paid = worker.cash;
    t.game = round_trip(&t.game);
    t.idle(90);
    assert_eq!(t.game.players[0].cash, paid);
    upstairs(&mut t);
    t.replay(fresh(2));
}

#[test]
fn held_jump_reload_cannot_launch_twice() {
    let mut initial = fresh(2);
    initial.players[0].pos = Pos::new(24., world::height(24., 37.5), 37.5);
    initial.players[0].yaw = 0.;
    let mut t = Trip {
        game: initial.clone(),
        script: vec![],
    };
    for i in 0..130 {
        let held = (40..90).contains(&i);
        t.step(Input {
            forward: if held && i >= 54 { -0.04 } else { 1. },
            handbrake: held,
            ..Input::default()
        });
        let p = &t.game.players[0];
        match i {
            39 => assert!(p.pos.z < 39.1),
            52 => {
                assert!(p.gait.airborne);
                t.game = round_trip(&t.game);
            }
            89 => {
                assert!(p.perched && !p.gait.airborne);
                assert!((p.pos.y - world::height(24., 40.) - 0.85).abs() < 0.01);
            }
            129 => assert!(!p.perched && !p.gait.airborne && p.hp == 100 && p.pos.z > 40.),
            _ => {}
        }
    }
    t.replay(initial);
}

#[test]
fn same_crossing_both_directions_without_layer_swap() {
    let base = world::height(0., 120.);
    for deck in [false, true] {
        let mut initial = fresh(2);
        let start = if deck {
            Pos::new(-8., base + 5., 120.)
        } else {
            Pos::new(0., world::height(0., 112.), 112.)
        };
        initial.players[0].pos = start;
        let mut t = Trip {
            game: initial.clone(),
            script: vec![],
        };
        for sign in [-1., 1.] {
            for step in 1..=80 {
                t.step(Input {
                    forward: if deck { 0. } else { sign },
                    strafe: if deck { sign } else { 0. },
                    run: true,
                    ..Input::default()
                });
                let p = t.game.players[0].pos;
                let y = if deck {
                    base + 5.
                } else {
                    world::height(p.x, p.z)
                };
                assert!((p.y - y).abs() < 0.01, "tick {}: {p:?}", t.game.tick);
                if step == 40 {
                    assert!(p.dist(Pos::new(0., y, 120.)) < 0.05, "{p:?}");
                    t.game = round_trip(&t.game);
                }
            }
        }
        assert!(t.game.players[0].pos.dist(start) < 0.05);
        t.replay(initial);
    }
}

fn jade_curb() -> Pos {
    Pos::new(25., world::height(25., 87.6), 87.6)
}

#[test]
fn full_bus_keeps_thirteenth_rider_at_curb() {
    let mut game = fresh(13);
    for p in &mut game.players {
        p.pos = jade_curb();
    }
    let board = Input {
        action: 'e',
        ..Input::default()
    };
    advance(&mut game, &[board; 13]);
    for i in 0..12 {
        assert_eq!(
            buses::prompt(&game, i).as_deref(),
            Some("E leave · Salt Exchange North")
        );
    }
    assert!(buses::prompt(&game, 12).unwrap().starts_with("Full"));
    assert_eq!(game.players[12].pos, jade_curb());
    // The next interaction releases a space before the waiting seat acts.
    let mut inputs = [Input::default(); 13];
    inputs[0] = board;
    inputs[12] = board;
    advance(&mut game, &inputs);
    assert_eq!(
        buses::prompt(&game, 12).as_deref(),
        Some("E leave · Salt Exchange North")
    );
    assert!(game.players[0].pos.dist(jade_curb()) < 3.);
}

#[test]
fn jade_closed_door_then_full_loop_and_save() {
    let mut initial = fresh(2);
    initial.players[0].pos = jade_curb();
    const LEG: u64 = 930;
    initial.tick = 149; // E is evaluated on tick 150, after the doors close.
    let mut t = Trip {
        game: initial.clone(),
        script: vec![],
    };
    let cue = |g: &Game| buses::prompt(g, 0).unwrap_or_default();
    assert!(cue(&t.game).starts_with("E board"));
    t.interact();
    assert!(!cue(&t.game).starts_with("E board"));
    assert_eq!(t.game.players[0].pos, jade_curb());
    t.idle(3 * LEG - 150);
    assert!(cue(&t.game).starts_with("E board Jade 1 → Lantern Court"));
    t.interact();
    t.idle(400);
    t.interact(); // a mid-block exit must not drop us into traffic
    assert_eq!(cue(&t.game), "Jade 1 → Lantern Court");
    assert!(t.game.players[0].pos.x < initial.players[0].pos.x - 20.);
    t.game = round_trip(&t.game);
    for (i, name) in [
        "Lantern Court",
        "Chinatown Gate",
        "Switchback North",
        "Chinatown Gate",
        "Lantern Court",
        "Salt Exchange North",
    ]
    .iter()
    .enumerate()
    {
        let arrival = (4 + i as u64) * LEG;
        while t.game.tick < arrival {
            let prev = t.game.players[0].pos;
            t.step(Input::default());
            assert!(
                prev.dist(t.game.players[0].pos) < 0.8,
                "jump at {}",
                t.game.tick
            );
        }
        assert_eq!(cue(&t.game), format!("E leave · {name}"));
    }
    t.interact();
    assert!(cue(&t.game).starts_with("E board"));
    assert!(t.game.players[0].pos.dist(initial.players[0].pos) < 3.);
    t.replay(initial);
}

#[test]
fn apartment_to_lantern_via_salt_exchange() {
    let mut initial = fresh(2);
    initial.tick = 49_500;
    assert_eq!(env::clock(initial.tick), "07:40");
    let mut t = downstairs(initial.tick);
    to_jade(&mut t);
    let departure = 19 * 2790;
    assert!((50_370..departure).contains(&t.game.tick));
    t.interact();
    assert!(buses::prompt(&t.game, 0).unwrap().starts_with("Queued"));
    t.idle(departure - t.game.tick);
    assert!(
        buses::prompt(&t.game, 0)
            .unwrap()
            .starts_with("E board Jade 1")
    );
    t.interact();
    t.idle(929);
    assert_eq!(
        buses::prompt(&t.game, 0).as_deref(),
        Some("E leave · Lantern Court")
    );
    t.interact();
    let p = t.game.players[0].pos;
    assert!((p.x + 135.).abs() < 18. && !world::inside(p));
    assert!((p.y - world::height(p.x, p.z)).abs() < 0.05);
    assert!(!buses::prompt(&t.game, 0).unwrap().starts_with("E leave"));
    t.replay(initial);
}

#[test]
fn rainy_midnight_has_no_phantom_jade_boarding() {
    let mut g = fresh(1);
    g.tick = 1_801_000;
    let p = jade_curb();
    g.players[0].pos = p;
    assert!(env::rain_at(g.tick, p.x, p.z) && env::light(g.tick) < 0.2);
    advance(
        &mut g,
        &[Input {
            action: 'e',
            ..Input::default()
        }],
    );
    assert_eq!(g.players[0].pos, p);
    let cue = buses::prompt(&g, 0).unwrap();
    assert!(
        cue.contains("Night 4") && !cue.starts_with("E board"),
        "{cue}"
    );
}

fn upstairs(t: &mut Trip) {
    t.walk_to(24., 27.);
    t.walk_to(18., 27.);
    for floor in 1..=5 {
        t.walk_to(18., 21.);
        t.walk_to(14., 21.);
        t.walk_to(14., 33.);
        assert!((t.game.players[0].pos.y - floor as f32 * 3.6).abs() < 0.01);
        t.walk_to(18., 33.);
    }
    t.walk_to(18., 27.);
    t.walk_to(24., 27.);
    t.walk_to(24., 33.);
    assert!((t.game.players[0].pos.y - world::spawn().y).abs() < 0.01);
    assert!(t.game.players[0].pos.dist(world::spawn()) < 0.05);
}

fn to_jade(t: &mut Trip) {
    // Follow the east side of Meridian Street from the station forecourt.
    for (x, z) in [
        (24., 15.),
        (7.6, 15.),
        (7.6, 45.),
        (7.6, 75.),
        (7.6, 87.6),
        (25., 87.6),
    ] {
        t.walk_to(x, z);
    }
}

mod corridor;
mod disruption;
mod excursion;
mod frontages;
