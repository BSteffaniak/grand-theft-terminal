use super::*;
use crate::model::{Car, Player};
use crate::world;

fn game() -> Game {
    Game {
        players: vec![
            Player {
                hp: 100,
                ..Default::default()
            };
            2
        ],
        ..Default::default()
    }
}

fn arrive(g: &mut Game, s: Sight, rare: bool) {
    g.tick = (0..24_300)
        .step_by(30)
        .find(|&t| s.rare(t) == rare)
        .unwrap();
    let foot = s.foot();
    let start = Pos::new(s.x, height(s.x, s.z - 4.), s.z - 4.);
    let p = &mut g.players[0];
    p.pos = walk(start, 0., 4., g.tick);
    assert!(
        p.pos.dist(foot) < 0.05 && (p.pos.y - foot.y).abs() < 0.1,
        "{}",
        s.name
    );
    p.yaw = s.yaw();
}

#[test]
fn walk_and_print_both_editions_in_any_order_once_per_seat() {
    let mut g = game();
    for rare in [false, true] {
        for n in [2, 8, 5, 4, 0, 3, 1, 7, 6] {
            let s = SIGHTS[n];
            arrive(&mut g, s, rare);
            let label = if rare { s.event() } else { s.print };
            assert!(world::prompt(&g, 0).unwrap().contains(label));
            assert!(world::interact(&mut g, 0));
            assert!(g.players[0].msg.contains(SETS[n / 3]));
            g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
            assert!(!world::interact(&mut g, 0));
            if !rare {
                assert!(world::prompt(&g, 0).unwrap().contains('~'));
            }
        }
        if !rare {
            assert_eq!(g.players[0].cash, 9 * 15 + 3 * 60);
        }
    }
    assert_eq!(album(&g, 0), ALL);
    assert_eq!(g.players[0].cash, 9 * 55 + 3 * 180 + 250);
    assert!(world::prompt(&g, 0).unwrap().contains("complete"));
    assert_eq!(album(&g, 1), 0);
    g.players[1] = Player {
        cash: 0,
        ..g.players[0].clone()
    };
    assert!(world::interact(&mut g, 1));
    assert_eq!(g.players[1].cash, 55);
    assert_eq!(album(&g, 1).count_ones(), 2);
}

#[test]
fn no_print_at_a_distance_off_axis_above_ground_or_by_a_car() {
    let mut g = game();
    let s = SIGHTS[0];
    arrive(&mut g, s, false);
    let pos = g.players[0].pos;
    g.players[0].pos = walk(pos, 0., -4., g.tick);
    assert!(prompt(&g, 0).unwrap().contains("Brass sight"));
    assert!(!interact(&mut g, 0));
    g.players[0].pos = pos;
    g.players[0].yaw += FRAC_PI_4;
    assert!(prompt(&g, 0).unwrap().contains("turn left"));
    assert!(!interact(&mut g, 0));
    g.players[0].yaw = s.yaw();
    g.players[0].pos.y += 3.;
    assert!(!interact(&mut g, 0));
    g.players[0].pos = pos;
    g.players[0].train = Some(0);
    assert!(!interact(&mut g, 0));
    g.players[0].train = None;
    g.cars.push(Car {
        pos,
        ..Default::default()
    });
    assert!(world::prompt(&g, 0).is_none());
    assert!(!world::interact(&mut g, 0));
    assert!(g.changes.is_empty());
}

#[test]
fn rare_windows_are_brief_dry_and_marked_until_collected() {
    let mut g = game();
    for s in SIGHTS {
        let mut seconds = 0;
        for t in (0..24_300).step_by(30).filter(|&t| s.rare(t)) {
            assert!(!env::rain_at(t, s.x, s.z));
            if s.direction > 4 {
                assert!(env::rain_at(t + 720, s.x, s.z));
            } else {
                assert!(env::wet(t, s.x, s.z) >= 0.8);
            }
            seconds += 1;
        }
        assert!((20..=50).contains(&seconds));
        arrive(&mut g, s, true);
        let mut blocks = vec![];
        world::errands::emit(&g, 0, &mut blocks);
        assert!(blocks.iter().any(|b| b.color == 0x70faff));
        assert!(blocks.iter().all(|b| b.pos.dist(s.foot()) < 1.1));
        assert!(world::interact(&mut g, 0));
        blocks.clear();
        world::errands::emit(&g, 0, &mut blocks);
        assert!(blocks.iter().any(|b| b.color == 0xbba5ef));
        assert!(!blocks.iter().any(|b| b.color == 0x70faff));
    }
    g.players[0].pos = Pos::default();
    let mut blocks = vec![];
    world::errands::emit(&g, 0, &mut blocks);
    assert!(blocks.is_empty());
}
