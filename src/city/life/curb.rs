//! Surveyed curb windows, open-sided motor courts and water points. The
//! authority and both renderers use the same ground positions and clock.
use super::*;
pub(crate) fn reserved(g: &Game, p: Pos) -> bool {
    dispatch::vehicles(g)
        .into_iter()
        .flatten()
        .any(|(car, _)| car.pos.dist(p) < 5.5 && (car.pos.y - p.y).abs() < 2.)
        || dispatch::reserved(g, p)
}

mod activity;
pub(in crate::city) mod dispatch;
use crate::world::urban::{self, Use as Land};
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Clone, Copy, Debug)]
struct Site {
    bay: Pos,
    kiosk: Pos,
    yaw: f32,
    kind: usize,
}
impl Site {
    fn role(self, minute: u32) -> Use {
        match self.kind {
            0 => Use::Accessible,
            1 if (300..540).contains(&minute) => Use::Loading,
            2 if minute < 330 => Use::Bins,
            3 => Use::Hydrant,
            _ => Use::Parking,
        }
    }
    fn garage(self) -> bool {
        self.kind == 4
    }
}
type Cell = (i32, i32);
fn cell(p: Pos) -> Cell {
    ((p.x / 128.).floor() as i32, (p.z / 128.).floor() as i32)
}
static SITES: LazyLock<BTreeMap<Cell, Vec<Site>>> = LazyLock::new(|| {
    let mut sites: BTreeMap<Cell, Vec<Site>> = BTreeMap::new();
    let mut n = 0;
    for (_, line) in world::road_routes() {
        let mut since = 0.;
        for w in line.windows(2) {
            let (a, b) = (w[0], w[1]);
            since += a.dist(b);
            if since < 42.
                || a.dist(b) < 0.1
                || a.dist(Pos::default()) < 125.
                || !world::downtown(a.x, a.z)
            {
                continue;
            }
            for side in [1., -1.] {
                let at = |r, d| {
                    let p = drive::offset(a, a, b, r * side, d * side);
                    ground(p.x, p.z)
                };
                let bay = at(4.65, 0.);
                if crate::buses::near_stop(bay)
                    || nearby(&sites, bay).any(|s| s.bay.dist(bay) < 15.)
                {
                    continue;
                }
                if ![-5., 0., 5.].into_iter().all(|d| {
                    let p = at(4.65, d);
                    let q = at(7.7, d);
                    urban::ground(p.x, p.z).usage == Land::Road
                        && urban::ground(q.x, q.z).usage == Land::Sidewalk
                        && !world::solid(p)
                        && (p.y - bay.y).abs() < 0.23
                }) {
                    continue;
                }
                let yaw = ((b.x - a.x) * side).atan2((b.z - a.z) * side);
                let mut site = Site {
                    bay,
                    kiosk: at(9.65, 0.),
                    yaw,
                    kind: n % 4,
                };
                // Keep the continuous 7.7 m walking line and public door runs free.
                let free = |p: Pos| {
                    !world::solid(p)
                        && !matches!(
                            urban::ground(p.x, p.z).usage,
                            Land::Cycle
                                | Land::Approach
                                | Land::Threshold
                                | Land::Passage
                                | Land::TreePit
                                | Land::Building
                                | Land::RailCut
                                | Land::Drop
                                | Land::Crossing
                                | Land::Road
                                | Land::ChannelBed
                                | Land::Ditch
                        )
                };
                if ![-1., 0., 1.].into_iter().all(|d| free(at(9.65, d))) {
                    continue;
                }
                if n % 3 == 0
                    && (10..=17).all(|r| {
                        (-4..=4).all(|d| {
                            let p = at(r as f32, d as f32);
                            free(p)
                                && world::road_distance(p.x, p.z) > 8.
                                && (p.y - bay.y).abs() < 0.25
                        })
                    })
                {
                    site.kind = 4;
                    site.bay = at(13.5, 0.);
                }
                sites.entry(cell(site.kiosk)).or_default().push(site);
                n += 1;
                since = 0.;
                break;
            }
        }
    }
    sites
});
fn nearby(sites: &BTreeMap<Cell, Vec<Site>>, p: Pos) -> impl Iterator<Item = &Site> {
    let (x, z) = cell(p);
    (x - 1..=x + 1)
        .flat_map(move |u| (z - 1..=z + 1).filter_map(move |v| sites.get(&(u, v))))
        .flatten()
}
fn booth(p: Pos) -> Option<Site> {
    nearby(&SITES, p)
        .copied()
        .find(|s| s.kiosk.dist(p) < 1.8 && (s.kiosk.y - p.y).abs() < 0.5)
}
pub(crate) fn garage(p: Pos) -> Option<(Pos, f32)> {
    booth(p).filter(|s| s.garage()).map(|s| (s.bay, s.yaw))
}
pub(crate) fn restricted(p: Pos, t: u64) -> bool {
    nearby(&SITES, p).any(|s| {
        s.bay.dist(p) < 4. && (s.bay.y - p.y).abs() < 0.8 && s.role(env::minutes(t)) != Use::Parking
    })
}
pub(super) fn player_prompt(g: &Game, i: usize, p: Pos) -> Option<String> {
    let t = g.tick;
    let s = booth(p)?;
    Some(if s.garage() {
        "Motor court · K recall · B buy".into()
    } else if activity::at_bench(s, p) {
        activity::prompt(s, g, i)
    } else {
        format!(
            "E water fountain · {:?} bay · {} at bench",
            s.role(env::minutes(t)),
            activity::label(s, t)
        )
    })
}
pub(super) fn use_site(g: &mut Game, i: usize) {
    let p = &mut g.players[i];
    let Some(s) = booth(p.pos) else { return };
    if activity::at_bench(s, p.pos) {
        activity::work(g, i, s);
        return;
    }
    if s.garage() {
        p.say(g.tick, "Covered pickup · K recall your car");
        return;
    }
    let key = format!("jobs:{i}:water");
    let now = (g.tick / 30) as i32;
    if g.changes.get(&key).is_some_and(|&end| end > now) {
        p.say(g.tick, "Fountain refilling");
        return;
    }
    g.changes.insert(key, now + 60);
    p.hp = (p.hp + 5).min(100);
    p.say(g.tick, "Fresh water · refreshed");
}
pub(super) fn draw(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    dispatch::draw(g, eye, out);
    for &s in nearby(&SITES, eye).filter(|s| eye.dist(s.kiosk) < 100.) {
        let mut part = |p, x, y, z, w, h, d, c| {
            out.push(Block::part(
                p,
                Pos::new(x, y, z),
                Pos::new(w, h, d),
                c,
                s.yaw,
                0.,
                0.,
            ))
        };
        let color = match s.role(env::minutes(g.tick)) {
            Use::Accessible => 0x418bea,
            Use::Loading => 0xfcc450,
            Use::Bins | Use::Hydrant => 0xd94531,
            _ => 0xf0eaca,
        };
        for z in [-3., 3.] {
            part(s.bay, 0., 0.05, z, 2., 0.04, 0.14, color);
        }
        part(s.kiosk, 0., 0.45, 0., 0.34, 0.9, 0.34, 0x354854);
        part(s.kiosk, 0., 0.99, 0., 0.58, 0.2, 0.55, color);
        if s.garage() {
            part(s.bay, 0., 3.2, 0., 6.7, 0.3, 7.8, 0x315569);
            for z in [-3.6, 3.6] {
                for x in [-3., 3.] {
                    part(s.bay, x, 1.55, z, 0.21, 3.1, 0.21, 0xdfb261);
                }
            }
            part(s.bay, -3.25, 3.05, 0., 0.15, 0.24, 6., 0x6cebd7);
        } else {
            part(s.kiosk, 0., 1.11, 0., 0.38, 0.06, 0.36, 0x42bfe9);
            part(s.kiosk, 0., 0.46, 1.6, 0.52, 0.14, 1.55, 0xad7241);
            for z in [1., 2.2] {
                part(s.kiosk, 0., 0.2, z, 0.41, 0.4, 0.12, 0x344851);
            }
            activity::draw(g, s, out);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_services_and_covered_recall() {
        let all: Vec<_> = SITES.values().flatten().collect();
        eprintln!(
            "district curbs: {} sites, {} motor courts",
            all.len(),
            all.iter().filter(|s| s.garage()).count()
        );
        assert!(all.len() > 30);
        let mut g = crate::fresh(1);
        let s = all.iter().find(|s| s.kind == 1).unwrap();
        assert_ne!(s.role(350), s.role(550));
        g.players[0].pos = s.kiosk;
        g.players[0].hp = 60;
        for _ in 0..2 {
            assert!(street_ride(
                &mut g,
                0,
                Input {
                    action: 'e',
                    ..Default::default()
                }
            ));
        }
        assert_eq!(g.players[0].hp, 65);
        let garage = all.iter().find(|s| s.garage()).unwrap();
        g.players[0].pos = garage.kiosk;
        g.players[0].owned.push(0);
        g.cars.truncate(1);
        crate::jobs::act(&mut g, 0, 'k');
        assert!(g.cars[0].pos.dist(garage.bay) < 0.01);
    }
}
