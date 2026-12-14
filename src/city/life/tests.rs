use super::*;
use crate::model::Player;
fn at((x, z): (f32, f32)) -> Game {
    Game {
        players: vec![Player {
            pos: ground(x, z),
            cash: 30,
            ..Default::default()
        }],
        ..Default::default()
    }
}
fn press(g: &mut Game) -> bool {
    street_ride(
        g,
        0,
        Input {
            action: 'e',
            ..Default::default()
        },
    )
}
fn parked(x: f32, z: f32) -> Car {
    Car {
        pos: ground(x, z),
        ..Default::default()
    }
}
fn run(g: &mut Game, n: usize) {
    for _ in 0..n {
        g.tick += 1;
        advance(g);
    }
}
#[test]
fn bakery_hail_waits_at_curb_and_rejoins_the_rank_route() {
    let mut g = at(PICKUP);
    assert!(!pickup(&g, g.players[0].pos), "loading window");
    g.tick = 1000 * 450;
    assert!(press(&mut g));
    assert_eq!(get(&g, TAXI), -160);
    for _ in 0..60 {
        g.tick += 1;
        street_ride(&mut g, 0, Input::default());
        assert!(near(g.players[0].pos, PICKUP));
    }
    assert!(press(&mut g));
    assert_eq!(g.players[0].cash, 30);
    assert!(press(&mut g));
    let mut last = vehicles(&g)[0].as_ref().unwrap().0.pos;
    for _ in 0..1200 {
        g.tick += 1;
        street_ride(&mut g, 0, Input::default());
        if !riding(&g, 0) {
            break;
        }
        let p = vehicles(&g)[0].as_ref().unwrap().0.pos;
        assert!(p.dist(last) < 0.26);
        last = p;
    }
    assert!(near(g.players[0].pos, (32., 72.4)));
    assert_eq!(g.players[0].cash, 24);
}

#[test]
fn turn_and_bypass_reserve_only_their_own_deck() {
    let mut g = at(BENCH);
    g.cars.push(cab(246));
    assert!(!turn_clear(&g));
    g.cars[0].pos.y += 6.;
    assert!(turn_clear(&g));
    g.cars = vec![parked(2.2, 47.), parked(4.65, 44.)];
    assert!(!bypass_clear(&g, 0));
    g.cars[1].pos.y += 6.;
    assert!(bypass_clear(&g, 0));
}

#[test]
fn shift_cyclist_requests_clearance_and_counts_only_finished_rides() {
    for minute in [420, 960] {
        let mut g = at(BENCH);
        g.tick = (minute - 350) * 450 - 1;
        run(&mut g, 1);
        assert!(cyclist(&g).is_some());
        let mut held = false;
        for _ in 0..600 {
            run(&mut g, 1);
            held |= get(&g, WALK) > 255;
            if let Some((p, _)) = cyclist(&g)
                && (73.0..87.).contains(&p.z)
            {
                assert!(walk_now(&g));
            }
        }
        assert!(held);
        assert_eq!(get(&g, "service/street/cyclist-done"), 1);
        assert!(cyclist(&g).is_none());
    }
}

#[test]
fn scheduled_services_can_complete_with_opening_fleet() {
    let mut g = at(RANK);
    g.cars = cars();
    assert!(press(&mut g));
    for _ in 0..1000 {
        g.tick += 1;
        street_ride(&mut g, 0, Input::default());
        super::super::tick(&mut g, &[]);
    }
    assert_eq!(get(&g, RECEIPT), 1, "van {}", get(&g, VAN));
    assert_eq!(
        g.players[0].cash,
        24,
        "cab {} {:?}",
        get(&g, TAXI),
        g.players[0].pos
    );
}
#[test]
fn curb_rejects_overlap_and_ramp() {
    assert!(!BAYS[0].accepts(bays()));
    assert!(!Bay::new(4.7, 70., 50, 90, Use::Parking).accepts(&[]));
    assert_eq!(allocation(ground(4.7, 24.), 419), Some(Use::Loading));
    assert_eq!(allocation(ground(4.7, 24.), 420), Some(Use::Parking));
    assert_eq!(allocation(ground(25., 84.5), 0), Some(Use::Bus));
    let g = Game {
        cars: cars(),
        ..Default::default()
    };
    assert!(!occupied(&g, ground(4.7, 24.), 3.5));
    assert!(!occupied(&g, ground(4.7, 40.), 3.));
}
#[test]
fn bench_is_exclusive_and_not_on_roof() {
    let mut g = at(BENCH);
    g.players.push(g.players[0].clone());
    assert!(press(&mut g));
    assert_eq!(get(&g, &mode(0)), SEATED);
    street_ride(
        &mut g,
        1,
        Input {
            action: 'e',
            ..Default::default()
        },
    );
    assert_eq!(get(&g, &mode(1)), 0);
    assert!(press(&mut g));
    assert_eq!(get(&g, &mode(0)), 0);
    g.players[0].pos.y += 5.;
    assert!(!press(&mut g));
    assert!(street_prompt(&g, 0).is_none());
}
#[test]
fn rental_stock_lock_return_and_negative_boarding() {
    let mut g = at(RACKS[0]);
    g.players[0].car = Some(0);
    assert!(!press(&mut g));
    g.players[0].car = None;
    g.changes.insert("places:0:jade".into(), 0);
    assert!(!press(&mut g));
    g.changes.clear();
    g.changes.insert(stock(0), 0);
    assert!(press(&mut g));
    assert_eq!(g.players[0].cash, 30);
    g.changes.clear();
    assert!(press(&mut g));
    assert_eq!(bikes(&g, 0), 1);
    g.players[0].pos = ground(11., 43.);
    assert!(press(&mut g));
    assert!(locked(&g, 0).is_some());
    assert!(press(&mut g));
    assert!(locked(&g, 0).is_none());
    assert_eq!(g.players[0].cash, 28);
    g.players[0].pos = ground(9.4, 61.);
    g.changes.insert(stock(1), 3);
    assert!(press(&mut g));
    assert_eq!(get(&g, &mode(0)), BIKE);
    g.changes.insert(stock(1), 2);
    assert!(press(&mut g));
    assert_eq!(bikes(&g, 1), 3);
    assert_eq!(get(&g, &mode(0)), 0);
}
#[test]
fn bike_crosses_only_on_release_and_does_not_board_twice() {
    let mut g = at(RACKS[0]);
    assert!(press(&mut g));
    g.players[0].pos = ground(11., 70.9);
    let pedal = Input {
        forward: 1.,
        ..Default::default()
    };
    request(&mut g);
    assert!(street_ride(&mut g, 0, pedal));
    assert!(g.players[0].pos.z < 71.);
    run(&mut g, 100);
    for _ in 0..90 {
        street_ride(&mut g, 0, pedal);
    }
    assert!(g.players[0].pos.z > 89., "{:?}", g.players[0].pos);
    g.players[0].train = Some(0);
    advance(&mut g);
    assert_eq!(get(&g, &mode(0)), 0);
    assert!(!street_ride(&mut g, 0, pedal));
}
#[test]
fn obstruction_after_commit_releases_junction_without_charging() {
    let mut g = at(RANK);
    assert!(press(&mut g));
    set(&mut g, TAXI, 185);
    g.cars.push(cab(186));
    for _ in 0..451 {
        g.tick += 1;
        street_ride(&mut g, 0, Input::default());
    }
    assert_eq!(get(&g, RIDER), 0);
    assert_eq!(g.players[0].cash, 30);
    assert_eq!(
        override_light(&g, junction().center, Light::Green),
        Light::Green
    );
}
#[test]
fn night_taxi_cancel_busy_and_pay_once() {
    let mut g = at(RANK);
    g.tick = 450 * 1000;
    g.cars.push(parked(4.7, 40.));
    press(&mut g);
    assert!(!riding(&g, 0));
    g.cars.clear();
    assert!(press(&mut g));
    assert!(press(&mut g));
    assert_eq!(g.players[0].cash, 30);
    assert!(!riding(&g, 0));
    assert!(press(&mut g));
    for _ in 0..1000 {
        g.tick += 1;
        if !street_ride(&mut g, 0, Input::default()) {
            break;
        }
    }
    assert!(near(g.players[0].pos, (32., 72.4)));
    assert_eq!(g.players[0].cash, 24);
    assert!(!riding(&g, 0));
}
#[test]
fn request_clears_and_green_does_not_push_into_queue() {
    let mut g = at(CALL);
    assert!(press(&mut g));
    run(&mut g, 100);
    assert!(walk_now(&g));
    assert_eq!(
        override_light(&g, junction().center, Light::Green),
        Light::Red
    );
    g.cars = vec![parked(2.2, 70.5), parked(2.2, 88.)];
    run(&mut g, 250);
    assert_eq!(get(&g, WALK), 0);
    assert!(press(&mut g));
    assert_eq!(
        get(&g, WALK),
        0,
        "repeated requests must leave a vehicle phase"
    );
    assert!(govern(&g, 0, Input::default()).handbrake);
    g.cars[1].pos.y += 6.;
    assert!(!govern(&g, 0, Input::default()).handbrake);
}
#[test]
fn freight_holds_then_receipt_survives_reload() {
    let mut g = at(PAPER);
    g.cars.push(parked(4.7, 24.));
    run(&mut g, 500);
    assert_eq!(get(&g, commute::STOCK), 0);
    assert!(get(&g, VAN) > 0);
    g.cars.clear();
    run(&mut g, 230);
    let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    run(&mut g, 500);
    assert_eq!(get(&g, commute::STOCK), 4);
    assert_eq!(get(&g, RECEIPT), 1);
    set(&mut g, VAN, 260);
    advance(&mut g);
    assert_eq!(get(&g, commute::STOCK), 4);
    g.tick = DAY;
    set(&mut g, VAN, 0);
    run(&mut g, 300);
    assert_eq!(get(&g, commute::STOCK), 8);
}
#[test]
fn turnover_skips_full_bays_and_incident_expires() {
    let mut g = at(METER);
    g.tick = 3599;
    g.cars = vec![parked(-4.7, 33.), parked(-4.7, 46.)];
    run(&mut g, 1);
    assert_eq!(get(&g, PARK), 0);
    g.cars.clear();
    g.tick = 7199;
    run(&mut g, 1);
    assert!(get(&g, PARK) > 0);
    incident(&mut g.changes, g.tick, ground(2., 35.));
    run(&mut g, 91);
    assert!(get(&g, INCIDENT) > 0);
    run(&mut g, 700);
    assert_eq!(get(&g, INCIDENT), 0);
    assert_eq!(get(&g, "service/street/completed"), 1);
}

#[test]
fn port_fleet_crosses_above_and_below_on_real_wheels() {
    let mut g = at(PAPER);
    g.cars = cars();
    let count = g.cars.len();
    g.tick = 1;
    super::super::tick(&mut g, &[]);
    let start = g.cars.clone();
    let mut crossed = [false; 6];
    for t in 2..=260 {
        g.tick = t;
        super::super::tick(&mut g, &[]);
        for (slot, &(id, _, _)) in traffic::PORT.iter().enumerate() {
            let p = g.cars[id].pos;
            let y = world::drive_height(p.x, p.z, p.y);
            assert!((y - p.y).abs() < 0.45, "{id} tick {t}: {p:?}, support {y}");
            let (axis, center, height) = match slot {
                0 => (p.x, 4680., 5.8),
                1 => (p.z, 100., 0.),
                2 => (p.z, 240., 6.),
                3 => (p.z, 240., 3.6),
                4 => (p.x, 4708., 0.),
                _ => (p.x, 4708., 7.2),
            };
            if (axis - center).abs() < 1. {
                assert!((p.y - height).abs() < 0.4, "{id}: {p:?}");
                crossed[slot] = true;
            }
        }
    }
    assert_eq!(g.cars.len(), count);
    for (slot, &(id, _, _)) in traffic::PORT.iter().enumerate() {
        let c = &g.cars[id];
        eprintln!("port {id}: {:?} -> {:?}", start[id].pos, c.pos);
        assert!(crossed[slot], "{id}: {:?} -> {:?}", start[id], c);
        assert_eq!(c.color, start[id].color);
    }
    g.players[0].pos = g.cars[135].pos;
    let mut out = Vec::new();
    super::super::blocks(&g, 0, &mut out);
    let car = &g.cars[135];
    assert_eq!(
        out.iter()
            .filter(|b| matches!(b.shape, crate::model::Shape::Chassis)
                && b.pos.dist(car.pos) < 1.
                && b.color == car.color)
            .count(),
        1
    );
}

#[test]
#[ignore = "regional endurance and per-handle motion ledger; run serially with --nocapture"]
fn port_return_loops_keep_contact_and_clear_their_turns() {
    let mut g = at(PAPER);
    g.cars = cars();
    let mut distance = [0.; 6];
    let mut gap = [0.; 6];
    for tick in 1..=4500 {
        let previous = traffic::PORT.map(|(id, _, _)| g.cars[id].pos);
        g.tick = tick;
        super::super::tick(&mut g, &[]);
        for (i, &(id, _, _)) in traffic::PORT.iter().enumerate() {
            let p = g.cars[id].pos;
            if tick > 1 {
                let step = p.dist(previous[i]);
                assert!(step < 1., "{tick}: {id} {step} m discontinuity");
                distance[i] += step;
            }
            let error = (p.y - world::drive_height(p.x, p.z, p.y)).abs();
            gap[i] = f32::max(gap[i], error);
            assert!(error < 0.5, "{id} tick {tick} lost support: {p:?}");
        }
    }
    eprintln!("port 4500 ticks: metres {distance:?}, peak support error {gap:?}");
    assert!(distance.into_iter().all(|d| d > 650.));
}

#[test]
fn continuing_world_dispatches_once_without_taking_owned_or_visible_cars() {
    let mut g = crate::fresh(2);
    g.tick = 81_000;
    g.players[0].owned.push(135);
    g.players[1].pos = g.cars[117].pos;
    let before = g.cars.clone();
    for (id, _, _) in traffic::PORT {
        g.cars[id].speed = 5.;
    }
    traffic::step(&mut g);
    for id in [135, 117] {
        assert_eq!(g.cars[id].pos, before[id].pos);
    }
    assert_eq!(get(&g, "service/street/port"), 1);
    let dispatched = traffic::PORT
        .into_iter()
        .filter(|&(id, _, _)| g.cars[id].pos != before[id].pos)
        .count();
    assert!(dispatched > 0);
    g.players[1].pos = crate::world::spawn();
    g.tick += 1;
    traffic::step(&mut g);
    assert_eq!(g.cars[117].pos, before[117].pos);
}

#[test]
fn port_preserves_seats_and_rejects_wrong_layer() {
    let mut g = at(RANK);
    g.cars = cars();
    g.players[0].owned.push(135);
    g.players[0].car = Some(117);
    let before = g.cars.clone();
    run(&mut g, 1);
    assert_eq!(g.cars[135].pos, before[135].pos);
    assert_eq!(g.cars[117].pos, before[117].pos);
    let mut car = parked(4678., 98.);
    car.yaw = PI / 2.;
    car.pos.y = 5.8;
    car.speed = 6.;
    g.cars[135] = car;
    g.cars[117] = parked(4682., 98.);
    assert!(!govern(&g, 135, Input::default()).handbrake);
    g.cars[117].pos.y = 5.8;
    assert!(govern(&g, 135, Input::default()).handbrake);
    g.cars[135].pos.y = 0.;
    let stopped = Input {
        handbrake: true,
        ..Default::default()
    };
    assert!(govern(&g, 135, stopped).handbrake);
}

#[test]
fn medic_waits_treats_once_and_leaves_no_phantom() {
    let mut g = at(PAPER);
    let mut roof = ground(2., 35.);
    roof.y += 6.;
    incident(&mut g.changes, g.tick, roof);
    assert_eq!(get(&g, INCIDENT), 0);
    incident(&mut g.changes, g.tick, ground(2., 35.));
    g.cars.push(parked(-2.2, 66.));
    run(&mut g, 30);
    assert!(response::medic(&g).is_none());
    g.cars[0].pos.y += 6.;
    run(&mut g, 165);
    let unit = response::medic(&g).unwrap();
    assert!(response::treating(&g));
    assert_eq!(unit.pos, ground(-2.2, 35.));
    assert!(service_obstacle(&g, unit.pos));
    let mut out = Vec::new();
    blocks(&g, g.players[0].pos, &mut out);
    assert_eq!(
        out.iter()
            .filter(|b| b.color == unit.color && matches!(b.shape, crate::model::Shape::Chassis))
            .count(),
        1
    );
    let mut loaded: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    run(&mut loaded, 150);
    assert_eq!(get(&loaded, INCIDENT), 0);
    assert_eq!(get(&loaded, "service/street/assisted"), 1);
    run(&mut loaded, 130);
    assert!(response::medic(&loaded).is_none());
    assert!(!service_obstacle(&loaded, unit.pos));
    assert_eq!(get(&loaded, SITE), 0);
    assert_eq!(get(&loaded, "service/street/assisted"), 1);
}

#[test]
fn parking_headway_inside_collection_window_defers_truck_until_exit() {
    let mut g = at(METER);
    g.tick = 14_399; // 06:22, both services eligible on the next tick.
    run(&mut g, 1);
    assert!(get(&g, PARK) > 0);
    assert!(response::collector(&g).is_none());
    run(&mut g, 800);
    assert_eq!(get(&g, "service/street/completed"), 1);
    assert!(response::collector(&g).is_some());
    run(&mut g, 400);
    assert_eq!(get(&g, "service/street/emptied"), 1);
}

#[test]
fn collection_waits_for_clear_bay_and_rolls_over() {
    let mut g = at(METER);
    g.tick = 13_499;
    g.cars.push(parked(-4.7, 60.));
    run(&mut g, 100);
    assert_eq!(response::lifting(&g), 0.);
    assert_eq!(get(&g, "service/street/emptied"), 0);
    g.cars.clear();
    run(&mut g, 55);
    assert!(response::lifting(&g) > 0.);
    run(&mut g, 430);
    assert!(response::collector(&g).is_none());
    assert_eq!(get(&g, "service/street/emptied"), 1);
    g.tick = DAY + 13_499;
    run(&mut g, 140);
    assert_eq!(get(&g, "service/street/emptied"), 2);
}

#[test]
fn jade_night_return_uses_opposite_curb_and_chooses_a_stop() {
    for long in [false, true] {
        let mut g = at(ARCADE);
        g.players[0].hp = 100;
        g.tick = 1000 * 450;
        let hail = Input {
            action: 'e',
            forward: if long { 1. } else { 0. },
            ..Input::default()
        };
        let stop = if long { SOUTH_END } else { RETURN_BAY };
        g.cars.push(parked(-4.7, stop.1));
        crate::advance(&mut g, &[hail]);
        assert!(!riding(&g, 0));
        g.cars.clear();
        crate::advance(&mut g, &[hail]);
        assert!(riding(&g, 0));
        let mut committed = false;
        for _ in 0..1200 {
            let prev = vehicles(&g)[0].as_ref().unwrap().0.pos;
            crate::advance(&mut g, &[]);
            if !riding(&g, 0) {
                break;
            }
            committed |= jade_reserved(&g);
            let next = vehicles(&g)[0].as_ref().unwrap().0.pos;
            assert!(prev.dist(next) < 0.21);
        }
        assert!(
            committed && near(g.players[0].pos, stop),
            "{:?}",
            g.players[0].pos
        );
        assert_eq!(g.players[0].cash, 24);
        assert!(!world::inside(g.players[0].pos));
    }
}
