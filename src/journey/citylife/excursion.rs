//! J03 outings start on the actual High Lantern roof or the step-free forecourt.
//! J02 uses separate destination fixtures to isolate the exact close tick.
mod district_runs;
use super::*;
use crate::{ferry, places};

fn key(action: char) -> Input {
    Input {
        action,
        ..Input::default()
    }
}

fn select(t: &mut Trip, name: &str) {
    for _ in 0..64 {
        t.step(key('j'));
        if t.game.players[0].job == name {
            return;
        }
    }
    panic!("missing {name}");
}

#[test]
fn competing_consignments_straddle_close_and_reload_unpaid() {
    for (name, open, close, receipt, amount) in [
        ("Market setup", 350_u64, 540_u64, places::STALL, 260),
        (
            "Noon parcel",
            690,
            750,
            "service/rooftop-market/parcel",
            175,
        ),
        (
            "Night food",
            1200,
            1360,
            "service/first-rise/night-food",
            135,
        ),
    ] {
        let mut ready = fresh(2);
        ready.tick = (open - 350) * 450;
        let cash = ready.players[0].cash;
        for p in &mut ready.players {
            p.pos = buses::lantern();
        }
        for _ in 0..64 {
            crate::advance(&mut ready, &[key('j'); 2]);
            if ready.players.iter().all(|p| p.job == name) {
                break;
            }
        }
        assert!(ready.players.iter().all(|p| p.job == name));
        crate::advance(&mut ready, &[key('f'); 2]);
        if name == "Market setup" {
            // Separate destination fixture; no fast travel in the job.
            for p in &mut ready.players {
                p.pos = places::market_roof();
            }
            crate::advance(&mut ready, &[key('f'); 2]);
        }
        if name != "Night food" {
            let work = ready.players[0].job.clone();
            for _ in 0..88 {
                crate::advance(&mut ready, &[]);
            }
            crate::advance(&mut ready, &[key('f'); 2]);
            // The independent rooftop counter pays its ordinary shift at
            // 90 samples (including arrival), one tick before setup can pay.
            // Neither that stamp nor the premature F may close the order.
            assert!(ready.players.iter().all(|p| p.job == work && p.score == 0));
            assert!(!ready.changes.contains_key(receipt));
            let bonus = if name == "Market setup" {
                if env::rain_at(ready.tick, 504., 27.) {
                    16
                } else {
                    14
                }
            } else {
                0
            };
            assert!(ready.players.iter().all(|p| p.cash == cash + bonus));
            ready = round_trip(&ready);
            let finish = if name == "Noon parcel" {
                key('f')
            } else {
                Input::default()
            };
            crate::advance(&mut ready, &[finish; 2]);
        }
        for p in &mut ready.players {
            p.pos = p.goal.unwrap();
        }
        let cash = ready.players[0].cash;
        let end = (close - 350) * 450;
        for tick in [end - 1, end, end + 1, (open + 1440 - 350) * 450] {
            let mut g = ready.clone();
            g.tick = tick - 1;
            let paid = tick < end;
            for attempt in 0..2 {
                if attempt == 1 {
                    g = round_trip(&g);
                }
                crate::advance(&mut g, &[key('f'); 2]);
                assert_eq!(
                    g.changes.get(receipt).copied(),
                    paid.then_some(0),
                    "{name} {tick}"
                );
                for (i, p) in g.players.iter().enumerate() {
                    let winner = paid && i == 0;
                    assert_eq!(p.cash, cash + if winner { amount } else { 0 });
                    assert_eq!(p.score, u32::from(winner));
                    if !winner {
                        assert_eq!(p.job, "Return crate");
                        assert_eq!(p.goal, Some(buses::lantern()));
                    }
                }
            }
            // Separate return fixture: even correct disposal cannot earn pay.
            for p in &mut g.players {
                p.pos = buses::lantern();
            }
            crate::advance(&mut g, &[key('f'); 2]);
            assert!(g.players.iter().all(|p| p.job.is_empty()));
            assert_eq!(g.players[1].cash, cash);
            assert_eq!(g.players[0].cash, cash + if paid { amount } else { 0 });
        }
    }
}

#[test]
fn missed_volley_retry_and_park_opening() {
    let mut initial = fresh(2);
    initial.tick = (959 - 350) * 450;
    initial.players[0].pos = Pos::new(-80., world::height(-80., 400.), 400.);
    let cash = initial.players[0].cash;
    let mut t = Trip {
        game: initial.clone(),
        script: vec![],
    };
    select(&mut t, "Court volley");
    t.step(key('f'));
    assert_eq!(t.game.players[0].job, "Left volley");
    t.idle(60);
    assert_eq!(t.game.players[0].job, "Court volley");
    assert_eq!(t.game.players[0].cash, cash);
    t.step(key('f'));
    for (stage, x) in [
        ("Left volley", -82.),
        ("Right volley", -78.),
        ("Match point", -80.),
    ] {
        assert_eq!(t.game.players[0].job, stage);
        let serve = t.game.tick;
        t.walk_to(x, 400.);
        t.idle(serve + 30 - t.game.tick);
        t.step(key('f'));
    }
    assert_eq!(t.game.players[0].cash, cash + 65);
    select(&mut t, "Park sprint");
    t.step(key('f'));
    assert_eq!(t.game.players[0].job, "Park sprint");
    t.idle(initial.tick + 450 - t.game.tick);
    assert_eq!(env::clock(t.game.tick), "16:00");
    t.step(key('f'));
    assert_eq!(t.game.players[0].job, "Sprint turn");
    t.idle(300);
    assert_eq!(t.game.players[0].job, "Park sprint");
    assert!(!t.game.changes.contains_key("jobs:0:sprint"));
    assert_eq!(t.game.players[0].cash, cash + 65);
    t.step(key('f'));
    assert_eq!(t.game.players[0].job, "Sprint turn");
    t.walk_to(-80., 420.);
    t.step(key('f'));
    assert_eq!(t.game.players[0].job, "Sprint home");
    t.game = round_trip(&t.game);
    t.walk_to(-80., 400.);
    t.step(key('f'));
    assert_eq!(t.game.players[0].cash, cash + 65 + 95);
    assert!(t.game.players[0].job.is_empty());
    t.replay(initial);
}

fn start(roof: bool) -> (Game, Trip) {
    let mut initial = fresh(2);
    initial.players[0].pos = if roof {
        places::market_roof()
    } else {
        places::market_entrance()
    };
    let mut t = Trip {
        game: initial.clone(),
        script: vec![],
    };
    select(&mut t, "Roof to quay");
    (initial, t)
}

fn rim(t: &mut Trip) {
    t.walk_to(504., 20.4);
    for i in 0..36 {
        t.step(Input {
            handbrake: true,
            forward: if i < 25 { 1. } else { -0.04 },
            ..Input::default()
        });
        let p = &t.game.players[0];
        if p.gait.airborne {
            assert_eq!(p.job, "Roof to quay");
        } else {
            assert!(p.perched, "missed rim at {:?}", p.pos);
            assert_eq!(p.job, "Basin Steps");
            assert_eq!(p.goal, Some(ferry::landing()));
            return;
        }
    }
    panic!("did not land on rim");
}

#[test]
fn over_the_market_edge_is_not_a_quay_landing() {
    let (initial, mut t) = start(true);
    rim(&mut t);
    for _ in 0..20 {
        t.step(Input {
            forward: 1.,
            ..Input::default()
        });
    }
    assert!(t.game.players[0].gait.airborne);
    t.idle(120);
    let p = &t.game.players[0];
    assert!(!p.gait.airborne && !p.perched && p.hp > 0);
    assert!(p.pos.dist(world::spawn()) < 0.1, "{:?}", p.pos);
    assert_eq!(p.cash, initial.players[0].cash);
    assert_eq!(p.score, initial.players[0].score);
    assert!(p.job.is_empty() && p.goal.is_none());
    assert!(!t.game.changes.contains_key("jobs:0:quay"));
    t.replay(initial);
}

fn excursion(roof: bool) {
    let (initial, mut t) = start(roof);
    if roof {
        rim(&mut t);
        t.walk_to(504., 21.);
        assert!(!t.game.players[0].perched);
        t.walk_to(504., 33.);
        t.walk_to(498., 33.);
        let floors = (places::market_roof().y / 3.6).round() as usize;
        for floor in (0..floors).rev() {
            t.walk_to(494., 33.);
            t.walk_to(494., 21.);
            assert!((t.game.players[0].pos.y - floor as f32 * 3.6).abs() < 0.01);
            t.walk_to(498., 21.);
            t.walk_to(498., 33.);
        }
        t.walk_to(498., 27.);
        t.walk_to(504., 27.);
        t.walk_to(504., 16.);
    } else {
        t.step(key('f'));
    }
    assert_eq!(t.game.players[0].job, "Basin Steps");
    t.walk_to(480., 16.);
    t.walk_to(480., 6.);
    t.wait_for("E board");
    t.interact();
    let train = t.game.players[0].train.unwrap();
    for n in 2..=10 {
        t.wait_for("Closed");
        t.wait_for("E exit");
        let p = &t.game.players[0];
        assert_eq!(p.train, Some(train));
        assert!(
            (p.pos.x - n as f32 * 480.).abs() < 12.,
            "stop {n}: {:?}",
            p.pos
        );
    }
    t.interact();
    assert!(t.game.players[0].train.is_none());
    // Around the viaduct abutment and down the lower road to Crane Quay.
    for (x, z) in [
        (4800., 28.),
        (4800., 60.),
        (4824., 60.),
        (4824., 90.),
        (4824., 120.),
        (4798., 120.),
        (4772., 120.),
        (4772., 150.),
        (4772., 180.),
        (4772., 199.),
    ] {
        t.walk_to(x, z);
    }
    assert!(t.game.players[0].pos.dist(ferry::crane_quay()) < 0.1);
    let cash = t.game.players[0].cash;
    t.step(key('f'));
    assert_eq!(t.game.players[0].cash, cash);
    // Wait for a fresh call that serves Basin Steps rather than West Pier.
    let mut call = t.game.tick.div_ceil(ferry::LEG);
    if (call + 2) % 8 == 7 {
        call += 1;
    }
    t.idle(call * ferry::LEG - t.game.tick);
    let cue = |t: &Trip| ferry::prompt(&t.game, 0).unwrap_or_default();
    assert!(cue(&t).starts_with("E board ferry"), "{}", cue(&t));
    t.interact();
    t.idle(450);
    t.interact();
    assert!(cue(&t).starts_with("Ferry "));
    t.game = round_trip(&t.game);
    for (i, port) in [(1, "Estuary"), (2, "Basin Steps")] {
        t.idle((call + i) * ferry::LEG - t.game.tick);
        assert!(
            cue(&t).starts_with(&format!("E leave · {port}")),
            "{}",
            cue(&t)
        );
        if i == 1 {
            t.step(key('f'));
            assert_eq!(t.game.players[0].job, "Basin Steps");
            assert_eq!(t.game.players[0].cash, cash);
            assert!(!t.game.changes.contains_key("jobs:0:quay"));
        }
    }
    t.interact();
    assert_eq!(t.game.players[0].pos, ferry::landing());
    if roof {
        t.step(Input {
            handbrake: true,
            ..key('f')
        });
        assert!(t.game.players[0].gait.airborne);
        assert_eq!(t.game.players[0].cash, cash);
        t.idle(36);
    }
    assert_eq!(t.game.players[0].hp, 100);
    t.step(key('f'));
    assert_eq!(t.game.players[0].cash, cash + 360);
    assert!(t.game.players[0].job.is_empty());
    assert!(t.game.changes.contains_key("jobs:0:quay"));
    assert_eq!(t.script.iter().any(|cmd| cmd.handbrake), roof);
    t.game = round_trip(&t.game);
    t.step(key('f'));
    assert_eq!(t.game.players[0].cash, cash + 360);
    assert_eq!(t.game.players[0].score, initial.players[0].score + 1);
    t.replay(initial);
}

#[test]
fn market_rim_to_basin_steps() {
    excursion(true);
}

#[test]
fn market_forecourt_to_basin_steps_without_jumping() {
    excursion(false);
}
