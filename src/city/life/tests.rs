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
