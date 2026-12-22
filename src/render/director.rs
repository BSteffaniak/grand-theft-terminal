//! Client-only camera director. The simulation is never paused or rewound.
use super::{Block, Game, Look, Player, Pos, Rc, point, pose, smooth};
use crate::model::{Car, Shape};
use bmux_tui_components::world::Camera;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraMode {
    #[default]
    Chase,
    First,
    Cockpit,
    Hood,
    Photo,
    Replay,
}

// Capture the last three seconds of presented ticks (30 Hz), not a second
// simulation. Repeated paints never advance the shutter or duplicate frames.
#[derive(Default)]
pub(super) struct Director {
    mode: CameraMode,
    last: Option<u64>,
    cut: u64,
    frames: VecDeque<Rc<Game>>,
    still: Option<Rc<Game>>,
}

// Tick, seat count and the address of the live Game can all stay fixed
// across edits. Compare the entire snapshot, without serialization or a
// lossy hash. Exhaustive patterns force a review when the model grows.
fn same_game(a: &Game, b: &Game) -> bool {
    fn position(Pos { x, y, z }: Pos) -> [u32; 3] {
        [x, y, z].map(f32::to_bits)
    }
    fn player(a: &Player, b: &Player) -> bool {
        let Player {
            vertical_speed,
            jump_held,
            jump_floor,
            perched,
            drift,
            gait,
            stride,
            moving,
            pos,
            yaw,
            cash,
            hp,
            heat,
            car,
            train,
            msg,
            until,
            owned,
            job,
            goal,
            score,
            home,
            cooldown,
            job_start,
            visited,
        } = a;
        position(*pos) == position(b.pos)
            && yaw.to_bits() == b.yaw.to_bits()
            && vertical_speed.to_bits() == b.vertical_speed.to_bits()
            && jump_floor.map(f32::to_bits) == b.jump_floor.map(f32::to_bits)
            && drift.map(f32::to_bits) == b.drift.map(f32::to_bits)
            && goal.map(position) == b.goal.map(position)
            && home.map(position) == b.home.map(position)
            && *jump_held == b.jump_held
            && *perched == b.perched
            && *gait == b.gait
            && *stride == b.stride
            && *moving == b.moving
            && *cash == b.cash
            && *hp == b.hp
            && *heat == b.heat
            && *car == b.car
            && *train == b.train
            && *msg == b.msg
            && *until == b.until
            && *owned == b.owned
            && *job == b.job
            && *score == b.score
            && *cooldown == b.cooldown
            && *job_start == b.job_start
            && *visited == b.visited
    }
    fn car(a: &Car, b: &Car) -> bool {
        let Car {
            pitch,
            roll,
            lateral,
            yaw_rate,
            steer,
            vertical,
            spin,
            suspension,
            pos,
            yaw,
            speed,
            traffic,
            color,
        } = a;
        position(*pos) == position(b.pos)
            && yaw.to_bits() == b.yaw.to_bits()
            && pitch.to_bits() == b.pitch.to_bits()
            && roll.to_bits() == b.roll.to_bits()
            && lateral.to_bits() == b.lateral.to_bits()
            && yaw_rate.to_bits() == b.yaw_rate.to_bits()
            && steer.to_bits() == b.steer.to_bits()
            && vertical.to_bits() == b.vertical.to_bits()
            && spin.to_bits() == b.spin.to_bits()
            && speed.to_bits() == b.speed.to_bits()
            && suspension.map(f32::to_bits) == b.suspension.map(f32::to_bits)
            && *traffic == b.traffic
            && *color == b.color
    }
    let Game {
        tick,
        players,
        cars,
        pvp,
        changes,
    } = a;
    *tick == b.tick
        && *pvp == b.pvp
        && players.len() == b.players.len()
        && cars.len() == b.cars.len()
        && players.iter().zip(&b.players).all(|(a, b)| player(a, b))
        && cars.iter().zip(&b.cars).all(|(a, b)| car(a, b))
        && *changes == b.changes
}

impl Director {
    // A fractional orbit may read an existing shutter but never open one,
    // reset a cut, or advance the replay timeline.
    pub(super) fn photo_preview(&self, game: &Game) -> Option<Rc<Game>> {
        let still = self.still.as_ref()?;
        let last = self.last?;
        (self.mode == CameraMode::Photo
            && game.players.len() == still.players.len()
            && (last..=last.saturating_add(90)).contains(&game.tick))
        .then(|| still.clone())
    }

    pub(super) fn select(&mut self, game: &Game, mode: CameraMode) -> (Option<Rc<Game>>, bool) {
        self.select_with_peers(game, mode, std::iter::empty())
    }

    // History contains at most one frame per tick. Usually the newest frame
    // is the only candidate; a seat ahead of us may have it farther back.
    fn matching_snapshot(&self, game: &Game) -> Option<&Rc<Game>> {
        let frame = self
            .frames
            .back()
            .and_then(|last| match last.tick.cmp(&game.tick) {
                std::cmp::Ordering::Less => None,
                std::cmp::Ordering::Equal => Some(last),
                std::cmp::Ordering::Greater => self
                    .frames
                    .binary_search_by_key(&game.tick, |g| g.tick)
                    .ok()
                    .map(|i| &self.frames[i]),
            });
        frame
            .filter(|g| same_game(g, game))
            .or_else(|| self.still.as_ref().filter(|g| same_game(g, game)))
    }

    pub(super) fn select_with_peers<'a>(
        &mut self,
        game: &Game,
        mode: CameraMode,
        mut peers: impl Iterator<Item = &'a Director>,
    ) -> (Option<Rc<Game>>, bool) {
        // Only search on a new capture, never on repeat paints. Share the
        // immutable value, not another seat's timeline or shutter state.
        let mut capture = |seat: &Director| {
            seat.matching_snapshot(game)
                .cloned()
                .or_else(|| peers.find_map(|peer| peer.matching_snapshot(game).cloned()))
                .unwrap_or_else(|| Rc::new(game.clone()))
        };
        let reset = self
            .last
            .is_some_and(|t| game.tick < t || game.tick - t > 90)
            || self
                .still
                .as_ref()
                .is_some_and(|g| g.players.len() != game.players.len())
            || self
                .frames
                .back()
                .is_some_and(|g| g.players.len() != game.players.len());
        if reset {
            *self = Self::default();
        }
        self.last = Some(game.tick);
        let changed = reset || mode != self.mode;
        if changed {
            self.mode = mode;
            self.cut = game.tick;
        }
        if mode == CameraMode::Photo {
            if self.still.is_none() {
                self.still = Some(capture(self));
            }
            return (self.still.clone(), changed);
        }
        let replay = mode == CameraMode::Replay;
        if !replay {
            while self
                .frames
                .front()
                .is_some_and(|g| game.tick - g.tick >= 90)
            {
                self.frames.pop_front();
            }
        }
        // Keep the outgoing still available until a live frame or empty
        // replay has had a chance to reuse it.
        if self
            .frames
            .back()
            .is_none_or(|g| !replay && g.tick != game.tick)
        {
            let frame = capture(self);
            self.frames.push_back(frame);
        }
        self.still = None;
        if replay {
            let time = self.frames[0]
                .tick
                .saturating_add((game.tick - self.cut) / 4);
            let i = self.frames.partition_point(|g| g.tick <= time);
            return (Some(self.frames[i - 1].clone()), changed);
        }
        (None, changed)
    }
}

fn speed(c: &Car) -> f32 {
    smooth((c.speed.hypot(c.lateral) - 4.) / 34.)
}

// Only open the matching driver's opaque cabin. Keep the actual bonnet,
// mirrors, roof, livery and every other vehicle in the scene.
fn mounted(c: &Car, hood: bool, look: Look, blocks: &mut Vec<Block>) -> Camera {
    // Read the actual window volume instead of duplicating the fleet catalog.
    // Upright vans use a bevel for the glass rather than a sloped greenhouse.
    let cabin = blocks.iter().enumerate().find_map(|(i, b)| {
        if !(b.shape == Shape::Glass || (b.shape == Shape::Bevel && b.color == 0x426781))
            || b.size.z < 0.9
            || b.size.x < 1.
            || b.yaw != c.yaw
            || b.pitch != c.pitch
            || b.roll != c.roll
        {
            return None;
        }
        let q = Pos::new(b.pos.x - c.pos.x, b.pos.y - c.pos.y, b.pos.z - c.pos.z)
            .unrotated(c.yaw, c.pitch, c.roll);
        (q.x.abs() < 0.05 && q.z.abs() < 1.6 && (0.85..2.).contains(&q.y)).then_some((i, q, b.size))
    });
    let local = if let Some((i, q, size)) = cabin {
        let height = q.y + 0.12 * size.y;
        let nose = q.z + size.z * 0.5;
        if hood {
            Pos::new(0., q.y - size.y * 0.5 + 0.25, nose + 0.08)
        } else {
            blocks.remove(i);
            // A dark dash and a single high-contrast rev strip read even at 80x24.
            let z = nose - (size.z * 0.31).min(0.85);
            let mut part = |x, y, depth, w, h, d, color| {
                blocks.push(Block::part(
                    c.pos,
                    Pos::new(x, height + y, z + depth),
                    Pos::new(w, h, d),
                    color,
                    c.yaw,
                    c.pitch,
                    c.roll,
                ))
            };
            part(0., -0.34, 0.58, 1.73, 0.25, 0.23, 0x182333);
            let width = 0.06 + 0.39 * speed(c);
            part(
                -0.56 + width * 0.5,
                -0.235,
                0.455,
                width,
                0.032,
                0.015,
                if speed(c) > 0.85 { 0xff7941 } else { 0x6bfff1 },
            );
            for side in [-1., 1.] {
                part(side * 0.79, 0., 0.83, 0.065, 0.89, 0.085, 0x242c38);
            }
            Pos::new(-0.32, height, z)
        }
    } else {
        // Open vehicles have no windshield to remove.
        if hood {
            Pos::new(0., 1.28, 0.9)
        } else {
            Pos::new(0., 1.67, 0.2)
        }
    };
    let orient = |p: Pos| point(p.rotated(c.yaw, c.pitch, c.roll));
    let eye = point(c.pos) + orient(local);
    let dir =
        orient(Pos::new(0., 0., 1.).rotated(look.yaw, (look.pitch - 0.065).clamp(-1.42, 1.42), 0.));
    Camera::new(eye, eye + dir)
        .up(orient(Pos::new(0., 1., 0.)))
        .fov(f64::from(60. * look.zoom.clamp(0.35, 2.).sqrt()).to_radians())
        .clip(0.045, 155.)
}

pub(super) fn lens(
    motion: &mut pose::Motion,
    game: &Game,
    p: &Player,
    blocks: &mut Vec<Block>,
    start: usize,
    mode: CameraMode,
    mut look: Look,
) -> (Camera, bool) {
    let vehicle = p.car.and_then(|id| game.cars.get(id).map(|c| (id, c)));
    let indoor = super::world::inside(p.pos) || p.train.is_some();
    let first = matches!(
        mode,
        CameraMode::First | CameraMode::Cockpit | CameraMode::Hood
    );
    let action = vehicle.is_none()
        && p.train.is_none()
        && (p.gait.airborne || p.perched || p.jump_floor.is_some());
    match mode {
        CameraMode::Replay => {
            // Slow three-quarter tracking shot; time comes from the recorded tick.
            look.yaw +=
                0.94 + 0.42 * ((game.tick % 360) as f32 * std::f32::consts::TAU / 360.).sin();
            look.pitch += 0.09;
            look.zoom *= 1.22;
        }
        CameraMode::Photo => look.zoom *= 1.25,
        CameraMode::Chase if action && look.pitch.abs() < 0.35 => {
            // Fade the automatic landing view out as the player aims. Stacking
            // it on a manual overhead orbit shortens the boom's horizontal
            // reach even above an unobstructed deck.
            let assist = 1. - smooth(look.pitch.abs() / 0.35);
            look.pitch -= assist * (0.21 + (-p.vertical_speed * 0.018).clamp(0., 0.13));
            // A low wall behind a jumper can force an abrupt first-person cut.
            // Try a steeper sight line before the normal collision sweep. Never
            // discard a parapet: the final pose still checks all geometry.
            let pivot = Pos::new(p.pos.x, p.pos.y + 1.63, p.pos.z);
            let clearance = |pitch: f32| {
                let delta = Pos::new(0., 0., -3.).rotated(
                    p.yaw + look.yaw,
                    (pitch - 0.255).clamp(-1.42, 1.42),
                    0.,
                );
                blocks[..start]
                    .iter()
                    .filter(|b| {
                        let reach = 3.2 + (b.size.x + b.size.y + b.size.z) * 0.5;
                        (b.pos.x - pivot.x).abs() < reach && (b.pos.z - pivot.z).abs() < reach
                    })
                    .map(|b| pose::hit(pivot, delta, b, 0.19))
                    .fold(1_f32, f32::min)
            };
            let room = clearance(look.pitch);
            let lift = assist * 0.38;
            if room < 0.75 && clearance(look.pitch - lift) > room + 0.2 {
                look.pitch -= lift;
            }
        }
        CameraMode::Chase => {
            if let Some((_, c)) = vehicle {
                look.zoom *= 1. - 0.08 * speed(c);
                look.yaw += (c.lateral * 0.012 - c.yaw_rate * 0.038).clamp(-0.14, 0.14) * speed(c);
            }
        }
        _ => {}
    }
    let (mut camera, hidden) = if let Some((_, c)) = vehicle
        && matches!(mode, CameraMode::Cockpit | CameraMode::Hood)
    {
        // Hide the door transfer animation before attaching the dashboard.
        blocks.truncate(start);
        (mounted(c, mode == CameraMode::Hood, look, blocks), false)
    } else {
        motion.camera(
            p,
            &blocks[..start],
            first,
            indoor,
            look,
            vehicle.map(|(_, c)| c),
        )
    };
    if let Some((_, c)) = vehicle
        && !matches!(mode, CameraMode::Photo | CameraMode::Replay)
    {
        camera.fov_y += f64::from(13. * speed(c)).to_radians();
    } else if matches!(mode, CameraMode::Photo | CameraMode::Replay) {
        camera.fov_y = 46_f64.to_radians();
    }
    (camera, hidden)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_shares_captures_but_not_cuts_or_same_tick_edits() {
        let mut g = Game {
            players: vec![Player::default(); 2],
            cars: vec![Car::default()],
            ..Game::default()
        };
        let mut left = Director::default();
        let mut right = Director::default();
        left.select(&g, CameraMode::Chase);
        right.select_with_peers(&g, CameraMode::First, std::iter::once(&left));
        assert!(Rc::ptr_eq(&left.frames[0], &right.frames[0]));

        g.tick = 1;
        left.select(&g, CameraMode::Chase);
        g.cars[0].suspension[3] = -0.;
        right.select_with_peers(&g, CameraMode::First, std::iter::once(&left));
        assert!(!Rc::ptr_eq(&left.frames[1], &right.frames[1]));
        g.cars[0].suspension[3] = 0.;
        right.select_with_peers(&g, CameraMode::First, std::iter::once(&left));
        assert!(right.frames[1].cars[0].suspension[3].is_sign_negative());
        g.players[1].visited.push("quay".into());
        let still = right
            .select_with_peers(&g, CameraMode::Photo, std::iter::once(&left))
            .0
            .unwrap();
        assert_eq!(still.players[1].visited.len(), 1);
        g.tick = 91;
        left.select(&g, CameraMode::Chase);
        assert_eq!(left.frames.len(), 1);
        assert_eq!(right.select(&g, CameraMode::Replay).0.unwrap().tick, 0);
    }

    #[test]
    fn same_tick_cuts_reuse_the_frame_or_outgoing_still() {
        let g = Game::default();
        for mode in [CameraMode::Chase, CameraMode::Replay] {
            let mut seat = Director::default();
            let still = seat.select(&g, CameraMode::Photo).0.unwrap();
            seat.select(&g, mode);
            assert!(seat.still.is_none());
            assert!(Rc::ptr_eq(&still, &seat.frames[0]));
            let again = seat.select(&g, CameraMode::Photo).0.unwrap();
            assert!(Rc::ptr_eq(&still, &again));
            assert_eq!(seat.frames.len(), 1);
        }
    }

    #[test]
    fn lagging_seat_reuses_only_exact_history_and_skips_peers_on_repaint() {
        let mut g = Game {
            players: vec![Player::default()],
            ..Game::default()
        };
        g.players[0].yaw = f32::from_bits(0x7fc0_0001);
        let mut ahead = Director::default();
        for tick in [2, 5, 9] {
            g.tick = tick;
            ahead.select(&g, CameraMode::Chase);
        }
        g.tick = 5;
        let mut seat = Director::default();
        seat.select_with_peers(&g, CameraMode::Chase, [&ahead].into_iter());
        assert_eq!(seat.frames.len(), 1);
        assert!(Rc::ptr_eq(&seat.frames[0], &ahead.frames[1]));

        g.players[0].yaw = f32::from_bits(0x7fc0_0002);
        seat.select_with_peers(
            &g,
            CameraMode::Chase,
            std::iter::once_with(|| panic!("repeat")),
        );
        assert!(Rc::ptr_eq(&seat.frames[0], &ahead.frames[1]));
        let photo = seat
            .select_with_peers(&g, CameraMode::Photo, [&ahead].into_iter())
            .0
            .unwrap();
        assert_eq!(photo.players[0].yaw.to_bits(), 0x7fc0_0002);
        assert!(!Rc::ptr_eq(&photo, &seat.frames[0]));
    }

    #[test]
    fn photo_previews_read_only_the_existing_shutter() {
        let mut d = Director::default();
        let mut game = crate::fresh(1);
        game.tick = 12;
        assert!(d.photo_preview(&game).is_none());
        let still = d.select(&game, CameraMode::Photo).0.unwrap();
        game.tick += 1;
        game.players[0].pos.x += 10.;
        for _ in 0..3 {
            assert!(Rc::ptr_eq(&still, &d.photo_preview(&game).unwrap()));
            assert_eq!(d.last, Some(12));
            assert!(d.frames.is_empty());
        }
        assert!(Rc::ptr_eq(
            &still,
            &d.select(&game, CameraMode::Photo).0.unwrap()
        ));
        game.tick = 11;
        assert!(d.photo_preview(&game).is_none());
        game.tick = 14;
        game.players.clear();
        assert!(d.photo_preview(&game).is_none());
    }

    #[test]
    fn shutter_replay_and_rewind_are_seat_local() {
        let mut director = Director::default();
        let mut g = Game::default();
        for t in 0..100 {
            g.tick = t;
            director.select(&g, CameraMode::Chase);
            director.select(&g, CameraMode::Chase);
        }
        assert_eq!(director.frames.len(), 90);
        assert_eq!(director.select(&g, CameraMode::Replay).0.unwrap().tick, 10);
        g.tick += 8;
        assert_eq!(director.select(&g, CameraMode::Replay).0.unwrap().tick, 12);
        director.select(&g, CameraMode::Photo);
        g.tick += 20;
        assert_eq!(director.select(&g, CameraMode::Photo).0.unwrap().tick, 107);
        g.tick = 1;
        assert_eq!(director.select(&g, CameraMode::Photo).0.unwrap().tick, 1);
        assert!(director.frames.is_empty());
    }
    #[test]
    fn cockpit_opens_only_the_local_glass_and_hood_stays_ahead() {
        let c = Car::default();
        let glass =
            |x| Block::new(Pos::new(x, 1.3, 0.), 1.7, 0.6, 2.4, 0x49718a).shaped(Shape::Glass);
        let mut blocks = vec![glass(0.), glass(3.)];
        let hood = mounted(&c, true, Look::default(), &mut blocks);
        assert_eq!(blocks.len(), 2);
        let cab = mounted(&c, false, Look::default(), &mut blocks);
        assert!(hood.eye.z < cab.eye.z);
        assert_eq!(blocks.iter().filter(|b| b.shape == Shape::Glass).count(), 1);
        assert_eq!(blocks[0].pos.x, 3.);
        assert!(
            speed(&Car {
                speed: 40.,
                ..Default::default()
            }) > speed(&c)
        );
    }
    #[test]
    fn airborne_boom_clears_a_lip_but_not_a_wall() {
        let mut p = Player {
            pos: Pos::new(0., 100., 0.),
            ..Default::default()
        };
        p.gait.airborne = true;
        let shot = |height| {
            let mut blocks = vec![Block::new(
                Pos::new(0., 100. + height / 2., -1.6),
                6.,
                height,
                0.2,
                0x808080,
            )];
            lens(
                &mut pose::Motion::default(),
                &Game::default(),
                &p,
                &mut blocks,
                1,
                CameraMode::Chase,
                Look::default(),
            )
            .0
        };
        assert!(shot(2.3).eye.z > 2.);
        assert!(shot(6.).eye.z < 1.6);
    }
}
