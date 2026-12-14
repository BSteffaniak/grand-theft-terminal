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
fn jade_signal_matches_lamps_holds_and_releases() {
    let mut g = game(1);
    let r = &ROUTES[0];
    let c = r.calls[0][0];
    let (_, arrive, go) = r.signal(c).unwrap();
    assert!(go > arrive);
    assert!(ride(&mut g, 0, action('e')));
    let mut before = None;
    for t in [arrive, go - 1, go, go + 90] {
        g.tick = t;
        advance(&mut g);
        assert!(ride(&mut g, 0, Input::default()));
        let p = g.players[0].pos;
        let mut scene = Vec::new();
        crate::city::blocks(&g, 0, &mut scene);
        // The westbound signal stands eight metres east of Meridian.
        let lamp = scene.iter().find(|b| {
            (b.pos.x - 8.).abs() < 1.
                && (b.pos.z - 86.6).abs() < 1.
                && matches!(b.color, 0x42ff87 | 0xffbd27 | 0xff2924)
        });
        assert_eq!(lamp.unwrap().color == 0x42ff87, green(t, false));
        if t < go {
            assert!(prompt(&g, 0).unwrap().contains("Signal hold"));
            assert!(before.get_or_insert(p).dist(p) < 0.001);
        } else if t > go {
            assert!(p.x < before.unwrap().x - 3.);
        }
    }
    eprintln!("Jade red: {arrive}..{go}, {} ticks", go - arrive);
}

#[test]
fn walk_request_holds_a_green_departure_without_changing_other_buses() {
    let mut g = game(1);
    let r = &ROUTES[0];
    let c = r.calls[0][0];
    let (_, _, go) = r.signal(c).unwrap();
    g.changes.insert("service/street/walk".into(), 120);
    for t in go..go + 90 {
        g.tick = t;
        advance(&mut g);
    }
    let actual = r.live(&g, 0, c);
    assert!(actual.hold > 0);
    assert_eq!(r.horizontal(actual, g.tick), r.horizontal(c, go));
    assert!(r.horizontal(c, g.tick).0.x < r.horizontal(actual, g.tick).0.x - 3.);
    assert_eq!(r.live(&g, 1, r.calls[1][0]).hold, 0);
    g.changes.remove("service/street/walk");
    g.tick += 90;
    advance(&mut g);
    assert!(r.horizontal(r.live(&g, 0, c), g.tick).0.x < r.horizontal(c, go).0.x - 3.);
}

#[test]
fn meridian_incident_detours_only_the_affected_run() {
    let mut g = game(1);
    let r = ROUTES.iter().find(|r| r.circular).unwrap();
    let c = r.calls[0][0];
    g.tick = c.start;
    g.players[0].pos = r.stops[0].p;
    assert!(ride(&mut g, 0, action('e')));
    let mut control = g.clone();
    g.changes.insert("service/street/incident".into(), 630);
    g.changes.insert("service/street/site".into(), 48);
    let mut passed = false;
    for t in c.close..=c.end {
        g.tick = t;
        control.tick = t;
        advance(&mut g);
        advance(&mut control);
        assert!(ride(&mut g, 0, Input::default()));
        assert!(ride(&mut control, 0, Input::default()));
        let clear = r.live(&control, r.first, c);
        assert_eq!(clear.bypass, 0);
        if !passed && (r.horizontal(c, t).0.z - 48.).abs() < 0.3 {
            let p = r.horizontal(r.live(&g, r.first, c), t).0;
            assert!((p.x - 4.65).abs() < 0.1);
            #[cfg(feature = "client")]
            {
                assert!(atlas::vehicles(&g).any(|q| q.dist(p) < 0.01));
                assert!(!atlas::vehicles(&control).any(|q| q.dist(p) < 0.01));
            }
            assert!(g.players[0].pos.x > control.players[0].pos.x + 1.5);
            assert!(prompt(&g, 0).unwrap().contains("detour"));
            assert!(!prompt(&control, 0).unwrap().contains("detour"));
            g.changes.remove("service/street/incident");
            g.changes.remove("service/street/site");
            g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
            assert_eq!(r.horizontal(r.live(&g, r.first, c), t).0, p);
            passed = true;
        }
    }
    assert!(passed);
    assert_eq!(g.players[0].pos, control.players[0].pos);
    assert_eq!(g.changes, control.changes);
}

#[test]
fn jade_late_green_leaves_room_for_the_terminal_turn() {
    let r = &ROUTES[0];
    let c = r.call(1, 8144).unwrap();
    let (_, _, go) = r.signal(c).unwrap();
    let passenger = |t| r.pose(c, t).local(-0.52, 0.47, 3.1);
    let mut prev = passenger(go);
    for t in go + 1..=c.end {
        let p = passenger(t);
        assert!(prev.dist(p) < 0.8, "jump at {t}");
        prev = p;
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
                assert!(r.pose(*c, c.end - 1).p.dist(r.pose(next, c.end % DAY).p) < 0.2);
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
        if r.first != 0 && !r.quay() {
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
fn garden_express_passes_both_local_platforms_in_each_direction() {
    let local = ROUTES.iter().find(|r| r.name == "Garden 3").unwrap();
    let express = &ROUTES[3];
    for (k, bypass) in [(2, [3, 4]), (3, [6, 7])] {
        let c = express.calls[0].iter().find(|c| c.k == k).unwrap();
        for j in bypass {
            let stop = &local.stops[j];
            let t = (c.close..c.end)
                .min_by(|&a, &b| {
                    let gap = |t| express.horizontal(*c, t).0.dist(stop.p);
                    gap(a).total_cmp(&gap(b))
                })
                .unwrap();
            let (p, yaw) = express.horizontal(*c, t);
            assert!(p.dist(stop.p) < 7. && (yaw - stop.yaw).cos() > 0.9);
            assert!(express.call(express.first, t).unwrap().close <= t);
            let mut g = game(1);
            g.players[0].pos = stop.p;
            g.tick = local.boards[j][0];
            assert!(ride(&mut g, 0, action('e')));
            assert_eq!(
                route(g.changes[&key(0)] as usize).unwrap().first,
                local.first
            );
        }
    }
}

#[test]
fn quay_full_dwell_is_skipped_without_poisoning_next_sailing() {
    let r = ROUTES.iter().find(|r| r.quay()).unwrap();
    let mut g = game(CAPACITY + 1);
    for i in 0..=CAPACITY {
        g.players[i].pos = r.stops[0].p;
        assert!(ride(&mut g, i, action('e')));
    }
    let next = r.boards[0][1];
    assert_eq!(r.next_boarding(&g, 0, 1), next);
    assert_eq!(r.next_boarding(&g, 0, next), next);
    assert!(waiting(&g, CAPACITY, r, 0));
    assert!(quay_connection(&g, quay_bay()).starts_with("next Quay 6"));
}

#[test]
fn day_of_boardings_from_both_wheel_tracks() {
    let mut g = game(2);
    for r in ROUTES.iter() {
        let mut waits = Vec::new();
        for (v, calls) in r.calls.iter().enumerate() {
            for c in calls.iter().filter(|c| !c.last) {
                let s = &r.stops[c.k];
                // A slower approach can miss this dwell. Use the real next
                // open door then ride to the next flag, including day rollover.
                for (i, duration) in [30, 75].into_iter().enumerate() {
                    let ready = c.close - 45 + duration;
                    let wait = r.arrivals(c.k, ready)[0];
                    waits.push(wait);
                    g.tick = ready + wait;
                    g.players[i].pos = offset(s.p, s.yaw, if i == 0 { -0.6 } else { 0.6 }, 0.);
                    assert!(ride(&mut g, i, action('e')));
                    let id = g.changes[&key(i)] as usize;
                    if i == 0 {
                        assert_eq!(id, r.first + v);
                    }
                    let call = r.call(id, g.tick).unwrap();
                    assert_eq!(call.k, c.k);
                    g.tick = g.tick - g.tick % DAY + call.end;
                    assert!(ride(&mut g, i, action('e')));
                    assert_eq!(g.players[i].pos, r.stops[r.next(c.k)].p);
                    assert_eq!(load(&g, id), 0);
                }
            }
        }
        waits.sort_unstable();
        assert_eq!(
            waits.len(),
            2 * r.boards.iter().map(Vec::len).sum::<usize>()
        );
        eprintln!(
            "{}: {} boardings, p95 {} ticks including overnight",
            r.name,
            waits.len(),
            waits[waits.len() * 95 / 100]
        );
    }
}

#[test]
fn full_duties_return_to_origin_on_every_line() {
    for r in ROUTES.iter() {
        let mut g = game(1);
        g.tick = r.calls[0][0].close + 1;
        g.players[0].pos = r.stops[0].p;
        assert!(ride(
            &mut g,
            0,
            Input {
                forward: 1.,
                ..action('j')
            }
        ));
        assert!(shift::active(&g, 0), "{}", r.name);
        for k in 0..r.stops.len() {
            assert_eq!(shift::leg(&g, r), k);
            assert_eq!(g.players[0].cash, 0);
            let step = |g: &mut Game, cmd| {
                g.tick += 1;
                assert!(ride(g, 0, cmd));
            };
            if k == 1 {
                g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
                let mut skipped = g.clone();
                step(
                    &mut skipped,
                    Input {
                        forward: 1.,
                        ..Default::default()
                    },
                );
                assert!(!shift::active(&skipped, 0));
                assert_eq!(skipped.players[0].cash, 0);
            }
            step(&mut g, action('e'));
            for _ in 0..90 {
                step(&mut g, Input::default());
            }
            for _ in 0..4000 {
                let d = g.changes.get("service/bus/relief/mm").copied().unwrap_or(0) as f32 / 1000.;
                let v = g.changes["service/bus/relief/speed"] as f32 / 1000.;
                let gap = r.distance(k) - d;
                if gap <= 2. && v == 0. {
                    break;
                }
                step(
                    &mut g,
                    Input {
                        forward: if gap < 1. + v * v / 6. { -1. } else { 1. },
                        ..Default::default()
                    },
                );
                assert!(shift::active(&g, 0), "{} {k}: {gap} m, {v} m/s", r.name);
            }
            step(&mut g, action('e'));
            if r.turning(k) {
                for _ in 0..180 {
                    step(&mut g, Input::default());
                }
            }
            let (_, pose, open, _) = shift::bus(&g).unwrap();
            assert!(
                open && pose.local(3.3, 0., 3.75).dist(r.stops[r.next(k)].p) < 0.3,
                "{} {k}",
                r.name
            );
            for _ in 0..90 {
                step(&mut g, Input::default());
            }
        }
        assert!(!shift::active(&g, 0));
        assert_eq!(g.players[0].cash, 50 * r.stops.len() as i32);
        assert_eq!(g.players[0].pos, r.stops[0].p);
    }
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
    let night = ROUTES.iter().find(|line| line.circular).unwrap();
    g.players[0].pos = night.stops[0].p;
    g.tick += night.arrivals(0, g.tick)[0];
    advance(&mut g);
    assert!(ride(&mut g, 0, e));
    assert_eq!(g.changes[&key(0)], night.first as i32);
}

#[test]
fn works_through_after_closed_doors_keeps_one_seat_to_northlight() {
    let r = &ROUTES[1];
    let mut g = game(1);
    assert!(prompt(&g, 0).unwrap().contains("Works 5 bay"));
    g.players[0].pos = r.stops[0].p;
    let first = r.calls[0][0];
    assert_eq!(through(r, 0, 0, None), Some((0, r.calls[0][4].start)));
    g.tick = first.close;
    assert!(ride(&mut g, 0, action('e')));
    assert!(waiting(&g, 0, r, 0));
    let (board, arrival) = through(r, 0, g.tick, None).unwrap();
    assert!(board > g.tick);
    assert!(
        prompt(&g, 0)
            .unwrap()
            .contains("through to Northlight Works")
    );
    let (id, _) = r.doors(0, board).unwrap();
    assert_ne!(id, r.first);
    let mut stops = Vec::new();
    while g.tick < arrival {
        g.tick += 1;
        advance(&mut g);
        if g.tick < board {
            assert!(!g.changes.contains_key(&key(0)));
            continue;
        }
        let input = if g.tick == board {
            action('e')
        } else {
            Input::default()
        };
        assert!(ride(&mut g, 0, input));
        assert_eq!(g.changes[&key(0)], id as i32);
        let c = r.call(id, g.tick).unwrap();
        if c.start == g.tick {
            stops.push(r.stops[c.k].name);
            if g.tick < arrival {
                assert!(prompt(&g, 0).unwrap().contains("stay for Northlight Works"));
            }
        }
    }
    assert_eq!(
        stops,
        [
            "Salt Exchange North",
            "Lantern Court",
            "Switchback North",
            "Lock Approach",
            "Northlight Works"
        ]
    );
    assert!(ride(&mut g, 0, action('e')));
    assert_eq!(g.players[0].pos, r.stops[4].p);
    assert_eq!(load(&g, id), 0);
    // A local call can still be boardable after the last through run.
    // Never promise Northlight if this vehicle will go out of service.
    for calls in &r.calls {
        for c in calls.iter().rev().take(4).filter(|c| !c.last) {
            let half = r.stops.len() / 2;
            let left = half - c.k % half;
            if through(r, c.k, c.start, None).is_some_and(|(start, _)| start == c.start) {
                let i = calls.partition_point(|call| call.start < c.start);
                assert!(i + left < calls.len());
            }
        }
    }
    assert!(through(r, 0, DAY - 1, None).is_none());
}

#[test]
fn works_round_trip_uses_both_curbs_and_recovers_a_rail_hold() {
    let r = ROUTES.iter().find(|r| r.name == "Works 5").unwrap();
    let mut g = game(1);
    g.players[0].pos = r.stops[0].p;
    assert!(ride(&mut g, 0, action('e')));
    for call in &r.calls[0][1..=r.stops.len()] {
        g.tick = call.start;
        assert!(ride(&mut g, 0, Input::default()));
        assert!(prompt(&g, 0).unwrap().contains(r.stops[call.k].name));
        assert_eq!(g.changes[&key(0)], r.first as i32);
    }
    assert!(ride(&mut g, 0, action('e')));
    assert_eq!(g.players[0].pos, r.stops[0].p);
    assert!(g.players[0].msg.contains("Salt Exchange"));
    for k in 1..r.stops.len() / 2 {
        let a = &r.stops[k];
        let b = &r.stops[r.stops.len() - k];
        assert_eq!(a.name, b.name);
        assert!(a.p.dist(b.p) > 6.);
        assert_ne!(r.destination(k), r.destination(r.stops.len() - k));
    }
    // A protected connection must actually extend an open door, not
    // just change the delay text for the following stop.
    let pair = r
        .calls
        .iter()
        .flatten()
        .find(|c| {
            !c.last
                && c.delay == 0
                && c.k != 0
                && !r.turning((c.k + r.stops.len() - 1) % r.stops.len())
                && c.close > c.start + DWELL
        })
        .unwrap();
    let (x, walk) = interchange(r.stops[pair.k].p).unwrap();
    let pulse = pair.close - walk - 30;
    assert!(pulse.is_multiple_of(crate::transit::LEG));
    assert!(from_ridge(pulse, x).unwrap().contains("bay"));
    g.tick = pair.close - 1;
    g.players[0].pos = r.stops[pair.k].p;
    assert!(ride(&mut g, 0, action('e')));
    assert!(g.changes.contains_key(&key(0)));
    assert!(r.doors(pair.k, pair.close).is_none());
}

#[test]
fn queue_survives_day_rollover_and_forced_recovery_releases_capacity() {
    let mut g = game(2);
    let e = action('e');
    g.tick = DWELL;
    assert!(ride(&mut g, 1, e));
    g.tick = DAY - 1;
    assert!(ride(&mut g, 0, e));
    g.tick = DAY + 3 * LEG;
    advance(&mut g);
    assert!(ride(&mut g, 0, e));
    assert!(!g.changes.contains_key(&key(0)));
    assert!(ride(&mut g, 1, e));
    let id = g.changes.remove(&key(1)).unwrap() as usize;
    advance(&mut g);
    assert_eq!(load(&g, id), 0);
    assert!(ride(&mut g, 0, e));
    assert_eq!(load(&g, id), 1);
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
