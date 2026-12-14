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
    let mut arrived = false;
    for elapsed in 0..2200 {
        let leave = cue(&clear).starts_with("E leave · Lantern Court");
        let input = Input {
            action: if elapsed == 0 || leave { 'e' } else { '\0' },
            ..Default::default()
        };
        advance(&mut clear, &[input]);
        t.step(input);
        assert!(!cue(&clear).contains("detour"));
        let a = clear.players[0].pos;
        let b = t.game.players[0].pos;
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
    assert!(passed && arrived);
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
}
