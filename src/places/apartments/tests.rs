use super::*;
use crate::{jobs, places, world};

fn entry(a: Flat) -> Pos {
    Pos {
        z: 30.5,
        ..a.home()
    }
}
fn game() -> Game {
    Game {
        tick: 1,
        players: vec![
            Player {
                pos: entry(FLATS[0]),
                hp: 50,
                cash: 2000,
                ..Player::default()
            };
            2
        ],
        ..Game::default()
    }
}

#[test]
fn real_interiors_support_all_stations_and_leave_lights_and_lift_alone() {
    let mut g = game();
    for a in FLATS {
        let mut q = Pos { z: 27., ..a.home() };
        for (dx, dz, spot) in [
            (0., 3.5, Spot::Entry),
            (0., 2.5, Spot::Entry),
            (1., 0., Spot::Bed),
            (-2.5, 0., Spot::Desk),
        ] {
            q = world::walk(q, dx, dz, 0);
            assert_eq!(world::relocate(q, 0), q);
            g.players[0].pos = q;
            if dx == 0. && dz == 2.5 {
                assert!(q.dist(a.home()) < 0.05);
            } else {
                assert!(here(&g.players[0]).is_some_and(|(_, s)| s == spot), "{q:?}");
                assert!(world::prompt(&g, 0).unwrap().contains("light"));
            }
        }
        g.players[0].pos = Pos {
            x: 33.,
            z: 26.,
            ..a.home()
        };
        assert!(!interact(&mut g, 0));
    }
}

#[test]
fn deed_is_exclusive_and_reselection_survives_save_and_recovery() {
    let [a, b] = FLATS;
    let mut g = game();
    assert!(crate::prompt(&g, 0).contains("F buy"));
    assert!(!places::buy_breakfast(&mut g, 0));
    jobs::act(&mut g, 0, 'f');
    assert_eq!(g.players[0].home, Some(a.home()));
    assert!(!interact(&mut g, 1));
    assert_eq!(g.players[1].cash, 2000);
    assert!(g.players[1].home.is_none());
    g.players[0].pos = entry(b);
    assert!(interact(&mut g, 0));
    assert_eq!(g.players[0].home, Some(b.home()));
    let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    g.players[0].pos = entry(a);
    assert!(interact(&mut g, 0));
    assert_eq!(g.players[0].cash, 2000 - a.price - b.price);
    assert_eq!(b.owner(&g), Some(0));
    g.players[0].pos = world::spawn();
    g.players[0].hp = 0;
    jobs::act(&mut g, 0, '\0');
    assert_eq!(g.players[0].pos, a.home());
}

#[test]
fn no_accidental_purchase_and_old_home_remains_selectable() {
    let mut g = game();
    let a = FLATS[0];
    let old = world::spawn();
    g.players[0].home = Some(old);
    g.players[0].cash = a.price - 1;
    assert!(interact(&mut g, 0));
    assert_eq!(g.players[0].cash, a.price - 1);
    assert_eq!(g.players[0].home, Some(old));
    g.players[0].cash += 1;
    g.players[0].job = "Crew".into();
    assert!(!interact(&mut g, 0));
    g.players[0].job.clear();
    g.players[0].heat = 1;
    assert!(!interact(&mut g, 0));
    g.players[0].heat = 0;
    g.players[0].pos.y += LEVEL;
    assert!(!interact(&mut g, 0));
    assert!(g.changes.is_empty());
    g.players[0].pos = entry(a);
    assert!(interact(&mut g, 0));
    assert_eq!(g.players[0].home, Some(a.home()));
    assert!(interact(&mut g, 0));
    assert_eq!(g.players[0].home, Some(old));
    assert_eq!(a.owner(&g), Some(0));
}

#[test]
fn upgrades_are_visible_once_and_only_mutual_guests_share_rest() {
    let mut g = game();
    let a = FLATS[0];
    assert!(interact(&mut g, 0));
    let count = |g: &Game| {
        let mut out = vec![];
        blocks(g, 1, &mut out);
        out.len()
    };
    let bare = count(&g);
    let bed = Pos { x: 25., ..a.home() };
    g.players[0].pos = bed;
    g.players[1].pos = bed;
    g.tick = 30;
    places::visit(&mut g, 0);
    assert_eq!(g.players[0].hp, 56);
    assert!(!interact(&mut g, 1));
    assert!(interact(&mut g, 0));
    assert!(!interact(&mut g, 0));
    let quilt = count(&g);
    assert!(quilt > bare);
    g.players[0].pos.x = 22.5;
    assert!(interact(&mut g, 0));
    assert!(count(&g) > quilt);
    assert_eq!(g.players[0].cash, 2000 - a.price - 120 - 65);
    g.changes.insert("jobs:1:partner".into(), 0);
    rest(&mut g, 1);
    assert_eq!(g.players[1].hp, 50);
    g.changes.insert("jobs:0:partner".into(), 1);
    g.tick += 30;
    rest(&mut g, 1);
    assert_eq!(g.players[1].hp, 68);
    assert!(g.players[1].home.is_none());
    g.changes.remove("jobs:1:partner");
    g.tick += 30;
    rest(&mut g, 1);
    assert_eq!(g.players[1].hp, 68);
}
