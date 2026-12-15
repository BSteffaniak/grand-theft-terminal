//! Survey from the brass stake, reverse at the far end, leave by the same row.
use super::*;

#[test]
fn farm_and_quarry_inspections_need_the_return_leg() {
    for (name, x, z, dx, dz) in [
        ("Quarry Lane", -512.91, 454.98, 10.26_f32, 12.28),
        ("Slate Gorge", -2884.72, 160.33, -3.62, 15.58),
        ("Old Mine Lane", -2835.29, -2982.92, -0.92, -15.97),
        ("Vineyard Run", 2968.68, -165.37, 7.17, -14.30),
    ] {
        let mut initial = fresh(2);
        initial.players[0].pos = Pos::new(x, world::height(x, z), z);
        initial.players[0].yaw = dx.atan2(dz);
        let mut t = Trip {
            game: initial.clone(),
            script: vec![],
        };
        let cue = |t: &Trip| crate::prompt(&t.game, 0);
        assert!(cue(&t).contains(name), "{name}: {}", cue(&t));
        for leg in 0..4 {
            let outward = leg % 2 == 0;
            for _ in 0..80 {
                t.step(Input {
                    forward: if outward { 1. } else { -1. },
                    run: true,
                    ..Default::default()
                });
                let p = t.game.players[0].pos;
                assert!(
                    !world::inside(p) && world::road_distance(p.x, p.z) > 12.,
                    "{name}: {p:?}"
                );
            }
            t.idle(3);
            let p = t.game.players[0].pos;
            let end = if outward { (x + dx, z + dz) } else { (x, z) };
            assert!((p.x - end.0).hypot(p.z - end.1) < 0.08, "{name}: {p:?}");
            if leg == 0 {
                assert!(cue(&t).contains("return along blue"), "{name}: {}", cue(&t));
                t.game = round_trip(&t.game);
            } else {
                assert!(
                    cue(&t).contains("inspection complete"),
                    "{name}: {}",
                    cue(&t)
                );
            }
            assert_eq!(
                t.game.players[0].score,
                initial.players[0].score + u32::from(leg > 0)
            );
            assert_eq!(t.game.players[1].score, initial.players[1].score);
        }
        t.replay(initial);
    }
}
