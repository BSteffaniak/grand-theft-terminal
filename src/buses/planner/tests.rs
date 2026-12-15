use super::*;

fn e() -> Input {
    Input {
        action: 'e',
        ..Default::default()
    }
}

#[test]
fn atlas_flags_board_and_alight_on_the_same_coach() {
    let nodes = stops();
    assert_eq!(
        nodes.iter().map(|s| s.1).collect::<Vec<_>>(),
        atlas::stops(0).map(|s| s.0).collect::<Vec<_>>()
    );
    let mut g = crate::fresh(1);
    for (index, &(_, p)) in nodes.iter().enumerate() {
        let (r, k) = atlas::itinerary::selected(index).unwrap();
        g.tick = DAY + r.boards[k][0] - 1;
        g.players[0].pos = p;
        let trip = rides(&g, 0, Some(index), g.tick + 1);
        assert_eq!(trip.len(), r.stops.len() - 1, "{} {k}", r.name);
        for edge in trip {
            g.players[0].pos = p;
            g.tick = edge.board;
            assert!(ride(&mut g, 0, e()));
            let id = g.changes[&key(0)] as usize;
            let a = r.call(id, edge.arrive).unwrap();
            assert_eq!(a.start, edge.arrive % DAY);
            assert_eq!(edge.end, index - k + a.k);
            g.tick = edge.arrive;
            assert!(ride(&mut g, 0, e()));
            assert_eq!(g.players[0].pos, nodes[edge.end].1);
            assert!(!g.changes.contains_key(&key(0)));
        }
    }
}

#[test]
fn request_and_exit_follow_only_the_riding_seat() {
    let mut g = crate::fresh(2);
    g.players[0].pos = stops()[0].1;
    let trip = rides(&g, 0, Some(0), 1);
    let first = trip.iter().find(|a| a.end == 1).unwrap();
    assert_eq!(first.board, 1);
    crate::advance(&mut g, &[e()]);
    assert!(rides(&g, 1, None, 2).is_empty());
    assert!(rides(&g, 0, None, 2)[0].cue.contains("E exit now"));
    g.tick = DWELL - 1;
    let next = &rides(&g, 0, None, DWELL)[0];
    assert_eq!((next.end, next.arrive), (1, first.arrive));
    assert!(next.cue.contains("E request"));
    crate::advance(&mut g, &[e()]);
    assert!(rides(&g, 0, None, DWELL + 1)[0].cue.contains("Requested"));
    g.tick = first.arrive - 1;
    crate::advance(&mut g, &[e()]);
    assert_eq!(g.players[0].pos, stops()[1].1);
    assert!(rides(&g, 0, None, g.tick + 1).is_empty());
}

#[test]
fn wrong_side_full_queue_and_closing_tick_are_not_boardings() {
    let mut g = crate::fresh(CAPACITY + 2);
    let s = &ROUTES[0].stops[0];
    for p in &mut g.players {
        p.pos = s.p;
    }
    let tail = CAPACITY + 1;
    g.players[tail].pos = offset(s.p, s.yaw, -2.9, 0.);
    assert!(rides(&g, tail, Some(0), 1).is_empty());
    assert!(!ride(&mut g, tail, e()));
    g.players[tail].pos = s.p;
    for i in 0..=CAPACITY {
        assert!(ride(&mut g, i, e()));
    }
    let full = &rides(&g, tail, Some(0), 1)[0];
    assert!(full.board > DWELL && full.cue.starts_with("Full"));
    assert!(ride(&mut g, 0, e()));
    assert!(
        rides(&g, tail, Some(0), 1)[0]
            .cue
            .starts_with("Queue ahead")
    );
    assert_eq!(rides(&g, CAPACITY, Some(0), 1)[0].board, 1);
    g.tick = DWELL - 1;
    let missed = &rides(&g, CAPACITY, Some(0), DWELL)[0];
    assert!(missed.board > DWELL && missed.cue.starts_with("Missed"));
}

#[test]
fn final_drop_is_not_a_departure_but_quay_runs_across_reset() {
    let mut g = crate::fresh(1);
    let r = &ROUTES[0];
    let calls = &r.calls[0];
    let c = calls[calls.len() - 2];
    g.tick = c.start;
    g.players[0].pos = r.stops[c.k].p;
    assert!(ride(&mut g, 0, e()));
    g.tick = c.close;
    let edges = rides(&g, 0, None, g.tick + 1);
    assert_eq!(edges.len(), 1);
    g.tick = edges[0].arrive;
    assert!(ride(&mut g, 0, Input::default()));
    assert_eq!(g.players[0].pos, stops()[edges[0].end].1);
    assert!(rides(&g, 0, Some(edges[0].end), g.tick + 1).is_empty());
    let nodes = stops();
    let yard = nodes.iter().position(|s| s.0 == "Freight Yard").unwrap();
    let quay = atlas::itinerary::selected(yard).unwrap().0;
    g.tick = quay.calls[0].last().unwrap().start - 1;
    g.players[0].pos = nodes[yard].1;
    let edge = &rides(&g, 0, Some(yard), g.tick + 1)[0];
    assert_eq!(edge.arrive, DAY);
    g.tick = edge.board;
    assert!(ride(&mut g, 0, e()));
    g.tick = DAY - 2;
    assert_eq!(rides(&g, 0, None, DAY - 1)[0].arrive, DAY);
    g.tick = DAY;
    assert!(ride(&mut g, 0, e()));
    assert_eq!(g.players[0].pos, quay_bay());
}
