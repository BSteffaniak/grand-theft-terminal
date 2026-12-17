//! Rear suites above First Rise. The deed belongs to the address, not the
//! current respawn point. service/ is visible to visitors in network snapshots.
use super::LEVEL;
use crate::model::{Block, Game, Player, Pos};

#[derive(Clone, Copy)]
struct Flat {
    floor: u8,
    price: i32,
    color: u32,
    deed: &'static str,
    quilt: &'static str,
    art: &'static str,
}

const FLATS: [Flat; 2] = [
    Flat {
        floor: 2,
        price: 750,
        color: 0xe27949,
        deed: "service/first-rise/f2/owner",
        quilt: "service/first-rise/f2/quilt",
        art: "service/first-rise/f2/print",
    },
    Flat {
        floor: 4,
        price: 950,
        color: 0x6783d9,
        deed: "service/first-rise/f4/owner",
        quilt: "service/first-rise/f4/quilt",
        art: "service/first-rise/f4/print",
    },
];

impl Flat {
    fn home(self) -> Pos {
        Pos::new(24., f32::from(self.floor - 1) * LEVEL, 33.)
    }
    fn owner(self, g: &Game) -> Option<i32> {
        g.changes.get(self.deed).copied()
    }
    fn recovery(self, g: &Game) -> i32 {
        if g.changes.contains_key(self.quilt) {
            18
        } else {
            6
        }
    }
}

// Separate activity points so a repeated deed press never buys furniture.
#[derive(Clone, Copy, PartialEq)]
enum Spot {
    Entry,
    Bed,
    Desk,
}

fn here(p: &Player) -> Option<(Flat, Spot)> {
    if p.hp <= 0
        || p.heat != 0
        || p.car.is_some()
        || p.train.is_some()
        || p.perched
        || p.gait.airborne
    {
        return None;
    }
    let q = p.pos;
    let spot = if (q.x - 24.).abs() < 1. && (29.4..31.8).contains(&q.z) {
        Spot::Entry
    } else if (32.35..33.5).contains(&q.z) && (24.6..27.95).contains(&q.x) {
        Spot::Bed
    } else if (32.4..35.7).contains(&q.z) && (21.1..23.4).contains(&q.x) {
        Spot::Desk
    } else {
        return None;
    };
    FLATS
        .into_iter()
        .find(|a| (q.y - a.home().y).abs() < 0.2)
        .map(|a| (a, spot))
}

// Preserve a pre-existing street deed while another home is selected. Store
// exact coordinates in the existing private, integer-valued save namespace.
fn street_key(i: usize, axis: char) -> String {
    format!("places:{i}:flat:{axis}")
}
fn street(g: &Game, i: usize) -> Option<Pos> {
    let read = |axis| {
        g.changes
            .get(&street_key(i, axis))
            .map(|&v| f32::from_bits(v as u32))
    };
    let q = Pos::new(read('x')?, read('y')?, read('z')?);
    (q.x.abs() <= 5000. && q.z.abs() <= 4000. && q.y.abs() <= 10000.).then_some(q)
}

enum Action {
    Buy,
    Select(Pos),
    Decor(&'static str, &'static str, i32),
    Info(String),
}

fn offer(g: &Game, i: usize) -> Option<(Flat, Action)> {
    let p = &g.players[i];
    if !p.job.is_empty() {
        return None;
    }
    let (a, spot) = here(p)?;
    let action = match a.owner(g) {
        None if spot == Spot::Entry => Action::Buy,
        None => Action::Info("For sale • F at entry".into()),
        Some(owner) if owner != i as i32 => Action::Info(format!(
            "P{} flat • paired crew may rest",
            owner.saturating_add(1)
        )),
        _ => match spot {
            Spot::Entry if p.home != Some(a.home()) => Action::Select(a.home()),
            Spot::Entry => street(g, i).map_or_else(
                || Action::Info("Home • H rest • upgrades at bed & desk".into()),
                Action::Select,
            ),
            Spot::Bed if !g.changes.contains_key(a.quilt) => {
                Action::Decor(a.quilt, "quilt (3x rest)", 120)
            }
            Spot::Desk if !g.changes.contains_key(a.art) => {
                Action::Decor(a.art, "harbour print", 65)
            }
            _ => Action::Info(format!("Furnished • bedside +{} HP/s", a.recovery(g))),
        },
    };
    Some((a, action))
}

pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    let (a, action) = offer(g, i)?;
    let text = match action {
        Action::Buy => format!("F buy ${} + set home", a.price),
        Action::Select(q) if q == a.home() => "F set home".into(),
        Action::Select(_) => "F restore old home • bed & desk upgrades".into(),
        Action::Decor(_, name, cost) => format!("F {name} ${cost}"),
        Action::Info(text) => text,
    };
    Some(format!("F{} flat • {text} • E lights", a.floor))
}

pub(super) fn interact(g: &mut Game, i: usize) -> bool {
    let Some((a, action)) = offer(g, i) else {
        return false;
    };
    let p = &mut g.players[i];
    let message = match action {
        Action::Buy if p.cash < a.price => format!("Flat costs ${}", a.price),
        Action::Buy => {
            if let Some(q) = p.home
                && !FLATS
                    .iter()
                    .any(|f| f.home() == q && g.changes.get(f.deed) == Some(&(i as i32)))
            {
                for (axis, value) in [('x', q.x), ('y', q.y), ('z', q.z)] {
                    g.changes
                        .insert(street_key(i, axis), value.to_bits() as i32);
                }
            }
            p.cash -= a.price;
            g.changes.insert(a.deed.into(), i as i32);
            p.home = Some(a.home());
            format!("F{} bought • H rest • F at bed & desk", a.floor)
        }
        Action::Select(q) => {
            p.home = Some(q);
            if q == a.home() {
                format!("Home set • First Rise F{}", a.floor)
            } else {
                "Previous home restored".into()
            }
        }
        Action::Decor(_, name, cost) if p.cash < cost => format!("{name} costs ${cost}"),
        Action::Decor(key, name, cost) => {
            p.cash -= cost;
            g.changes.insert(key.into(), 1);
            format!("Installed {name} • -${cost}")
        }
        Action::Info(_) => return false,
    };
    p.say(g.tick, message);
    true
}

// Pairing is voluntary and revocable. Mirror jobs::crew's mutual link check
// on the host; guests never receive the deed, rent, or a respawn change.
pub(super) fn rest(g: &mut Game, i: usize) {
    let p = &g.players[i];
    if !g.tick.is_multiple_of(30) || p.hp >= 100 || p.moving || p.job == "Duel" {
        return;
    }
    let Some((a, Spot::Bed)) = here(p) else {
        return;
    };
    let Some(owner) = a.owner(g) else { return };
    if owner as usize >= g.players.len() {
        return;
    }
    if owner != i as i32
        && !(g.changes.get(&format!("jobs:{i}:partner")) == Some(&owner)
            && g.changes.get(&format!("jobs:{owner}:partner")) == Some(&(i as i32)))
    {
        return;
    }
    g.players[i].hp = (p.hp + a.recovery(g)).min(100);
}

pub(super) fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let eye = g.players[seat].pos;
    for a in FLATS {
        let home = a.home();
        if (home.y - eye.y).abs() > 2. || home.dist(eye) > 24. {
            continue;
        }
        // Local offsets match world::interiors::historic_bay. Flush finishes
        // leave the narrow washroom and sleeping alcove approaches intact.
        let mut add = |x: f32, y, z: f32, w, h, d, color| {
            out.push(Block::new(
                Pos::new(24. + x, home.y + y, 27. + z),
                w,
                h,
                d,
                color,
            ))
        };
        let color = match a.owner(g) {
            None => 0xffca54,
            Some(s) if s == seat as i32 => 0x55ffbf,
            _ => 0x8696af,
        };
        add(-2., 1.55, 1.89, 0.85, 0.46, 0.05, color);
        add(0., 0.026, 3.55, 1.65, 0.04, 1.2, color);
        if g.changes.contains_key(a.quilt) {
            add(3.12, 0.69, 6.85, 1.65, 0.09, 1.36, a.color);
            for z in [6.42, 7.28] {
                add(3.12, 0.742, z, 1.64, 0.02, 0.065, 0xffdfac);
            }
        }
        if g.changes.contains_key(a.art) {
            add(-2.38, 1.78, 5.1, 1.86, 1.2, 0.07, 0x543631);
            add(-2.38, 1.78, 5.15, 1.7, 1.04, 0.04, a.color);
            add(-2.04, 1.94, 5.19, 0.36, 0.36, 0.04, 0xffdf87);
            add(-2.38, 1.46, 5.19, 1.7, 0.4, 0.04, 0x235167);
            for (x, w) in [(-2.85, 0.55), (-2.14, 0.3)] {
                add(x, 1.68, 5.23, w, 0.09, 0.04, 0xffebcf);
            }
        }
    }
}

#[cfg(test)]
mod tests;
