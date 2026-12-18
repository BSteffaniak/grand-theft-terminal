use super::*;
use crate::model::{Car, Player};

#[test]
fn look_accounts_for_reverse_slip_and_support() {
    let mut g = Game {
        cars: vec![Car {
            pos: Pos::new(0., 0., 8.),
            speed: 10.,
            ..Default::default()
        }],
        ..Default::default()
    };
    let p = Pos::default();
    assert_eq!(look(&g, p), None);
    g.cars[0].speed = -10.;
    assert_eq!(look(&g, p), Some(0.));
    g.cars[0].pos.y = 5.;
    assert_eq!(look(&g, p), None);
    g.cars[0].pos = Pos::new(8., 0., 0.);
    assert_eq!(look(&g, p), None);
    g.cars[0].speed = 0.;
    g.cars[0].lateral = -10.;
    assert_eq!(look(&g, p), Some(FRAC_PI_2));
}

#[test]
fn same_party_takes_cover_then_returns_even_after_reload() {
    let site = *SITES.iter().find(|s| s.kind == Lantern).unwrap();
    let mut g = Game {
        tick: (1024 - 350) * 450,
        ..Default::default()
    };
    g.changes.insert(life::DELIVERY.into(), 1);
    let party = |g: &Game| {
        let mut v = vec![];
        Program::new(g, site).visitors(|p| v.push(p));
        v
    };
    let dry = party(&g);
    assert_eq!(dry.len(), 10);
    assert!(dry.iter().all(|v| v.seated));
    let p = site.point(0., 5.);
    let cut = |y: f32| {
        format!(
            "service/street/closure/{:.0}/{:.0}/{:.0}",
            p.x * 10.,
            y * 10.,
            p.z * 10.
        )
    };
    g.changes.insert(cut(p.y + 7.), 500);
    advance(&mut g);
    assert_eq!(watch(&g, site), 0);
    g.changes.insert(cut(p.y), 500);
    for _ in 0..WALK {
        g.tick += 1;
        advance(&mut g);
    }
    let sheltered = party(&g);
    assert_eq!(dry.len(), sheltered.len());
    for (before, after) in dry.iter().zip(&sheltered) {
        assert_eq!(before.id, after.id);
        assert!(after.sheltered && before.p.dist(after.p) > 2.);
    }
    g.changes.remove(&cut(p.y));
    let mut restored: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    for _ in 0..RECOVERY {
        restored.tick += 1;
        advance(&mut restored);
    }
    assert!(!restored.changes.contains_key(key(site)));
    assert_eq!(party(&restored), dry);
}

#[test]
fn two_racers_share_one_gate_and_the_gallery_disperses() {
    let gate = ground(89., -243.);
    let mut g = Game {
        players: vec![
            Player {
                car: Some(0),
                job: "Thorn • Sweep".into(),
                goal: Some(gate),
                ..Default::default()
            };
            2
        ],
        cars: vec![Car::default(); 2],
        ..Default::default()
    };
    g.players[1].car = Some(1);
    g.changes.insert("service/district/gallery/old".into(), 2);
    for elapsed in 1..=60 {
        g.tick += 1;
        advance(&mut g);
        assert_eq!(
            g.changes.get("service/district/gallery/89/-243"),
            Some(&elapsed)
        );
        assert_eq!(
            g.changes.get("service/district/gallery/old").copied(),
            (elapsed == 1).then_some(1)
        );
    }
    assert_eq!(g.changes.len(), 1);
    let mut out = vec![];
    draw(&g, gate, &mut out);
    assert!(!out.is_empty());
    g.players.clear();
    advance(&mut g);
    assert_eq!(g.changes.len(), 1);
    for _ in 1..60 {
        advance(&mut g);
    }
    assert!(g.changes.is_empty());
}
