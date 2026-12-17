//! Public forecourts. Districts do not own the bakery courier, station passengers,
//! indoor room rosters or bus queues. A visit is a reservation, not a render spawn.
use crate::{
    env,
    model::{Block, Game, Pos, Shape},
    people, transit, world,
};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::LazyLock;
mod approaches;
mod errands;
mod life;
mod reaction;
pub(crate) use reaction::look;
#[cfg(test)]
mod tests;
mod turns;
mod view;
mod walks;
use Kind::*;
use life::{Program, Visit};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
enum Kind {
    Rise,
    Lantern,
    Guild,
    Marble,
    Italy,
    Exchange,
    Campus,
    Works,
    Garden,
    Divide,
    School,
    Workshop,
    Arcade,
}

#[derive(Clone, Copy, Debug)]
struct Site {
    kind: Kind,
    name: &'static str,
    door: Pos,
    yaw: f32,
    paint: u32,
}
fn ground(x: f32, z: f32) -> Pos {
    Pos::new(x, world::height(x, z), z)
}
impl Site {
    // x runs along the facade. Positive d is *out* toward the street.
    fn point(self, x: f32, d: f32) -> Pos {
        let (s, c) = self.yaw.sin_cos();
        ground(self.door.x + c * x - s * d, self.door.z - s * x - c * d)
    }
    fn distance(self, p: Pos) -> f32 {
        let reach = if self.kind == Rise { 40. } else { 0. };
        (self.door.x + reach - p.x).hypot(self.door.z - p.z) - reach
    }
    fn nearby(self, p: Pos) -> bool {
        (self.door.y - p.y).abs() < 2.
            && self.door.dist(p) < 17.
            && self.point(0., 3.).dist(p) < 13.
    }
}

// The same metre survey used by settlement, including its yaw convention. The
// three smaller terraces use actual verge runs, never a district centroid as a door.
const LANDMARKS: [(f32, f32, f32, f32, f32, i32); 6] = include!("../data/landmark-sites.in");
static SITES: LazyLock<Vec<Site>> = LazyLock::new(|| {
    let mut sites = Vec::new();
    for (kind, name, index, paint) in [
        (Works, "Northlight Works", 1, 0xe89039),
        (Guild, "Tide Guildhall", 2, 0x9a5443),
        (Lantern, "Lantern Court", 3, 0xc43832),
        (Exchange, "Tidal Crown", 0, 0x498498),
        (Campus, "Estuary Conservatory", 4, 0x477a58),
        (Divide, "Overlook Hotel", 5, 0x8c5441),
    ] {
        let (x, z, yaw, width, depth, _) = LANDMARKS[index];
        // Overlook's lobby is offset along the facade (world::plan).
        let entry = if kind == Divide { -0.12 * width } else { 0. };
        let door = ground(
            x + yaw.cos() * entry - yaw.sin() * depth * 0.5,
            z - yaw.sin() * entry - yaw.cos() * depth * 0.5,
        );
        sites.push(Site {
            kind,
            name,
            door,
            yaw,
            paint,
        });
    }
    let bakery = crate::places::bakery();
    let market = crate::places::market_entrance();
    sites.push(Site {
        kind: Arcade,
        name: "Market arcade",
        door: ground(market.x, market.z + 2.),
        yaw: 0.,
        paint: 0xb75e75,
    });
    for (kind, name, x, paint) in [
        (Rise, "First Rise", bakery.x, 0xd67b38),
        (School, "School Row", 584., 0x347984),
        (Workshop, "Boxcar Row", -2856., 0x87523d),
    ] {
        sites.push(Site {
            kind,
            name,
            door: ground(x, 18.),
            yaw: 0.,
            paint,
        });
    }
    for (kind, name, x, z, paint) in [
        (Marble, "Marble Arch", 585., -245., 0x326993),
        (Italy, "Little Italy", 105., 362., 0xb95334),
        (Garden, "Garden Belt", -925., 515., 0x578542),
    ] {
        if let Some(site) = verge(kind, name, x, z, paint) {
            sites.push(site);
        }
    }
    sites
});

fn verge(kind: Kind, name: &'static str, x: f32, z: f32, paint: u32) -> Option<Site> {
    let mut candidates = Vec::new();
    for (_, road) in world::road_routes() {
        for pair in road.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let dist = (a.x - x).hypot(a.z - z);
            if dist > 135. || a.dist(b) < 0.01 {
                continue;
            }
            let angle = (a.x - b.x).atan2(a.z - b.z) + FRAC_PI_2;
            // Set back the six-metre court beyond the widest street
            // section. Try a deeper alignment when the road bends inward.
            for (setback, yaw) in [
                (19., angle),
                (19., angle + PI),
                (22., angle),
                (22., angle + PI),
            ] {
                candidates.push((
                    dist + setback - 19.,
                    Site {
                        kind,
                        name,
                        door: Pos::new(a.x + setback * yaw.sin(), 0., a.z + setback * yaw.cos()),
                        yaw,
                        paint,
                    },
                ));
            }
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut field_edge = None;
    for (distance, mut site) in candidates {
        // Don't displace a neighborhood court to a different district or
        // scan the entire quarter looking for a drop on a rural lane.
        if field_edge.is_some() && distance > 65. {
            break;
        }
        site.door = site.point(0., 0.);
        if (-9..=9).all(|i| {
            (0..=6).all(|d| {
                let p = site.point(i as f32, d as f32);
                (p.y - site.door.y).abs() < 1.
                    && world::road_distance(p.x, p.z) > 12.
                    && !world::solid(p)
                    && !transit::trench(p.x, p.z)
            })
        }) {
            match approaches::walk_in(site) {
                Some(true) => return Some(site),
                Some(false) if field_edge.is_none() => field_edge = Some(site),
                _ => (),
            }
        }
    }
    // A rural court can be reached along the field, not across a ditch.
    field_edge
}

pub fn advance(g: &mut Game) {
    reaction::advance(g);
    life::dispatch(g);
    errands::advance(g);
    walks::advance(g);
}

pub fn prompt(g: &Game, i: usize) -> Option<String> {
    let player = g.players.get(i)?;
    if player.car.is_some() || player.train.is_some() {
        return None;
    }
    let Some(&site) = SITES.iter().find(|s| s.nearby(player.pos)) else {
        return walks::hint(g, i);
    };
    let program = Program::new(g, site);
    if world::inside(player.pos) {
        return (site.kind == Workshop)
            .then(|| errands::hint(g, i, &program))
            .flatten();
    }
    let group = program.count();
    let weather = if program.raining() && group > 0 {
        " · rain shelter"
    } else {
        ""
    };
    let cue = if site.kind == Lantern && program.activity() == life::Activity::Closed {
        crate::buses::board(g.tick, player.pos)
    } else {
        program.cue()
    };
    let watch = reaction::cue(program.watch);
    if let Some(task) = errands::hint(g, i, &program) {
        return Some(format!("{task} · {} · {cue}{watch}", site.name));
    }
    let mut text = format!(
        "{} · {} · {} outside{weather}{watch}",
        site.name, cue, group
    );
    if let Some(walk) = walks::hint(g, i) {
        text.push_str(" · ");
        text.push_str(&walk);
    }
    Some(text)
}

// world::view draws the original station-row front leaf before the crowds.
// Slide just that leaf into its pocket, never a jamb, upper floor, locked
// utility door or wall. Multiple approaches may request the same opening.
pub(crate) fn approach(out: &mut [Block], eye: Pos, door: Pos, feet: Pos) -> bool {
    // Beyond the room LOD the whole ground floor is one sealed mass.
    // Occlude the last step instead of drawing limbs through that proxy.
    let center = Pos::new(door.x, door.y, door.z + 9.);
    if eye.dist(center) >= 24. || (eye.y - door.y).abs() >= 5.4 {
        return feet.z < door.z - 0.4;
    }
    if (feet.y - door.y).abs() >= 1.
        || (feet.x - door.x).abs() >= 1.2
        || (feet.z - door.z).abs() >= 2.5
    {
        return true;
    }
    if let Some(leaf) = out.iter_mut().find(|b| {
        b.size == Pos::new(3., 2.7, 0.1)
            && b.color == 0x405064
            && b.pos.dist(door) < 0.01
            && (b.pos.y - door.y - 1.35).abs() < 0.01
    }) {
        leaf.pos.x += 3.;
    }
    true
}

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let Some(player) = g.players.get(seat) else {
        return;
    };
    let eye = player.pos;
    reaction::draw(g, eye, out);
    approaches::country(eye, out);
    turns::draw(eye, out);
    walks::draw(g, seat, out);
    for &site in SITES.iter() {
        let distance = site.distance(eye);
        if distance > 140. || (eye.y - site.door.y).abs() > 85. {
            continue;
        }
        let program = Program::new(g, site);
        if site.door.dist(eye) < 115. {
            view::street(&program, eye, out);
            if distance < 40. {
                errands::draw(g, seat, &program, out);
            }
        }
        if distance < 76. {
            program.visitors(|mut visit| {
                if !visit.seated
                    && let Some(yaw) = look(g, visit.p)
                    && !world::inside(visit.p)
                {
                    visit.yaw = yaw;
                    visit.performs = false;
                }
                view::actor(&program, visit, eye, out)
            });
            if let Some(visit) = program.indoor() {
                view::actor(&program, visit, eye, out);
            }
        }
    }
}
