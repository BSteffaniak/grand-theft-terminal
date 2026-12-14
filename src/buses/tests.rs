use super::*;
fn game(n: usize) -> Game {
    let p = Player {
        pos: ROUTES[0].stops[0].p,
        ..Default::default()
    };
    Game {
        players: vec![p; n],
        ..Default::default()
    }
}
fn action(action: char) -> Input {
    Input {
        action,
        ..Default::default()
    }
}

#[test]
fn jade_round_trip() {
    let mut g = game(1);
    let r = &ROUTES[0];
    let start = g.players[0].pos;
    let e = action('e');
    assert!(ride(&mut g, 0, e));
    for t in 1..=6 * LEG {
        let before = g.players[0].pos;
        g.tick = t;
        assert!(ride(
            &mut g,
            0,
            if t == DWELL + 1 { e } else { Input::default() }
        ));
        assert!(g.players[0].pos.dist(before) < 0.8, "jump at {t}");
        if t == DWELL + 1 {
            assert_eq!(read(&g, 0, "bell"), 1);
        }
        if t == LEG {
            assert_eq!(read(&g, 0, "bell"), 0);
        }
        if t % LEG == 0 {
            let k = t as usize / LEG as usize % 6;
            assert_eq!(
                prompt(&g, 0).unwrap(),
                format!("E leave · {}", r.stops[k].name)
            );
        }
    }
    assert!(ride(&mut g, 0, e));
    assert_eq!(g.players[0].pos, start);
    assert_eq!(load(&g, 0), 0);
}

#[test]
fn full_queue_wrong_side_and_reload() {
    let mut g = game(CAPACITY + 2);
    let e = action('e');
    let s = &ROUTES[0].stops[0];
    g.players[0].pos = offset(s.p, s.yaw, -2.9, 0.);
    assert!(!ride(&mut g, 0, e));
    g.players[0].pos = s.p;
    for i in 0..CAPACITY {
        assert!(ride(&mut g, i, e));
    }
    assert_eq!(load(&g, 0), CAPACITY);
    g.tick = 1;
    assert!(ride(&mut g, CAPACITY + 1, e));
    g.tick = 2;
    assert!(ride(&mut g, CAPACITY, e));
    assert!(!g.changes.contains_key(&key(CAPACITY)));
    assert!(ride(&mut g, 0, e));
    assert!(ride(&mut g, CAPACITY, e));
    assert!(!g.changes.contains_key(&key(CAPACITY)));
    assert!(ride(&mut g, CAPACITY + 1, e));
    assert_eq!(load(&g, 0), CAPACITY);
    g.tick = DWELL + 90;
    let input = Input {
        forward: 1.,
        ..Default::default()
    };
    let before = (read(&g, 1, "x"), read(&g, 1, "z"));
    assert!(ride(&mut g, 1, input));
    assert_ne!(before, (read(&g, 1, "x"), read(&g, 1, "z")));
    let mut copy: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    for state in [&mut g, &mut copy] {
        state.tick += 1;
        advance(state);
        assert!(ride(state, 1, input));
    }
    assert_eq!(copy.players[1].pos, g.players[1].pos);
    assert_eq!(copy.changes, g.changes);
}

#[test]
fn service_day_doors_and_recovery() {
    for r in ROUTES.iter() {
        let mut delays = 0;
        eprintln!(
            "{}: {} bays, {} boardable calls/day, legs (m): {:?}",
            r.name,
            r.stops.len(),
            r.boards.iter().map(Vec::len).sum::<usize>(),
            (0..r.stops.len())
                .map(|k| r.distance(k).round() as usize)
                .collect::<Vec<_>>()
        );
        let mut observed = vec![vec![]; r.stops.len()];
        for (v, calls) in r.calls.iter().enumerate() {
            let id = r.first + v;
            for c in calls {
                let p = r.stops[c.k].p;
                assert!(
                    !world::inside(p) && !world::solid(Pos::new(p.x, p.y + 0.6, p.z)),
                    "{} {}",
                    r.name,
                    c.k
                );
                assert_eq!(nearby(p).unwrap().0.first, r.first);
                if c.last {
                    continue;
                }
                assert_eq!(r.doors(c.k, c.start).unwrap().0, id);
                assert_eq!(r.doors(c.k, c.close - 1).unwrap().0, id);
                assert!(r.doors(c.k, c.close).is_none());
                let next = r.call(id, c.end).unwrap();
                assert_eq!(next.k, r.next(c.k));
                assert!(r.pose(*c, c.end - 1).p.dist(r.pose(next, c.end).p) < 0.2);
                if c.delay > 0 && next.delay == 0 {
                    delays += 1;
                }
                observed[c.k].push(c.start);
            }
        }
        for (k, times) in observed.iter_mut().enumerate() {
            times.sort_unstable();
            for pair in times.windows(2) {
                let t = pair[0].saturating_sub(1);
                assert_eq!(r.arrivals(k, t), [pair[0] - t, pair[1] - t]);
            }
            assert_eq!(r.arrivals(k, DAY - 1), [times[0] + 1, times[1] + 1]);
            assert_eq!(board(0, r.stops[k].p), board(DAY, r.stops[k].p));
        }
        if r.first != 0 {
            assert!(delays > 0, "{} did not recover", r.name);
        }
    }
}

#[test]
fn relief_requires_boarding_and_controlled_stop() {
    let mut g = game(1);
    g.tick = 600;
    let step = |g: &mut Game, cmd| {
        g.tick += 1;
        assert!(ride(g, 0, cmd));
    };
    let power = Input {
        forward: 1.,
        ..Default::default()
    };
    step(&mut g, action('j'));
    step(&mut g, power);
    assert_eq!(g.players[0].cash, 0);
    assert!(!shift::active(&g, 0));
    step(&mut g, action('j'));
    step(&mut g, action('e'));
    for _ in 0..90 {
        step(&mut g, Input::default());
    }
    let target = ROUTES[0].distance(0);
    for _ in 0..1000 {
        let distance = g.changes.get("service/bus/relief/mm").copied().unwrap_or(0) as f32 / 1000.;
        let v = g.changes["service/bus/relief/speed"] as f32 / 1000.;
        if target - distance < 2. && v == 0. {
            break;
        }
        let brake = target - distance < 1. + v * v / 6.;
        step(
            &mut g,
            Input {
                forward: if brake { -1. } else { 1. },
                ..Default::default()
            },
        );
    }
    step(&mut g, action('e'));
    for _ in 0..90 {
        step(&mut g, Input::default());
    }
    assert_eq!(g.players[0].cash, 50);
    assert!(!shift::active(&g, 0));
}

#[test]
fn after_hours_and_last_run_leave_on_the_curb() {
    let mut g = game(1);
    let e = action('e');
    let jade = &ROUTES[0];
    let last = *jade.calls[0].last().unwrap();
    g.tick = jade.calls[0][jade.calls[0].len() - 2].start;
    g.players[0].pos = jade.stops[jade.calls[0][jade.calls[0].len() - 2].k].p;
    assert!(ride(&mut g, 0, e));
    assert!(g.changes.contains_key(&key(0)));
    g.tick = last.start;
    assert!(ride(&mut g, 0, Input::default()));
    assert_eq!(g.players[0].pos, jade.stops[last.k].p);
    assert!(!g.changes.contains_key(&key(0)));
    g.tick = 1_801_001;
    g.players[0].pos = jade.stops[0].p;
    assert!(ride(&mut g, 0, e));
    assert!(prompt(&g, 0).unwrap().contains("Night 4"));
    assert!(!g.changes.contains_key(&key(0)));
    let night = ROUTES.last().unwrap();
    g.players[0].pos = night.stops[0].p;
    g.tick += night.arrivals(0, g.tick)[0];
    advance(&mut g);
    assert!(ride(&mut g, 0, e));
    assert_eq!(g.changes[&key(0)], night.first as i32);
}

#[test]
fn following_cars_brake_without_stopping_other_decks() {
    let mut g = game(1);
    let r = &ROUTES[0];
    let b = r.pose(r.call(0, 0).unwrap(), 0);
    let car = Car {
        traffic: true,
        pos: offset(b.p, b.yaw, 0., -8.),
        yaw: b.yaw,
        speed: 8.,
        ..Default::default()
    };
    g.cars = vec![car.clone(), car];
    g.cars[1].pos.y += 6.;
    advance(&mut g);
    assert_eq!(g.cars[0].speed, 0.);
    assert_eq!(g.cars[1].speed, 8.);
}
