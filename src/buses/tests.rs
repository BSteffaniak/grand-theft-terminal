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
            g.tick = t;
            assert!(ride(&mut g, 0, action('e')));
            if let Some(&id) = g.changes.get(&key(0)) {
                assert_eq!(route(id as usize).unwrap().first, local.first);
                assert!(ride(&mut g, 0, action('e')));
            } else {
                assert!(waiting(&g, 0, local, j));
            }
            g.tick += local.arrivals(j, g.tick)[0];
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
    g.tick = pulse;
    assert!(ridge_board(&g, x, -1.).unwrap().contains("bay"));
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

#[test]
fn mixed_speed_fifo_waits_for_second_coach_at_every_flag() {
    let mut entries = 0;
    for r in ROUTES.iter() {
        let mut waits = Vec::new();
        for (k, stop) in r.stops.iter().enumerate() {
            let mut g = game(CAPACITY + 1);
            let e = action('e');
            let (_, first) = r.doors(k, r.boards[k][0]).unwrap();
            let mut missed = game(1);
            missed.tick = (first.close..first.end - 1)
                .find(|&t| {
                    let p = r.horizontal(first, t).0;
                    p.dist(r.horizontal(first, t + 1).0) > 0.05 && r.doors(k, t).is_none()
                })
                .expect("moving coach");
            missed.players[0].pos = stop.p;
            assert!(ride(&mut missed, 0, e));
            assert!(waiting(&missed, 0, r, k));
            assert!(!missed.changes.contains_key(&key(0)));
            // Mix 1.2 and 3 m/s approaches on opposite wheel tracks. Use
            // reversed seat numbers within each wave to exercise priority.
            let mut order = Vec::new();
            for i in 0..=CAPACITY {
                let side = if i % 2 == 0 { -0.6 } else { 0.6 };
                let start = offset(stop.p, stop.yaw, side, -3.);
                let mut p = Pos::new(start.x, world::height(start.x, start.z), start.z);
                let duration = if i % 2 == 0 { 75 } else { 30 };
                let end = offset(stop.p, stop.yaw, side, 0.);
                for left in (1..=duration).rev() {
                    let dx = (end.x - p.x) / left as f32;
                    let dz = (end.z - p.z) / left as f32;
                    p = world::walk(p, dx, dz, first.close + duration - left);
                }
                assert!(p.dist(end) < 0.002);
                g.players[i].pos = p;
                order.push((first.close + duration + (CAPACITY - i) as u64, i));
            }
            order.sort_unstable();
            for &(ready, i) in &order {
                g.tick = ready;
                assert!(ride(&mut g, i, e));
                assert!(waiting(&g, i, r, k));
            }
            let query = g.tick;
            let display = board(query, stop.p);
            let mut openings = Vec::new();
            let mut open = false;
            for t in query..query + DAY * 2 {
                let doors = r.doors(k, t);
                if !open && let Some((id, call)) = doors {
                    openings.push((t, id, call));
                    if openings.len() == 2 {
                        break;
                    }
                }
                open = doors.is_some();
            }
            let [(t, id, call), (next, next_id, _)] = openings[..] else {
                panic!("{} missing calls at {k}", r.name);
            };
            let observed = [t - query, next - query];
            assert_eq!(r.arrivals(k, query), observed);
            let [a, b] = observed.map(|ticks| ticks.div_ceil(30));
            assert!(display.contains(&format!("{a}s / {b}s · +{}s", call.delay / 30)));
            g.tick = t;
            let (ready, last) = order[CAPACITY];
            assert_eq!(queue_age(&g, last), t - ready);
            assert!(ride(&mut g, last, e));
            assert!(waiting(&g, last, r, k));
            let mut seats = std::collections::BTreeSet::new();
            for &(arrival, i) in &order[..CAPACITY] {
                assert!(ride(&mut g, i, e));
                assert_eq!(g.changes[&key(i)], id as i32);
                assert!(seats.insert(read(&g, i, "seat")));
                waits.push(t - arrival);
            }
            assert!(ride(&mut g, last, e));
            assert_eq!(load(&g, id), CAPACITY);
            assert!(waiting(&g, last, r, k));
            assert_eq!(r.next_boarding(&g, k, t), next);
            g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
            g.tick = t - t % DAY + call.end;
            for &(_, i) in &order[..CAPACITY] {
                assert!(ride(&mut g, i, e));
                assert_eq!(g.players[i].pos, r.stops[r.next(k)].p);
            }
            assert_eq!(load(&g, id), 0);
            assert!(g.tick <= next);
            g.tick = next;
            assert_eq!(queue_age(&g, last), next - ready);
            assert!(ride(&mut g, last, e));
            assert_eq!(g.changes[&key(last)], next_id as i32);
            waits.push(next - ready);
            entries += 1;
        }
        waits.sort_unstable();
        let p95 = waits[(waits.len() * 95).div_ceil(100) - 1];
        eprintln!(
            "F04/05 {} {} queued boardings p95={p95} ticks",
            r.name,
            waits.len()
        );
    }
    assert_eq!(entries, 46);
}

#[test]
fn missed_evening_ridge_walks_to_night_four_after_last_jade() {
    let mut g = game(1);
    let e = action('e');
    let jade = &ROUTES[0];
    let night = ROUTES.iter().find(|r| r.circular).unwrap();
    // Ridge is continuous. Miss a real locked departure after Jade stops,
    // then walk the advertised interchange instead of resetting the player.
    let last = *jade.boards[0].last().unwrap();
    let (_, call) = jade.doors(0, last).unwrap();
    let platform = Pos::new(0., world::height(0., 6.), 6.);
    g.players[0].pos = platform;
    g.tick = call.close;
    while !crate::transit::prompt(&g, 0).is_some_and(|s| s.contains("| Doors closed |")) {
        g.tick += 1;
        assert!(g.tick < call.close + 2 * crate::transit::LEG);
    }
    assert!(!crate::transit::ride(&mut g, 0, e));
    assert_eq!(g.players[0].train, None);
    assert!(times(jade, 0, g.tick).contains("Night 4"));
    let target = night.stops[0].p;
    let mut p = platform;
    for (x, z) in [(7.6, 6.), (7.6, target.z), (target.x, target.z)] {
        let n = ((p.x - x).hypot(p.z - z) * 10.).ceil() as u64;
        for left in (1..=n).rev() {
            g.tick += 1;
            p = world::walk(p, (x - p.x) / left as f32, (z - p.z) / left as f32, g.tick);
        }
    }
    assert!(p.dist(target) < 0.002);
    g.players[0].pos = p;
    let reopening = g.tick + jade.arrivals(0, g.tick)[0];
    while g.tick < reopening && night.doors(0, g.tick).is_none() {
        g.tick += 1;
    }
    assert!(g.tick < reopening);
    assert!(ride(&mut g, 0, e));
    assert_eq!(g.changes[&key(0)], night.first as i32);
}

#[test]
fn far_side_and_lane_protection_are_directional_on_every_line() {
    for r in ROUTES.iter() {
        for (k, s) in r.stops.iter().enumerate() {
            let mut g = game(1);
            g.tick = r.boards[k][0];
            let (_, call) = r.doors(k, g.tick).unwrap();
            let b = r.pose(call, g.tick);
            g.players[0].pos = offset(s.p, s.yaw, -2., 0.);
            assert!(!ride(&mut g, 0, action('e')), "{} {k}", r.name);
            assert!(!g.changes.contains_key(&key(0)));
            let mut cars = [0., 3.5, 0., 0.].map(|side| {
                let mut p = offset(b.p, b.yaw, side, -8.);
                p.y = world::height(b.p.x, b.p.z);
                Car {
                    traffic: true,
                    pos: p,
                    yaw: b.yaw,
                    speed: 8.,
                    ..Default::default()
                }
            });
            cars[2].yaw += std::f32::consts::PI;
            cars[3].pos.y += 5.;
            protect_lane(&mut cars, b.p, b.yaw);
            assert_eq!(cars.map(|car| car.speed), [0., 8., 8., 8.]);
        }
    }
}

#[test]
fn jade_infill_preserves_two_way_headways_and_distinct_through_service() {
    // Three 250 m legs cannot fit between the two rail exchanges. Jade
    // serves Chinatown; Works bypasses it on a longer Lantern–Switchback leg.
    let jade = &ROUTES[0];
    let works = &ROUTES[1];
    for k in 0..jade.stops.len() {
        assert!((100.0..250.).contains(&jade.distance(k)));
        assert!(
            jade.boards[k]
                .windows(2)
                .all(|pair| pair[1] - pair[0] == 3 * LEG)
        );
        assert!(jade.arrivals(k, jade.boards[k].last().unwrap() + DWELL)[0] > 3 * LEG);
    }
    for k in [1, 6] {
        assert!((250.0..=450.).contains(&works.distance(k)));
        assert_ne!(works.stops[works.next(k)].name, "Chinatown Gate");
    }
    assert_eq!(jade.stops[2].name, "Chinatown Gate");
    assert_eq!(jade.stops[4].name, "Chinatown Gate");
}

#[test]
fn last_short_turn_advertises_only_the_reachable_terminus() {
    let mut short = 0;
    for r in ROUTES.iter().filter(|r| !r.circular && !r.quay()) {
        for run in &r.calls {
            let c = run[run.len() - 2];
            let end = r.stops[run.last().unwrap().k].name;
            if end != r.destination(c.k) {
                assert_eq!(r.destination_at(c.k, c.start), end);
                assert_eq!(r.destination_at(c.k, DAY + c.start), end);
                assert_eq!(r.destination_at(c.k, DAY), r.destination(c.k));
                short += 1;
            }
        }
    }
    assert!(short > 0);
}

#[test]
fn through_hint_observes_last_input_tick_and_fifo() {
    let r = &ROUTES[1];
    let mut g = game(2);
    for p in &mut g.players {
        p.pos = r.stops[0].p;
    }
    let first = r.calls[0][0];
    let next = through(r, 0, first.close, None).unwrap().0;
    g.tick = first.close - 2;
    assert!(works_hint(&g, 0, r, 0).contains("board 1s /"));
    g.changes.insert(field(1, "queue"), bay(r, 0) as i32);
    let wait = |t: u64| format!("board {}s /", (next - t).div_ceil(30));
    assert!(works_hint(&g, 0, r, 0).contains(&wait(g.tick)));
    assert!(works_hint(&g, 1, r, 0).contains("board 1s /"));
    g.tick += 1;
    assert!(works_hint(&g, 1, r, 0).contains(&wait(g.tick)));
    g.tick += 1;
    assert!(ride(&mut g, 1, action('e')));
    assert!(waiting(&g, 1, r, 0));
    assert!(!g.changes.contains_key(&key(1)));
}

#[test]
fn connections_check_the_walk_not_only_the_bay() {
    let mut g = game(1);
    let cut = |x: f32, z: f32, up: f32| {
        format!(
            "service/street/closure/{:.0}/{:.0}/{:.0}",
            x * 10.,
            (world::height(x, z) + up) * 10.,
            z * 10.
        )
    };
    // Both East Market flags share this leg west of the Ridge exit.
    for dir in [-1., 1.] {
        let before = ridge_board(&g, 480., dir).unwrap();
        g.changes.insert(cut(420., 72.4, 5.), 300);
        assert_eq!(ridge_board(&g, 480., dir).unwrap(), before);
        let key = cut(420., 72.4, 0.);
        g.changes.insert(key.clone(), 630);
        assert!(ridge_board(&g, 480., dir).is_none());
        assert!(ridge_board(&g, 0., dir).is_some());
        g.changes.insert(key, 0);
        assert_eq!(ridge_board(&g, 480., dir).unwrap(), before);
    }
    let gate = crate::ferry::crane_quay();
    let before = quay_connection(&g, gate);
    let key = cut(4720., gate.z, 0.);
    g.changes.insert(key.clone(), 1);
    assert!(!closed(&g, quay_bay()));
    assert!(quay_connection(&g, gate).contains("walk closed"));
    assert!(ferry_hint(&g).contains("walk closed"));
    g.changes.remove(&key);
    assert_eq!(quay_connection(&g, gate), before);
}

#[test]
fn jade_exit_restores_each_riders_walking_heading() {
    let mut g = game(2);
    let headings = [std::f32::consts::PI, 0.67];
    for (i, yaw) in headings.into_iter().enumerate() {
        g.players[i].yaw = yaw;
        assert!(ride(&mut g, i, action('e')));
        assert_ne!(g.players[i].yaw, yaw);
    }
    g.tick = ROUTES[0].calls[0][0].end;
    for (i, yaw) in headings.into_iter().enumerate() {
        assert_eq!(prompt(&g, i).as_deref(), Some("E leave · Lantern Court"));
        assert!(ride(&mut g, i, action('e')));
        assert_eq!(g.players[i].yaw, yaw);
        assert!(!g.changes.contains_key(&field(i, "street_yaw")));
    }
}

#[test]
fn aisle_camera_keeps_manual_look_through_a_terminal_turn() {
    let mut g = game(1);
    let r = &ROUTES[0];
    let c = *r.calls[0].iter().find(|c| r.turning(c.k)).unwrap();
    g.players[0].pos = r.stops[c.k].p;
    g.tick = c.start;
    assert!(ride(&mut g, 0, action('e')));
    assert_eq!(g.changes.get(&key(0)), Some(&0));
    g.players[0].yaw += 0.38;
    for t in c.close..c.end {
        g.tick = t;
        assert!(ride(&mut g, 0, Input::default()));
        let relative = g.players[0].yaw - r.horizontal(c, t).1;
        assert!((relative - 0.38).cos() > 0.99999, "look drift at {t}");
    }
}

#[test]
fn approaching_a_cut_bay_warns_but_keeps_the_exit_and_ramp() {
    let mut g = game(2);
    let r = &ROUTES[0];
    let c = r.calls[0][0];
    let p = r.stops[r.next(c.k)].p;
    for i in 0..2 {
        assert!(ride(&mut g, i, action('e')));
    }
    g.tick = c.end - 31;
    assert!(ride(&mut g, 0, action('e')));
    assert!(ride(&mut g, 1, Input::default()));
    for i in 0..2 {
        let mut out = Vec::new();
        blocks(&g, i, &mut out);
        assert_eq!(out.iter().any(|b| b.color == 0xff7345), i == 0);
        assert!(out.iter().any(|b| b.wheel));
    }
    let cut = format!(
        "service/street/closure/{:.0}/{:.0}/{:.0}",
        p.x * 10.,
        p.y * 10.,
        p.z * 10.
    );
    g.changes.insert(cut, 120);
    let cue = prompt(&g, 0).unwrap();
    assert!(cue.contains("Exit only") && cue.contains("Arriving in 2s"));
    #[cfg(feature = "client")]
    assert!(
        atlas::onboard(&g, 0)
            .unwrap()
            .contains("Lantern Court in 2s")
    );
    g.tick = c.end;
    assert!(ride(&mut g, 0, Input::default()));
    assert_eq!(read(&g, 0, "bell"), 0);
    assert!(
        prompt(&g, 0)
            .unwrap()
            .starts_with("E leave · Lantern Court · Exit only")
    );
    let mut out = Vec::new();
    blocks(&g, 0, &mut out);
    assert!(
        out.iter()
            .any(|b| b.color == 0xff365e && b.pos.dist(p) < 2.1)
    );
    assert!(
        out.iter()
            .any(|b| b.color == 0xe2bf70 && b.pos.dist(p) < 1.5)
    );
    assert!(ride(&mut g, 0, action('e')));
    assert_eq!(g.players[0].pos, p);
    assert_eq!(load(&g, 0), 1);
    assert!(ride(&mut g, 0, action('e')));
    assert!(!g.changes.contains_key(&key(0)));
}
