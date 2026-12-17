//! Extensions to the district forecourts. Read the existing dispatch receipts;
//! no new clock, per-camera state or second collection/construction simulation.
use super::{Block, Motion, Pos, TAU, Task, draw as draw_body};
use crate::{districts, env, model::Game, places, world};

mod household;
#[cfg(test)]
mod tests;

const LANDMARKS: [(f32, f32, f32, f32, f32, i32); 6] = include!("../../data/landmark-sites.in");
const TEA: &str = "service/district/tea";
const SOLD: &str = "service/district/tea-portions";
const COLLECTION: &str = "service/district/collection";
const PROJECT: &str = "service/district/workshop";
const GOLD: u32 = 0xffc15a;
const BLUE: u32 = 0x438fac;
const RED: u32 = 0xba4938;
const STEEL: u32 = 0x344553;
const WHITE: u32 = 0xffedcf;

#[derive(Clone, Copy)]
struct Front {
    x: f32,
    z: f32,
    yaw: f32,
}
const SCHOOL: Front = Front {
    x: 584.,
    z: 18.,
    yaw: 0.,
};
const SHOP: Front = Front {
    x: -2856.,
    z: 18.,
    yaw: 0.,
};
fn front(i: usize) -> Front {
    let (x, z, yaw, _, depth, _) = LANDMARKS[i];
    Front {
        x: x - yaw.sin() * depth * 0.5,
        z: z - yaw.cos() * depth * 0.5,
        yaw,
    }
}
impl Front {
    fn near(self, p: Pos, r: f32) -> bool {
        (p.x - self.x).abs() < r && (p.z - self.z).abs() < r
    }
    fn point(self, u: f32, d: f32) -> Pos {
        let (s, c) = self.yaw.sin_cos();
        let x = self.x + c * u - s * d;
        let z = self.z - s * u - c * d;
        Pos::new(x, world::height(x, z), z)
    }
    fn local(self, p: Pos) -> (f32, f32) {
        let (s, c) = self.yaw.sin_cos();
        let (x, z) = (p.x - self.x, p.z - self.z);
        (x * c - z * s, -x * s - z * c)
    }
    fn put(self, out: &mut Vec<Block>, at: [f32; 3], size: [f32; 3], color: u32) {
        let [u, y, d] = at;
        let [w, h, b] = size;
        out.push(Block::part(
            self.point(u, d),
            Pos::new(0., y, 0.),
            Pos::new(w, h, b),
            color,
            self.yaw,
            0.,
            0.,
        ));
    }
}
fn street_motion(tick: u64, moving: bool, task: Task, cycle: f32) -> Motion {
    let mut motion = Motion {
        tick,
        task,
        cycle: Some(cycle),
        ..Default::default()
    };
    if moving {
        motion.gait.weight = crate::model::Gait::STEPS;
    }
    motion
}

fn day(g: &Game) -> i32 {
    places::day(g.tick).clamp(0, i32::MAX / 32 - 1)
}
fn done(g: &Game, key: &str) -> bool {
    g.changes.get(key) == Some(&(day(g) + 1))
}
fn stage(g: &Game) -> i32 {
    g.changes.get(PROJECT).copied().unwrap_or(0).rem_euclid(4)
}
fn permit(g: &Game) -> bool {
    day(g) % 7 >= 5 && (570..990).contains(&env::minutes(g.tick))
}

// A cart takes six portions from the morning consignment. The remaining
// wholesale crates still belong to the district market, not this till.
const PORTIONS: i32 = 6;
fn portions(g: &Game) -> i32 {
    if !done(g, TEA) {
        return 0;
    }
    let receipt = g.changes.get(SOLD).copied().unwrap_or(0);
    if receipt / 8 == day(g) {
        PORTIONS - (receipt % 8).clamp(0, PORTIONS)
    } else {
        PORTIONS
    }
}
fn menu(tick: u64) -> Option<(&'static str, i32, i32)> {
    match env::minutes(tick) {
        365..=659 => Some(("pear tea", 2, 10)),
        660..=839 => Some(("dumplings", 5, 25)),
        1020..=1359 => Some(("night noodles", 4, 20)),
        _ => None,
    }
}
fn at_cart(g: &Game, i: usize) -> bool {
    let Some(p) = g.players.get(i) else {
        return false;
    };
    let court = front(3);
    if p.car.is_some()
        || p.train.is_some()
        || p.gait.airborne
        || p.perched
        || !court.near(p.pos, 13.)
    {
        return false;
    }
    let cart = court.point(8.35, 2.);
    p.pos.dist(cart) < 1.85 && (p.pos.y - cart.y).abs() < 0.65 && !world::inside(p.pos)
}
const MATERIALS: &str = "service/district/workshop-materials";

// The public loading point moves as the scaffold grows. One unloading
// per phase, not per player or per reload. District dispatch still owns
// the build calendar and can source the material without player help.
fn delivery_point(phase: i32) -> Pos {
    SHOP.point(-4.85, [2.25, 2.94, 3.65][phase as usize])
}
#[cfg(feature = "client")]
pub(crate) fn receiving_bay(g: &Game) -> Option<Pos> {
    let phase = stage(g);
    (phase < 3).then(|| delivery_point(phase))
}
fn delivered(g: &Game) -> bool {
    g.changes.get(MATERIALS) == Some(&(stage(g) + 1))
}
fn delivery(g: &Game, i: usize) -> Option<Result<&'static str, &'static str>> {
    let p = g.players.get(i)?;
    if !SHOP.near(p.pos, 12.)
        || p.car.is_some()
        || p.train.is_some()
        || p.perched
        || p.gait.airborne
    {
        return None;
    }
    let phase = stage(g);
    if phase == 3 {
        return None;
    }
    let bay = delivery_point(phase);
    if p.pos.dist(bay) > 1.12 || (p.pos.y - bay.y).abs() > 0.6 {
        return None;
    }
    Some(if delivered(g) {
        Err("Boxcar Row · delivery received")
    } else if day(g) % 7 >= 5 || !(480..960).contains(&env::minutes(g.tick)) {
        Err("Boxcar Row · receiving weekdays 08:00–16:00")
    } else if env::rain_at(g.tick, SHOP.x, SHOP.z) {
        Err("Boxcar Row · unloading paused in rain")
    } else if g
        .cars
        .iter()
        .any(|c| c.pos.dist(bay) < 2. && (c.pos.y - bay.y).abs() < 1.5)
    {
        Err("Boxcar Row · clear the loading bay")
    } else {
        Ok([
            "E unload fence panels · $4",
            "E unload scaffold · $4",
            "E unload fittings · $4",
        ][phase as usize])
    })
}

pub(crate) fn prompt(g: &Game, i: usize) -> Option<String> {
    if let Some(Ok(text) | Err(text)) = delivery(g, i) {
        return Some(text.into());
    }
    if !at_cart(g, i) {
        return None;
    }
    Some(match menu(g.tick) {
        None => "Lantern cart · closed · 06:05–14:00 / 17:00–22:40".into(),
        _ if !done(g, TEA) => "Lantern cart · awaiting delivery".into(),
        _ if portions(g) == 0 => "Lantern cart · sold out".into(),
        Some((dish, price, hp)) => format!("E {dish} ${price} (+{hp} HP) · {} left", portions(g)),
    })
}
pub(crate) fn interact(g: &mut Game, i: usize) -> bool {
    if let Some(offer) = delivery(g, i) {
        let message = match offer {
            Ok(_) => {
                let stamp = stage(g) + 1;
                g.changes.insert(MATERIALS.into(), stamp);
                g.players[i].cash = g.players[i].cash.saturating_add(4);
                "Boxcar Row · unloaded +$4"
            }
            Err(reason) => reason,
        };
        g.players[i].say(g.tick, message);
        return true;
    }
    let Some(status) = prompt(g, i) else {
        return false;
    };
    let left = portions(g);
    let message = match menu(g.tick) {
        Some((dish, price, hp)) if left > 0 => {
            let today = day(g);
            let p = &mut g.players[i];
            if p.hp >= 100 {
                "Already at full health".into()
            } else if p.cash < price {
                format!("{dish} costs ${price}")
            } else {
                p.cash -= price;
                p.hp = (p.hp + hp).min(100);
                g.changes
                    .insert(SOLD.into(), today * 8 + PORTIONS - left + 1);
                format!("{dish} · {} left", left - 1)
            }
        }
        _ => status,
    };
    g.players[i].say(g.tick, message);
    true
}

// The blocked strip expands with the scaffold and the fit-out pallet.
// Distances include a pedestrian radius. Keep the central entrance clear;
// allow movement out when a permit starts around a player or a save resumes.
fn exclusion(g: &Game, site: Front, p: Pos, work: bool) -> f32 {
    let (u, d) = site.local(p);
    let (center, width, depth, height): (f32, f32, f32, f32) = if work {
        match stage(g) {
            0 => (4.85, 2.4, 0.14, 1.44),
            1 => (4.85, 2.5, 0.65, 6.8),
            2 => (4.85, 2.5, 1.35, 6.8),
            _ => (4.85, 1.6, 0.1, 2.),
        }
    } else {
        (8.35, 0.6, 1.65, 1.15)
    };
    let y = p.y - world::height(p.x, p.z);
    if y > height || y < -0.65 {
        return 0.;
    }
    let offset = if work { 1. } else { 2.5 };
    (width + 0.27 - (u.abs() - center).abs())
        .min(depth + 0.27 - (d - offset).abs())
        .max(0.)
}
pub(crate) fn blocked(g: &Game, from: Pos, to: Pos) -> bool {
    let enters = |site: Front, work| {
        site.near(to, 12.) && exclusion(g, site, to, work) > exclusion(g, site, from, work)
    };
    enters(SHOP, true) || (permit(g) && enters(front(2), false))
}

fn cart(g: &Game, out: &mut Vec<Block>) {
    let site = front(3);
    let open = menu(g.tick).is_some() && done(g, TEA);
    let mut put = |u, y, d, w, h, b, color| site.put(out, [u, y, d], [w, h, b], color);
    for x in [7.87, 8.83] {
        put(x, 0.24, 2., 0.25, 0.47, 0.48, STEEL);
    }
    put(8.35, 0.68, 2., 1.47, 0.71, 0.74, RED);
    put(8.35, 1.06, 2., 1.61, 0.08, 0.87, WHITE);
    if !open {
        put(8.35, 1.28, 2., 1.52, 0.37, 0.8, STEEL);
        return;
    }
    for x in [7.68, 9.02] {
        put(x, 1.72, 1.7, 0.07, 1.38, 0.07, STEEL);
    }
    put(
        8.35,
        2.45,
        2.,
        1.67,
        0.13,
        1.1,
        if env::rain_at(g.tick, site.x, site.z) {
            BLUE
        } else {
            GOLD
        },
    );
    for k in 0..portions(g) {
        put(7.83 + k as f32 * 0.21, 1.18, 2.15, 0.16, 0.16, 0.17, GOLD);
    }
    if portions(g) > 0 && env::minutes(g.tick) >= 1020 {
        put(8.35, 2.3, 2.34, 1.18, 0.12, 0.13, WHITE);
    }
}

fn guild(g: &Game, out: &mut Vec<Block>) {
    let site = front(2);
    let m = env::minutes(g.tick);
    if permit(g) {
        for side in [-1., 1.] {
            site.put(out, [side * 8.35, 0.63, 4.], [1.23, 0.15, 0.1], WHITE);
            site.put(out, [side * 8.35, 0.78, 4.], [1.23, 0.13, 0.1], RED);
        }
        if (600..960).contains(&m) {
            // Silent beat meter on the busker's amp, dark during pack-up.
            for i in 0..4 {
                let h = 0.1 + 0.38 * ((g.tick % 30) as f32 * TAU / 30. + i as f32).sin().abs();
                site.put(
                    out,
                    [-5.12 + i as f32 * 0.18, 1.98 + h * 0.5, 1.32],
                    [0.11, h, 0.07],
                    GOLD,
                );
            }
        }
    } else if (480..1200).contains(&m) && m % 60 < 6 && !(day(g) % 7 < 5 && (590..600).contains(&m))
    {
        for side in [-1., 1.] {
            let swing = (g.tick % 60) as f32 * TAU / 60.;
            site.put(
                out,
                [side * 4.85, 4.65, 1.],
                [0.91, 0.13, 0.21],
                if swing.sin().abs() > 0.82 {
                    GOLD
                } else {
                    STEEL
                },
            );
        }
    }
    let start = if day(g) % 7 >= 5 { 990 } else { 600 };
    if !(start..start + 10).contains(&m) {
        return;
    }
    // Dispatch retries on minute boundaries. Keep the crew in the
    // loading bay until the final retry, then wheel the sorted loads away.
    let progress = if done(g, COLLECTION) && m == start + 9 {
        ((g.tick % 450) as f32 / 240.).min(1.)
    } else {
        0.
    };
    if progress >= 1. {
        return;
    }
    // Sorted loads are now on separate hand trucks. Missed service waits
    // beside the bay rather than deleting the district's uncollected bins.
    for side in [-1., 1.] {
        let u = side * 8.35;
        let d = 4.85 + progress * 4.;
        site.put(out, [u, 0.25, d], [0.9, 0.24, 0.83], STEEL);
        if done(g, COLLECTION) {
            site.put(
                out,
                [u, 0.68, d],
                [0.71, 0.7, 0.65],
                if side < 0. { BLUE } else { STEEL },
            );
        }
        let p = site.point(u, d - 0.72);
        // Handle is 39 cm ahead of the worker, with uprights down to the deck.
        for offset in [-0.26, 0.26] {
            site.put(
                out,
                [u + offset, 0.67, d - 0.33],
                [0.045, 0.86, 0.045],
                STEEL,
            );
        }
        // Anchor the handle to the same ground sample as the hands.
        out.push(Block::part(
            p,
            Pos::new(0., 1.1, 0.39),
            Pos::new(0.67, 0.044, 0.044),
            STEEL,
            site.yaw + std::f32::consts::PI,
            0.,
            0.,
        ));
        draw_body(
            out,
            p,
            site.yaw + std::f32::consts::PI,
            316_000 + u32::from(side > 0.),
            (g.tick % 450) as f32 * TAU / 60.,
            street_motion(g.tick, progress > 0., Task::Push, 1.),
            true,
        );
    }
}
fn works(g: &Game, out: &mut Vec<Block>) {
    let site = front(1);
    for side in [-1., 1.] {
        let rising = g.tick % 900 < 450;
        for n in 0..3 {
            let phase = (g.tick / 10) % 3;
            let lit = if rising { phase } else { 2 - phase };
            site.put(
                out,
                [side * 10., 6.6 + n as f32 * 0.53, 2.44],
                [0.52, 0.35, 0.13],
                if lit == n { GOLD } else { STEEL },
            );
        }
    }
}
fn workshop(g: &Game, out: &mut Vec<Block>) {
    let phase = stage(g);
    let window = day(g) % 7 < 5 && (480..960).contains(&env::minutes(g.tick));
    for side in [-1., 1.] {
        let u = side * 4.85;
        if phase == 3 {
            SHOP.put(
                out,
                [u, 2.25, 1.],
                [3.2, 0.31, 0.22],
                if (480..1080).contains(&env::minutes(g.tick)) {
                    GOLD
                } else {
                    STEEL
                },
            );
        } else if window {
            let wet = env::rain_at(g.tick, SHOP.x, SHOP.z);
            let d = [0.98, 1.34, 1.94][phase as usize];
            if side < 0. {
                let bay = delivery_point(phase);
                out.push(Block::new(
                    Pos::new(bay.x, bay.y + 0.02, bay.z),
                    1.8,
                    0.03,
                    0.19,
                    if delivered(g) { BLUE } else { GOLD },
                ));
                if !delivered(g) {
                    continue;
                }
            }
            let material = [STEEL, RED, WHITE][phase as usize];
            for n in 0..=phase {
                SHOP.put(
                    out,
                    [u, 0.18 + n as f32 * 0.29, d],
                    [1.8, 0.26, 0.7],
                    if wet { BLUE } else { material },
                );
            }
        }
    }
}

pub(crate) fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let Some(p) = g.players.get(seat) else {
        return;
    };
    let eye = p.pos;
    let near = |s: Front| s.near(eye, 48.) && (eye.y - s.point(0., 0.).y).abs() < 24.;
    if near(front(3)) {
        cart(g, out);
    }
    if near(front(2)) {
        guild(g, out);
    }
    if near(front(1)) {
        works(g, out);
    }
    if near(SHOP) {
        workshop(g, out);
    }
    household::transfers(g.tick, eye, out);
    if (eye.x - SCHOOL.x - 40.).abs() < 100. && (eye.z - SCHOOL.z).abs() < 60. {
        household::draw(g, eye, out);
    }
}

#[test]
fn service_receipt_to_last_meal_and_silent_cleanup() {
    use crate::model::Player;
    let clock = |m: u64| (5 * 1440 + m - 350) * 450;
    let mut g = Game {
        tick: clock(365),
        players: vec![Player {
            pos: front(3).point(8.35, 3.),
            cash: 100,
            ..Default::default()
        }],
        ..Default::default()
    };
    districts::advance(&mut g);
    for (i, m) in [365, 500, 700, 730, 1021, 1359].into_iter().enumerate() {
        g.tick = clock(m);
        g.players[0].hp = 10;
        let (_, price, gain) = menu(g.tick).unwrap();
        let cash = g.players[0].cash;
        assert!(interact(&mut g, 0));
        assert_eq!(g.players[0].cash, cash - price);
        assert_eq!(g.players[0].hp, 10 + gain);
        assert_eq!(portions(&g), PORTIONS - i as i32 - 1);
    }
    let cash = g.players[0].cash;
    for m in [1359, 1360, 1375] {
        g.tick = clock(m);
        assert!(interact(&mut g, 0));
        assert_eq!((portions(&g), g.players[0].cash), (0, cash));
    }
    let meter = |g: &Game| {
        let mut out = vec![];
        blocks(g, 0, &mut out);
        out.iter()
            .filter(|b| b.color == GOLD)
            .map(|b| b.size.y)
            .collect::<Vec<_>>()
    };
    g.tick = clock(660);
    g.players[0].pos = front(2).point(0., 3.);
    let pulse = meter(&g);
    assert_eq!(pulse.len(), 4);
    g.tick += 7;
    assert_ne!(meter(&g), pulse);
    g.players[0].pos = front(2).point(0., 100.);
    assert!(meter(&g).is_empty());
    g.players[0].pos = front(2).point(0., 3.);
    g.tick = clock(960);
    assert!(meter(&g).is_empty());
    g.tick = clock(990);
    assert!(!permit(&g));
    assert!(!blocked(&g, front(2).point(8., 7.), front(2).point(8., 4.)));
}
