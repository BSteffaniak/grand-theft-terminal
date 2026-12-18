//! Public sports grounds. Local +Z is downcourt and X points right.
use crate::jobs::keys::{SeatKeys, store};
use crate::model::{Block, Game, Input, Pos, Shape};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sport {
    Basketball,
    Bowling,
    Pool,
    Darts,
    Golf,
    Tennis,
    Volleyball,
    Fishing,
    Arcade,
    Kart,
    Skate,
    Bmx,
}

// Zeroed at entry; age 0 on first update; best persists per sport, higher wins.
#[derive(Default, Clone, Copy)]
struct Play {
    v: [i32; 24],
    age: i32,
    best: i32,
    // Local avatar coordinates and heading (initially zero).
    x: f32,
    y: f32,
    z: f32,
    yaw: f32,
}
mod aim;
mod court;
mod fishing;
mod kart;
mod park;
mod roll;

// Stable save IDs are one-based indices. The reserved mill apron between
// the arch and the freight road keeps courts clear of settlement infill.
struct Site {
    sport: Sport,
    name: &'static str,
    x: f32,
    z: f32,
    step: fn(Sport, &mut Play, Input),
    hint: fn(Sport, &Play) -> String,
    draw: fn(Sport, Option<&Play>, &mut Vec<Block>),
}
macro_rules! site {
    ($s:ident,$module:ident,$name:literal,$x:expr,$z:expr) => {
        Site {
            sport: Sport::$s,
            name: $name,
            x: $x,
            z: $z,
            step: $module::step,
            hint: $module::hint,
            draw: $module::draw,
        }
    };
}
const SITES: &[Site] = &[
    site!(Basketball, aim, "Basketball", 4560., 192.),
    site!(Bowling, roll, "Bowling", 4572., 192.),
    site!(Pool, roll, "Pool", 4584., 192.),
    site!(Darts, aim, "Darts", 4596., 192.),
    site!(Golf, roll, "Mini golf", 4608., 192.),
    site!(Tennis, court, "Tennis", 4636., 192.),
    site!(Volleyball, court, "Volleyball", 4652., 192.),
    site!(Fishing, fishing, "Head Creek fishing", 4508., 227.),
    site!(Arcade, aim, "Slipgate arcade", 4620., 192.),
    site!(Kart, kart, "Go-karts", 4562., 148.),
    site!(Skate, park, "Skateboard", 4612., 148.),
    site!(Bmx, park, "BMX", 4640., 148.),
];
impl Site {
    fn start(&self) -> Pos {
        Pos::new(self.x, 0., self.z)
    }
    fn record(&self, score: i32) -> String {
        if self.sport == Sport::Kart {
            kart::record(score)
        } else if self.sport == Sport::Fishing {
            format!("{score} cm")
        } else {
            score.to_string()
        }
    }
}
fn nearby(g: &Game, i: usize) -> Option<usize> {
    let p = g.players.get(i)?;
    if p.car.is_some() || p.train.is_some() || p.gait.airborne || p.perched || p.pos.y.abs() > 0.65
    {
        return None;
    }
    let id = SITES.iter().position(|s| p.pos.dist(s.start()) <= 2.4)?;
    // Interaction runs before the street and public transport dismounts.
    for key in [
        format!("service/street/rider/{i}"),
        format!("service/ferry/{i}"),
        format!("places:{i}:bus:seat"),
        format!("places:{i}:jade"),
    ] {
        if g.changes.contains_key(&key) {
            return None;
        }
    }
    Some(id)
}
fn get(g: &Game, key: &str) -> i32 {
    g.changes.get(key).copied().unwrap_or(0)
}
static ACTIVE: SeatKeys<String> = SeatKeys::new(|i| format!("service/rec/{i}"));
static FIELDS: SeatKeys<Vec<String>> =
    SeatKeys::new(|i| (0..29).map(|n| format!("service/rec/{i}/{n}")).collect());
static RECORDS: SeatKeys<Vec<String>> = SeatKeys::new(|i| {
    (0..SITES.len())
        .map(|id| format!("service/pb/{i}/{id}"))
        .collect()
});
fn active(g: &Game, i: usize) -> Option<usize> {
    let id = get(g, &ACTIVE.get(i));
    (1..=SITES.len() as i32)
        .contains(&id)
        .then(|| id as usize - 1)
}
pub fn mounted(g: &Game, i: usize) -> bool {
    active(g, i).is_some()
}
fn owner(g: &Game, id: usize) -> Option<usize> {
    (0..g.players.len()).find(|&i| active(g, i) == Some(id))
}
fn best(g: &Game, i: usize, id: usize) -> i32 {
    get(g, &RECORDS.get(i)[id])
}
// Local pose stays at full precision across save/load, independent of the
// network's quantized player coordinates. No timer depends on wall time.
type Snapshot = [Option<i32>; 29];
fn snapshot(g: &Game, i: usize) -> Snapshot {
    let keys = FIELDS.get(i);
    std::array::from_fn(|n| g.changes.get(&keys[n]).copied())
}
fn load(g: &Game, i: usize, id: usize) -> Play {
    decode(snapshot(g, i), best(g, i, id))
}
fn decode(fields: Snapshot, best: i32) -> Play {
    let field = |n: usize| fields[n].unwrap_or(0);
    let float = |n| f32::from_bits(field(n) as u32);
    Play {
        v: std::array::from_fn(field),
        age: field(24),
        x: float(25),
        y: float(26),
        z: float(27),
        yaw: float(28),
        best,
    }
}
fn save(g: &mut Game, i: usize, p: Play, before: Option<Snapshot>) {
    let keys = FIELDS.get(i);
    let pose = [p.x, p.y, p.z, p.yaw].map(|v| v.to_bits() as i32);
    for (n, v) in p.v.into_iter().chain([p.age]).chain(pose).enumerate() {
        // Compare encoded bits, not floats. An explicit zero must still be removed.
        if before
            .as_ref()
            .is_some_and(|old| old[n] == (v != 0).then_some(v))
        {
            continue;
        }
        if v == 0 {
            g.changes.remove(&keys[n]);
        } else {
            store(g, &keys[n], v);
        }
    }
}
pub fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    let (id, mut p, cmd, before) = if let Some(id) = active(g, i) {
        if input.action == 'e' || input.action == 'x' {
            g.changes.remove(ACTIVE.get(i).as_str());
            save(g, i, Play::default(), None);
            g.players[i].pos = SITES[id].start();
            return true;
        }
        let fields = snapshot(g, i);
        (id, decode(fields, best(g, i, id)), input, Some(fields))
    } else {
        if input.action != 'e' {
            return false;
        }
        let Some(id) = nearby(g, i) else { return false };
        if owner(g, id).is_some() {
            return true;
        }
        g.changes.insert(ACTIVE.get(i).into_owned(), id as i32 + 1);
        g.players[i].until = g.tick;
        (
            id,
            Play {
                best: best(g, i, id),
                ..Play::default()
            },
            Input::default(),
            None,
        )
    };
    let site = &SITES[id];
    let previous = p.best;
    (site.step)(site.sport, &mut p, cmd);
    p.age = (p.age + 1) % 10_000_000;
    if p.best > previous {
        store(g, &RECORDS.get(i)[id], p.best);
    }
    save(g, i, p, before);
    let player = &mut g.players[i];
    player.pos = Pos::new(site.x + p.x, p.y, site.z + p.z);
    player.yaw = p.yaw;
    true
}
pub fn prompt(g: &Game, i: usize) -> Option<String> {
    if let Some(id) = active(g, i) {
        let site = &SITES[id];
        let p = load(g, i, id);
        let mut text = (site.hint)(site.sport, &p);
        if p.best > 0 {
            text.push_str(&format!(" · PB {}", site.record(p.best)));
        }
        return Some(text + " · E exit");
    }
    let id = nearby(g, i)?;
    let site = &SITES[id];
    let cue = if owner(g, id).is_some() {
        "In play"
    } else {
        "E play"
    };
    let score = best(g, i, id);
    let pb = if score > 0 {
        format!(" · PB {}", site.record(score))
    } else {
        String::new()
    };
    Some(format!("{cue} · {}{pb}", site.name))
}
pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let eye = g.players[seat].pos;
    for (id, site) in SITES.iter().enumerate() {
        let distance = eye.dist(site.start());
        let reach = match site.sport {
            Sport::Kart => 94.,
            Sport::Bmx | Sport::Skate => 76.,
            _ => 48.,
        };
        if distance > reach {
            continue;
        }
        let participant = owner(g, id);
        let play = participant.map(|i| load(g, i, id));
        let start = out.len();
        (site.draw)(site.sport, play.as_ref(), out);
        // The same luminous chevron marks the interaction point everywhere.
        if play.is_none() {
            for sign in [-1., 1.] {
                let mut stripe = Block::new(
                    Pos::new(sign * 0.37, 0.07, -0.34),
                    0.88,
                    0.05,
                    0.19,
                    0xffca43,
                );
                stripe.yaw = sign * 0.5;
                out.push(stripe);
            }
        }
        for b in &mut out[start..] {
            b.pos.x += site.x;
            b.pos.z += site.z;
        }
        // Mounted seats are skipped by scene's pedestrian pass. A low stance
        // keeps the athlete below the first-person lens and reaching forward.
        if let Some(i) = participant {
            let start = out.len();
            let player = &g.players[i];
            crate::people::avatar_action(out, player, i, true, 1., g.tick);
            if site.sport == Sport::Kart {
                for b in &mut out[start..] {
                    b.pos.y = player.pos.y + 0.22 + (b.pos.y - player.pos.y) * 0.72;
                    b.size.y *= 0.72;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_updates_match_full_save_including_zero_and_pose_bits() {
        for i in [0, 127, 128] {
            let mut g = Game::default();
            g.changes.insert(format!("service/rec/{i}/0"), 0);
            g.changes.insert(format!("service/rec/{i}/1"), -7);
            g.changes.insert(format!("service/rec/{i}/29"), 99);
            let mut expected = g.changes.clone();
            for age in 1..=4 {
                let before = snapshot(&g, i);
                let mut p = decode(before, 0);
                p.age = age;
                p.v[1] = if age < 3 { -7 } else { 0 };
                p.x = if age < 3 { -0.0 } else { 0.0 };
                p.yaw = f32::from_bits(0x3f800001);
                save(&mut g, i, p, Some(before));
                let pose = [p.x, p.y, p.z, p.yaw].map(|x| x.to_bits() as i32);
                for (n, value) in p.v.into_iter().chain([age]).chain(pose).enumerate() {
                    let k = format!("service/rec/{i}/{n}");
                    if value == 0 {
                        expected.remove(&k);
                    } else {
                        expected.insert(k, value);
                    }
                }
                assert_eq!(g.changes, expected);
                assert_eq!(load(&g, i, 0).x.to_bits(), p.x.to_bits());
            }
        }
    }
    #[test]
    fn every_site_is_grounded_exclusive_and_releases_controls() {
        for site in SITES {
            let start = site.start();
            assert!(
                crate::world::height(start.x, start.z).abs() < 0.1,
                "{}",
                site.name
            );
            assert!(!crate::world::solid(start), "{}", site.name);
            let mut g = Game {
                players: vec![
                    crate::model::Player {
                        pos: start,
                        ..Default::default()
                    };
                    2
                ],
                ..Default::default()
            };
            let e = Input {
                action: 'e',
                ..Default::default()
            };
            assert!(prompt(&g, 0).unwrap().contains(site.name));
            assert!(!ride(&mut g, 0, Input::default()));
            assert!(ride(&mut g, 0, e));
            assert!(mounted(&g, 0));
            assert!(ride(&mut g, 1, e));
            assert!(!mounted(&g, 1));
            assert!(prompt(&g, 0).unwrap().contains("exit"));
            let mut out = vec![];
            blocks(&g, 0, &mut out);
            assert!(!out.is_empty());
            assert!(ride(&mut g, 0, e));
            assert_eq!(g.players[0].pos, start);
            assert!(g.changes.is_empty());
        }
    }
    #[test]
    fn main_loop_routes_play_instead_of_street_actions() {
        let mut g = crate::fresh(1);
        let enter = Input {
            action: 'e',
            ..Default::default()
        };
        for (id, site) in SITES.iter().enumerate() {
            g.players[0].pos = site.start();
            assert!(
                crate::prompt(&g, 0).contains(site.name),
                "{}: {}",
                site.name,
                crate::prompt(&g, 0)
            );
            crate::advance(&mut g, &[enter]);
            assert_eq!(active(&g, 0), Some(id), "{}", site.name);
            let mut reference = load(&g, 0, id);
            for action in ['\0', 'f', '\0'] {
                let input = Input {
                    action,
                    turn: 1.,
                    forward: 1.,
                    ..Default::default()
                };
                (site.step)(site.sport, &mut reference, input);
                reference.age += 1;
                crate::advance(&mut g, &[input]);
                assert_eq!(load(&g, 0, id).v, reference.v, "{}", site.name);
                assert_eq!(
                    g.players[0].pos,
                    Pos::new(site.x + reference.x, reference.y, site.z + reference.z),
                    "{}",
                    site.name
                );
                assert_eq!(g.players[0].yaw, reference.yaw);
            }
            crate::advance(&mut g, &[enter]);
            assert!(!mounted(&g, 0));
            assert!(g.players[0].job.is_empty());
        }
    }
    #[test]
    fn dart_record_survives_exit_but_is_not_shared() {
        let mut g = Game {
            players: vec![
                crate::model::Player {
                    pos: SITES[3].start(),
                    ..Default::default()
                };
                2
            ],
            ..Default::default()
        };
        for action in ['e', 'f'].into_iter().chain(['\0'; 27]).chain(['e']) {
            assert!(ride(
                &mut g,
                0,
                Input {
                    action,
                    ..Default::default()
                }
            ));
        }
        assert!(best(&g, 0, 3) > 0);
        assert_eq!(best(&g, 1, 3), 0);
        assert_eq!(g.changes.len(), 1);
    }
}
