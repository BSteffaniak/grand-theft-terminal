use super::*;
use crate::model::Player;

fn bin() -> Pos {
    Pos::new(12., world::height(12., 20.), 20.)
}
fn approach() -> Car {
    let p = bin();
    Car {
        pos: Pos::new(p.x, p.y, p.z - 2.2),
        speed: 10.,
        ..Default::default()
    }
}

#[test]
fn push_not_a_wall_and_no_second_charge() {
    let mut g = Game::default();
    let mut c = approach();
    let p = bin();
    assert!(top(p, &g.changes).is_some() && !rigid(p));
    assert!(collide(&mut g.changes, 0, &mut c, 2.05, 1110.));
    assert!((9.5..10.).contains(&c.speed));
    assert!(top(p, &g.changes).is_none());
    let after = c.speed;
    assert!(!collide(&mut g.changes, 1, &mut c, 2.05, 1110.));
    assert_eq!(after, c.speed);
    let mut restored: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    restored.tick = 30;
    let f = furniture::local(p, 0.1).next().unwrap();
    let mut parts = Vec::new();
    assert!(wreckage(&restored, f, &mut parts));
    // The bin borders First Rise; the slide must not enter its wall.
    assert!(parts[0].pos.dist(p) <= 1.21);
    assert!(top(p, &restored.changes).is_none());
}

#[test]
fn planter_slides_in_the_direction_of_travel() {
    let mut g = Game::default();
    let p = Pos::new(22., world::height(22., 11.), 11.);
    let mut c = Car {
        pos: Pos::new(p.x, p.y, p.z - 2.2),
        speed: 8.,
        ..Default::default()
    };
    assert!(collide(&mut g.changes, 0, &mut c, 2.05, 1110.));
    let f = furniture::local(p, 0.1).next().unwrap();
    let mut parts = Vec::new();
    g.tick = 30;
    assert!(wreckage(&g, f, &mut parts));
    assert!(parts[0].pos.z > p.z && parts[0].pos.dist(p) <= 1.21);
}

#[test]
fn repair_waits_for_people_and_cars_across_clock_wrap() {
    let mut g = Game::default();
    g.changes.insert("service/other".into(), 7);
    let mut c = approach();
    assert!(collide(&mut g.changes, 65520, &mut c, 2.05, 1110.));
    g.tick = 65520 + u64::from(REPAIR) - 30;
    advance(&mut g);
    assert!(top(bin(), &g.changes).is_none());
    g.tick += 30;
    g.cars.push(c);
    advance(&mut g);
    assert!(top(bin(), &g.changes).is_none());
    g.cars.clear();
    g.players.push(Player {
        pos: bin(),
        ..Default::default()
    });
    g.tick += 30;
    advance(&mut g);
    assert!(top(bin(), &g.changes).is_none());
    g.tick = 65520 + 65520;
    advance(&mut g);
    g.players.clear();
    g.tick += 30;
    advance(&mut g);
    assert!(top(bin(), &g.changes).is_some());
    assert_eq!(g.changes, Changes::from([("service/other".into(), 7)]));
}

#[test]
fn airborne_and_departing_cars_leave_props_alone() {
    let mut c = approach();
    let mut changes = Changes::new();
    c.speed = -4.;
    assert!(!collide(&mut changes, 0, &mut c, 2.05, 1110.));
    c.speed = 4.;
    c.pos.y += 4.;
    assert!(!collide(&mut changes, 0, &mut c, 2.05, 1110.));
    assert!(changes.is_empty());
    assert!(rigid(Pos::new(14., world::height(14., 11.) + 0.6, 11.)));
    assert!(world::solid(Pos::new(24., 0.62, 19.)));
    assert!(!furniture::slide_clear(Pos::new(24., 0., 19.)));
}
