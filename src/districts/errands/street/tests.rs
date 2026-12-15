use super::*;
use crate::model::Input;

fn walk(g: &mut Game, strafe: f32, ticks: usize) {
    for _ in 0..ticks {
        crate::advance(
            g,
            &[Input {
                strafe,
                run: true,
                ..Default::default()
            }],
        );
    }
}

fn claim(kind: Kind, minute: u64) -> Game {
    let site = *SITES.iter().find(|s| s.kind == kind).unwrap();
    let mut g = crate::fresh(1);
    g.tick = (5 * 1440 + minute - 350) * 450;
    g.players[0].pos = site.point(-3.2, 3.65);
    g.players[0].yaw = site.yaw;
    walk(&mut g, 0., 60);
    g
}

fn expect(g: &Game, text: &str) {
    let cue = prompt(g, 0).unwrap_or_default();
    assert!(cue.contains(text), "expected {text}: {cue} at {}", g.tick);
}

#[test]
fn chorus_needs_moving_feet_on_the_beat() {
    let mut g = claim(Guild, 602);
    let (cash, score) = (g.players[0].cash, g.players[0].score);
    let mut old = g.clone();
    walk(&mut old, 1., 32);
    walk(&mut old, 0., 180);
    assert_eq!((old.players[0].cash, old.players[0].score), (cash, score));

    // Cross the centre on amber and stay there through a full mint pulse.
    walk(&mut g, 0., 24);
    walk(&mut g, 1., 16);
    expect(&g, "wait · 0/3");
    walk(&mut g, 0., 80);
    expect(&g, "GO · 0/3");
    walk(&mut g, -1., 3);
    walk(&mut g, 1., 3);
    expect(&g, "1/3");
    walk(&mut g, 1., 18);
    expect(&g, "2/3");
    assert_eq!(g.players[0].cash, cash);
    walk(&mut g, 0., 36);
    walk(&mut g, -1., 18);
    expect(&g, "done today");
    walk(&mut g, -1., 16);
    walk(&mut g, 0., 66);
    expect(&g, "done today");
    assert_eq!(
        (g.players[0].cash, g.players[0].score),
        (cash + 7, score + 1)
    );
}

#[test]
fn expired_bag_cannot_cash_out_at_the_bin() {
    let mut g = claim(Guild, 962);
    let cash = g.players[0].cash;
    walk(&mut g, 1., 8);
    walk(&mut g, 0., 12);
    walk(&mut g, 1., 16);
    walk(&mut g, 0., 12);
    expect(&g, "Bag full");
    walk(&mut g, 0., 810);
    walk(&mut g, 1., 8);
    walk(&mut g, 0., 30);
    expect(&g, "stand on amber");
    assert_eq!(g.players[0].cash, cash);
}

#[test]
fn sweeping_needs_two_distinct_stops_then_bin_after_reload() {
    for (kind, minute, first, across) in [
        (Guild, 962, 24, -1.),
        (Marble, 872, 8, 1.),
        (Italy, 1332, 24, -1.),
        (Lantern, 1362, 8, 1.),
    ] {
        let mut g = claim(kind, minute);
        let (cash, score) = (g.players[0].cash, g.players[0].score);
        walk(&mut g, 1., 32);
        walk(&mut g, 0., 132);
        expect(&g, "0/2");
        walk(&mut g, -1., 32 - first);
        walk(&mut g, 0., 30);
        expect(&g, "1/2");
        g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        walk(&mut g, 0., 30);
        expect(&g, "1/2");
        walk(&mut g, across, 16);
        walk(&mut g, 0., 12);
        expect(&g, "Bag full");
        assert_eq!((g.players[0].cash, g.players[0].score), (cash, score));
        walk(&mut g, 1., first);
        walk(&mut g, 0., 12);
        expect(&g, "done today");
        walk(&mut g, -1., 32);
        walk(&mut g, 0., 66);
        expect(&g, "done today");
        assert_eq!(
            (g.players[0].cash, g.players[0].score),
            (cash + 6, score + 1)
        );
    }
}
