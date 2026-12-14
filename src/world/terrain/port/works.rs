//! The weigh station and pump controls sit on the public side of customs.
//! Only the harbour crew enters the floating dry dock. One shared work order
//! per berth, stored with other world changes, independent of the observer.
use super::{Block, Pos};
use crate::model::Game;
// Public service keys travel with observer snapshots. Keep reading the
// legacy phase until the first transition of a pre-cargo save.
const ORDER: &str = "service/quay/phase";
const OPERATOR: &str = "service/quay/operator";
const LOADS: &str = "service/quay/loads";
const STATIONS: [(f32, f32, &str); 3] = [
    (4756., 134.5, "Register repair cradle • weighbridge"),
    (4784., 161.8, "Start pumps • drain berth"),
    (4767.6, 185., "Release repaired launch • flood dock"),
];
fn station(p: Pos) -> Option<usize> {
    if p.x < 4752. || p.y.abs() > 0.4 {
        return None;
    }
    STATIONS
        .iter()
        .position(|&(x, z, _)| (x - p.x).hypot(z - p.z) < 1.55)
}
fn state(g: &Game) -> usize {
    g.changes
        .get(ORDER)
        .or_else(|| g.changes.get("quay/berth/1"))
        .copied()
        .unwrap_or(0)
        .clamp(0, 2) as usize
}

fn available(g: &Game, i: usize) -> bool {
    state(g) == 0
        || g.changes
            .get(OPERATOR)
            .is_none_or(|&seat| seat == i as i32 || g.players.get(seat as usize).is_none())
}
// Public side of the promenade, between the flood steps and Basin Steps.
// Serve from the verge, leaving the continuous z=282 walking line free.
fn supper(p: Pos) -> bool {
    p.y.abs() < 0.1 && (p.x - 4768.).hypot(p.z - 283.) < 1.2
}

pub(in crate::world) fn prompt(g: &Game, i: usize) -> Option<String> {
    if supper(g.players[i].pos) {
        return Some("E Pier kitchen • fish supper $6 (+15 HP)".into());
    }
    let id = station(g.players[i].pos)?;
    let next = state(g);
    let (x, z, label) = STATIONS[next];
    Some(if !available(g, i) {
        "Berth 1 • crane in use".into()
    } else if id == next {
        format!("E {label}")
    } else {
        format!("Berth 1 • {label} ({x:.0}, {z:.0})")
    })
}
pub(in crate::world) fn interact(g: &mut Game, i: usize) -> bool {
    if supper(g.players[i].pos) {
        let p = &mut g.players[i];
        let msg = if p.hp >= 100 {
            "Already at full health"
        } else if p.cash < 6 {
            "Not enough cash"
        } else {
            p.cash -= 6;
            p.hp = (p.hp + 15).min(100);
            "Pier kitchen • fish supper"
        };
        p.say(g.tick, msg);
        return true;
    }
    let Some(id) = station(g.players[i].pos) else {
        return false;
    };
    if state(g) != id || !available(g, i) {
        return false;
    }
    let next = (id + 1) % STATIONS.len();
    if next == 0 {
        // The shared serial and the operator's last signed delivery commit
        // on the same transition. An observer never receives the receipt.
        let serial = g.changes.get(LOADS).copied().unwrap_or(0).saturating_add(1);
        g.changes.insert(LOADS.into(), serial);
        g.changes.insert(format!("jobs:{i}:quay-receipt"), serial);
        g.changes.remove(OPERATOR);
    } else {
        g.changes.insert(OPERATOR.into(), i as i32);
    }
    g.changes.remove("quay/berth/1");
    g.changes.insert(ORDER.into(), next as i32);
    g.players[i].say(
        g.tick,
        [
            "Launch afloat • truck loaded • receipt signed",
            "Cradle lifted • pump house east of yard",
            "Berth dry • lower onto truck at east fence",
        ][next],
    );
    true
}
pub(in crate::world) fn emit(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let eye = g.players[seat].pos;
    if (eye.x - 4754.).hypot(eye.z - 179.) > 260. {
        return;
    }
    let phase = state(g);
    let mut part = |x, y, z, w, h, d, c| out.push(Block::new(Pos::new(x, y, z), w, h, d, c));
    if eye.dist(Pos::new(4756., 0., 280.)) < 120. {
        // West Pier's outer side is a small-craft berth. Keep clear of
        // the tip used by the relief ferry and the public walking surface.
        let water = super::tide(g.tick);
        for z in [268., 273.] {
            part(4731.5, water, z, 4., 0.6, 1.6, 0x48718b);
            part(4731.5, water + 0.3, z, 3.8, 0.1, 1.4, 0xeee0c4);
            part(4731., water + 2., z, 0.09, 4., 0.09, 0x604b3e);
        }
        // Awning and task lights above the open-air dining counter.
        part(4768., 3.1, 285., 6., 0.18, 4., 0x9d4f41);
        for x in [4766., 4770.] {
            part(x, 2.9, 283.3, 1.2, 0.16, 0.3, 0xffdf91);
        }
    }
    for (id, (x, z, _)) in STATIONS.iter().enumerate() {
        let (u, v) = match id {
            0 => (*x, 136.),
            1 => (*x, 163.),
            _ => (4766., *z),
        };
        part(u, 1.26, v, 0.48, 0.7, 0.48, 0x293743);
        part(
            u,
            1.76,
            v,
            0.38,
            0.25,
            0.38,
            if phase == id { 0x42ff87 } else { 0xff2924 },
        );
    }
    // Pump-house delivery pipes and twin exhaust risers.
    for x in [4781., 4787.] {
        part(x, 5.9, 171., 0.9, 2.8, 0.9, 0x994936);
        part(x, 7.2, 171., 1.1, 0.28, 1.1, 0x333f4d);
        part(x, 2.5, 163., 0.38, 5., 0.38, 0x3ab6b7);
    }
    // Gated repair caisson inside the perimeter, below the crane boom.
    part(4757., 0.2, 178., 12., 0.4, 16., 0x364958);
    for side in [-1., 1.] {
        part(4757. + 5.6 * side, 1.45, 178., 0.8, 2.9, 16., 0x637987);
        part(4757., 1.45, 178. + 7.6 * side, 10.4, 2.9, 0.8, 0x46545b);
        part(4757. + 2. * side, 0.72, 178., 0.55, 0.72, 11., 0xebad47);
    }
    let y = if phase == 2 { 1.08 } else { 2. };
    if phase != 2 {
        part(4757., 1.4, 178., 10.4, 2., 14.4, 0x287784);
    }
    part(4757., y + 0.6, 178., 5., 1.2, 10., 0xbc5535);
    part(4757., y + 1.3, 178., 5.2, 0.25, 10.2, 0xeee6cb);
    part(4757., y + 2.15, 177., 3.6, 1.5, 4., 0xeee6cb);
    part(4757., y + 2.4, 177., 3.7, 0.6, 4.1, 0x34515e);
    // A short travelling gantry joins the caisson to the weigh deck.
    // Its load stays behind the customs fence even at maximum outreach.
    for x in [4752.5, 4761.5] {
        for z in [139., 187.] {
            part(x, 5., z, 0.45, 10., 0.45, 0x43505b);
        }
        part(x, 10., 163., 0.5, 0.6, 49., 0xd39542);
    }
    // Flatbed, cab and wheels on the existing weighbridge.
    part(4756., 0.88, 145., 2.6, 0.64, 6., 0x425062);
    part(4756., 1.65, 140.9, 2.6, 2.3, 2.2, 0x995440);
    part(4756., 2.1, 139.78, 2.3, 0.8, 0.08, 0x233345);
    for x in [4754.8, 4757.2] {
        for z in [141., 146.8] {
            part(x, 0.48, z, 0.35, 0.9, 1., 0x252a32);
        }
    }
    // One cradle: afloat on the launch roof, clear of the caisson,
    // suspended above the truck, then resting on its 1.2 m deck.
    let delivered = phase == 0 && g.changes.contains_key(LOADS);
    let (x, h, z) = match phase {
        1 => (4757., 8., 178.),
        2 => (4756., 8., 145.),
        _ if delivered => (4756., 1.8, 145.),
        _ => (4757., 5.5, 178.),
    };
    part(x, h, z, 2., 1.2, 3., 0xe47436);
    for dz in [-1., 1.] {
        part(x, h, z + dz, 2.04, 1.24, 0.12, 0x343e46);
    }
    part(4757., 10.5, z, 9.6, 0.5, 0.65, 0xd39542);
    let hook = if delivered { 8.6 } else { h + 0.6 };
    part(
        x,
        (10.25 + hook) * 0.5,
        z,
        0.14,
        10.25 - hook,
        0.14,
        0x394048,
    );
    part(x, hook + 0.15, z, 1.4, 0.3, 0.8, 0xffbd27);
}
#[test]
fn one_cradle_from_launch_to_truck_survives_reload_and_competing_inputs() {
    use crate::model::Input;
    let mut g = crate::fresh(2);
    let press = Input {
        action: 'e',
        ..Default::default()
    };
    let load = |g: &Game, seat| {
        let mut scene = Vec::new();
        crate::world::blocks(g, seat, &mut scene);
        let mut crates = scene
            .iter()
            .filter(|b| b.color == 0xe47436 && b.size.x == 2.);
        let load = crates.next().expect("missing repair cradle");
        let p = load.pos;
        assert!(crates.next().is_none(), "duplicate load");
        // Require contact with the launch cabin, tackle or flatbed in
        // the observer's actual scene, not merely a phase-coloured block.
        let suspended = state(g) != 0;
        let carrier = if suspended {
            0xffbd27
        } else if g.changes.contains_key(LOADS) {
            0x425062
        } else {
            0xeee6cb
        };
        assert!(
            scene.iter().any(|b| {
                let gap = if suspended {
                    b.pos.y - p.y
                } else {
                    p.y - b.pos.y
                };
                b.color == carrier
                    && (b.pos.x - p.x).abs() < 0.01
                    && (b.pos.z - p.z).abs() <= 1.
                    && (gap - (b.size.y + load.size.y) * 0.5).abs() < 0.001
            }),
            "unattached cradle at {p:?}"
        );
        p
    };
    for (id, (x, z, _)) in STATIONS.into_iter().enumerate() {
        for p in &mut g.players {
            p.pos = Pos::new(x, 0., z);
        }
        if id == 0 {
            let p = load(&g, 0);
            assert!(p.z == 178. && p.y > 4.);
        } else {
            let before = g.changes.get(OPERATOR).copied();
            crate::advance(&mut g, &[Input::default(), press]);
            assert_eq!(state(&g), id, "operator stole the next station");
            assert_eq!(g.changes.get(OPERATOR).copied(), before);
        }
        crate::advance(&mut g, &[press, press]);
        assert_eq!(state(&g), (id + 1) % 3);
        let p = load(&g, 1);
        assert_eq!(p, load(&g, 0));
        match id {
            0 => assert!(p.z == 178. && p.y > 7.),
            1 => assert!(p.z == 145. && p.y > 7.),
            _ => assert!(p.z == 145. && (p.y - 1.8).abs() < 0.01),
        }
        g = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert_eq!(p, load(&g, 1));
        assert_eq!(
            g.changes.get(LOADS).copied().unwrap_or(0),
            i32::from(id == 2)
        );
    }
    crate::advance(&mut g, &[press, press]);
    assert_eq!(g.changes["service/quay/loads"], 1);
    assert_eq!(g.changes["jobs:0:quay-receipt"], 1);
    assert!(!g.changes.contains_key("jobs:1:quay-receipt"));
}

#[test]
fn work_order_round_trip() {
    use crate::world::{interact, prompt, walk};
    let mut g = Game::default();
    g.players.resize(2, Default::default());
    let mut p = Pos::new(4756., 0., 134.5);
    for (id, (x, z, _)) in STATIONS.iter().copied().enumerate() {
        p = walk(p, x - p.x, 0., 0);
        p = walk(p, 0., z - p.z, 0);
        if id == 2 {
            // approach via the open ferry walk west of the pump house
            assert!(p.x < 4769.);
        }
        assert_eq!(station(p), Some(id), "{p:?}");
        g.players[0].pos = p;
        g.players[1].pos = p;
        assert!(prompt(&g, 0).unwrap().starts_with("E "));
        assert!(interact(&mut g, 0));
        assert!(!interact(&mut g, 1));
        let mut blocks = vec![];
        emit(&g, 1, &mut blocks);
        assert_eq!(blocks.iter().any(|b| b.color == 0x287784), id != 1);
        g = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
    }
    assert_eq!(state(&g), 0);
}
