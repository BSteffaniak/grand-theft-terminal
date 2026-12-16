//! Connection-local public visibility. Only the requesting seats contribute centers;
//! a visible actor never subscribes the connection to their own goals or property.
use crate::{
    ferry,
    model::{Game, Pos},
    transit,
};

const RADIUS: f32 = 240.;

#[derive(PartialEq)]
enum Cabin {
    Train(usize),
    Bus(i32),
    Ferry(usize),
}

fn cabin(game: &Game, seat: usize) -> Option<Cabin> {
    if let Some(id) = game.players[seat]
        .train
        .filter(|&id| id < transit::TRAIN_COUNT)
    {
        return Some(Cabin::Train(id));
    }
    if let Some(&id) = game.changes.get(&format!("places:{seat}:jade")) {
        return (id >= 0).then_some(Cabin::Bus(id));
    }
    // ferry::ticket packs six deck positions per launch.
    let ticket = usize::try_from(*game.changes.get(&format!("service/ferry/{seat}"))?).ok()?;
    (ticket < 18).then_some(Cabin::Ferry(ticket / 6))
}

fn next_leg(tick: u64, leg: u64) -> u64 {
    tick.saturating_add(leg - tick % leg)
}

pub(super) struct Interest {
    centers: Vec<Pos>,
    cars: Vec<bool>,
    players: Vec<bool>,
}

impl Interest {
    pub(super) fn new(game: &Game, seats: &[usize]) -> Self {
        let mut view = Self {
            centers: Vec::with_capacity(4 * seats.len()),
            cars: vec![false; game.cars.len()],
            players: vec![false; game.players.len()],
        };
        let mut cabins = Vec::new();
        for &seat in seats {
            let Some(p) = game.players.get(seat) else {
                continue;
            };
            view.players[seat] = true;
            // Crew markers follow a mutually accepted link, not an invitation.
            // Expose only the partner pose (and occupied car), never use their
            // position as a new center for unrelated bystanders or rooms.
            if let Some(&other) = game.changes.get(&format!("jobs:{seat}:partner"))
                && let Ok(other) = usize::try_from(other)
                && other < game.players.len()
                && game.changes.get(&format!("jobs:{other}:partner")) == Some(&(seat as i32))
            {
                view.players[other] = true;
            }
            view.centers.push(p.pos);
            view.centers.extend(p.goal);
            view.centers.extend(p.home);
            for &index in &p.owned {
                if let Some(show) = view.cars.get_mut(index) {
                    *show = true;
                }
            }
            if let Some(ride) = cabin(game, seat) {
                match ride {
                    Cabin::Train(id) => view
                        .centers
                        .push(transit::train_pos(next_leg(game.tick, transit::LEG), id)),
                    Cabin::Ferry(id) => view
                        .centers
                        .extend(ferry::fleet(next_leg(game.tick, ferry::LEG)).nth(id)),
                    // Bus route and dispatch predictions aren't exposed on headless hosts.
                    Cabin::Bus(_) => {}
                }
                cabins.push(ride);
            }
        }
        for (i, car) in game.cars.iter().enumerate() {
            if view.near(car.pos) {
                view.cars[i] = true;
            }
        }
        for (i, p) in game.players.iter().enumerate() {
            if view.players[i]
                || view.near(p.pos)
                || (!cabins.is_empty() && cabin(game, i).is_some_and(|c| cabins.contains(&c)))
            {
                view.players[i] = true;
                if let Some(show) = p.car.and_then(|index| view.cars.get_mut(index)) {
                    *show = true;
                }
            }
        }
        view
    }

    fn near(&self, pos: Pos) -> bool {
        self.centers.iter().any(|p| {
            let dx = p.x - pos.x;
            let dz = p.z - pos.z;
            dx * dx + dz * dz <= RADIUS * RADIUS
        })
    }

    pub(super) fn mask(self, game: &Game) -> Mask {
        use std::ops::Bound::{Included, Unbounded};
        // Seek directly to the light namespace instead of scanning every
        // seat's private changes for each connection.
        let lights = game
            .changes
            .range::<str, _>((Included("light/"), Unbounded))
            .map(|(key, _)| key)
            .take_while(|key| key.starts_with("light/"))
            .filter(|k| self.light(k))
            .cloned()
            .collect();
        Mask {
            cars: self.cars,
            players: self.players,
            lights,
        }
    }

    pub(super) fn light(&self, key: &str) -> bool {
        let Some(coords) = key.strip_prefix("light/") else {
            return false;
        };
        let mut fields = coords.split('/');
        let mut coordinate = || fields.next()?.parse::<f32>().ok();
        let (Some(x), Some(z)) = (coordinate(), coordinate()) else {
            return false;
        };
        let mut number = || fields.next()?.parse::<i32>().ok();
        self.near(Pos::new(x, 0., z))
            && number().is_some()
            && number().is_some()
            && fields.next().is_none()
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Mask {
    cars: Vec<bool>,
    players: Vec<bool>,
    pub(super) lights: std::collections::BTreeSet<String>,
}

impl Mask {
    pub(super) fn car(&self, i: usize) -> bool {
        self.cars[i]
    }
    pub(super) fn player(&self, i: usize) -> bool {
        self.players[i]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Car, Player};

    fn at(x: f32) -> Player {
        Player {
            pos: Pos::new(x, 0., 0.),
            ..Player::default()
        }
    }

    #[test]
    fn light_range_keeps_only_valid_nearby_lights_on_all_floors() {
        let mut game = Game {
            players: vec![at(0.)],
            ..Game::default()
        };
        let visible = ["light/-240/0/0/0", "light/0/240/100/1"];
        for key in visible.into_iter().chain([
            "jobs:0:light/0/0/0/0",
            "light/",
            "light/0/0/1/0/extra",
            "light/0/0/bad/1",
            "light/240/1/0/0",
            "light0/0/0/0/0",
            "places:0:jade",
        ]) {
            game.changes.insert(key.into(), 1);
        }
        let mask = Interest::new(&game, &[0]).mask(&game);
        assert_eq!(mask.lights, visible.map(String::from).into_iter().collect());
        assert!(Interest::new(&game, &[]).mask(&game).lights.is_empty());
    }

    #[test]
    fn separated_seats_union_without_following_other_players() {
        let mut g = Game {
            players: vec![at(-1500.), at(1500.), at(1720.), at(0.), at(3000.)],
            cars: [-1500., 1500., 0., 0., 0.]
                .map(|x| Car {
                    pos: at(x).pos,
                    ..Car::default()
                })
                .into(),
            ..Game::default()
        };
        g.players[0].owned.push(2);
        g.players[1].goal = Some(at(3000.).pos);
        g.players[2].car = Some(3);
        g.players[2].home = Some(at(0.).pos);
        let solo = Interest::new(&g, &[0]).mask(&g);
        assert!(!solo.player(1) && !solo.car(1) && !solo.player(4));
        let pair = Interest::new(&g, &[0, 1]);
        let mask = pair.mask(&g);
        assert!([0, 1, 2, 4].into_iter().all(|i| mask.player(i)));
        assert!((0..4).all(|i| mask.car(i)));
        assert!(!mask.player(3) && !mask.car(4));
        let pair = Interest::new(&g, &[0, 1]);
        assert!(pair.light("light/-1500.5/0/1/0") && pair.light("light/1500/220/2/1"));
        for key in [
            "light/0/0/0/0",
            "light/1500/900/0/0",
            "light/1500/0",
            "places:1:jade",
        ] {
            assert!(!pair.light(key));
        }
    }

    #[test]
    fn interest_exit_and_reentry_replace_the_delta_baseline() -> std::io::Result<()> {
        use super::super::{HIDDEN, SNAPSHOT, client, delta, encode_public, observation, send};
        let mut game = crate::fresh(3);
        game.cars = vec![Car::default(); 8];
        game.players[2].car = Some(6);
        game.players[2].msg = "owner message".into();
        game.changes.insert("jobs:2:hidden".into(), 42);
        let mut base = None;
        game.changes.insert("service/wheels/8".into(), 99);
        for x in [24., 1500., 25.] {
            game.tick += 1;
            let phase = game.tick as i32;
            game.changes.insert("service/wheels/6".into(), phase);
            game.players[2].pos.x = x;
            game.cars[6].pos = game.players[2].pos;
            let mask = Interest::new(&game, &[0, 1]).mask(&game);
            let frame = observation(&game, &[0, 1], encode_public(&game, Some(&mask))?)?;
            if x == 1500. {
                game.changes.insert("service/wheels/6".into(), -1);
                assert_eq!(frame.public, encode_public(&game, Some(&mask))?);
            }
            let public = delta::encode(base.as_deref(), &frame.public)?;
            if base.is_some() {
                assert_eq!(public[0], delta::DELTA);
            }
            let mut wire = Vec::new();
            send(&mut wire, &public, SNAPSHOT + 1)?;
            send(&mut wire, &frame.private, SNAPSHOT)?;
            let (view, ids) = client::snapshot(&mut std::io::Cursor::new(wire), &mut base)?;
            assert_eq!(ids, [0, 1]);
            let expected = if x == 1500. {
                HIDDEN
            } else {
                game.players[2].pos
            };
            assert_eq!(view.players[2].pos, expected);
            assert_eq!(view.cars[6].pos, expected);
            assert_eq!(
                view.changes.get("service/wheels/6").copied(),
                (x != 1500.).then_some(phase)
            );
            assert!(!view.changes.contains_key("service/wheels/8"));
            assert_eq!(view.players[2].car, (x != 1500.).then_some(6));
            assert!(view.players[2].msg.is_empty());
            assert!(!view.changes.contains_key("jobs:2:hidden"));
        }
        Ok(())
    }

    #[test]
    fn shared_cabins_override_distance_but_not_other_services() {
        // Separate poses deliberately so proximity cannot make the test pass.
        let mut g = Game {
            players: vec![at(-3000.), at(2000.), at(2100.)],
            ..Game::default()
        };
        let check = |g: &Game| {
            let view = Interest::new(g, &[0]).mask(g);
            assert!(view.player(1) && !view.player(2));
        };
        for (p, train) in g.players.iter_mut().zip([0, 0, 1]) {
            p.train = Some(train);
        }
        check(&g);
        let stop = transit::train_pos(transit::LEG, 0);
        assert!(Interest::new(&g, &[0]).near(stop));
        for (i, p) in g.players.iter_mut().enumerate() {
            p.train = None;
            g.changes
                .insert(format!("places:{i}:jade"), i32::from(i == 2));
        }
        check(&g);
        g.changes.clear();
        for (i, ticket) in [0, 5, 6].into_iter().enumerate() {
            g.changes.insert(format!("service/ferry/{i}"), ticket);
        }
        check(&g);
        assert!(Interest::new(&g, &[0]).near(ferry::crane_quay()));
    }
}
