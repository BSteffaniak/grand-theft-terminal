#[cfg(feature = "client")]
mod autosave;
mod buses;
mod city;
#[cfg(feature = "client")]
mod client;
mod districts;
mod encounters;
mod env;
mod ferry;
mod flight;
mod impact;
mod jobs;
#[cfg(test)]
mod journey;
mod machines;
mod marine;
#[cfg(feature = "client")]
mod mesh;
mod model;
#[cfg(feature = "native")]
mod native;
mod net;
mod people;
mod places;
#[cfg(all(test, feature = "client"))]
mod postcards;
mod recreation;
#[cfg(feature = "client")]
mod render;
mod scene;
#[cfg(feature = "client")]
mod stage;
mod store;
mod transit;
mod world;
use model::*;
use std::{
    io,
    path::{Path, PathBuf},
    time::Instant,
};

fn new_player(index: usize) -> Player {
    let mut pos = world::spawn();
    if index % 2 == 1 {
        pos = world::walk(pos, 0.65, 0., 0);
    }
    Player {
        pos,
        yaw: std::f32::consts::PI,
        cash: 350,
        hp: 100,
        msg: "PORT MERIDIAN  •  Tab guide   M map   E interact".into(),
        until: 160,
        ..Default::default()
    }
}
fn fresh(count: usize) -> Game {
    Game {
        players: (0..count).map(new_player).collect(),
        cars: city::cars(),
        ..Default::default()
    }
}
fn clean(v: f32) -> f32 {
    if v.is_finite() { v.clamp(-1., 1.) } else { 0. }
}
fn advance(g: &mut Game, inputs: &[Input]) {
    // Keep ordinary rosters on the stack, but don't truncate larger saves.
    let mut inline = [Input::default(); 16];
    let mut overflow;
    let controls = if let Some(slice) = inline.get_mut(..g.players.len()) {
        slice
    } else {
        overflow = vec![Input::default(); g.players.len()];
        &mut overflow[..]
    };
    for (out, input) in controls.iter_mut().zip(inputs) {
        let mut cmd = *input;
        cmd.turn = clean(cmd.turn);
        cmd.look_yaw = if cmd.look_yaw.is_finite() {
            cmd.look_yaw
                .clamp(-std::f32::consts::PI, std::f32::consts::PI)
        } else {
            0.
        };
        cmd.forward = clean(cmd.forward);
        cmd.strafe = clean(cmd.strafe);
        *out = cmd;
    }
    advance_controls(g, controls);
}
fn advance_controls(g: &mut Game, controls: &[Input]) {
    g.tick += 1;
    buses::advance(g);
    districts::advance(g);
    impact::advance(g);
    encounters::advance(g);
    for (i, cmd) in controls.iter().copied().enumerate() {
        let p = &mut g.players[i];
        if p.car.is_none() {
            p.yaw = (p.yaw + cmd.turn * 0.076 + cmd.look_yaw).rem_euclid(std::f32::consts::TAU);
        }
        let mut cmd = cmd;
        if flight::mounted(g, i)
            || machines::mounted(g, i)
            || recreation::mounted(g, i)
            || marine::mounted(g, i)
            || cmd.action == 'e'
            || cmd.action == 'f'
            || g.players[i].pos.x > 5100.
            || g.players[i].pos.z < -8200.
        {
            let consumed = if flight::mounted(g, i) {
                flight::ride(g, i, cmd)
            } else if machines::mounted(g, i) {
                machines::ride(g, i, cmd)
            } else if recreation::mounted(g, i) {
                recreation::ride(g, i, cmd)
            } else if marine::mounted(g, i) {
                marine::ride(g, i, cmd)
            } else {
                flight::ride(g, i, cmd)
                    || marine::ride(g, i, cmd)
                    || machines::ride(g, i, cmd)
                    || recreation::ride(g, i, cmd)
            };
            if consumed {
                jobs::act(g, i, '\0');
                continue;
            }
        }
        if encounters::ride(g, i, cmd) {
            cmd.action = '\0';
        }
        let p = &mut g.players[i];
        let origin = p.pos;
        let mut on_foot = false;
        let mut action = cmd.action;
        if p.car.is_none() {
            let available = !p.gait.airborne && !p.perched;
            let bus = available
                && (buses::ride(g, i, cmd)
                    || ferry::ride(g, i, cmd)
                    || city::street_ride(g, i, cmd));
            if bus {
                action = '\0';
            }
            let riding = bus || available && transit::ride(g, i, cmd);
            if riding {
                if action == 'e' {
                    action = '\0';
                }
            } else {
                let p = &mut g.players[i];
                let (s, c) = p.yaw.sin_cos();
                let speed =
                    if cmd.run { 6.0 } else { 3.1 } / 30. / cmd.forward.hypot(cmd.strafe).max(1.);
                world::motion_live(
                    p,
                    (s * cmd.forward + c * cmd.strafe) * speed,
                    (c * cmd.forward - s * cmd.strafe) * speed,
                    cmd.handbrake,
                    g.tick,
                    &g.changes,
                );
                let destination = p.pos;
                if people::blocked(g, origin, destination) {
                    g.players[i].pos = origin;
                }
                on_foot = true;
                let p = &mut g.players[i];
                p.step_gait(origin, cmd.run);
                if p.gait.airborne || p.perched {
                    action = '\0';
                }
                if action == 'e' {
                    // A closed door must not turn a boarding attempt into car theft.
                    if let Some(board) = transit::prompt(g, i) {
                        g.players[i].say(g.tick, board);
                        action = '\0';
                    } else if people::interact(g, i) || world::interact(g, i) {
                        action = '\0';
                    }
                }
            }
        }
        if !on_foot {
            let p = &mut g.players[i];
            p.jump_held = cmd.handbrake;
            p.step_gait(p.pos, false);
        }
        if action == 'f' && places::buy_breakfast(g, i) {
            action = '\0';
        }
        jobs::act(g, i, action);
        if action == 'l' {
            places::select(g, i);
        }
    }
    city::tick(g, controls);
    for seat in 0..g.players.len() {
        places::visit(g, seat);
    }
}
fn prompt(g: &Game, i: usize) -> String {
    if let Some(hint) = flight::prompt(g, i)
        .or_else(|| marine::prompt(g, i))
        .or_else(|| machines::prompt(g, i))
        .or_else(|| recreation::prompt(g, i))
        .or_else(|| encounters::prompt(g, i))
    {
        return hint;
    }
    let p = &g.players[i];
    if p.perched && p.gait.airborne {
        return "Hold Space · W climb · S descend · Q/R traverse · release to drop".into();
    }
    if p.gait.airborne {
        return if p.vertical_speed > 0. {
            "Jumping"
        } else {
            "Falling"
        }
        .into();
    }
    if p.car.is_none()
        && p.train.is_none()
        && let Some(text) = buses::prompt(g, i)
            .or_else(|| ferry::prompt(g, i))
            .or_else(|| city::street_prompt(g, i))
    {
        return text;
    }
    if let Some(offer) = places::breakfast(g, i) {
        return offer;
    }
    if p.car.is_none()
        && let Some(text) = transit::prompt(g, i)
            .or_else(|| people::prompt(g, i))
            .or_else(|| world::prompt(g, i))
    {
        return text;
    }
    let hint = jobs::prompt(g, i);
    if hint.is_empty() {
        districts::prompt(g, i).unwrap_or_else(|| places::guide(g, i))
    } else {
        hint
    }
}
#[cfg(feature = "client")]
struct Session {
    game: Game,
    seats: Vec<usize>,
    remote: Option<net::Remote>,
    saves: Option<autosave::Autosave>,
}
#[cfg(feature = "client")]
impl Session {
    fn finish(&mut self) -> io::Result<()> {
        if let Some(writer) = self.saves.take() {
            writer.finish(Some(&self.game))?;
        }
        Ok(())
    }

    fn step(&mut self, mut inputs: Vec<Input>) -> io::Result<()> {
        if let Some(link) = &mut self.remote {
            if let Some(game) = link.step(inputs)? {
                self.game = game;
            }
            return Ok(());
        }
        if self.saves.as_ref().is_some_and(autosave::Autosave::failed) {
            return self.finish();
        }
        if self.seats.len() == 1 && inputs.first().is_some_and(|c| c.action == 'c') {
            inputs[0].action = '\0';
            // Wait in place rather than teleporting a moving support out from under a rider.
            for _ in 0..27000 {
                advance(&mut self.game, &[]);
            }
        }
        let previous: Vec<_> = self.game.players.iter().map(|p| p.cash).collect();
        advance(&mut self.game, &inputs);
        if self.game.tick.is_multiple_of(300)
            || self
                .game
                .players
                .iter()
                .zip(previous)
                .any(|(p, before)| p.cash != before)
            || inputs.iter().any(|c| c.action == 'e')
        {
            self.saves
                .as_ref()
                .expect("local writer")
                .submit(&self.game);
        }
        Ok(())
    }
}
#[cfg(feature = "client")]
impl Drop for Session {
    fn drop(&mut self) {
        if let Err(e) = self.finish() {
            eprintln!("Could not save on close: {e}");
        }
    }
}

fn script(t: u64, i: usize) -> Input {
    Input {
        forward: 1.,
        turn: if (t + i as u64 * 17) % 180 < 25 {
            0.8
        } else {
            0.
        },
        run: t % 500 < 170,
        action: if t % 270 == 30 { 'e' } else { '\0' },
        ..Default::default()
    }
}
fn hash(g: &Game) -> u64 {
    serde_json::to_vec(g)
        .unwrap()
        .into_iter()
        .fold(0xcbf29ce484222325, |v, b| {
            (v ^ u64::from(b)).wrapping_mul(0x100000001b3)
        })
}
fn bench(ticks: u64, n: usize, dispersed: bool) {
    let mut g = fresh(n);
    for (i, p) in g.players.iter_mut().enumerate() {
        let (x, z) = if dispersed {
            (
                ((i * 37 % 119) as f32 - 59.) * 80.,
                ((i * 19 % 95) as f32 - 47.) * 80.,
            )
        } else {
            ((i % 10) as f32 - 5., 6. + (i / 10) as f32 * 0.45)
        };
        p.pos = Pos::new(x, world::height(x, z), z);
    }
    let mut samples = Vec::new();
    let started = Instant::now();
    for t in 0..ticks {
        let input: Vec<_> = (0..n).map(|i| script(t, i)).collect();
        let t0 = Instant::now();
        advance(&mut g, &input);
        samples.push(t0.elapsed().as_nanos());
    }
    samples.sort_unstable();
    let scene = scene::blocks(&g, 0);
    // Report an observable scene signature independently of the simulation hash.
    let signature = scene.iter().fold(0u32, |h, b| {
        h.rotate_left(5) ^ b.pos.x.to_bits() ^ b.size.y.to_bits() ^ b.color
    });
    println!(
        "scene {signature:08x} · daylight {:.2} · {}",
        env::light(g.tick),
        prompt(&g, 0)
    );
    println!(
        "{ticks} ticks · {n} seats · {:?} elapsed · p95 {} ns · p99 {} ns · {} visible blocks · {} · {:016x}",
        started.elapsed(),
        samples[samples.len() * 95 / 100],
        samples[samples.len() * 99 / 100],
        scene.len(),
        env::clock(g.tick),
        hash(&g)
    );
}
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    #[cfg(feature = "client")]
    if let Err(unknown) = stage::Renderer::from_env() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, unknown));
    }
    let cmd = args.first().map(String::as_str).unwrap_or("play");
    let arg = |i: usize| {
        args.get(i)
            .map(String::as_str)
            .filter(|s| !s.starts_with("--"))
    };
    let dir = if let Some(index) = args.iter().position(|s| s == "--world") {
        PathBuf::from(arg(index + 1).ok_or_else(|| io::Error::other("missing --world directory"))?)
    } else {
        PathBuf::from(if cmd == "server" || cmd == "host" {
            ".gtt/server"
        } else {
            ".gtt/local"
        })
    };
    // Only one process can own local or hosted world state. Lock the inode, not
    // its existence: a crashed process must never leave a stale reservation.
    let _lease = if matches!(cmd, "play" | "host" | "server" | "restore") {
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(&dir)?;
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("owner.lock"))?;
        file.try_lock().map_err(|e| {
            io::Error::other(format!("Cannot reserve world {}: {e}", dir.display()))
        })?;
        Some(file)
    } else {
        None
    };
    match cmd {
        "play" | "join" => {
            #[cfg(feature = "client")]
            {
                let n = if args.iter().any(|a| a == "--split") {
                    2
                } else {
                    1
                };
                let session = if cmd == "join" {
                    let (remote, game, seats) =
                        net::Remote::connect(arg(1).unwrap_or("127.0.0.1:4410"), n)?;
                    Session {
                        game,
                        seats,
                        remote: Some(remote),
                        saves: None,
                    }
                } else {
                    let mut game = store::load(&dir)?.unwrap_or_else(|| fresh(n));
                    while game.players.len() < n {
                        game.players.push(new_player(game.players.len()));
                    }
                    Session {
                        game,
                        seats: (0..n).collect(),
                        remote: None,
                        saves: Some(autosave::Autosave::new(dir)?),
                    }
                };
                if args.iter().any(|a| a == "--native") {
                    #[cfg(feature = "native")]
                    return native::run(session);
                    #[cfg(not(feature = "native"))]
                    return Err(io::Error::other(
                        "rebuild with --features native for BTerm pointer lock",
                    ));
                }
                client::run(session)
            }
            #[cfg(not(feature = "client"))]
            {
                Err(io::Error::other("rebuild with --features client"))
            }
        }
        "server" | "host" => {
            let mut game = store::load(&dir)?.unwrap_or_else(|| fresh(0));
            game.pvp = args.iter().any(|a| a == "--pvp");
            net::serve(
                arg(1).unwrap_or("127.0.0.1:4410"),
                &dir,
                game,
                net::HostOptions {
                    pause_when_empty: args.iter().any(|a| a == "--pause-when-empty"),
                    locked_roster: args.iter().any(|a| a == "--locked-roster"),
                },
            )
        }
        "verify-world" => {
            world::validate().map_err(io::Error::other)?;
            println!("Port Meridian: world validation passed");
            Ok(())
        }
        "bench" | "--headless" => {
            bench(
                arg(1)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(7200u64)
                    .clamp(1, 2000000),
                arg(2)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(1usize)
                    .clamp(1, 128),
                args.iter().any(|a| a == "--spread"),
            );
            Ok(())
        }
        "backup" | "restore" => {
            let path = Path::new(arg(1).ok_or_else(|| io::Error::other("specify backup file"))?);
            if cmd == "backup" {
                if let Some(index) = args.iter().position(|s| s == "--previous") {
                    #[cfg(feature = "client")]
                    return store::backup_previous(
                        &dir,
                        path,
                        arg(index + 1)
                            .and_then(|n| n.parse().ok())
                            .ok_or_else(|| io::Error::other("expected --previous 1 or 2"))?,
                    );
                    #[cfg(not(feature = "client"))]
                    return Err(io::Error::other(format!(
                        "{} requires client support",
                        args[index]
                    )));
                }
                store::backup(&dir, path)
            } else {
                store::restore(&dir, path)
            }
        }
        "help" | "--help" | "-h" => {
            println!(
                "Grand Theft Terminal • Port Meridian\n  gtt play [--split] [--native] [--world DIR]\n  gtt server|host [HOST:PORT] [--world DIR] [--pvp] [--pause-when-empty] [--locked-roster]\n  gtt join [HOST:PORT] [--split]\n  gtt backup|restore FILE [--world DIR]\n  gtt verify-world | bench [TICKS] [SEATS] [--spread]\n\n  GTT_RENDER=raster3d-auto|raster3d|classic chooses who draws the city (default: raster3d-auto)"
            );
            Ok(())
        }
        _ => Err(io::Error::other("Unknown command. Try gtt --help")),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inline_controls_match_collected_every_tick() {
        for count in [1, 16, 17] {
            let mut game = fresh(count);
            let mut reference = game.clone();
            for supplied in [count + 1, 0, count - 1, count] {
                let inputs = vec![
                    Input {
                        turn: f32::NAN,
                        look_yaw: 5.,
                        forward: 2.,
                        strafe: f32::NEG_INFINITY,
                        ..Default::default()
                    };
                    supplied
                ];
                let expected: Vec<_> = (0..count)
                    .map(|i| {
                        if i < supplied {
                            Input {
                                forward: 1.,
                                look_yaw: std::f32::consts::PI,
                                ..Default::default()
                            }
                        } else {
                            Input::default()
                        }
                    })
                    .collect();
                advance(&mut game, &inputs);
                advance_controls(&mut reference, &expected);
                assert!(
                    serde_json::to_vec(&game).unwrap() == serde_json::to_vec(&reference).unwrap(),
                    "{count} seats, {supplied} supplied"
                );
            }
        }
    }

    #[test]
    fn gait_controls_and_mid_blend_replay() {
        let mut game = fresh(1);
        let mut cmd = Input {
            strafe: 1.,
            ..Default::default()
        };
        let start = game.players[0].clone();
        for _ in 0..Gait::STEPS {
            advance(&mut game, &[cmd]);
        }
        let p = &game.players[0];
        assert_eq!(p.yaw, start.yaw);
        assert_eq!(p.gait.heading, 90);
        assert_eq!(p.gait.blend(), (1., 0.));
        assert!((p.pos.dist(start.pos) - 3.1 / 6.).abs() < 0.001);
        let (blocks, first) = scene::with_avatar(&game, 0);
        assert!((blocks[first].yaw - p.yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        cmd.run = true;
        cmd.strafe = 0.;
        cmd.forward = -1.;
        let before = p.stride;
        advance(&mut game, &[cmd]);
        let p = &game.players[0];
        assert!(before.wrapping_sub(p.stride) < 9000 && p.stride != before);
        assert!((0.01..0.99).contains(&p.gait.blend().1));
        let mut replay: Game = serde_json::from_slice(&serde_json::to_vec(&game).unwrap()).unwrap();
        for _ in 1..Gait::STEPS {
            advance(&mut game, &[cmd]);
            advance(&mut replay, &[cmd]);
            assert_eq!(hash(&game), hash(&replay));
        }
        assert_eq!(game.players[0].gait.blend(), (1., 1.));
        let stopped = game.players[0].stride;
        for _ in 0..Gait::STEPS {
            advance(
                &mut game,
                &[Input {
                    run: true,
                    ..Default::default()
                }],
            );
        }
        assert_eq!(game.players[0].stride, stopped);
        assert_eq!(game.players[0].gait, Gait::default());
    }
    #[test]
    fn replay_is_not_affected_by_observers() {
        let mut a = fresh(2);
        let mut b = a.clone();
        for t in 0..600 {
            let inputs = [script(t, 0), script(t, 1)];
            advance(&mut a, &inputs);
            advance(&mut b, &inputs);
            if t % 30 == 0 {
                for i in 0..2 {
                    assert!(!scene::blocks(&b, i).is_empty());
                }
            }
        }
        assert_eq!(hash(&a), hash(&b));
        assert_ne!(hash(&a), hash(&fresh(2)));
    }
    #[test]
    fn last_loaf_is_sold_once() {
        let mut g = fresh(2);
        for p in &mut g.players {
            p.pos = Pos::new(24., 0., 21.);
            p.hp = 50;
        }
        let key = "city/first-rise/stock";
        g.changes.insert(key.into(), 1);
        let buy = Input {
            action: 'f',
            ..Default::default()
        };
        advance(&mut g, &[buy, buy]);
        assert_eq!(g.changes[key], 0);
        assert_eq!((g.players[0].cash, g.players[1].cash), (345, 350));
        assert_eq!((g.players[0].hp, g.players[1].hp), (75, 50));
    }
    #[test]
    fn bakery_shift_is_three_seconds_and_pays_once() {
        let mut g = fresh(1);
        g.players[0].pos = Pos::new(24., 0., 21.);
        let starting = g.players[0].cash;
        for _ in 0..89 {
            advance(&mut g, &[]);
        }
        assert_eq!(g.players[0].cash, starting);
        advance(&mut g, &[]);
        let paid = g.players[0].cash;
        assert!(paid > starting);
        for _ in 0..100 {
            advance(&mut g, &[]);
        }
        assert_eq!(g.players[0].cash, paid);
    }
    #[test]
    fn mouse_delta_is_per_seat_and_not_a_held_turn() {
        let mut g = fresh(2);
        let before = g.players[1].yaw;
        advance(
            &mut g,
            &[Input {
                look_yaw: 0.43,
                ..Default::default()
            }],
        );
        advance(
            &mut g,
            &[Input {
                look_yaw: f32::NAN,
                ..Default::default()
            }],
        );
        assert!((g.players[0].yaw - before - 0.43).abs() < 1e-5);
        assert_eq!(g.players[1].yaw, before);
    }
    #[test]
    fn invalid_axes_are_idle() {
        let mut a = fresh(1);
        let mut b = a.clone();
        advance(
            &mut a,
            &[Input {
                turn: f32::INFINITY,
                forward: f32::NAN,
                ..Default::default()
            }],
        );
        advance(&mut b, &[]);
        assert_eq!(hash(&a), hash(&b));
    }
}
