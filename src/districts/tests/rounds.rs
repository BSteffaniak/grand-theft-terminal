use super::*;

fn check_step(last: Pos, next: Pos, tick: u64) {
    assert!(
        last.dist(next) < 0.051,
        "jump at {tick}: {last:?} -> {next:?}"
    );
    let reached = world::walk(last, next.x - last.x, next.z - last.z, tick);
    assert!(
        reached.dist(next) < 0.01,
        "blocked at {tick}: {last:?} -> {next:?}"
    );
}

#[test]
fn indoor_rounds_reach_both_fixtures_without_public_demand() {
    for (kind, id, start, near, far, stop, prop) in [
        (
            Rise,
            life::BAKER,
            at(0, 370) + 1808 + 100,
            (1.8, -4.25),
            (-0.72, -4.25),
            150,
            Pos::new(0.43, 0.17, 0.24),
        ),
        (
            Workshop,
            life::REPAIRER,
            at(0, 485),
            (1.55, -4.25),
            (1.55, -1.75),
            300,
            Pos::new(0.49, 0.08, 0.27),
        ),
    ] {
        let s = site(kind);
        let mut g = scene(kind, start);
        g.changes.insert("service/district/workshop".into(), 3);
        let mut last = s.point(near.0, near.1);
        for dt in 0..=450 {
            g.tick = start + dt;
            let p = Program::new(&g, s);
            let v = p.indoor().unwrap();
            assert_eq!(v.id, id);
            assert_eq!(p.count(), if kind == Rise { 0 } else { 4 });
            assert!(world::inside(v.p));
            check_step(last, v.p, g.tick);
            last = v.p;
            if dt == stop {
                assert!(!v.moving && v.p.dist(s.point(far.0, far.1)) < 0.01);
            }
            if dt == 240 {
                assert!(v.moving);
                let frame = draw(&g, 0);
                assert!(
                    frame
                        .iter()
                        .any(|b| b.size == prop && b.pos.dist(v.p) < 0.6)
                );
                assert_eq!(Program::new(&g, s).indoor(), Some(v));
            }
        }
        assert!(last.dist(s.point(near.0, near.1)) < 0.01);
    }
}

#[test]
fn lunch_paper_is_collected_read_and_returned_at_the_rack() {
    let s = site(Rise);
    let start = at(0, 720) + 184;
    let end = at(0, 750);
    let mut g = scene(Rise, start);
    let mut last = s.point(-5., 3.);
    for tick in (start..=start + 210).chain(end - 210..=end) {
        g.tick = tick;
        let p = Program::new(&g, s);
        assert_eq!(p.count(), 1);
        assert!(p.indoor().is_none());
        let v = visits(&p)[0];
        assert_eq!(v.id, life::BAKER);
        check_step(last, v.p, tick);
        last = v.p;
        let age = (tick - start).min(end - tick);
        if age == 90 {
            assert!(v.sheltered && !v.moving && v.p.dist(s.point(-5., 1.25)) < 0.01);
        }
        if age == 210 {
            assert!(!v.moving && v.p.dist(s.point(-5., 4.6)) < 0.01);
            assert!(
                draw(&g, 0)
                    .iter()
                    .any(|b| b.size == Pos::new(0.55, 0.37, 0.025))
            );
        }
        assert_eq!(v.goods, age >= 80);
    }
}

#[test]
fn counter_handoff_happens_once_and_only_at_service() {
    let s = site(Arcade);
    let mut g = scene(Arcade, 0);
    g.changes.insert(places::STALL.into(), 0);
    let mut last = s.point(0., -2.5);
    let mut purchases = 0;
    let mut carrying = false;
    for dt in 0..5400 {
        g.tick = at(0, 350) + dt;
        let p = Program::new(&g, s);
        let party = visits(&p);
        assert_eq!(party.len(), p.count());
        let v = party[0];
        assert_eq!(v.id, 400_000 + Arcade as u32 * 15_000 + 3500);
        assert!(last.dist(v.p) < 0.09);
        if v.goods != carrying {
            purchases += 1;
            assert!(v.goods && !v.moving);
            assert!(v.p.dist(s.point(6.8, 1.96)) < 0.02);
            assert!(
                draw(&g, 0)
                    .iter()
                    .any(|b| b.size == Pos::new(0.24, 0.36, 0.29) && b.pos.dist(v.p) < 0.5)
            );
        }
        carrying = v.goods;
        last = v.p;
    }
    assert_eq!(purchases, 1);
    assert!(last.dist(s.point(0., -2.5)) < 0.06);
}

#[test]
fn weekend_files_meet_the_single_rendered_pass_and_keep_their_slots() {
    let s = site(School);
    let mut g = scene(School, at(5, 840));
    let start = (0..15)
        .map(|batch| at(5, 840 + batch * 12))
        .find(|&tick| {
            (450..=900)
                .step_by(30)
                .all(|dt| !env::rain_at(tick + dt, s.door.x, s.door.z))
        })
        .unwrap();
    g.tick = start + 600;
    let mut previous = visits(&Program::new(&g, s));
    assert_eq!(previous.len(), 8);
    for dt in 600..=810 {
        g.tick = start + dt;
        let p = Program::new(&g, s);
        let party = visits(&p);
        assert_eq!(party.len(), 8);
        for (old, v) in previous.iter().zip(&party) {
            assert_eq!(old.id, v.id);
            assert!(old.p.dist(v.p) < 0.051);
        }
        if dt == 600 || dt == 810 {
            let ball = s.point(if dt == 600 { -6.35 } else { 6.35 }, 5.48);
            let frame = draw(&g, 0);
            let mut balls = frame
                .iter()
                .filter(|b| b.size == Pos::new(0.33, 0.33, 0.33));
            assert!(balls.next().unwrap().pos.dist(ball) < 0.01 && balls.next().is_none());
            let receiver = party[usize::from(dt == 600)];
            assert!(!receiver.moving && receiver.p.dist(ball) < 0.8);
        }
        previous = party;
    }
}
