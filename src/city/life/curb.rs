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
pub(super) use activity::reconcile_cab;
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
// Harbor's east path lies between the physical divider at +5 and the
// parapet at +9. Continue to the two approach junctions on the same axis.
const HARBOR: [(f32, f32); 2] = [(4887., 44.), (4887., 436.)];

fn harbor(p: Pos) -> Option<usize> {
    HARBOR
        .iter()
        .position(|&q| near(p, q))
        .map(|k| RACKS.len() + k)
}

fn crowded(g: &Game, i: usize, p: Pos) -> bool {
    g.players
        .iter()
        .enumerate()
        .any(|(j, other)| j != i && (other.pos.y - p.y).abs() < 1.5 && other.pos.dist(p) < 1.35)
}

fn rack_action(g: &mut Game, i: usize, k: usize) {
    let p = g.players[i].pos;
    let n = bikes(g, k);
    let key = mode(i);
    if crowded(g, i, p) || occupied(g, p, 2.6) || service_obstacle(g, p) {
        g.players[i].say(g.tick, "Rack blocked · keep the queue clear");
    } else if get(g, &key) == BIKE {
        if n == 3 {
            g.players[i].say(g.tick, "Dock full · use another rack");
        } else {
            g.changes.insert(stock(k), n + 1);
            set(g, &key, 0);
            g.players[i].say(g.tick, "Harbor bike returned");
        }
    } else if get(g, &key) == 0 && locked(g, i).is_none() && !riding(g, i) {
        if n == 0 || g.players[i].cash < 2 {
            g.players[i].say(g.tick, "Need $2 and a free bike");
        } else {
            g.changes.insert(stock(k), n - 1);
            set(g, &key, BIKE);
            g.players[i].cash -= 2;
            g.players[i].drift = [0.; 2];
            g.players[i].say(
                g.tick,
                "Harbor protected lane · W pedal · E return at far end",
            );
        }
    }
}

pub(super) fn travel_prompt(g: &Game, i: usize) -> Option<String> {
    let p = g.players[i].pos;
    if let Some(k) = harbor(p) {
        return Some(if get(g, &mode(i)) == BIKE {
            "E return Harbor bike".into()
        } else {
            format!(
                "E Harbor bike $2 · {} available · bridge ↔ Lookout",
                bikes(g, k)
            )
        });
    }
    activity::cab_prompt(g, i)
}

pub(super) fn travel(g: &mut Game, i: usize, input: Input) -> bool {
    if !available(g, i) || riding(g, i) {
        return false;
    }
    let p = g.players[i].pos;
    if p.x < 4480. && !activity::aboard(g, i) {
        return input.action == 'e' && get(g, &mode(i)) == BIKE && crowded(g, i, p);
    }
    if input.action == 'e'
        && let Some(k) = harbor(p)
    {
        rack_action(g, i, k);
        return true;
    }
    if get(g, &mode(i)) == BIKE {
        if input.action == 'e' && crowded(g, i, p) {
            g.players[i].say(g.tick, "Move clear of the queue before dismounting");
            return true;
        }
        if (4885.5..=4888.5).contains(&p.x) && (43.0..=437.).contains(&p.z) {
            if input.action == 'e' {
                g.players[i].say(g.tick, "Keep the bridge clear · dock at either end");
                return true;
            }
            let dz = if input.handbrake {
                0.
            } else {
                g.players[i].yaw.cos() * input.forward.clamp(-0.45, 1.) * 7. * DT
            };
            let dz = (p.z + dz).clamp(44., 436.) - p.z;
            let q = world::walk(p, 0., dz, g.tick);
            if !crowded(g, i, q)
                && !occupied(g, q, 2.6)
                && !service_obstacle(g, q)
                && (q.y - p.y).abs() < 0.3
                && q.dist(p) <= 0.24
            {
                g.players[i].pos = q;
            }
            return true;
        }
        return false;
    }
    activity::cab_input(g, i, input)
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
    activity::travel_draw(g, eye, out);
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
    fn interact(g: &mut Game) -> bool {
        street_ride(
            g,
            0,
            Input {
                action: 'e',
                ..Default::default()
            },
        )
    }

    #[test]
    fn harbor_protected_night_return_conserves_rentals() {
        let mut g = crate::fresh(2);
        g.cars.clear();
        g.tick = 433_000;
        g.players[0].pos = ground(4887., 44.);
        g.players[0].yaw = 0.;
        let cash = g.players[0].cash;
        g.players[0].train = Some(0);
        assert!(!interact(&mut g));
        assert_eq!((bikes(&g, 3), g.players[0].cash), (2, cash));
        g.players[0].train = None;
        assert!(interact(&mut g));
        assert_eq!(get(&g, &mode(0)), BIKE);
        assert_eq!(bikes(&g, 3), 1);
        for (end, rack) in [(436., 4), (44., 3)] {
            let mut deck = false;
            for _ in 0..1900 {
                let p = g.players[0].pos;
                if (p.z - end).abs() < 0.2 {
                    break;
                }
                deck |= (p.z - 240.).abs() < 1. && (p.y - 6.).abs() < 0.05;
                g.tick += 1;
                let pedal = Input {
                    forward: 1.,
                    ..Default::default()
                };
                assert!(street_ride(&mut g, 0, pedal));
                assert!(g.players[0].pos.dist(p) <= 0.24);
            }
            assert!(deck, "{:?}", g.players[0].pos);
            assert!((g.players[0].pos.z - end).abs() < 0.2);
            g.players[1].pos = g.players[0].pos;
            g.changes.insert("places:1:bus:queue".into(), 1);
            let before = bikes(&g, rack);
            assert!(interact(&mut g));
            assert_eq!(bikes(&g, rack), before);
            assert_eq!(get(&g, &mode(0)), BIKE);
            g.players[1].pos = ground(10., 30.);
            assert!(interact(&mut g));
            assert_eq!(get(&g, &mode(0)), 0);
            assert_eq!(bikes(&g, rack), before + 1);
            if rack == 4 {
                g.players[0].yaw = PI;
                assert!(interact(&mut g));
            }
        }
        assert_eq!((bikes(&g, 3), bikes(&g, 4)), (2, 2));
        assert_eq!(g.players[0].cash, cash - 4);
    }

    #[test]
    fn lookout_releases_stale_rider_on_transfer_or_removal() {
        let mut g = crate::fresh(2);
        g.cars.clear();
        g.players[0].pos = ground(4600., 443.);
        let cash = g.players[0].cash;
        assert!(interact(&mut g) && activity::aboard(&g, 0));
        g.players[0].train = Some(0);
        let pos = crate::transit::train_pos(g.tick, 0);
        g.players[0].pos = pos;
        super::super::advance(&mut g);
        assert!(!activity::aboard(&g, 0));
        assert_eq!(g.players[0].pos, pos);
        assert_eq!(g.players[0].cash, cash);
        g.players[1].pos = ground(4600., 443.);
        assert!(street_ride(
            &mut g,
            1,
            Input {
                action: 'e',
                ..Default::default()
            }
        ));
        assert!(activity::aboard(&g, 1));
        g.players.pop();
        super::super::advance(&mut g);
        assert!(!activity::aboard(&g, 1));
    }

    #[test]
    fn lookout_address_cab_cancel_occupied_and_night_return() {
        let mut g = crate::fresh(1);
        g.tick = 433_000;
        g.cars.clear();
        let cash = g.players[0].cash;
        g.players[0].pos = ground(4600., 443.);
        g.players[0].yaw = PI / 2.;
        assert!(street_prompt(&g, 0).unwrap().contains("4640"));
        let select = Input {
            action: 'e',
            strafe: 1.,
            ..Default::default()
        };
        assert!(street_ride(&mut g, 0, select));
        assert!(street_prompt(&g, 0).unwrap().contains("4680"));
        g.cars.push(Car {
            pos: ground(4680., 440.7),
            ..Default::default()
        });
        assert!(interact(&mut g));
        assert_eq!(g.players[0].cash, cash);
        assert!(!street_prompt(&g, 0).unwrap().contains("cancel"));
        g.cars.clear();
        assert!(interact(&mut g));
        assert!(street_prompt(&g, 0).unwrap().contains("cancel"));
        assert!(interact(&mut g));
        assert_eq!(g.players[0].cash, cash);
        for (x, fare) in [(4680., 6), (4600., 12)] {
            if x == 4600. {
                g.players[0].yaw = -PI / 2.;
                let prev = Input {
                    strafe: -1.,
                    ..select
                };
                assert!(street_ride(&mut g, 0, prev));
            }
            assert!(interact(&mut g));
            for _ in 0..550 {
                g.tick += 1;
                if !street_ride(&mut g, 0, Input::default()) {
                    break;
                }
            }
            assert!((g.players[0].pos.x - x).abs() < 0.1);
            assert_eq!(g.players[0].cash, cash - fare);
        }
    }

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
