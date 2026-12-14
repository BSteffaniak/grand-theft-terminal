//! K01/K04: paired host journeys. The only difference at the start is the
//! Meridian incident fixture. Neither the bypass nor the clearance is seeded.
use super::*;

#[test]
fn night_four_detour_rejoins_the_clear_run() {
    let mut clear = fresh(2);
    clear.tick = (23 * 60 - 350) * 450 - 9000 + 495;
    clear.players[0].pos = Pos::new(7.6, world::height(7.6, 20.), 20.);
    let mut initial = clear.clone();
    initial
        .changes
        .insert("service/street/incident".into(), 630);
    initial.changes.insert("service/street/site".into(), 48);
    let mut t = Trip {
        game: initial.clone(),
        script: vec![],
    };
    let cue = |g: &Game| buses::prompt(g, 0).unwrap_or_default();
    assert!(
        cue(&clear).starts_with("E board Night 4"),
        "{}",
        cue(&clear)
    );
    assert!(!cue(&clear).contains("detour"));
    assert!(cue(&initial).contains("detour"));
    let mut passed = false;
    let mut requested = false;
    let mut arrived = false;
    for elapsed in 0..2200 {
        let leave = cue(&clear).starts_with("E leave · Lantern Court");
        let request = passed && !requested;
        let input = Input {
            action: if elapsed == 0 || request || leave {
                'e'
            } else {
                '\0'
            },
            ..Default::default()
        };
        advance(&mut clear, &[input]);
        t.step(input);
        assert!(!cue(&clear).contains("detour"));
        let a = clear.players[0].pos;
        let b = t.game.players[0].pos;
        if request {
            // First input after the moving save: ring, don't alight into
            // either the incident or the clear traffic lane.
            for g in [&clear, &t.game] {
                assert!(cue(g).contains("Stop requested"), "{}", cue(g));
                assert!(g.changes.contains_key("places:0:jade"));
            }
            requested = true;
        }
        if leave {
            assert_eq!(a, b);
            assert!(!t.game.changes.contains_key("places:0:jade"));
            assert!(!clear.changes.contains_key("places:0:jade"));
            assert!(!world::inside(b));
            arrived = true;
            break;
        }
        assert_eq!(
            t.game.changes["places:0:jade"],
            clear.changes["places:0:jade"]
        );
        if !passed && (a.z - 51.).abs() < 0.4 {
            assert!(cue(&t.game).contains("detour"));
            assert!(b.x > a.x + 1.5, "clear={a:?} detour={b:?}");
            eprintln!("Night 4 at {} clear={a:?} detour={b:?}", t.game.tick);
            t.game = round_trip(&t.game);
            passed = true;
        }
    }
    assert!(passed && requested && arrived);
    assert_eq!(t.game.changes["service/street/assisted"], 1);
    for key in [
        "service/street/incident",
        "service/street/medic",
        "service/street/site",
    ] {
        assert!(!t.game.changes.contains_key(key), "stale {key}");
    }
    assert!(!clear.changes.contains_key("service/street/assisted"));
    t.replay(initial);
    println!("K01 Night 4 arrivals: 2/2 (clear and detour)");
}

#[test]
fn hungry_customer_at_last_open_tick_and_first_closed_tick() {
    // Full health would refuse even an open sale. Use identical eligible
    // customers and dispatch the morning stock before the late-start fixture.
    let mut initial = fresh(2);
    initial.tick = 15 * 450;
    crate::districts::advance(&mut initial);
    initial.players[0].pos = Pos::new(-94., world::height(-94., 153.5), 153.5);
    initial.players[0].hp = 40;
    let closing = (1360 - 350) * 450;
    let sold = "service/district/tea-portions";
    for open in [true, false] {
        initial.tick = closing - if open { 2 } else { 1 };
        let mut t = Trip {
            game: initial.clone(),
            script: vec![],
        };
        let offer = crate::people::prompt(&t.game, 0).unwrap();
        assert!(offer.contains("night noodles"), "{offer}");
        t.interact();
        let p = &t.game.players[0];
        if open {
            assert_eq!(p.cash, initial.players[0].cash - 4);
            assert_eq!(p.hp, 60);
            assert_eq!(t.game.changes[sold] % 8, 1);
        } else {
            assert_eq!(env::clock(t.game.tick), "22:40");
            assert_eq!(p.cash, initial.players[0].cash);
            assert_eq!(p.hp, 42); // normal recovery tick only
            assert!(!t.game.changes.contains_key(sold));
        }
        t.replay(initial.clone());
    }
}
