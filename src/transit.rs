//! Twin tracks about z=0. All times (including holds) are pure functions of the host tick.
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
const LEG: u64 = 24 * HZ;
const DWELL: u64 = 8 * HZ;
const TRAINS: usize = 20;
const CAPACITY: usize = 12;
const TRACK: f32 = 2.2;

fn nearest(x: f32) -> f32 {
    (x / SPACING).round().clamp(-10., 10.) * SPACING
}
pub fn station(x: f32) -> &'static str {
    STOPS[(nearest(x) / SPACING + 10.) as usize]
}

// Slots 0..19 go east; 20..39 return west. One train every two slots.
// A signal hold uses recovery time in the following leg, never a position jump.
#[derive(Clone, Copy)]
struct Run {
    id: usize,
    x: f32,
    dir: f32,
    elapsed: u64,
    hold: u64,
}
impl Run {
    fn at(tick: u64, id: usize) -> Self {
        let slot = tick / LEG + 10 + 2 * (id % TRAINS) as u64;
        let k = (slot % 40) as i32;
        Self {
            id,
            x: END - (k - 20).abs() as f32 * SPACING,
            dir: if k < 20 { 1. } else { -1. },
            elapsed: tick % LEG,
            hold: if slot % 7 == 4 { 3 * HZ } else { 0 },
        }
    }
    fn departure(self) -> u64 {
        DWELL + self.hold
    }
    fn open(self) -> bool {
        self.elapsed < self.departure() - HZ
    }
    fn next(self) -> &'static str {
        station(self.x + self.dir * SPACING)
    }
    fn direction(self) -> &'static str {
        if self.dir > 0. { "East" } else { "West" }
    }
    fn delay(self) -> &'static str {
        if self.hold > 0 { " (+3s delay)" } else { "" }
    }
    fn pos(self) -> Pos {
        let t =
            self.elapsed.saturating_sub(self.departure()) as f32 / (LEG - self.departure()) as f32;
        let x = self.x + self.dir * SPACING * smooth(t);
        Pos::new(x, height(x), self.dir * track(x))
    }
}
fn smooth(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
// Both tracks converge on one terminal berth before reversing.
fn track(x: f32) -> f32 {
    TRACK * smooth(((END - x.abs() - 16.) / 80.).clamp(0., 1.))
}
fn height(x: f32) -> f32 {
    let d = (x.rem_euclid(SPACING) - 120.).abs();
    0.45 + 6. * smooth(((96. - d) / 72.).clamp(0., 1.))
}
pub fn train_pos(tick: u64, id: usize) -> Pos {
    Run::at(tick, id).pos()
}

// Search the current and next two slots. The train at a particular berth
// repeats every two legs, including at a turnback.
fn departure(g: &Game, i: usize) -> Option<(Run, u64)> {
    let player = g.players.get(i)?;
    let p = player.pos;
    let x = nearest(p.x);
    if player.car.is_some() || (p.x - x).abs() > 16. || p.z.abs() > 12. || p.y.abs() > 2. {
        return None;
    }
    let dir = if x.abs() == END {
        -x.signum()
    } else if p.z < 0. {
        -1.
    } else {
        1.
    };
    for wait in [0, LEG - g.tick % LEG, 2 * LEG - g.tick % LEG] {
        for id in 0..TRAINS {
            let run = Run::at(g.tick + wait, id);
            if run.x == x && run.dir == dir && run.elapsed < run.departure() {
                return Some((run, wait + run.departure() - run.elapsed));
            }
        }
    }
    None
}
fn boarding(g: &Game, i: usize, r: Run, remaining: u64) -> Result<(), &'static str> {
    let p = g.players[i].pos;
    if remaining > r.departure() {
        return Err("Wait");
    }
    if !r.open() {
        return Err("Doors closed");
    }
    if g.players.iter().filter(|p| p.train == Some(r.id)).count() >= CAPACITY {
        return Err("Full");
    }
    if (p.x - r.x).abs() > 9. || p.z.abs() > 8. {
        return Err("Approach doors");
    }
    Ok(())
}
pub fn prompt(g: &Game, i: usize) -> Option<String> {
    if let Some(id) = g.players.get(i)?.train {
        let r = Run::at(g.tick, id);
        let side = if (r.x + r.dir * SPACING).abs() == END {
            "both sides"
        } else {
            "left"
        };
        return Some(if r.elapsed < r.departure() {
            let doors = if r.open() { "E exit" } else { "Closed" };
            format!(
                "{} | {doors} | {} to {} in {}s{}",
                station(r.x),
                r.direction(),
                r.next(),
                (r.departure() - r.elapsed).div_ceil(HZ),
                r.delay()
            )
        } else {
            format!(
                "{} | {} in {}s | doors {side}",
                r.direction(),
                r.next(),
                (LEG - r.elapsed).div_ceil(HZ)
            )
        });
    }
    let (r, remaining) = departure(g, i)?;
    Some(format!(
        "{} | {} | {} to {} in {}s{}",
        station(r.x),
        boarding(g, i, r, remaining).err().unwrap_or("E board"),
        r.direction(),
        r.next(),
        remaining.div_ceil(HZ),
        r.delay()
    ))
}

/// Called once per host tick after yaw, before ordinary walking or vehicle entry.
pub fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    let Some(player) = g.players.get(i) else {
        return false;
    };
    if let Some(id) = player.train {
        let r = Run::at(g.tick, id);
        let old = train_pos(g.tick.saturating_sub(1), id);
        let now = r.pos();
        let p = &mut g.players[i];
        if input.action == 'e' && r.open() {
            p.train = None;
            p.pos = Pos::new(r.x, 0., 6. * r.dir);
            p.say(g.tick, station(r.x));
            return true;
        }
        // The snapshot stores world coordinates. Recover carriage-local coordinates
        // against the previous pose, then transform once into this tick's frame.
        let (s, c) = p.yaw.sin_cos();
        let step = (if input.run { 6. } else { 3. })
            / HZ as f32
            / input.forward.hypot(input.strafe).max(1.);
        let dx = p.pos.x - old.x + step * (s * input.forward + c * input.strafe);
        let dz = p.pos.z - old.z + step * (c * input.forward - s * input.strafe);
        p.pos = Pos::new(
            now.x + dx.clamp(-8.4, 8.4),
            now.y,
            now.z + dz.clamp(-1.2, 1.2),
        );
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
    let p = &mut g.players[i];
    p.train = Some(r.id);
    p.pos = r.pos();
    p.say(g.tick, format!("{} to {}", r.direction(), r.next()));
    true
}

const IRON: u32 = 0x364251;
const GOLD: u32 = 0xffbd46;
const LIGHT: u32 = 0xffedbb;
fn carriage(out: &mut Vec<Block>, r: Run, inside: bool) {
    let p = r.pos();
    let mut part = |x, y, z, w, h, d, color| {
        out.push(Block::new(
            Pos::new(p.x + x, p.y + y, p.z + z),
            w,
            h,
            d,
            color,
        ))
    };
    let paint = if r.dir > 0. { 0x158d90 } else { 0xc05039 };
    part(0., -0.15, 0., 18., 0.3, 3.5, IRON);
    if !inside {
        part(0., 2.85, 0., 18., 0.22, 3.6, 0xd4dfde);
    }
    for side in [-1., 1.] {
        part(8.9 * side, 1.35, 0., 0.2, 2.7, 3.5, paint);
        part(
            9.05 * side,
            1.,
            0.,
            0.12,
            0.3,
            2.,
            if side == r.dir { LIGHT } else { 0xe92936 },
        );
        let z = side * 1.68;
        part(0., 2.55, z, 18., 0.45, 0.14, paint);
        for end in [-1., 1.] {
            part(end * 5., 0.47, z, 8., 0.94, 0.14, paint);
            for a in [1., 5.] {
                part(end * a, 1.62, z, 0.16, 1.44, 0.14, IRON);
            }
        }
        if !r.open() || (side != r.dir && r.x.abs() != END) {
            part(0., 1.16, z, 2., 2.32, 0.14, GOLD);
        }
    }
}

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let Some(view) = g.players.get(seat) else {
        return;
    };
    if view.pos.z.abs() > 260. {
        return;
    }
    let eye = view.pos.x;
    let mut add = |x, y, z, w, h, d, color| out.push(Block::new(Pos::new(x, y, z), w, h, d, color));
    for n in -10..=10 {
        let x = n as f32 * SPACING;
        if (x - eye).abs() > 260. {
            continue;
        }
        for side in [-1., 1.] {
            let lip = track(x) + 1.85;
            let z = side * (lip + 2.5);
            add(x, 0.06, z, 30., 0.12, 5., 0x8c939b);
            add(x, 0.14, side * (lip + 0.3), 30., 0.04, 0.38, GOLD);
            add(x, 4.4, z, 28., 0.3, 5., IRON);
            add(x, 4.2, z, 20., 0.1, 0.4, LIGHT);
            for a in [-10., 10.] {
                add(x + a, 2.2, z + side * 1.5, 0.32, 4.4, 0.32, IRON);
            }
        }
    }
    // Blocks have yaw but no pitch; use short, overlapping decks on grades.
    let center = (eye / 8.).floor() as i32;
    for k in (center - 30).max(-600)..=(center + 30).min(599) {
        let x = k as f32 * 8. + 4.;
        let y = height(x);
        let along = x.rem_euclid(SPACING);
        add(x, y - 0.63, 0., 8.1, 0.62, 8., IRON);
        for side in [-1., 1.] {
            for offset in [-0.78, 0.78] {
                add(
                    x,
                    y - 0.26,
                    track(x) * side + offset,
                    8.1,
                    0.14,
                    0.16,
                    0xa6afba,
                );
            }
        }
        if y > 1. && k.rem_euclid(3) == 0 && (x - (x / 80.).round() * 80.).abs() > 10. {
            add(x, (y - 0.8) * 0.5, 0., 1.8, y - 0.8, 4., 0x747981);
        }
        if (328.0..392.0).contains(&along) {
            add(x, 5.1, 0., 8.1, 0.9, 11., 0x545965);
            for side in [-1., 1.] {
                add(x, 2.4, side * 5., 8.1, 4.8, 1., IRON);
                add(x, 2.5, side * 4.4, 1.6, 0.25, 0.18, LIGHT);
            }
        }
    }
    for id in 0..TRAINS {
        let r = Run::at(g.tick, id);
        if (r.pos().x - eye).abs() < 260. {
            carriage(out, r, view.train == Some(id));
        }
    }
}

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
            let base = train_pos(t, 0);
            assert_eq!(g.players[0].pos.y, base.y);
            if t >= 30 {
                assert!((g.players[0].pos.x - base.x - 3.).abs() < 0.01);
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
        assert!(prompt(&g, 0).unwrap().contains("35s (+3s delay)"));
        assert!(!ride(&mut g, 0, interact()));
        g.tick = LEG + DWELL;
        assert!(prompt(&g, 0).unwrap().contains("E board"));
        assert_eq!(train_pos(g.tick, 0).x, 480.);
        g.tick += 2 * HZ;
        assert!(!ride(&mut g, 0, interact()));
        g.tick += 2 * HZ;
        assert!(train_pos(g.tick, 0).x > 480.);
        assert!(prompt(&g, 0).unwrap().contains("Wait"));
        assert!(!ride(&mut g, 0, interact()));
    }
    #[test]
    fn westbound_capacity_is_shared() {
        let mut g = platform(0., -6.);
        g.players.resize(CAPACITY + 1, g.players[0].clone());
        for i in 0..CAPACITY {
            assert!(ride(&mut g, i, interact()));
        }
        assert_eq!(g.players[0].train, Some(10));
        assert!(!ride(&mut g, CAPACITY, interact()));
        assert!(ride(&mut g, 0, interact()));
        assert!(ride(&mut g, CAPACITY, interact()));
    }
    #[test]
    fn observer_and_rider_share_elevated_floor() {
        let mut g = platform(0., 6.);
        assert!(ride(&mut g, 0, interact()));
        g.players.push(Player::default());
        for t in 1..=DWELL + 160 {
            g.tick = t;
            ride(&mut g, 0, Input::default());
        }
        let feet = g.players[0].pos;
        assert!(feet.y > 6.);
        for seat in 0..2 {
            let mut scene = Vec::new();
            blocks(&g, seat, &mut scene);
            assert!(scene.iter().any(|b| b.size.x == 18.
                && b.pos.dist(feet) < 0.01
                && (b.pos.y + b.size.y / 2. - feet.y).abs() < 0.01));
        }
    }
    #[test]
    fn terminals_turn_back_without_teleporting() {
        for (leg, x) in [(10, END), (30, -END)] {
            let tick = leg * LEG;
            let p = train_pos(tick, 0);
            assert_eq!(p, Pos::new(x, 0.45, 0.));
            assert!(train_pos(tick - 1, 0).dist(p) < 0.05);
            assert!(train_pos(tick + LEG, 0).x.abs() < END);
        }
    }
}
