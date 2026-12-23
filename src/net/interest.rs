//! Connection-local public visibility. Only the requesting seats contribute centers;
//! a visible actor never subscribes the connection to their own goals or property.
use crate::{
    ferry,
    model::{Game, Pos},
    transit,
};

const RADIUS: f32 = 240.;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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
    cars: Bits,
    players: Bits,
}

impl Interest {
    fn requested(game: &Game, seats: &[usize]) -> (Self, Vec<Cabin>) {
        let mut view = Self {
            centers: Vec::with_capacity(4 * seats.len()),
            cars: Bits::new(game.cars.len()),
            players: Bits::new(game.players.len()),
        };
        let mut cabins = Vec::new();
        for &seat in seats {
            let Some(p) = game.players.get(seat) else {
                continue;
            };
            view.players.insert(seat);
            // Crew markers follow a mutually accepted link, not an invitation.
            // Expose only the partner pose (and occupied car), never use their
            // position as a new center for unrelated bystanders or rooms.
            if let Some(&other) = game.changes.get(&format!("jobs:{seat}:partner"))
                && let Ok(other) = usize::try_from(other)
                && other < game.players.len()
                && game.changes.get(&format!("jobs:{other}:partner")) == Some(&(seat as i32))
            {
                view.players.insert(other);
            }
            view.centers.push(p.pos);
            view.centers.extend(p.goal);
            view.centers.extend(p.home);
            for &index in &p.owned {
                if index < game.cars.len() {
                    view.cars.insert(index);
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
        (view, cabins)
    }

    pub(super) fn new(game: &Game, seats: &[usize]) -> Self {
        let (mut view, cabins) = Self::requested(game, seats);
        for (i, car) in game.cars.iter().enumerate() {
            if view.near(car.pos) {
                view.cars.insert(i);
            }
        }
        for (i, p) in game.players.iter().enumerate() {
            if view.players.contains(i)
                || view.near(p.pos)
                || (!cabins.is_empty() && cabin(game, i).is_some_and(|c| cabins.contains(&c)))
            {
                view.players.insert(i);
                if let Some(index) = p.car.filter(|&i| i < game.cars.len()) {
                    view.cars.insert(index);
                }
            }
        }
        view
    }

    fn near(&self, pos: Pos) -> bool {
        self.centers.iter().any(|&p| near(p, pos))
    }

    pub(super) fn mask(self, sites: &[Pos]) -> Mask {
        let sites = sites.iter().map(|&p| self.near(p)).collect();
        Mask {
            cars: self.cars,
            players: self.players,
            sites,
        }
    }
}

fn near(center: Pos, pos: Pos) -> bool {
    let dx = center.x - pos.x;
    let dz = center.z - pos.z;
    dx * dx + dz * dz <= RADIUS * RADIUS
}

// One sorted strip index for the tick. Partition on the same rounded difference
// as near(), not center +/- RADIUS (which can round away a boundary candidate).
pub(super) struct Index {
    points: Vec<(Pos, super::Audience)>,
    riders: std::cell::OnceCell<std::collections::BTreeMap<Cabin, Vec<usize>>>,
}

impl Index {
    pub(super) fn new(game: &Game, sites: &[Pos]) -> Self {
        use super::Audience::*;
        let mut points = Vec::with_capacity(game.cars.len() + game.players.len() + sites.len());
        points.extend(game.cars.iter().enumerate().map(|(i, c)| (c.pos, Car(i))));
        points.extend(
            game.players
                .iter()
                .enumerate()
                .map(|(i, p)| (p.pos, Rider(i))),
        );
        points.extend(sites.iter().enumerate().map(|(i, &p)| (p, Site(i))));
        points.retain(|(p, _)| p.x.is_finite());
        points.sort_unstable_by(|a, b| a.0.x.total_cmp(&b.0.x));
        Self {
            points,
            riders: Default::default(),
        }
    }

    pub(super) fn mask(&self, game: &Game, seats: &[usize], site_count: usize) -> Mask {
        let (mut view, cabins) = Interest::requested(game, seats);
        let mut sites = vec![false; site_count];
        for &center in &view.centers {
            let first = self
                .points
                .partition_point(|(p, _)| center.x - p.x > RADIUS);
            for &(pos, audience) in &self.points[first..] {
                if center.x - pos.x < -RADIUS {
                    break;
                }
                if near(center, pos) {
                    match audience {
                        super::Audience::Car(i) => view.cars.insert(i),
                        super::Audience::Rider(i) => view.players.insert(i),
                        super::Audience::Site(i) => sites[i] = true,
                        super::Audience::All => unreachable!(),
                    }
                }
            }
        }
        for ride in cabins {
            let riders = self.riders.get_or_init(|| {
                let mut groups = std::collections::BTreeMap::<_, Vec<_>>::new();
                for i in 0..game.players.len() {
                    if let Some(c) = cabin(game, i) {
                        groups.entry(c).or_default().push(i);
                    }
                }
                groups
            });
            for &i in &riders[&ride] {
                view.players.insert(i);
            }
        }
        for i in view.players.indices() {
            if let Some(id) = game.players[i].car.filter(|&id| id < game.cars.len()) {
                view.cars.insert(id);
            }
        }
        Mask {
            cars: view.cars,
            players: view.players,
            sites,
        }
    }
}

pub(super) fn site(key: &str) -> Option<Pos> {
    // Fixture strikes are keyed by centimetres, not metres.
    if let Some(coords) = key.strip_prefix("service/impact/") {
        let (x, z) = coords.split_once('/')?;
        return Some(Pos::new(
            x.parse::<i32>().ok()? as f32 / 100.,
            0.,
            z.parse::<i32>().ok()? as f32 / 100.,
        ));
    }
    let light = key.strip_prefix("light/");
    let coords = light.or_else(|| key.strip_prefix("service/district/gallery/"))?;
    let mut fields = coords.split('/');
    let x: f32 = fields.next()?.parse().ok()?;
    let z: f32 = fields.next()?.parse().ok()?;
    if light.is_some() {
        fields.next()?.parse::<i32>().ok()?;
        fields.next()?.parse::<i32>().ok()?;
    }
    (fields.next().is_none() && x.is_finite() && z.is_finite()).then_some(Pos::new(x, 0., z))
}

// Canonical cache keys; iterate only set bits within each word, in wire order.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Bits(Vec<u64>);

impl Bits {
    fn new(len: usize) -> Self {
        Self(vec![0; len.div_ceil(64)])
    }
    fn insert(&mut self, i: usize) {
        self.0[i / 64] |= 1 << (i % 64);
    }
    fn contains(&self, i: usize) -> bool {
        self.0[i / 64] & (1 << (i % 64)) != 0
    }
    fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().enumerate().flat_map(|(word, &mut_bits)| {
            let mut bits = mut_bits;
            std::iter::from_fn(move || {
                if bits == 0 {
                    return None;
                }
                let i = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                Some(word * 64 + i)
            })
        })
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Mask {
    cars: Bits,
    players: Bits,
    pub(super) sites: Vec<bool>,
}

impl Mask {
    pub(super) fn cars(&self) -> impl Iterator<Item = usize> + '_ {
        self.cars.indices()
    }
    pub(super) fn players(&self) -> impl Iterator<Item = usize> + '_ {
        self.players.indices()
    }
    pub(super) fn car(&self, i: usize) -> bool {
        self.cars.contains(i)
    }
    pub(super) fn player(&self, i: usize) -> bool {
        self.players.contains(i)
    }
}

#[cfg(test)]
mod tests {
    use super::super::Publication;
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
        let publication = Publication::new(&game).unwrap();
        assert_eq!(publication.sites.len(), 3);
        assert_eq!(publication.mask(&[0]).sites, [true, true, false]);
        assert_eq!(publication.mask(&[]).sites, [false; 3]);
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
        let solo = Interest::new(&g, &[0]).mask(&[]);
        assert!(!solo.player(1) && !solo.car(1) && !solo.player(4));
        let pair = Interest::new(&g, &[0, 1]);
        let mask = pair.mask(&[]);
        assert!([0, 1, 2, 4].into_iter().all(|i| mask.player(i)));
        assert!((0..4).all(|i| mask.car(i)));
        assert!(!mask.player(3) && !mask.car(4));
        let pair = Interest::new(&g, &[0, 1]);
        let nearby = |key| site(key).is_some_and(|p| pair.near(p));
        assert!(nearby("light/-1500.5/0/1/0") && nearby("light/1500/220/2/1"));
        for key in [
            "light/0/0/0/0",
            "light/1500/900/0/0",
            "light/1500/0",
            "places:1:jade",
        ] {
            assert!(!nearby(key));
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
            let mask = Publication::new(&game)?.mask(&[0, 1]);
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
    fn far_split_round_trip_keeps_both_regions_and_private_activity() -> std::io::Result<()> {
        use super::super::{HIDDEN, SNAPSHOT, client, delta, observation, send};
        let mut game = Game {
            players: vec![Player::default(); 5],
            cars: vec![Car::default(); 3],
            ..Game::default()
        };
        let west = Pos::new(-14300.25, 812., 9200.5);
        let east = Pos::new(12700., -12., -11300.);
        for (p, pos) in game.players.iter_mut().zip([west, east, west, east]) {
            p.pos = pos;
        }
        game.cars[0].pos = west;
        game.cars[1].pos = east;
        let nearby = [
            "light/-14300.25/9200.5/1/0",
            "light/12700/-11300/2/1",
            "service/rec/2",
            "service/rec/2/28",
            "service/rec/4",
            "service/impact/-1430025/920050",
            "service/district/gallery/12700/-11300",
            "service/damage/0",
            "service/door/1",
            "service/brake/1",
            "flight:2:mode",
            "flight:2:speed",
            "service/marine/0/seat",
        ];
        let distant = [
            "light/0/0/1/1",
            "service/rec/4/24",
            "service/rec/2/29",
            "service/impact/0/0",
            "service/district/gallery/0/0",
            "service/damage/2",
            "service/door/2",
            "service/brake/2",
            "flight:4:speed",
        ];
        for key in nearby.into_iter().chain(distant) {
            game.changes.insert(key.into(), 1);
        }
        let private = [
            "service/enc/race/meet/1",
            "service/enc/race/grid/0",
            "service/street/plaza/ring/0",
            "service/lookout/select/1/4600",
            "service/pb/1/3",
            "drive/mode/0",
            "service/marine/log/1",
            "service/enc/arts/jade/1",
            "flight:0:nav",
        ];
        let other = [
            "service/enc/race/meet/2",
            "service/enc/race/grid/3",
            "service/street/plaza/ring/3",
            "service/lookout/select/10/4600",
            "service/pb/2/3",
            "drive/mode/2",
            "service/marine/log/3",
            "service/enc/arts/duo/2",
            "flight:2:nav",
        ];
        let mut base = None;
        for tick in 1..=2 {
            game.tick = tick;
            for key in private.into_iter().chain(other) {
                game.changes.insert(key.into(), tick as i32);
            }
            let publication = Publication::new(&game)?;
            let mask = publication.mask(&[0, 1]);
            let frame = observation(&game, &[0, 1], publication.encode(Some(&mask))?)?;
            let public =
                std::str::from_utf8(&frame.public[4 + 3 * super::super::CAR_BYTES..]).unwrap();
            for key in private.into_iter().chain(other) {
                assert!(!public.contains(key));
            }
            let mut wire = Vec::new();
            let body = delta::encode(base.as_deref(), &frame.public)?;
            if tick == 2 {
                assert_eq!(body[0], delta::DELTA);
            }
            send(&mut wire, &body, SNAPSHOT + 1)?;
            send(&mut wire, &frame.private, SNAPSHOT)?;
            let (view, seats) = client::snapshot(&mut std::io::Cursor::new(wire), &mut base)?;
            assert_eq!(seats, [0, 1]);
            assert_eq!(
                view.players.iter().map(|p| p.pos).collect::<Vec<_>>(),
                [west, east, west, east, HIDDEN]
            );
            assert_eq!(
                view.cars.iter().map(|c| c.pos).collect::<Vec<_>>(),
                [west, east, HIDDEN]
            );
            for key in nearby {
                assert_eq!(view.changes[key], 1);
            }
            for key in private {
                assert_eq!(view.changes[key], tick as i32);
            }
            for key in distant.into_iter().chain(other) {
                assert!(!view.changes.contains_key(key));
            }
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
            let view = Interest::new(g, &[0]).mask(&[]);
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
