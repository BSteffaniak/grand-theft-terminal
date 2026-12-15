use super::*;
use std::collections::BTreeMap;

fn sample(kind: Kind, day: u64, minute: u64, dt: u64) -> Program {
    let g = Game {
        tick: (day * 1440 + minute - 350) * MINUTE + dt,
        ..Default::default()
    };
    Program::new(&g, *SITES.iter().find(|s| s.kind == kind).unwrap())
}

fn party(p: &Program) -> BTreeMap<u32, Visit> {
    let mut group = BTreeMap::new();
    p.visitors(|v| assert!(group.insert(v.id, v).is_none()));
    assert_eq!(group.len(), p.count());
    group
}

#[test]
fn both_classes_reassemble_in_pairs_without_losing_or_cloning_pupils() {
    for (class, release) in [(470, 900), (482, 912)] {
        let roster = party(&sample(School, 0, class, 540));
        assert_eq!(roster.len(), 8);
        for kind in [School, Garden] {
            let p = sample(kind, 0, release, 540);
            let group = party(&p);
            assert_eq!(group.len(), 9);
            let ids: Vec<_> = group.keys().copied().collect();
            if kind == School {
                assert!(roster.keys().copied().eq(ids[..8].iter().copied()));
            }
            for i in [0, 1, 4, 5] {
                let a = group[&ids[i]];
                let b = group[&ids[i + 2]];
                assert!((a.p.dist(b.p) - 0.9).abs() < 0.01);
                assert!((a.yaw - b.yaw).cos() < -0.99);
            }
            let duration = if release == 900 { 12 } else { 13 };
            let origin = p.site.point(0., if kind == School { -2.5 } else { 5.8 });
            for (slot, id) in ids.iter().enumerate() {
                let delay = slot as u64 * 22;
                let entering = party(&sample(kind, 0, release, delay));
                let leaving = party(&sample(kind, 0, release, duration * MINUTE - 1 - delay));
                assert_eq!(entering.len(), slot + 1);
                assert_eq!(leaving.len(), slot + 1);
                assert!(entering[id].p.dist(origin) < 0.01);
                assert!(leaving[id].p.dist(origin) < 0.06);
            }
            assert_eq!(sample(kind, 0, 925, 0).count(), 0);
            assert_eq!(sample(kind, 5, release, 0).activity(), Games);
        }
    }
}

#[test]
fn gate_relief_takes_four_loads_and_returns_by_public_side() {
    for (minute, length) in [(830, 12), (842, 8)] {
        let mid = length * MINUTE / 2;
        let before = party(&sample(Works, 0, minute, mid - 1));
        let after = party(&sample(Works, 0, minute, mid));
        assert_eq!(before.len(), 8);
        assert_eq!(after.values().filter(|v| v.goods).count(), 4);
        let site = sample(Works, 0, minute, 0).site;
        for (slot, (&id, v)) in before.iter().enumerate() {
            assert_eq!(v.goods, slot < 4);
            assert_ne!(v.goods, after[&id].goods);
            assert!(v.p.dist(after[&id].p) < 0.05);
            let other = &after[&(id - slot as u32 + (slot ^ 6) as u32)];
            assert!((v.p.dist(other.p) - 1.).abs() < 0.04);
            assert!((v.yaw - other.yaw).cos() < -0.99);
            let origin = if slot < 4 {
                site.point(0., -2.5)
            } else {
                site.point(if slot % 2 == 0 { 7.75 } else { -7.75 }, 5.75)
            };
            let last = length * MINUTE - slot as u64 * 22 - 1;
            let exit = party(&sample(Works, 0, minute, last));
            assert!(exit[&id].p.dist(origin) < 0.06);
        }
    }
    assert_eq!(sample(Works, 0, 850, 0).count(), 0);
}

#[test]
fn two_office_waves_leave_the_lobby_once() {
    let mut exits = BTreeMap::new();
    for (start, duration) in [(1020, 12), (1032, 8)] {
        let queue = party(&sample(Exchange, 0, start, 500));
        assert_eq!(queue.len(), 10);
        assert!(queue.values().all(|v| v.sheltered));
        for slot in 0..10 {
            let door = sample(Exchange, 0, start, 50 + slot * 22);
            let id = party(&door)
                .into_values()
                .find(|v| v.p.dist(door.site.door) < 0.01)
                .unwrap()
                .id;
            assert!(queue.contains_key(&id));
            let exit = sample(Exchange, 0, start, duration * MINUTE - (9 - slot) * 22 - 1);
            let leaving = party(&exit);
            assert_eq!(leaving.len(), 10 - slot as usize);
            let side = if slot % 2 == 0 { 1. } else { -1. };
            assert!(leaving[&id].p.dist(exit.site.point(side * 13., 4.)) < 0.06);
            assert!(exits.insert(id, start).is_none());
        }
    }
    assert_eq!(exits.len(), 20);
    assert_eq!(sample(Exchange, 0, 1040, 0).count(), 0);
    assert_eq!(sample(Exchange, 5, 1024, 0).count(), 0);
}

#[test]
fn bell_files_return_and_rain_keeps_all_eight_under_stone() {
    let mut p = sample(Guild, 0, 603, 0);
    let mut groups = [None, None];
    for tick in (0..1440 * MINUTE).step_by(90) {
        p.tick = tick;
        let group = party(&p);
        if group.values().all(|v| v.sheltered) {
            groups[1] = Some(group);
        } else if group.values().all(|v| v.p.dist(p.site.door) > 9.) {
            groups[0] = Some(group);
        }
        if groups.iter().all(Option::is_some) {
            break;
        }
    }
    let [dry, wet] = groups.map(Option::unwrap);
    assert_eq!(dry.len(), 8);
    assert!(dry.keys().eq(wet.keys()));
    for slot in 0..8 {
        let mut arch = sample(Guild, 0, 600, 189 + slot * 22);
        let side = if slot % 2 == 0 { 1. } else { -1. };
        let id = party(&arch)
            .into_values()
            .find(|v| v.p.dist(arch.site.point(side * 4.85, 2.1)) < 0.01)
            .unwrap()
            .id;
        assert!(dry.contains_key(&id));
        arch = sample(Guild, 0, 600, 6 * MINUTE - 50 - slot * 22);
        assert!(party(&arch)[&id].p.dist(arch.site.door) < 0.01);
    }
    assert_eq!(sample(Guild, 0, 606, 0).count(), 0);
    assert_eq!(sample(Guild, 5, 603, 0).activity(), Fair);
}

#[test]
fn final_class_team_walks_straight_from_shuttles_to_reading_places() {
    let class = party(&sample(Campus, 0, 963, 0));
    let team = party(&sample(Campus, 0, 1139, 449));
    let handoff = party(&sample(Campus, 0, 1140, 0));
    let desks = party(&sample(Campus, 0, 1141, 0));
    assert_eq!(
        (class.len(), team.len(), handoff.len(), desks.len()),
        (9, 3, 3, 3)
    );
    for (&id, v) in &team {
        assert!(class.contains_key(&id) && v.moving);
        assert!(v.p.dist(handoff[&id].p) < 0.04);
        assert!(desks[&id].seated && desks[&id].p.dist(v.p) > 1.);
    }
    assert!(
        party(&sample(Campus, 0, 1152, 0))
            .keys()
            .all(|id| !team.contains_key(id))
    );
    assert_eq!(sample(Campus, 5, 1139, 0).count(), 0);
    assert_eq!(sample(Campus, 0, 1127, 0).count(), 0);
}
