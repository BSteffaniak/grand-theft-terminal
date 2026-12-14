//! The weigh station and pump controls sit on the public side of customs.
//! Only the harbour crew enters the floating dry dock. One shared work order
//! per berth, stored with other world changes, independent of the observer.
use super::{Block, Pos};
use crate::model::Game;
const ORDER: &str = "quay/berth/1";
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
    g.changes.get(ORDER).copied().unwrap_or(0).clamp(0, 2) as usize
}
pub(in crate::world) fn prompt(g: &Game, i: usize) -> Option<String> {
    let id = station(g.players[i].pos)?;
    let next = state(g);
    let (x, z, label) = STATIONS[next];
    Some(if id == next {
        format!("E {label}")
    } else {
        format!("Berth 1 • {label} ({x:.0}, {z:.0})")
    })
}
pub(in crate::world) fn interact(g: &mut Game, i: usize) -> bool {
    let Some(id) = station(g.players[i].pos) else {
        return false;
    };
    if state(g) != id {
        return false;
    }
    let next = (id + 1) % 3;
    g.changes.insert(ORDER.into(), next as i32);
    g.players[i].say(
        g.tick,
        [
            "Launch afloat • berth released",
            "Cradle weighed • pump house east of yard",
            "Berth dry • inspect launch at east fence",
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
    // Loaded weigh deck and moving crane tackle, all within customs.
    if phase == 1 {
        part(4756., 0.65, 145., 4., 1.2, 8., 0x995440);
    }
    let z = if phase == 2 { 189. } else { 201. };
    part(4760., 10., z, 0.14, 9., 0.14, 0x394048);
    part(4760., 5.6, z, 1.4, 0.75, 0.8, 0xffbd27);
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
