//! The wind atlas. Each lookout has a brass sight pointing down the view.
//! Take a rubbing in any weather; catch the moving rain line for a foil print.
use super::*;
use crate::env;
use std::f32::consts::FRAC_PI_4;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
struct Sight {
    name: &'static str,
    print: &'static str,
    x: f32,
    z: f32,
    direction: usize,
}

// Save layout: consecutive trios of ordinary prints, then their foils at +9.
const SETS: [&str; 3] = ["Garden birds", "Salt shells", "Cloud stones"];
const SIGHTS: [Sight; 9] = [
    Sight {
        name: "Common Sunset",
        print: "Wren",
        x: 80.,
        z: 456.,
        direction: 5,
    },
    Sight {
        name: "Lantern Saddle",
        print: "Kite",
        x: 480.,
        z: 704.,
        direction: 5,
    },
    Sight {
        name: "Fern Fan",
        print: "Thrush",
        x: 1200.,
        z: 560.,
        direction: 6,
    },
    Sight {
        name: "Whistling Dune",
        print: "Conch",
        x: -2160.,
        z: -520.,
        direction: 3,
    },
    Sight {
        name: "Cape Horn",
        print: "Cowrie",
        x: -4320.,
        z: -1840.,
        direction: 1,
    },
    Sight {
        name: "Stonecut Spit",
        print: "Nautilus",
        x: 4640.,
        z: 688.,
        direction: 3,
    },
    Sight {
        name: "Split Cirque",
        print: "Opal",
        x: -3840.,
        z: 2320.,
        direction: 6,
    },
    Sight {
        name: "East Horn",
        print: "Jade",
        x: 120.,
        z: 2880.,
        direction: 3,
    },
    Sight {
        name: "Sunrise Lip",
        print: "Amber",
        x: 3440.,
        z: 2720.,
        direction: 2,
    },
];
const REACH: f32 = 2.2;
const FOIL: usize = SIGHTS.len();
const ALL: i32 = (1 << (FOIL * 2)) - 1;

impl Sight {
    fn foot(self) -> Pos {
        Pos::new(self.x, height(self.x, self.z), self.z)
    }

    fn yaw(self) -> f32 {
        self.direction as f32 * FRAC_PI_4
    }

    fn event(self) -> &'static str {
        if self.direction > 4 {
            "First veil"
        } else {
            "Silver wake"
        }
    }

    // Sample the same deterministic weather as the server, not the camera.
    // West: a curtain on the horizon before the first drops here. East:
    // the same curtain leaving a mirror of wet ground behind it.
    fn rare(self, tick: u64) -> bool {
        let (dx, dz) = self.yaw().sin_cos();
        !env::rain_at(tick, self.x, self.z)
            && env::rain_at(tick, self.x + 360. * dx, self.z + 360. * dz)
            && (self.direction > 4 || env::wet(tick, self.x, self.z) >= 0.8)
    }

    fn forecast(self, tick: u64) -> String {
        // Five-second samples fit even the shortest diagonal crossing.
        let next = (1..=180)
            .map(|n| tick.saturating_add(n * 150))
            .find(|&t| self.rare(t));
        next.map_or_else(
            || self.event().into(),
            |t| format!("{} ~{}", self.event(), env::clock(t)),
        )
    }
}

fn key(i: usize) -> String {
    format!("places:{i}:errand:wind-atlas")
}

fn album(g: &Game, i: usize) -> i32 {
    g.changes.get(&key(i)).copied().unwrap_or_default() & ALL
}

struct Visit {
    n: usize,
    distance: f32,
    aligned: bool,
    book: i32,
    fresh: i32,
}

fn visit(g: &Game, i: usize) -> Option<Visit> {
    let p = g.players.get(i)?;
    let (n, &s) = SIGHTS
        .iter()
        .enumerate()
        .find(|(_, s)| (s.x - p.pos.x).abs() <= 60. && (s.z - p.pos.z).abs() <= 60.)?;
    let distance = (s.x - p.pos.x).hypot(s.z - p.pos.z);
    if distance > 60. || p.hp <= 0 || p.car.is_some() || p.train.is_some()
        || p.gait.airborne || p.perched || nearby(p.pos).is_some() || action(g, i).is_some()
        || (p.pos.y - height(p.pos.x, p.pos.z)).abs() > 0.35
        // Vehicle entry is dispatched *after* world interactions.
        || g.cars.iter().any(|c| p.pos.dist(c.pos) <= 5.5 && (p.pos.y - c.pos.y).abs() < 4.)
    {
        return None;
    }
    let book = album(g, i);
    let available = (1 << n) | if s.rare(g.tick) { 1 << (FOIL + n) } else { 0 };
    Some(Visit {
        n,
        distance,
        aligned: (p.yaw - s.yaw()).cos() >= 0.91,
        book,
        fresh: available & !book,
    })
}

fn trail(book: i32, n: usize) -> String {
    // Point to an unvisited view first, then help finish the foil edition.
    for layer in [0, FOIL] {
        for step in 1..=SIGHTS.len() {
            let k = (n + step) % SIGHTS.len();
            if book & (1 << (layer + k)) == 0 {
                if k == n {
                    return format!("{} here", SIGHTS[n].event());
                }
                let s = SIGHTS[k];
                let from = SIGHTS[n];
                let a = Pos::new(from.x, 0., from.z);
                let b = Pos::new(s.x, 0., s.z);
                return format!(
                    "{} {}{:.0}m ({},{})",
                    s.name,
                    bearing(a, b),
                    a.dist(b),
                    s.x,
                    s.z
                );
            }
        }
    }
    "Wind atlas complete!".into()
}

pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    let v = visit(g, i)?;
    let p = &g.players[i];
    let s = SIGHTS[v.n];
    if v.distance > REACH {
        if !p.job.is_empty() || v.book & (1 << (FOIL + v.n)) != 0 {
            return None;
        }
        return Some(format!(
            "Brass sight • {} {}{:.0}m",
            s.name,
            bearing(p.pos, s.foot()),
            v.distance
        ));
    }
    let dir = COMPASS[s.direction];
    if v.fresh == 0 {
        // Look down the sight for the weather table, turn away for the map.
        return Some(if v.aligned && v.book & (1 << (FOIL + v.n)) == 0 {
            format!("{} • {} • turn for map", s.name, s.forecast(g.tick))
        } else {
            format!(
                "Atlas {}/18 • {} • face {dir}",
                v.book.count_ones(),
                trail(v.book, v.n)
            )
        });
    }
    let label = if v.fresh >> FOIL != 0 {
        s.event()
    } else {
        s.print
    };
    Some(if v.aligned {
        let (reward, _) = reward(&v);
        format!("E Print {label} • {} • ${reward}", s.name)
    } else {
        let turn = if (s.yaw() - p.yaw).sin() > 0. {
            "right"
        } else {
            "left"
        };
        format!("{} • turn {turn} to {dir} • {label}", s.name)
    })
}

fn reward(v: &Visit) -> (i32, String) {
    let book = v.book | v.fresh;
    let s = SIGHTS[v.n];
    let set = v.n / 3;
    let mut pay = 0;
    let mut receipt = String::new();
    for (layer, price, bonus) in [(0, 15, 60), (FOIL, 40, 120)] {
        if v.fresh & (1 << (layer + v.n)) != 0 {
            let count = ((book >> (layer + set * 3)) & 7).count_ones();
            pay += price;
            if count == 3 {
                pay += bonus;
            }
            let label = if layer == 0 { s.print } else { s.event() };
            receipt.push_str(&format!("{label} {count}/3 • "));
        }
    }
    if book == ALL {
        pay += 250;
    }
    (pay, format!("{receipt}{} +${pay}", SETS[set]))
}

pub(super) fn interact(g: &mut Game, i: usize) -> bool {
    let Some(v) = visit(g, i).filter(|v| v.distance <= REACH && v.aligned && v.fresh != 0) else {
        return false;
    };
    let (pay, receipt) = reward(&v);
    g.changes.insert(key(i), v.book | v.fresh);
    let p = &mut g.players[i];
    p.cash = p.cash.saturating_add(pay);
    p.say(g.tick, receipt);
    true
}

pub(super) fn emit(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let eye = g.players[seat].pos;
    for (n, s) in SIGHTS.iter().copied().enumerate() {
        if (eye.x - s.x).hypot(eye.z - s.z) > 150. {
            continue;
        }
        let foot = s.foot();
        let book = album(g, seat);
        let foil = book & (1 << (FOIL + n)) != 0;
        let live = !foil && s.rare(g.tick);
        let ink = if live {
            0x70faff
        } else if foil {
            0xbba5ef
        } else if book & (1 << n) != 0 {
            0x659c91
        } else {
            0xff973c
        };
        let brass = 0xffda84;
        let phase = (g.tick % 120) as f32 * std::f32::consts::TAU / 120.;
        let mut part = |x, y, z, w, h, d, color, roll| {
            // Roll the piece about its own centre, not about the post's foot.
            let mut block = Block::part(
                foot,
                Pos::new(x, y, z),
                Pos::new(w, h, d),
                color,
                s.yaw(),
                0.,
                0.,
            );
            block.roll = roll;
            out.push(block);
        };
        // A hollow diamond with a pointing needle. Keep the middle open
        // at eye level; the three inlaid studs track this seat's edition.
        part(0., 0.45, 0., 0.14, 1.55, 0.14, 0x28505a, 0.);
        part(0., 1.1, 0., 0.86, 0.16, 0.2, 0x493e39, 0.);
        for k in 0..3 {
            let bit = n / 3 * 3 + k + if live || foil { FOIL } else { 0 };
            let color = if book & (1 << bit) != 0 {
                brass
            } else {
                0x142634
            };
            part((k as f32 - 1.) * 0.26, 1.1, 0., 0.12, 0.12, 0.23, color, 0.);
        }
        for sign in [-1., 1.] {
            for side in [-1., 1.] {
                part(
                    side * 0.29,
                    1.78 + sign * 0.29,
                    0.,
                    0.84,
                    0.075,
                    0.1,
                    brass,
                    -side * sign * FRAC_PI_4,
                );
            }
        }
        part(0., 1.23, 0.36, 0.08, 0.08, 1.1, ink, 0.);
        part(0., 1.23, 0.94, 0.14, 0.14, 0.14, ink, FRAC_PI_4);
        let y = 2.75 + phase.sin() * 0.12;
        part(0., y, 0., 0.38, 0.38, 0.34, ink, FRAC_PI_4);
        if live {
            // Moving glints trace the rain line across the brass sight.
            for k in 0..6 {
                let a = phase + k as f32 * std::f32::consts::TAU / 6.;
                part(
                    a.cos() * 0.78,
                    y + a.sin() * 0.22,
                    a.sin() * 0.78,
                    0.1,
                    0.3,
                    0.1,
                    ink,
                    0.,
                );
            }
        }
    }
}
