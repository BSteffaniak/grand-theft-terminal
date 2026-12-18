//! Lifeboat stations. A berth, its practice wake and the dive buoy share
//! one local frame, so that sailing straight out always leads to the wreck.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Bay {
    pub name: &'static str,
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
    pub wreck: &'static str,
}
pub(super) const BAYS: [Bay; 3] = [
    Bay {
        name: "Sunhaven East",
        x: 5241.,
        z: -6500.,
        yaw: FRAC_PI_2,
        wreck: "Amber Star",
    },
    Bay {
        name: "South Sound",
        x: 3200.,
        z: -8383.,
        yaw: PI,
        wreck: "Petrel",
    },
    // Append only: boat keys and discovery bits are persistent. Facing
    // south from North Quay (199,199) across the fairway into Lock Cut.
    Bay {
        name: "North Quay",
        x: 3188.,
        z: -6728.,
        yaw: PI,
        wreck: "Bell Tender",
    },
];
impl Bay {
    pub fn point(self, side: f32, out: f32) -> Pos {
        let d = Pos::new(side, 0., out).rotated(self.yaw, 0., 0.);
        Pos::new(self.x + d.x, 0., self.z + d.z)
    }
    pub fn buoy(self) -> Pos {
        self.point(0., 185.)
    }
    pub fn cache(self) -> Pos {
        let p = self.buoy();
        Pos {
            y: world::height(p.x, p.z) + 0.6,
            ..p
        }
    }
    pub fn crest(self) -> Pos {
        self.point(0., 85.)
    }
}

fn log(i: usize) -> String {
    format!("service/marine/log/{i}")
}
fn found(g: &Game, i: usize) -> i32 {
    g.changes.get(&log(i)).copied().unwrap_or_default()
}
fn bearing(p: Pos, q: Pos) -> String {
    let sector = ((q.x - p.x).atan2(q.z - p.z) * 4. / PI).round() as i32;
    let dir = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][sector.rem_euclid(8) as usize];
    format!("{dir} {:.0}m", p.dist(q))
}

pub(super) fn course(g: &Game, i: usize) -> String {
    let p = g.players[i].pos;
    if level(p).is_some_and(|surface| surface > 0.) {
        return format!(
            "Redstone River · {:.1}m to bed",
            p.y - world::height(p.x, p.z)
        );
    }
    let mask = found(g, i);
    let nearest = BAYS
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| p.dist(a.buoy()).total_cmp(&p.dist(b.buoy())))
        .unwrap();
    let (n, b) = nearest;
    if mask & (1 << n) == 0 {
        format!("{} {}", b.wreck, bearing(p, b.buoy()))
    } else {
        format!(
            "Log {}/{} · {} {}",
            mask.count_ones(),
            BAYS.len(),
            b.name,
            bearing(p, b.point(0., 0.))
        )
    }
}

#[derive(Clone, Copy)]
enum Offer {
    Dive(usize),
    Launch(Boat),
    Berth(Boat),
}
fn offer(g: &Game, i: usize) -> Option<Offer> {
    let p = g.players[i].pos;
    for (n, b) in BAYS.iter().enumerate() {
        if p.dist(b.buoy()) < 4. && p.y < -1.6 && found(g, i) & (1 << n) == 0 {
            return Some(Offer::Dive(n));
        }
    }
    for boat in Boat::all() {
        if p.dist(boat.dock()) < 3. && (p.y - boat.dock().y).abs() <= 1.8 {
            return Some(Offer::Berth(boat));
        }
    }
    if (p.y - level(p)?).abs() > 1.8 {
        return None;
    }
    Boat::all()
        .filter(|b| b.owner(g).is_none() && !b.stored(g) && p.dist(b.pose(g).0) < 3.5)
        .min_by(|a, b| p.dist(a.pose(g).0).total_cmp(&p.dist(b.pose(g).0)))
        .map(Offer::Launch)
}
pub(super) fn hint(g: &Game, i: usize) -> Option<String> {
    let p = g.players[i].pos;
    match offer(g, i) {
        Some(Offer::Dive(n)) => {
            let b = BAYS[n];
            let down = p.y - b.cache().y;
            Some(if down.abs() < 1.5 && p.y < -1.6 {
                format!("E recover {} ship's log", b.wreck)
            } else {
                format!("{} · hold Space to dive {:.1}m", b.wreck, down.max(0.))
            })
        }
        Some(Offer::Berth(b)) if b.owner(g).is_some() => {
            Some(format!("{} · {} in use", b.bay().name, b.name()))
        }
        Some(Offer::Berth(b)) => Some(format!(
            "{} · E launch {} · F {}",
            b.bay().name,
            b.name(),
            if b.stored(g) { "retrieve" } else { "store" }
        )),
        Some(Offer::Launch(b)) => Some(format!("E board {} · hold Space to dive", b.name())),
        None => {
            if immersed(&g.players[i]) {
                return None;
            }
            let b = BAYS.iter().find(|b| p.dist(b.point(0., 0.)) < 65.)?;
            Some(format!(
                "{} · jet ski {} · sailboat {}",
                b.name,
                bearing(p, b.point(0., 0.)),
                bearing(p, b.point(12., 0.))
            ))
        }
    }
}
pub(super) fn interact(g: &mut Game, i: usize, key: char) -> bool {
    match offer(g, i) {
        Some(Offer::Dive(n)) if key == 'e' => {
            let b = BAYS[n];
            let p = g.players[i].pos;
            if (p.y - b.cache().y).abs() >= 1.5 || p.y >= -1.6 {
                return false;
            }
            let mask = found(g, i) | (1 << n);
            g.changes.insert(log(i), mask);
            let player = &mut g.players[i];
            player.cash = player.cash.saturating_add(150);
            player.say(
                g.tick,
                format!(
                    "{} discovered · log {}/{} · +$150",
                    b.wreck,
                    mask.count_ones(),
                    BAYS.len()
                ),
            );
        }
        Some(Offer::Berth(b)) if b.owner(g).is_none() => {
            if key == 'f' {
                b.store(g, i);
            } else {
                b.board(g, i, true);
            }
        }
        Some(Offer::Launch(b)) if key == 'e' => b.board(g, i, false),
        _ => return false,
    }
    true
}
