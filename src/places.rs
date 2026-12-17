//! Street counters are flush with the existing frontage. Indoor merchandise
//! sits on world::rooms furniture; no new solids or alternative walk mesh.
mod apartments;

use crate::env::{minutes, rain_at};
use crate::model::*;
use crate::world::{district, height};

#[derive(Clone, Copy)]
enum Crown {
    Oven,
    Observatory,
    Shed,
    Crane,
    Freight,
    Pines,
    Windmill,
    Arcade,
    Bridge,
    Stadium,
}
use Crown::*;
struct Place {
    name: &'static str,
    crown: Crown,
    x: f32,
    z: f32,
    paint: u32,
    // Day, night, wet shift (rain takes priority).
    shifts: [&'static str; 3],
}
// Guaranteed SW parcel in each chosen cell. Tests check roof heights against
// the actual walkable building rather than duplicating the world seed recipe.
const TOUR: [Place; 10] = [
    Place {
        name: "First Rise Bakery",
        crown: Oven,
        x: 24.,
        z: 27.,
        paint: 0xe26a37,
        shifts: ["Score loaves", "Start the ovens", "Pack hot rolls"],
    },
    Place {
        name: "Rooftop Market",
        crown: Observatory,
        x: 504.,
        z: 27.,
        paint: 0xbc58a0,
        shifts: ["Sort citrus", "Light lanterns", "Fold parasols"],
    },
    Place {
        name: "Brine Hall",
        crown: Shed,
        x: -456.,
        z: 27.,
        paint: 0x469eab,
        shifts: ["Weigh salt", "Call bids", "Cover sacks"],
    },
    Place {
        name: "Hook Nine",
        crown: Crane,
        x: -936.,
        z: 27.,
        paint: 0xeba73c,
        shifts: ["Tally cargo", "Signal tugs", "Secure lines"],
    },
    Place {
        name: "Boxcar Row",
        crown: Freight,
        x: -2856.,
        z: 27.,
        paint: 0xcb503a,
        shifts: ["Tag engines", "Sort freight", "Check seals"],
    },
    Place {
        name: "Fir Lookout",
        crown: Pines,
        x: 1464.,
        z: 27.,
        paint: 0x399563,
        shifts: ["Map trails", "Count owls", "Read gauges"],
    },
    Place {
        name: "Gull Rotor",
        crown: Windmill,
        x: -1896.,
        z: -933.,
        paint: 0x56b9d5,
        shifts: ["Log wind", "Watch buoys", "Dry nets"],
    },
    Place {
        name: "Lock Arcade",
        crown: Arcade,
        x: -456.,
        z: -933.,
        paint: 0xb47743,
        shifts: ["Price antiques", "Float candles", "Check locks"],
    },
    Place {
        name: "Prism Link",
        crown: Bridge,
        x: 984.,
        z: -933.,
        paint: 0x7765d1,
        shifts: ["Relay parcels", "Test neon", "Polish glass"],
    },
    Place {
        name: "Lap Bell",
        crown: Stadium,
        x: 1944.,
        z: -933.,
        paint: 0xd54579,
        shifts: ["Time laps", "Run lights", "Flag puddles"],
    },
];
const LEVEL: f32 = 3.6;
const SHIFT: i32 = 90;
impl Place {
    // Sample the centre of each storey, avoiding float equality at the roof.
    fn floors(&self) -> u8 {
        let mut p = self.base();
        let mut floors = 0;
        p.y += LEVEL * 0.5;
        while crate::world::inside(p) {
            floors += 1;
            p.y += LEVEL;
        }
        floors
    }
    fn base(&self) -> Pos {
        Pos::new(self.x, height(self.x, self.z), self.z)
    }
    fn target(&self) -> Pos {
        let b = self.base();
        match self.crown {
            Oven => Pos::new(b.x, b.y, b.z - 6.),
            Observatory => Pos::new(b.x, crate::world::roof(b).expect("market roof"), b.z - 6.),
            _ => Pos::new(b.x + 6., b.y, b.z - 11.),
        }
    }
    fn near(&self, p: Pos) -> bool {
        if (p.x - self.x).abs() > 8. || (p.z - self.z).abs() > 13. {
            return false;
        }
        let t = self.target();
        (t.y - p.y).abs() < 0.4 && t.dist(p) < 1.4
    }
    fn shift(&self, tick: u64) -> (&'static str, i32) {
        let m = minutes(tick);
        let (n, bonus) = if rain_at(tick, self.x, self.z) {
            (2, 6)
        } else if !(360..1140).contains(&m) {
            (1, 4)
        } else {
            (0, 0)
        };
        let dawn = matches!(self.crown, Oven) && (300..480).contains(&m);
        (self.shifts[n], 10 + bonus + if dawn { 5 } else { 0 })
    }
}
fn pin(g: &Game, i: usize) -> Option<usize> {
    let n = *g.changes.get(&format!("places:{i}:pin"))? as usize;
    (n < TOUR.len()).then_some(n)
}
const SHARE: i32 = 80;
const DIVIDEND: i32 = 25;

// A counter share pays on work at *other* stops, not for waiting at home.
// The shift receipt also settles the dividend; no passive clock or second claim.
fn share(i: usize) -> String {
    format!("places:{i}:co-op")
}
fn offer(g: &Game, i: usize) -> Option<usize> {
    let p = &g.players[i];
    let n = pin(g, i)?;
    let a = &TOUR[n];
    (n != 0
        && p.job.is_empty()
        && p.heat == 0
        && p.train.is_none()
        && p.car.is_none()
        && a.near(p.pos)
        && !g.changes.contains_key(&share(i))
        && g.changes.get(&paid_key(i, a)) == Some(&day(g.tick)))
    .then_some(n)
}
pub(crate) fn share_prompt(g: &Game, i: usize) -> Option<String> {
    offer(g, i).map(|_| format!("F buy co-op share ${SHARE} • +${DIVIDEND} per other L shift"))
}
pub(crate) fn invest(g: &mut Game, i: usize) -> bool {
    if apartments::interact(g, i) {
        return true;
    }
    let Some(n) = offer(g, i) else {
        return false;
    };
    let p = &mut g.players[i];
    if p.cash < SHARE {
        p.say(g.tick, format!("Co-op costs ${SHARE} • L find more shifts"));
    } else {
        p.cash -= SHARE;
        g.changes.insert(share(i), n as i32);
        p.say(
            g.tick,
            format!(
                "{} share -${SHARE} • L work elsewhere +${DIVIDEND}",
                TOUR[n].name
            ),
        );
    }
    true
}
fn dividend(g: &Game, i: usize, n: usize) -> i32 {
    match g.changes.get(&share(i)) {
        Some(&home) if (home as usize) < TOUR.len() && home as usize != n => DIVIDEND,
        _ => 0,
    }
}

pub fn select(g: &mut Game, i: usize) {
    if crate::world::select_floor(g, i) {
        return;
    }
    let key = format!("places:{i}:pin");
    let n = pin(g, i).map_or(0, |n| n + 1);
    if let Some(place) = TOUR.get(n) {
        g.changes.insert(key, n as i32);
        let note = if dividend(g, i, n) > 0 {
            " • +$25 co-op"
        } else if n != 0 && !g.changes.contains_key(&share(i)) {
            " • shift then F share $80"
        } else {
            ""
        };
        g.players[i].say(
            g.tick,
            format!("{} / {}{note}", place.name, district(place.base())),
        );
    } else {
        g.changes.remove(&key);
        g.players[i].say(g.tick, "Nearest attraction");
    }
}
fn paid_key(i: usize, place: &Place) -> String {
    format!("places:{i}:paid:{}", place.name)
}
// Calendar starts at 05:50; credits renew at midnight, not on reconnect.
pub(crate) fn day(tick: u64) -> i32 {
    ((tick / 450 + 350) / 1440) as i32
}
fn work_key(i: usize) -> String {
    format!("places:{i}:work")
}
fn progress(g: &Game, i: usize, n: usize) -> i32 {
    let raw = g.changes.get(&work_key(i)).copied().unwrap_or_default();
    if raw / SHIFT == n as i32 {
        raw % SHIFT
    } else {
        0
    }
}

pub(crate) const STOCK: &str = "city/first-rise/stock";
pub(crate) const STALL: &str = "service/rooftop-market/setup";

pub(crate) fn bakery() -> Pos {
    TOUR[0].target()
}
pub(crate) fn market_roof() -> Pos {
    TOUR[1].target()
}
pub(crate) fn market_entrance() -> Pos {
    let b = TOUR[1].base();
    Pos::new(b.x, b.y, b.z - 11.)
}

// The contextual prompt precedes indoor E prompts. Apartment purchases still
// dispatch through free-roam invest, never through the food inventory.
pub fn breakfast(g: &Game, i: usize) -> Option<String> {
    apartments::prompt(g, i).or_else(|| counter(g, i))
}

fn counter(g: &Game, i: usize) -> Option<String> {
    let p = &g.players[i];
    if !p.job.is_empty() || p.car.is_some() || p.train.is_some() || !TOUR[0].near(p.pos) {
        return None;
    }
    let left = g.changes.get(STOCK).copied().unwrap_or_default();
    Some(if left > 0 {
        format!("First Rise • F breakfast $5 (+25 HP) • {left} left")
    } else {
        "First Rise • waiting for delivery".into()
    })
}

pub fn buy_breakfast(g: &mut Game, i: usize) -> bool {
    if counter(g, i).is_none() {
        return false;
    }
    let p = &mut g.players[i];
    let stock = g.changes.entry(STOCK.into()).or_default();
    let response = if *stock < 1 {
        "Sold out"
    } else if p.hp >= 100 {
        "Already at full health"
    } else if p.cash < 5 {
        "Breakfast costs $5"
    } else {
        *stock -= 1;
        p.cash -= 5;
        p.hp = (p.hp + 25).min(100);
        "Breakfast • +25 HP (max 100)"
    };
    p.say(g.tick, response);
    true
}

pub fn visit(g: &mut Game, i: usize) {
    crate::world::clear_panel(g, i);
    apartments::rest(g, i);
    let p = &g.players[i];
    let here = if p.car.is_none() && p.train.is_none() {
        TOUR.iter().enumerate().find(|(_, a)| a.near(p.pos))
    } else {
        None
    };
    let Some((n, a)) = here else {
        if !g.changes.is_empty() {
            g.changes.remove(&work_key(i));
        }
        return;
    };
    let paid = paid_key(i, a);
    if g.changes.get(&paid) == Some(&day(g.tick)) {
        g.changes.remove(&work_key(i));
        return;
    }
    let elapsed = progress(g, i, n) + 1;
    let (task, pay) = a.shift(g.tick);
    let pay = pay + dividend(g, i, n);
    let p = &mut g.players[i];
    if !p.visited.iter().any(|v| v == a.name) {
        p.visited.push(a.name.into());
        if p.until <= g.tick {
            p.say(g.tick, format!("Stamp: {} • stay 3s", a.name));
            p.until = g.tick + SHIFT as u64;
        }
    }
    if elapsed < SHIFT {
        // Encode the counter and partial shift together; moving to another
        // counter cannot carry progress across a teleport or respawn.
        g.changes.insert(work_key(i), n as i32 * SHIFT + elapsed);
        return;
    }
    g.changes.remove(&work_key(i));
    g.changes.insert(paid, day(g.tick));
    p.cash = p.cash.saturating_add(pay);
    if matches!(a.crown, Oven) && p.hp > 0 {
        p.hp = (p.hp + 15).min(100);
    }
    if p.until <= g.tick + 1 {
        p.say(g.tick, format!("{task} +${pay} • {}", a.name));
    }
}

pub fn guide(g: &Game, i: usize) -> String {
    let p = &g.players[i];
    let n = pin(g, i).unwrap_or_else(|| {
        TOUR.iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.target().dist(p.pos).total_cmp(&b.target().dist(p.pos)))
            .unwrap()
            .0
    });
    let a = &TOUR[n];
    let t = a.target();
    let name = a.name;
    if a.near(p.pos) {
        if p.car.is_some() || p.train.is_some() {
            return format!("{name}: on foot");
        }
        if g.changes.get(&paid_key(i, a)) == Some(&day(g.tick)) {
            return format!("{name} • stamped • L next");
        }
        let (task, pay) = a.shift(g.tick);
        let pay = pay + dividend(g, i, n);
        return format!(
            "{name}: {task} ${pay} • stay {}s",
            (SHIFT - progress(g, i, n) + 29) / 30
        );
    }
    let b = a.base();
    if matches!(a.crown, Oven | Observatory) && b.dist(p.pos) < 16. && (t.y - p.pos.y).abs() > 0.5 {
        if matches!(a.crown, Oven) {
            return format!("{name}: lift down to F1 • flats F2/F4 rear");
        }
        if (p.pos.x - b.x).abs() < 12. && (p.pos.z - b.z).abs() < 9. {
            return format!("{name}: east lift F{}, west stairs to roof", a.floors());
        }
    }
    let waypoint = if matches!(a.crown, Observatory) && (p.pos.y - t.y).abs() > 0.5 {
        Pos::new(b.x, b.y, b.z - 9.)
    } else {
        t
    };
    let dx = waypoint.x - p.pos.x;
    let dz = waypoint.z - p.pos.z;
    let angle = dx.atan2(dz) - p.yaw;
    let dir = if angle.cos() > 0.94 {
        "ahead"
    } else if angle.cos() < -0.94 {
        "behind"
    } else if angle.sin() > 0. {
        "right"
    } else {
        "left"
    };
    format!("{name} {:.0}m {dir} • L", dx.hypot(dz))
}

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    apartments::blocks(g, seat, out);
    let eye = g.players[seat].pos;
    let radius = if crate::world::inside(eye) {
        110.
    } else {
        160.
    };
    for a in &TOUR {
        let b = a.base();
        let range = eye.dist(b);
        if range > radius {
            continue;
        }
        let wet = rain_at(g.tick, b.x, b.z);
        let night = !(360..1140).contains(&minutes(g.tick));
        let lamp = if night {
            0xffdf80
        } else if wet {
            0x71ddff
        } else {
            0xfff2ce
        };
        let ink = 0x354356;
        let paint = a.paint;
        let mut add = |x: f32, y: f32, z: f32, w: f32, h: f32, d: f32, color| {
            out.push(Block::new(
                Pos::new(b.x + x, b.y + y + h / 2., b.z + z),
                w,
                h,
                d,
                color,
            ))
        };
        if range < 65. {
            // Cantilevered stripes above head height, outside the entrance hood.
            for j in 0..6 {
                add(
                    3.6 + j as f32,
                    2.65,
                    -10.1,
                    1.,
                    0.26,
                    if wet { 3.4 } else { 2.4 },
                    if j % 2 == 0 { paint } else { lamp },
                );
            }
            add(6., 0.9, -9.15, 5., 0.2, 0.26, ink);
            for j in 0..5 {
                add(
                    4. + j as f32,
                    1.1,
                    -9.15,
                    0.78,
                    0.45,
                    0.22,
                    if j % 2 == 0 { lamp } else { paint },
                );
            }
        }
        if range < 24. && matches!(a.crown, Oven | Observatory) {
            let y = a.target().y - b.y;
            if (eye.y - b.y - y).abs() < 5. {
                let oven = matches!(a.crown, Oven);
                let shelf = y + 1.;
                if !oven {
                    add(3., y + 0.6, -6.5, 1.8, 0.4, 1.4, ink);
                }
                for j in 0..3 {
                    let x = 2.42 + j as f32 * 0.58;
                    add(
                        x,
                        shelf,
                        -6.5,
                        0.56,
                        0.26,
                        0.95,
                        if oven {
                            0xcb783e
                        } else {
                            [0xec5536, 0x9ad341, 0xffae39][j]
                        },
                    );
                    add(x, shelf + 0.26, -6.5, 0.22, 0.08, 0.35, lamp);
                    add(
                        x,
                        y + 2.5,
                        -6.5,
                        0.64,
                        0.35,
                        1.5,
                        if j == 1 { lamp } else { paint },
                    );
                }
            }
        }
        // Keep the skyline on the front half of the roof, clear of rear HVAC.
        let roof = LEVEL * f32::from(a.floors());
        // The observatory sits on a raised canopy so the approach from the stairs stays open.
        let canopy = if matches!(a.crown, Observatory) {
            4.0
        } else {
            0.0
        };
        if canopy > 0. {
            // Hang the produce banners overhead, clear of walking and jumping.
            if g.changes.get(STALL) == Some(&day(g.tick)) && minutes(g.tick) < 1200 {
                for (x, color) in [(-3., 0xe45b34), (0., 0xffb831), (3., 0x76ba56)] {
                    add(x, roof + canopy - 0.45, -7.6, 2.9, 0.45, 0.1, color);
                }
            }
            for x in [-4.6, 4.6] {
                for z in [-7.6, 1.6] {
                    add(x, roof, z, 0.28, canopy, 0.28, ink);
                }
            }
        }
        let mut cap = |x, y, w, h, d, c| add(x, roof + canopy + y, -3., w, h, d, c);
        match a.crown {
            Oven => {
                for x in [-3., 3.] {
                    cap(x, 0., 2., 5., 2., paint);
                    cap(x, 5., 2.6, 0.7, 2.6, lamp);
                }
            }
            Observatory => {
                for j in 0..4 {
                    let w = 10. - j as f32 * 2.;
                    cap(
                        0.,
                        j as f32 * 1.4,
                        w,
                        1.4,
                        w,
                        if j == 1 { lamp } else { paint },
                    );
                }
                cap(0., 5.6, 0.5, 5., 0.5, ink);
                cap(0., 10.6, 1.3, 1.3, 1.3, lamp);
            }
            Shed => {
                for j in -3i32..=3 {
                    cap(
                        j as f32 * 2.,
                        0.,
                        2.,
                        6. - j.abs() as f32,
                        5.,
                        if j % 2 == 0 { paint } else { ink },
                    );
                }
            }
            Crane => {
                cap(-5., 0., 2., 12., 2., paint);
                cap(0., 10., 19., 1., 1., paint);
                cap(8., 5., 0.25, 5., 0.25, ink);
                cap(8., 4., 1., 1., 1., lamp);
            }
            Freight => {
                for (x, y, c) in [(-5., 0., ink), (5., 0., paint), (0., 3., lamp)] {
                    cap(x, y, 9.8, 3., 4., c);
                }
            }
            Pines => {
                for x in [-6., 0., 6.] {
                    let h = if x == 0. { 5. } else { 2. };
                    cap(x, 0., 1., h, 1., ink);
                    for j in 0..3 {
                        let w = 5. - j as f32 * 1.5;
                        cap(x, h + j as f32 * 1.8, w, 1.8, w, paint);
                    }
                }
            }
            Windmill => {
                cap(0., 0., 1., 9., 1., ink);
                for j in 0..4 {
                    let t = g.tick as f32 * 0.03 + j as f32 * std::f32::consts::FRAC_PI_2;
                    for k in 1..=5 {
                        let r = k as f32;
                        cap(
                            t.cos() * r,
                            8.5 + t.sin() * r,
                            1.1,
                            1.1,
                            1.,
                            if k == 5 { paint } else { lamp },
                        );
                    }
                }
            }
            Arcade => {
                for x in [-9., -3., 3., 9.] {
                    cap(x, 0., 2., 5., 3., paint);
                }
                cap(0., 5., 21., 1., 4., lamp);
            }
            Bridge => {
                for x in [-7., 7.] {
                    cap(x, 0., 3., 14., 4., paint);
                }
                cap(0., 8., 11., 2., 3., lamp);
            }
            Stadium => {
                for x in [-8., 8.] {
                    cap(x, 0., 0.6, 8., 0.6, ink);
                    cap(x, 8., 5., 3., 0.8, lamp);
                }
                cap(0., 0., 10., 4., 2., paint);
                for j in 0..5 {
                    cap(
                        -4. + j as f32 * 2.,
                        4.,
                        2.,
                        1.,
                        2.,
                        if j % 2 == 0 { ink } else { lamp },
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game(pos: Pos) -> Game {
        Game {
            players: vec![
                Player {
                    pos,
                    hp: 70,
                    ..Player::default()
                };
                2
            ],
            ..Game::default()
        }
    }
    fn stay(g: &mut Game, ticks: u64) {
        for _ in 0..ticks {
            visit(g, 0);
            g.tick += 1;
        }
    }
    #[test]
    fn tour_has_ten_walkable_stamps_and_daily_shifts() {
        let mut districts = std::collections::BTreeSet::new();
        let mut g = game(crate::world::spawn());
        for a in &TOUR {
            let t = a.target();
            assert!(districts.insert(district(t)), "{}", a.name);
            assert!(a.floors() >= 2);
            let approach = Pos::new(t.x, t.y, t.z - 2.);
            let end = crate::world::walk(approach, 0., 2., g.tick);
            assert!(a.near(end), "{}: {end:?}", a.name);
            g.players[0].pos = end;
            let mut out = Vec::new();
            blocks(&g, 0, &mut out);
            assert!(
                out.iter()
                    .any(|block| block.pos.y > a.base().y + LEVEL * f32::from(a.floors()))
            );
            let cash = g.players[0].cash;
            stay(&mut g, 90);
            assert!(g.players[0].cash > cash);
            let paid = g.players[0].cash;
            stay(&mut g, 90);
            assert_eq!(g.players[0].cash, paid);
        }
        assert_eq!(g.players[0].visited.len(), 10);
        assert_eq!(g.players[0].hp, 85);
        assert!(g.players[1].visited.is_empty());
    }
    #[test]
    fn pin_is_seat_local_and_does_not_take_a_job_slot() {
        let mut g = game(TOUR[2].target());
        let goal = Some(crate::world::spawn());
        g.players[0].goal = goal;
        g.players[0].job = "relay".into();
        for a in &TOUR {
            select(&mut g, 0);
            assert!(guide(&g, 0).contains(a.name));
            assert!(guide(&g, 1).contains(TOUR[2].name));
        }
        select(&mut g, 0);
        assert_eq!(guide(&g, 0), guide(&g, 1));
        assert_eq!(g.players[0].goal, goal);
        assert_eq!(g.players[0].job, "relay");
    }
    #[test]
    fn street_below_market_and_interrupted_work_do_not_pay() {
        let a = &TOUR[1];
        let mut g = game(a.target());
        g.players[0].pos.y = a.base().y;
        stay(&mut g, 90);
        assert!(g.players[0].visited.is_empty());
        g.players[0].pos = a.target();
        stay(&mut g, 89);
        g.players[0].train = Some(0);
        stay(&mut g, 1);
        g.players[0].train = None;
        stay(&mut g, 89);
        assert_eq!(g.players[0].cash, 0);
        stay(&mut g, 1);
        let paid = g.players[0].cash;
        assert!(paid > 0);
        g.tick += 450 * 1440;
        stay(&mut g, 90);
        assert!(g.players[0].cash > paid);
        assert_eq!(g.players[0].visited.len(), 1);
    }
    #[test]
    fn counter_offers_follow_clock_and_local_front() {
        let a = &TOUR[0];
        assert_eq!(a.shift(0), ("Start the ovens", 19));
        assert_eq!(a.shift(2000), ("Pack hot rolls", 21));
        assert_eq!(a.shift(5000), ("Score loaves", 15));
    }
}
