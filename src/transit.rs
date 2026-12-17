//! All three services share the host clock, boarding rules and carriage geometry.
mod alignment;
pub mod branch;
pub mod roof;
mod support;
pub use support::{rail_clearance, rail_deck, rail_solid, rail_support};
mod connections;
pub(crate) use connections::{east_ridge_board, ridge_connection};
mod line;
#[cfg(feature = "client")]
pub(crate) mod planner;
mod track;
use alignment::{FLOOR, HEAD};
use line::Line;
pub const TRAIN_COUNT: usize = 2 * line::COUNT;
const LINES: [Line; 3] = [Line::Ridge, Line::North, Line::Coast];
use crate::model::{Block, Game, Input, Pos};

const STOPS: [&str; 21] = [
    "West Sound",
    "Breakwater",
    "Ferry Quay",
    "Dune Park",
    "Tideworks",
    "Dry Dock",
    "Old Cut",
    "Canal Steps",
    "Bakery Row",
    "Switchback",
    "Salt Exchange",
    "High Lantern",
    "Observatory",
    "Glass Mile",
    "South Circuit",
    "Stadium",
    "Mill Creek",
    "Orchard",
    "Lake Road",
    "Reservoir",
    "East Ridge",
];
const SPACING: f32 = 480.;
const END: f32 = 4800.;
const HZ: u64 = 30;
pub(crate) const LEG: u64 = 60 * HZ;
const DWELL: u64 = 8 * HZ;
const TRAINS: usize = 20;
const CAPACITY: usize = 12;
const TRACK: f32 = 2.2;

#[cfg(any(test, feature = "client"))]
pub fn stations() -> impl Iterator<Item = (Pos, &'static str)> {
    LINES.into_iter().flat_map(|line| {
        line.stops().iter().enumerate().map(move |(index, &name)| {
            (
                line.world(line.start() + SPACING * index as f32, 0., 0.),
                name,
            )
        })
    })
}

#[cfg(test)]
fn nearest(x: f32) -> f32 {
    (x / SPACING).round().clamp(-10., 10.) * SPACING
}
#[cfg(test)]
pub fn station(x: f32) -> &'static str {
    STOPS[(nearest(x) / SPACING + 10.) as usize]
}

// Each line has one train per slot, with a reversal at either end.
// A signal hold uses recovery time in the following leg, never a position jump.
#[derive(Clone, Copy)]
struct Run {
    line: Line,
    id: usize,
    x: f32,
    dir: f32,
    elapsed: u64,
    hold: u64,
}
// The southbound starter at Switchback North may not clear before
// either Ridge train has departed, even when Ridge takes its signal hold.
fn signal_hold(line: Line, x: f32, dir: f32, late: bool) -> u64 {
    if late || (line == Line::North && x == 32. && dir < 0.) {
        3 * HZ
    } else {
        0
    }
}
impl Run {
    fn at(tick: u64, id: usize) -> Self {
        let line = Line::for_id(id);
        let legs = line.legs() as u64;
        // Keep the original fleet phases and fill the empty slots with extras.
        let phase = if line == Line::Ridge { 10 } else { 0 };
        let slot = tick / LEG
            + phase
            + 2 * (id % line::COUNT - line.first()) as u64
            + (id / line::COUNT) as u64;
        let k = slot % (2 * legs);
        let x = line.start() + (legs - k.abs_diff(legs)) as f32 * SPACING;
        let dir = if k < legs { 1. } else { -1. };
        Self {
            line,
            id,
            x,
            dir,
            elapsed: tick % LEG,
            hold: signal_hold(line, x, dir, slot % 7 == 4),
        }
    }
    fn departure(self) -> u64 {
        DWELL + self.hold
    }
    fn open(self) -> bool {
        self.elapsed < self.departure() - HZ
    }
    fn next(self) -> &'static str {
        self.line.name(self.x + self.dir * SPACING)
    }
    fn direction(self) -> &'static str {
        if self.line == Line::North {
            if self.dir > 0. { "North" } else { "South" }
        } else if self.dir > 0. {
            "East"
        } else {
            "West"
        }
    }
    fn delay(self) -> &'static str {
        if self.hold > 0 { " (+3s delay)" } else { "" }
    }
    fn pos(self) -> Pos {
        self.body().0.origin
    }
}
fn smooth(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
// The street spans the covered portion only; the approaches are open cuts.
pub fn trench(x: f32, z: f32) -> bool {
    let p = Pos::new(x, 0., z);
    LINES.into_iter().any(|line| {
        let Some((a, b)) = line.corridor(p) else {
            return false;
        };
        if b.abs() >= 4.5 || a < line.start() || a > line.end() {
            return false;
        }
        if line == Line::Ridge {
            return alignment::ridge(a) < 0. && !track::covered(a);
        }
        line.head(a) < crate::world::height(x, z) + 0.04
    })
}
pub(crate) fn passenger(tick: u64, id: usize, along: f32, side: f32) -> Pos {
    Run::at(tick, id).body().0.world(Pos::new(-side, 0., along))
}
// Authoritative origin, destination and arrival for a reserved Ridge leg.
pub(crate) fn ridge_event(tick: u64, id: usize) -> Option<(u64, f32, f32, u64)> {
    if id >= TRAIN_COUNT || Line::for_id(id) != Line::Ridge {
        return None;
    }
    let r = Run::at(tick, id);
    let start = tick - r.elapsed;
    Some((start, r.x, r.x + r.dir * SPACING, start + LEG))
}
pub fn train_pos(tick: u64, id: usize) -> Pos {
    Run::at(tick, id).pos()
}

impl Line {
    fn platform(self, x: f32, dir: f32) -> Pos {
        let side = 6. * dir;
        self.world(x, self.ground(x, side), side)
    }

    fn outbound(self, x: f32, side: f32) -> f32 {
        if x == self.start() {
            1.
        } else if x == self.end() || side < 0. {
            -1.
        } else {
            1.
        }
    }
}

// Each platform has a departure in this slot or the next one.
fn departure(g: &Game, i: usize) -> Option<(Run, u64)> {
    let player = g.players.get(i)?;
    let p = player.pos;
    if player.car.is_some() {
        return None;
    }
    for line in LINES {
        let (along, side) = line.local(p);
        let x = line.start() + line.index(along) as f32 * SPACING;
        if (along - x).abs() > 16.
            || side.abs() > 12.
            || (p.y - line.ground(along, side)).abs() > 2.
        {
            continue;
        }
        let dir = line.outbound(x, side);
        for wait in [0, LEG - g.tick % LEG] {
            for id in line.ids() {
                let run = Run::at(g.tick + wait, id);
                if run.x == x && run.dir == dir && run.elapsed < run.departure() {
                    return Some((run, wait + run.departure() - run.elapsed));
                }
            }
        }
    }
    None
}
// At a shared interchange E goes to the nearer boarding point, not
// unconditionally to the bus just because its handler runs first.
pub(crate) fn nearer_platform(p: Pos, bay: Pos) -> bool {
    LINES.into_iter().any(|line| {
        let (along, side) = line.local(p);
        let x = line.start() + line.index(along) as f32 * SPACING;
        let q = line.platform(x, side.signum());
        q.dist(p) < p.dist(bay) && (q.y - p.y).abs() < 0.55 && q.dist(p) < 1.0
    })
}
fn occupancy(g: &Game, id: usize, tick: u64) -> usize {
    g.players.iter().filter(|p| p.train == Some(id)).count() + crate::city::passengers(tick, id)
}

// Common forecast for platform boards, interchange signs and the atlas.
// Other players keep their seats; a transferring passenger vacates theirs.
// Revisit the fleet once so temporary commuter reservations can clear.
fn forecast(
    g: &Game,
    line: Line,
    x: f32,
    dir: f32,
    ready: u64,
    vacating: Option<usize>,
) -> Option<(Run, u64, &'static str)> {
    let mut tick = ready;
    let mut reason = "";
    for _ in 0..=4 * line.legs() {
        let run = line
            .ids()
            .map(|id| Run::at(tick, id))
            .find(|r| r.x == x && r.dir == dir)?;
        if !run.open() {
            reason = "Missed · ";
        } else if occupancy(g, run.id, tick) - usize::from(vacating == Some(run.id)) >= CAPACITY {
            reason = "Full · ";
        } else {
            return Some((run, tick, reason));
        }
        tick = tick.checked_add(LEG - run.elapsed)?;
    }
    None
}

fn next_opening(g: &Game, r: Run) -> String {
    let ready = g.tick.saturating_add(LEG - g.tick % LEG);
    match forecast(g, r.line, r.x, r.dir, ready, None) {
        Some((_, tick, _)) => format!("next {}s", (tick - g.tick).div_ceil(HZ)),
        None => "no space forecast".to_owned(),
    }
}

fn boarding(g: &Game, i: usize, r: Run, remaining: u64) -> Result<(), &'static str> {
    let p = g.players[i].pos;
    let gate = r.line.platform(r.x, r.line.local(p).1.signum());
    if connections::disrupted(g, gate, gate) {
        return Err("Boarding suspended · street closure");
    }
    if remaining > r.departure() {
        return Err("Wait");
    }
    if !r.open() {
        return Err("Doors closed");
    }
    if occupancy(g, r.id, g.tick) >= CAPACITY {
        return Err("Full");
    }
    let (along, side) = r.line.local(p);
    if (along - r.x).abs() > 2.5
        || side.abs() > 8.
        || side.abs() < r.line.track(r.x) + 1.75
        || (p.y - r.line.ground(along, side)).abs() >= 0.55
    {
        return Err("Approach doors");
    }
    Ok(())
}
pub fn prompt(g: &Game, i: usize) -> Option<String> {
    if let Some(text) = roof::prompt(g, i).or_else(|| branch::prompt(g, i)) {
        return Some(text);
    }
    if let Some(id) = g.players.get(i)?.train {
        let r = Run::at(g.tick, id);
        let dwelling = r.elapsed < r.departure();
        let stop = if dwelling { r.x } else { r.x + r.dir * SPACING };
        let side = if r.line.terminal(stop) {
            "both sides"
        } else {
            "left"
        };
        return Some(if dwelling {
            let gate = r.line.platform(r.x, r.dir);
            let doors = if !r.open() {
                "Closed".into()
            } else {
                let seconds = (r.departure() - HZ - r.elapsed).div_ceil(HZ);
                let alert = if connections::disrupted(g, gate, gate) {
                    " · exit only"
                } else {
                    ""
                };
                format!("E exit · {seconds}s{alert}")
            };
            format!(
                "{} | {doors} | {} to {} in {}s{} | {} · doors {side}{}",
                r.line.name(r.x),
                r.direction(),
                r.next(),
                (r.departure() - r.elapsed).div_ceil(HZ),
                r.delay(),
                r.line.label(),
                r.onward(g)
            )
        } else {
            let left = LEG - r.elapsed;
            let arrival = Run::at(g.tick + left, id);
            let phase = if left <= 8 * HZ {
                "Arriving"
            } else if left <= 18 * HZ {
                "Braking"
            } else {
                "Next"
            };
            let gate = arrival.line.platform(arrival.x, arrival.dir);
            let alert = if connections::disrupted(g, gate, gate) {
                " · exit only"
            } else if r.line.terminal(stop) {
                " · turns back"
            } else {
                ""
            };
            format!(
                "{} {} | {phase}: {} in {}s | doors {side}{alert}{}",
                r.line.label(),
                r.direction(),
                r.next(),
                left.div_ceil(HZ),
                arrival.interchange(g, g.tick + left)
            )
        });
    }
    let (r, remaining) = departure(g, i)?;
    let status = match boarding(g, i, r, remaining) {
        Err("Full") => format!("Full · {}", next_opening(g, r)),
        Err(reason @ ("Doors closed" | "Wait")) => format!("{reason} | {}", next_opening(g, r)),
        Err(reason) => reason.to_owned(),
        Ok(()) => format!("E board · {}/{CAPACITY}", occupancy(g, r.id, g.tick)),
    };
    Some(format!(
        "{} | {status} | {} to {} in {}s{}{} | {}",
        r.line.name(r.x),
        r.direction(),
        r.next(),
        remaining.div_ceil(HZ),
        r.delay(),
        r.onward(g),
        r.line.label()
    ))
}

/// Called once per host tick after yaw, before ordinary walking or vehicle entry.
pub fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    if roof::ride(g, i, input) || branch::ride(g, i, input) {
        return true;
    }
    let Some(player) = g.players.get(i) else {
        return false;
    };
    if let Some(id) = player.train {
        let r = Run::at(g.tick, id);
        let previous = Run::at(g.tick.saturating_sub(1), id);
        let old = previous.body().0;
        let now = r.body().0;
        let p = &mut g.players[i];
        if input.action == 'e' && r.open() {
            p.train = None;
            p.pos = r.line.platform(r.x, r.dir);
            p.drift = [0.; 2];
            let onward = r.onward(g);
            g.players[i].say(g.tick, format!("{}{onward}", r.line.name(r.x)));
            return true;
        }
        // The snapshot stores world coordinates. Recover carriage-local coordinates
        // against the previous pose, then transform once into this tick's frame.
        let (s, c) = p.yaw.sin_cos();
        let step = (if input.run { 6. } else { 3. })
            / HZ as f32
            / input.forward.hypot(input.strafe).max(1.);
        let local = previous.cabin_local(old, p.pos);
        let walk = Pos::new(
            step * (s * input.forward + c * input.strafe),
            0.,
            step * (c * input.forward - s * input.strafe),
        )
        .unrotated(now.yaw, now.pitch, 0.);
        p.pos = now.world(Pos::new(
            (local.x + walk.x).clamp(-1.2, 1.2),
            0.,
            (local.z + walk.z).clamp(-8.4, 8.4),
        ));
        return true;
    }
    if input.action != 'e' {
        return false;
    }
    let Some((r, remaining)) = departure(g, i) else {
        return false;
    };
    if boarding(g, i, r, remaining).is_err() {
        return false;
    }
    // The first player retains the centre spawn. Fill gaps rather than
    // using the load as a seat index when someone leaves out of order.
    let cabin = r.body().0;
    let position = (0..CAPACITY)
        .map(|n| {
            let row = n.div_ceil(2) as f32 * if n % 2 == 0 { -1. } else { 1. };
            cabin.world(Pos::new(0., 0., row * 1.3))
        })
        .find(|&q| {
            !g.players
                .iter()
                .any(|p| p.train == Some(r.id) && p.pos.dist(q) < 0.6)
        });
    let p = &mut g.players[i];
    p.train = Some(r.id);
    p.pos = position.unwrap_or_else(|| r.pos());
    p.say(g.tick, format!("{} to {}", r.direction(), r.next()));
    true
}

const IRON: u32 = 0x364251;
const GOLD: u32 = 0xffbd46;
const LIGHT: u32 = 0xffedbb;
mod fittings;
use fittings::carriage;

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let Some(view) = g.players.get(seat) else {
        return;
    };
    branch::blocks(g, seat, out);
    for line in LINES {
        let (eye, side) = line.local(view.pos);
        if side.abs() > 260. || eye < line.start() - 260. || eye > line.end() + 260. {
            continue;
        }
        infrastructure(g, line, eye, side, out);
        for id in line.ids() {
            let run = Run::at(g.tick, id);
            if run.pos().dist(view.pos) < 260. {
                carriage(
                    out,
                    run,
                    view.train == Some(id) && !roof::on_roof(g.tick, id, view.pos),
                );
            }
        }
    }
}
fn infrastructure(g: &Game, line: Line, eye: f32, lateral: f32, out: &mut Vec<Block>) {
    let mut add = |x, y, z, w, h, d, color| out.push(line.block(Pos::new(x, y, z), w, h, d, color));
    for n in 0..=line.legs() {
        let x = line.start() + n as f32 * SPACING;
        if (x - eye).abs() > 260. {
            continue;
        }
        for side in [-1., 1.] {
            let lip = line.track(x) + 1.85;
            // The boarding ledge ends at the street-level approach. Leave
            // the North crossing at Switchback clear of raised slabs.
            let ledge = lip + 0.48;
            let z = side * (lip + 2.5);
            let base = line.head(x) + FLOOR - HEAD;
            if line == Line::Ridge && x == -480. {
                for end in [-1., 1.] {
                    add(
                        x + end * 9.75,
                        base - 0.4,
                        side * ledge,
                        10.5,
                        1.04,
                        0.96,
                        0x8c939b,
                    );
                }
            } else {
                add(x, base - 0.4, side * ledge, 30., 1.04, 0.96, 0x8c939b);
                add(x, base + 0.14, side * (lip + 0.3), 30., 0.04, 0.38, GOLD);
            }
            add(x, base + 4.4, z, 28., 0.3, 5., line.color());
            add(x, base + 4.2, z, 20., 0.1, 0.4, LIGHT);
            if (x - eye).hypot(z - lateral) < 90. {
                fittings::station(g, line, x, side, &mut add);
            }
            for a in [-10., 10.] {
                add(x + a, base + 1.74, z + side * 1.5, 0.32, 5.32, 0.32, IRON);
            }
        }
    }
    track::draw(line, eye, out);
}

#[cfg(test)]
mod physics_tests;
#[cfg(test)]
mod transfers;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Player;

    fn platform(x: f32, z: f32) -> Game {
        Game {
            players: vec![Player {
                pos: Pos::new(x, 0., z),
                ..Player::default()
            }],
            ..Game::default()
        }
    }
    fn interact() -> Input {
        Input {
            action: 'e',
            ..Input::default()
        }
    }

    // Start each independent fixture at a real open train door. A terminal
    // reverses in place, so the non-departure side is a boarding fixture.
    #[test]
    #[ignore = "all platform sides, continuous host inputs to street and back"]
    fn station_walks_on_host() {
        let mut sides = 0;
        let mut inputs = 0;
        let mut alighted = 0;
        for line in LINES {
            for (i, name) in line.stops().iter().enumerate() {
                let x = line.start() + i as f32 * SPACING;
                for dir in [-1., 1.] {
                    let side = 6. * dir;
                    let feet = line.world(x, line.ground(x, side), side);
                    let mut g = crate::fresh(1);
                    g.tick = LEG * 40;
                    if let Some(r) = line
                        .ids()
                        .map(|id| Run::at(g.tick + 1, id))
                        .find(|r| r.x == x && r.dir == dir)
                    {
                        g.players[0].train = Some(r.id);
                        g.players[0].pos = r.pos();
                        crate::advance(&mut g, &[interact()]);
                        assert_eq!(g.players[0].train, None);
                        assert_eq!(g.players[0].pos, feet);
                        alighted += 1;
                    } else {
                        assert!(line.terminal(x));
                        g.players[0].pos = feet;
                    }
                    let path = crate::world::platform_walk::street_exit(feet).unwrap();
                    for &goal in path.iter().skip(1).chain(path.iter().rev().skip(1)) {
                        for _ in 0..5 {
                            let p = &g.players[0];
                            if p.pos.dist(goal) < 0.002 {
                                break;
                            }
                            let (s, c) = p.yaw.sin_cos();
                            let (dx, dz) = (goal.x - p.pos.x, goal.z - p.pos.z);
                            let k = 5_f32.min(1. / dx.hypot(dz));
                            crate::advance(
                                &mut g,
                                &[Input {
                                    forward: k * (s * dx + c * dz),
                                    strafe: k * (c * dx - s * dz),
                                    run: true,
                                    ..Default::default()
                                }],
                            );
                            inputs += 1;
                        }
                        let actual = g.players[0].pos;
                        assert!(
                            actual.dist(goal) < 0.002 && (actual.y - goal.y).abs() < 0.002,
                            "{name} {dir} tick {} {actual:?} != {goal:?}",
                            g.tick
                        );
                    }
                    sides += 1;
                    eprintln!("{sides} {name} {dir} returned; {inputs} movement inputs");
                }
            }
        }
        assert_eq!((sides, alighted), (72, 66));
    }

    #[test]
    fn walk_and_transfer_on_arrival_only() {
        let mut g = platform(0., 6.);
        assert_eq!(station(-479.), "Switchback");
        assert!(ride(&mut g, 0, interact()));
        assert_eq!(g.players[0].train, Some(0));
        for t in 1..LEG {
            g.tick = t;
            let input = if t == DWELL + 20 {
                interact()
            } else {
                Input {
                    strafe: if t <= 30 { 1. } else { 0. },
                    ..Input::default()
                }
            };
            assert!(ride(&mut g, 0, input));
            assert_eq!(g.players[0].train, Some(0));
            let local = Run::at(t, 0).body().0.local(g.players[0].pos);
            assert!(local.y.abs() < 0.001);
            if t >= 30 {
                assert!((local.z - 3.).abs() < 0.01);
            }
        }
        g.tick = LEG;
        assert!(ride(&mut g, 0, interact()));
        assert_eq!(g.players[0].train, None);
        assert_eq!(g.players[0].pos, Pos::new(480., 0., 6.));
        assert_eq!(station(g.players[0].pos.x), "High Lantern");
    }
    #[test]
    fn delay_changes_prediction_and_door_deadline() {
        let mut g = platform(480., 6.);
        g.tick = LEG - 24 * HZ;
        assert!(prompt(&g, 0).unwrap().contains("35s (+3s delay)"));
        assert!(prompt(&g, 0).unwrap().contains("Wait | next 24s"));
        assert!(!ride(&mut g, 0, interact()));
        g.tick = LEG + DWELL;
        assert!(prompt(&g, 0).unwrap().contains("E board"));
        assert_eq!(train_pos(g.tick, 0).x, 480.);
        g.tick += 2 * HZ;
        assert!(prompt(&g, 0).unwrap().contains("Doors closed | next 50s"));
        assert!(!ride(&mut g, 0, interact()));
        g.tick += 2 * HZ;
        assert!(train_pos(g.tick, 0).x > 480.);
        assert!(prompt(&g, 0).unwrap().contains("Wait"));
        assert!(!ride(&mut g, 0, interact()));
    }
    #[test]
    fn ridge_underpass_keeps_street_and_cabin_separate() {
        for x in [680., 720., -240., -200.] {
            assert!(!trench(x, 0.));
            assert!(Line::Ridge.head(x) + FLOOR + 3.5 < crate::world::height(x, 0.));
            let street = crate::world::walk(Pos::new(x, 0., -7.), 0., 14., 0);
            assert!((street.z - 7.).abs() < 0.1 && street.y == 0.);
        }
        assert!(trench(-360., 0.));
        assert!(crate::world::walk(Pos::new(-360., 0., -7.), 0., 14., 0).z < -4.5);
    }
    #[test]
    fn westbound_capacity_is_shared() {
        let mut g = platform(0., -6.);
        g.players.resize(CAPACITY + 1, g.players[0].clone());
        for i in 0..CAPACITY {
            assert!(ride(&mut g, i, interact()));
        }
        assert_eq!(g.players[0].train, Some(10));
        assert!(prompt(&g, CAPACITY).unwrap().contains("Full · next 60s"));
        for (i, p) in g.players[..CAPACITY].iter().enumerate() {
            assert!(g.players[..i].iter().all(|q| q.pos.dist(p.pos) > 1.));
        }
        assert!(!ride(&mut g, CAPACITY, interact()));
        assert!(ride(&mut g, 0, interact()));
        assert!(ride(&mut g, CAPACITY, interact()));
    }
    #[test]
    fn full_calls_and_chime_forecast_the_first_free_doors() {
        let mut g = platform(0., -6.);
        let mut ids = Vec::new();
        for slot in 0..3 {
            g.tick = slot * LEG;
            let (call, _) = departure(&g, 0).unwrap();
            ids.push(call.id);
            if slot < 2 {
                g.players.extend((0..CAPACITY).map(|_| Player {
                    train: Some(call.id),
                    ..Default::default()
                }));
            }
        }
        g.tick = 0;
        assert!(prompt(&g, 0).unwrap().contains("Full · next 120s"));
        assert!(!ride(&mut g, 0, interact()));
        g.tick = Run::at(0, ids[0]).departure() - HZ;
        let seconds = (2 * LEG - g.tick).div_ceil(HZ);
        assert!(
            prompt(&g, 0)
                .unwrap()
                .contains(&format!("Doors closed | next {seconds}s"))
        );
        for tick in [LEG, 2 * LEG - 1] {
            g.tick = tick;
            assert!(!ride(&mut g, 0, interact()));
            assert_eq!(g.players[0].train, None);
        }
        g.tick = 2 * LEG;
        assert!(ride(&mut g, 0, interact()));
        assert_eq!(g.players[0].train, Some(ids[2]));
    }

    #[test]
    fn platform_layer_and_turnback_door_cues_follow_the_run() {
        for line in LINES {
            let mut g = platform(0., 0.);
            let feet = line.platform(line.start(), -1.);
            g.players[0].pos = feet;
            g.players[0].pos.y += 1.;
            assert!(!prompt(&g, 0).unwrap().contains("E board"));
            assert!(!ride(&mut g, 0, interact()));
            g.players[0].pos = feet;
            assert!(ride(&mut g, 0, interact()));
            let id = g.players[0].train.unwrap();
            let run = Run::at(g.tick, id);
            assert_eq!(run.dir, 1.);
            for (tick, side) in [(0, "both sides"), (run.departure(), "left")] {
                g.tick = tick;
                let text = prompt(&g, 0).unwrap();
                assert!(text.contains(line.label()) && text.contains(run.next()));
                assert!(text.contains(&format!("doors {side}")), "{text}");
            }
            assert!(ride(&mut g, 0, interact()));
            assert_eq!(g.players[0].train, Some(id));
        }
    }

    #[test]
    fn observer_and_rider_share_elevated_floor() {
        let mut g = platform(0., 6.);
        assert!(ride(&mut g, 0, interact()));
        g.players.push(Player::default());
        for t in 1..=(LEG + DWELL) / 2 {
            g.tick = t;
            ride(&mut g, 0, Input::default());
        }
        let feet = g.players[0].pos;
        assert!(feet.y > 6.);
        for seat in 0..2 {
            let mut scene = Vec::new();
            blocks(&g, seat, &mut scene);
            assert!(scene.iter().any(|b| b.size.z == 18.
                && b.pos.dist(feet) < 0.01
                && (b.pos.y + b.size.y / 2. - feet.y).abs() < 0.01));
        }
    }
    #[test]
    fn terminals_turn_back_without_teleporting() {
        for (leg, x) in [(10, END), (30, -END)] {
            let tick = leg * LEG;
            let p = train_pos(tick, 0);
            assert_eq!(p, Pos::new(x, HEAD + FLOOR, 0.));
            assert!(train_pos(tick - 1, 0).dist(p) < 0.05);
            assert!(train_pos(tick + LEG, 0).x.abs() < END);
        }
    }
}
