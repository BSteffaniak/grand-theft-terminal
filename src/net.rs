//! Private, pinned TLS transport. See NET.md for trust and capacity limits.
use crate::model::{Car, Game, Input, Pos};
use rustls::{
    ServerConfig, ServerConnection, StreamOwned, crypto::ring, pki_types::PrivatePkcs8KeyDer,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::{
    env, fs,
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

const VERSION: u8 = 2;
const DEFAULT_CAP: usize = 16;
const MAX_CAP: usize = 128;

fn player_cap(value: Option<&str>) -> io::Result<usize> {
    let Some(value) = value else {
        return Ok(DEFAULT_CAP);
    };
    value
        .parse()
        .ok()
        .filter(|n| (1..=MAX_CAP).contains(n))
        .ok_or_else(|| io::Error::other("GTT_MAX_PLAYERS must be 1..=128"))
}
const COMMAND: usize = 2048;
const SNAPSHOT: usize = 2 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);
const STALE: Duration = Duration::from_millis(250);
const TICK: Duration = Duration::from_nanos(1_000_000_000 / 30);
const PREFIX: &str = "net:v1:";

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid GTT message")
}
fn closed() -> io::Error {
    io::Error::new(
        io::ErrorKind::ConnectionAborted,
        "GTT connection closed or join refused",
    )
}
fn token() -> io::Result<String> {
    env::var("GTT_TOKEN")
        .ok()
        .filter(|s| !s.trim().is_empty() && s.len() <= 256)
        .ok_or_else(|| io::Error::other("set GTT_TOKEN to a private random token (1–256 bytes)"))
}

fn digest(bytes: &[u8]) -> String {
    let sha256 = ring::cipher_suite::TLS13_AES_128_GCM_SHA256
        .tls13()
        .unwrap()
        .common
        .hash_provider;
    sha256
        .hash(bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn create(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut opts = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.create_new(true).write(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn server_config(dir: &Path) -> io::Result<ServerConfig> {
    fs::create_dir_all(dir)?;
    let key = dir.join("server.key");
    let cert = dir.join("server.der");
    if !key.try_exists()? && !cert.try_exists()? {
        let pair = rcgen::generate_simple_self_signed(vec!["gtt.local".into()])
            .map_err(io::Error::other)?;
        create(&key, &pair.key_pair.serialize_der())?;
        create(&cert, pair.cert.der())?;
    }
    ServerConfig::builder_with_provider(Arc::new(ring::default_provider()))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(io::Error::other)?
        .with_no_client_auth()
        .with_single_cert(
            vec![fs::read(cert)?.into()],
            PrivatePkcs8KeyDer::from(fs::read(key)?).into(),
        )
        .map_err(io::Error::other)
}

fn configure(socket: &TcpStream) -> io::Result<()> {
    socket.set_nodelay(true)?;
    socket.set_read_timeout(Some(TIMEOUT))?;
    socket.set_write_timeout(Some(TIMEOUT))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Hello {
    version: u8,
    token: String,
    secret: [u8; 32],
    count: usize,
}

fn receive<T: serde::de::DeserializeOwned>(stream: &mut impl Read, limit: usize) -> io::Result<T> {
    let mut header = [0; 4];
    stream.read_exact(&mut header)?;
    let n = u32::from_be_bytes(header) as usize;
    if n == 0 || n > limit {
        return Err(invalid());
    }
    let mut body = vec![0; n];
    stream.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(|_| invalid())
}

fn send(stream: &mut impl Write, body: &[u8], limit: usize) -> io::Result<()> {
    if body.len() > limit {
        return Err(invalid());
    }
    stream.write_all(&(body.len() as u32).to_be_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn validate(inputs: &[Input], count: usize) -> io::Result<()> {
    if inputs.len() != count
        || inputs.iter().any(|i| {
            ![i.forward, i.strafe, i.turn]
                .iter()
                .all(|v| (-1.0..=1.0).contains(v))
                || !"\0efbkhjxl".contains(i.action)
        })
    {
        return Err(invalid());
    }
    Ok(())
}

// The worker cannot submit another request until the authority replies. TCP
// supplies ordering; seat indices are assigned once and never taken from input.
struct Peer {
    id: String,
    count: usize,
    seats: Vec<usize>,
    commands: Receiver<Vec<Input>>,
    replies: SyncSender<Observation>,
    held: Vec<Input>,
    last: Instant,
    waiting: bool,
}

fn worker(
    socket: &TcpStream,
    config: Arc<ServerConfig>,
    password: &str,
    joins: SyncSender<Peer>,
) -> io::Result<()> {
    configure(socket)?;
    let mut tls = StreamOwned::new(
        ServerConnection::new(config).map_err(io::Error::other)?,
        socket,
    );
    let hello: Hello = receive(&mut tls, COMMAND)?;
    let count = hello.count;
    if hello.version != VERSION
        || !(1..=2).contains(&count)
        || digest(hello.token.as_bytes()) != digest(password.as_bytes())
    {
        return Err(closed());
    }
    let (tx, commands) = mpsc::sync_channel(1);
    let (replies, rx) = mpsc::sync_channel(1);
    joins
        .try_send(Peer {
            id: digest(&hello.secret),
            count,
            seats: vec![],
            commands,
            replies,
            held: vec![Input::default(); count],
            last: Instant::now(),
            waiting: true,
        })
        .map_err(|_| closed())?;
    loop {
        let frame = rx.recv_timeout(TIMEOUT).map_err(|_| closed())?;
        send(&mut tls, &frame.public, SNAPSHOT)?;
        send(&mut tls, &frame.private, SNAPSHOT - frame.public.len())?;
        let input: Vec<Input> = receive(&mut tls, COMMAND)?;
        validate(&input, count)?;
        tx.try_send(input).map_err(|_| closed())?;
    }
}

// Persist the verifier with the actors, so rollback/backup can't separate
// identity from ownership. No secret or verifier goes into observations.
fn assign(game: &mut Game, id: &str, count: usize, cap: usize) -> Option<Vec<usize>> {
    let key = format!("{PREFIX}{id}");
    // Low two bits store the original split count. Never let a reconnect
    // expand into the adjacent player's slot.
    if let Some(&packed) = game.changes.get(&key) {
        let packed = usize::try_from(packed).ok()?;
        let start = packed / 4;
        return (packed % 4 == count && start + count <= game.players.len())
            .then(|| (start..start + count).collect());
    }
    let start = game.players.len();
    if start + count > cap {
        return None;
    }
    let seats: Vec<_> = (start..start + count).collect();
    game.players
        .extend(seats.iter().copied().map(crate::new_player));
    game.changes.insert(key, (start * 4 + count) as i32);
    Some(seats)
}

// Explicit public allowlist. Positions retain the actor index, not the
// actor's inventory, finances, messages, task state or reconnect identity.
type Pose = (Pos, f32, Option<usize>, Option<usize>);
#[derive(Serialize, Deserialize)]
struct Public {
    tick: u64,
    pvp: bool,
    poses: Vec<Pose>,
    cars: Vec<Car>,
    world: BTreeMap<String, i32>,
}
struct Observation {
    public: Arc<Vec<u8>>,
    private: Vec<u8>,
}
fn public_frame(game: &Game) -> io::Result<Arc<Vec<u8>>> {
    let public = Public {
        tick: game.tick,
        pvp: game.pvp,
        poses: game
            .players
            .iter()
            .map(|p| (p.pos, p.yaw, p.car, p.train))
            .collect(),
        cars: game.cars.clone(),
        world: game
            .changes
            .iter()
            .filter(|(k, _)| {
                k.starts_with("light/")
                    || k.starts_with("service/")
                    || k.as_str() == "city/first-rise/stock"
            })
            .map(|(k, v)| (k.clone(), *v))
            .collect(),
    };
    encode(&public, SNAPSHOT).map(Arc::new)
}
fn observation(game: &Game, seats: &[usize], public: Arc<Vec<u8>>) -> io::Result<Observation> {
    let mut players = Vec::new();
    let mut changes = BTreeMap::new();
    for &i in seats {
        players.push((i, &game.players[i]));
        for scope in ["jobs", "places"] {
            let prefix = format!("{scope}:{i}:");
            for (k, v) in game
                .changes
                .range(prefix.clone()..)
                .take_while(|(k, _)| k.starts_with(&prefix))
            {
                changes.insert(k, v);
            }
        }
    }
    let private = encode(&(players, changes), SNAPSHOT - public.len())?;
    Ok(Observation { public, private })
}

fn encode(view: &impl Serialize, limit: usize) -> io::Result<Vec<u8>> {
    struct Frame(Vec<u8>, usize);
    impl Write for Frame {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if bytes.len() > self.1 - self.0.len() {
                return Err(io::Error::other("world exceeds GTT snapshot limit"));
            }
            self.0.write(bytes)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut frame = Frame(Vec::new(), limit);
    serde_json::to_writer(&mut frame, view)?;
    Ok(frame.0)
}

pub fn serve(addr: &str, dir: &Path, game: Game) -> io::Result<()> {
    let password = token()?;
    let listener = TcpListener::bind(addr)?;
    let setting = env::var_os("GTT_MAX_PLAYERS");
    let cap = player_cap(setting.as_ref().map(|s| s.to_str().unwrap_or("")))?;
    run(listener, dir, game, password, cap)
}

fn run(
    listener: TcpListener,
    dir: &Path,
    mut game: Game,
    password: String,
    cap: usize,
) -> io::Result<()> {
    if game.players.len() > cap {
        return Err(io::Error::other("saved players exceed GTT_MAX_PLAYERS"));
    }
    let stop = dir.join("STOP");
    let tls = Arc::new(server_config(dir)?);
    listener.set_nonblocking(true)?;
    eprintln!(
        "GTT listening on {} · {cap} seats · client pin: {}",
        listener.local_addr()?,
        dir.join("server.der").display()
    );
    let (joins, incoming) = mpsc::sync_channel(cap);
    let mut workers: Vec<(Arc<TcpStream>, thread::JoinHandle<()>)> = vec![];
    let mut peers: Vec<Peer> = vec![];
    let mut next = Instant::now();
    let mut saved = next;
    while !stop.try_exists()? {
        workers.retain(|(_, w)| !w.is_finished());
        for _ in 0..4 {
            let socket = match listener.accept() {
                Ok((s, _)) => s,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            if workers.len() >= cap + 4 {
                continue;
            }
            socket.set_nonblocking(false)?;
            let (config, token, tx) = (tls.clone(), password.clone(), joins.clone());
            let control = Arc::new(socket);
            let socket = control.clone();
            let handle = thread::Builder::new().spawn(move || {
                let _ = worker(&socket, config, &token, tx);
            })?;
            workers.push((control, handle));
        }
        let mut dirty = false;
        for mut peer in incoming.try_iter().take(cap) {
            let before = game.players.len();
            let Some(seats) = assign(&mut game, &peer.id, peer.count, cap) else {
                continue;
            };
            dirty |= game.players.len() != before;
            // Possession of the secret supersedes a stale connection.
            peers.retain(|old| old.id != peer.id);
            peer.seats = seats;
            peers.push(peer);
        }
        let mut inputs = vec![Input::default(); game.players.len()];
        peers.retain_mut(|peer| {
            match peer.commands.try_recv() {
                Ok(cmd) => {
                    peer.last = Instant::now();
                    peer.held = cmd;
                    peer.waiting = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => return false,
                Err(mpsc::TryRecvError::Empty) => (),
            }
            if peer.last.elapsed() < STALE {
                for (&seat, cmd) in peer.seats.iter().zip(&mut peer.held) {
                    inputs[seat] = *cmd;
                    cmd.action = '\0';
                }
            }
            true
        });
        let balances: Vec<_> = game.players.iter().map(|p| p.cash).collect();
        crate::advance(&mut game, &inputs);
        dirty |= game.players.iter().map(|p| p.cash).ne(balances);
        if dirty || saved.elapsed() >= Duration::from_secs(5) {
            crate::save(dir, &game)?;
            saved = Instant::now();
        }
        // Coalesce pending replies at high fanout; a stalled socket never
        // requests a second observation until its first one is consumed.
        let stride = match peers.len() {
            0..=16 => 1,
            17..=48 => 2,
            _ => 3,
        };
        if game.tick.is_multiple_of(stride) && peers.iter().any(|p| p.waiting) {
            let public = public_frame(&game)?;
            for peer in peers.iter_mut().filter(|p| p.waiting) {
                let frame = observation(&game, &peer.seats, public.clone())?;
                peer.waiting = false;
                let _ = peer.replies.try_send(frame);
            }
        }
        next += TICK;
        if next < Instant::now() {
            next = Instant::now();
        }
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    drop(listener);
    drop(peers);
    drop(incoming);
    for (socket, _) in &workers {
        let _ = socket.shutdown(std::net::Shutdown::Both);
    }
    for (_, worker) in workers {
        let _ = worker.join();
    }
    crate::save(dir, &game)?;
    fs::remove_file(stop)
}

#[cfg(feature = "client")]
pub use client::Remote;

#[cfg(any(feature = "client", test))]
mod client {
    use super::*;
    use rustls::{ClientConfig, ClientConnection, RootCertStore, pki_types::CertificateDer};
    use std::{
        collections::VecDeque,
        net::{Shutdown, ToSocketAddrs},
        sync::Mutex,
    };

    use crate::model::Player;
    pub(super) fn read_frame(stream: &mut impl Read) -> io::Result<(Game, Vec<usize>)> {
        let mut limited = stream.take((SNAPSHOT + 8) as u64);
        let public: Public = receive(&mut limited, SNAPSHOT)?;
        if public.poses.len() > MAX_CAP {
            return Err(invalid());
        }
        type Private = (Vec<(usize, Player)>, BTreeMap<String, i32>);
        let (owners, changes): Private = receive(&mut limited, SNAPSHOT)?;
        let mut game = Game {
            tick: public.tick,
            pvp: public.pvp,
            cars: public.cars,
            changes: public.world,
            players: public
                .poses
                .into_iter()
                .map(|(pos, yaw, car, train)| Player {
                    pos,
                    yaw,
                    car,
                    train,
                    ..Default::default()
                })
                .collect(),
        };
        game.changes.extend(changes);
        let mut seats = Vec::new();
        for (i, p) in owners {
            *game.players.get_mut(i).ok_or_else(invalid)? = p;
            seats.push(i);
        }
        Ok((game, seats))
    }

    pub struct Remote {
        socket: TcpStream,
        updates: SyncSender<(Instant, Vec<Input>)>,
        latest: Arc<Mutex<Option<Game>>>,
        count: usize,
    }
    impl Drop for Remote {
        fn drop(&mut self) {
            let _ = self.socket.shutdown(Shutdown::Both);
        }
    }

    pub(super) fn identity(path: &Path) -> io::Result<[u8; 32]> {
        if !path.try_exists()? {
            let mut secret = [0; 32];
            ring::default_provider()
                .secure_random
                .fill(&mut secret)
                .map_err(|_| io::Error::other("no secure randomness"))?;
            create(path, &secret)?;
        }
        fs::read(path)?
            .try_into()
            .map_err(|_| io::Error::other("invalid GTT identity file"))
    }

    impl Remote {
        #[cfg(feature = "client")]
        pub fn connect(addr: &str, count: usize) -> io::Result<(Self, Game, Vec<usize>)> {
            let password = token()?;
            let cert = fs::read(
                env::var_os("GTT_CERT").unwrap_or_else(|| ".gtt/server/server.der".into()),
            )
            .map_err(|e| {
                io::Error::new(
                    e.kind(),
                    format!("set GTT_CERT to the trusted server.der: {e}"),
                )
            })?;
            let path = if let Some(path) = env::var_os("GTT_ID") {
                path.into()
            } else {
                let dir = Path::new(".gtt/client");
                fs::create_dir_all(dir)?;
                dir.join(format!("{}-{count}.id", digest(&cert)))
            };
            Self::join(addr, count, password, cert, identity(&path)?)
        }

        pub(super) fn join(
            addr: &str,
            count: usize,
            token: String,
            cert: Vec<u8>,
            secret: [u8; 32],
        ) -> io::Result<(Self, Game, Vec<usize>)> {
            if !(1..=2).contains(&count) {
                return Err(invalid());
            }
            let pin = CertificateDer::from(cert);
            let mut roots = RootCertStore::empty();
            roots.add(pin.clone()).map_err(io::Error::other)?;
            let config = ClientConfig::builder_with_provider(Arc::new(ring::default_provider()))
                .with_protocol_versions(&[&rustls::version::TLS13])
                .map_err(io::Error::other)?
                .with_root_certificates(roots)
                .with_no_client_auth();
            let mut conn = ClientConnection::new(Arc::new(config), "gtt.local".try_into().unwrap())
                .map_err(io::Error::other)?;
            let mut socket = addr
                .to_socket_addrs()?
                .take(4)
                .find_map(|a| TcpStream::connect_timeout(&a, TIMEOUT).ok())
                .ok_or_else(closed)?;
            configure(&socket)?;
            while conn.is_handshaking() {
                conn.complete_io(&mut socket)?;
            }
            if conn.peer_certificates().and_then(|c| c.first()) != Some(&pin) {
                return Err(invalid());
            }
            let mut tls = StreamOwned::new(conn, socket.try_clone()?);
            let hello = Hello {
                version: VERSION,
                token,
                secret,
                count,
            };
            send(&mut tls, &serde_json::to_vec(&hello)?, COMMAND)?;
            let (game, seats) = read_frame(&mut tls)?;
            if seats.len() != count
                || seats.iter().any(|&i| i >= game.players.len())
                || !seats.is_sorted_by(|a, b| a < b)
            {
                return Err(invalid());
            }
            let (updates, rx) = mpsc::sync_channel(8);
            let latest = Arc::new(Mutex::new(None));
            let output = latest.clone();
            let assigned = seats.clone();
            thread::Builder::new().spawn(move || {
                let _ = exchange(&mut tls, rx, output, assigned);
            })?;
            Ok((
                Self {
                    socket,
                    updates,
                    latest,
                    count,
                },
                game,
                seats,
            ))
        }

        pub fn step(&mut self, mut inputs: Vec<Input>) -> io::Result<Option<Game>> {
            // Fast-forward is a solo-only UI command.
            for input in &mut inputs {
                if input.action == 'c' {
                    input.action = '\0';
                }
            }
            validate(&inputs, self.count)?;
            match self.updates.try_send((Instant::now(), inputs)) {
                Ok(()) | Err(mpsc::TrySendError::Full(_)) => (),
                Err(mpsc::TrySendError::Disconnected(_)) => return Err(closed()),
            }
            Ok(self.latest.try_lock().ok().and_then(|mut slot| slot.take()))
        }
    }

    fn exchange(
        tls: &mut StreamOwned<ClientConnection, TcpStream>,
        updates: Receiver<(Instant, Vec<Input>)>,
        latest: Arc<Mutex<Option<Game>>>,
        seats: Vec<usize>,
    ) -> io::Result<()> {
        let count = seats.len();
        let mut held = vec![Input::default(); count];
        let mut actions = vec![VecDeque::new(); count];
        let mut last = Instant::now();
        loop {
            for (at, inputs) in updates.try_iter().take(8) {
                last = at;
                for (q, cmd) in actions.iter_mut().zip(&inputs) {
                    if cmd.action != '\0' && q.len() < 8 {
                        q.push_back((at, cmd.action));
                    }
                }
                held = inputs;
            }
            if last.elapsed() > STALE {
                held.fill(Input::default());
            }
            for (q, cmd) in actions.iter_mut().zip(&mut held) {
                q.retain(|(at, _)| at.elapsed() < STALE);
                cmd.action = q.pop_front().map_or('\0', |(_, key)| key);
            }
            send(tls, &serde_json::to_vec(&held)?, COMMAND)?;
            let (frame, ids) = read_frame(tls)?;
            if ids != seats {
                return Err(invalid());
            }
            *latest.lock().map_err(|_| closed())? = Some(frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        client::{Remote, identity},
        *,
    };

    #[test]
    fn protocol_bounds_and_seat_ownership() -> io::Result<()> {
        let large = ((COMMAND + 1) as u32).to_be_bytes();
        assert_eq!(
            receive::<Hello>(&mut &large[..], COMMAND)
                .err()
                .unwrap()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert!(validate(&[], 1).is_err());
        for turn in [f32::NAN, 1.001, -2.] {
            assert!(
                validate(
                    &[Input {
                        turn,
                        ..Default::default()
                    }],
                    1
                )
                .is_err()
            );
        }
        assert!(
            validate(
                &[Input {
                    action: '?',
                    ..Default::default()
                }],
                1
            )
            .is_err()
        );
        let mut game = Game::default();
        assert_eq!(player_cap(None)?, 16);
        assert_eq!(player_cap(Some("128"))?, 128);
        for value in ["0", "129", "bad", ""] {
            assert!(player_cap(Some(value)).is_err());
        }
        for i in 0..MAX_CAP {
            assert_eq!(assign(&mut game, &i.to_string(), 1, MAX_CAP), Some(vec![i]));
        }
        assert!(assign(&mut game, "full", 1, MAX_CAP).is_none());
        assert_eq!(assign(&mut game, "0", 1, MAX_CAP), Some(vec![0]));
        game.players[0].msg = "x".repeat(SNAPSHOT);
        assert!(observation(&game, &[0], public_frame(&game)?).is_err());
        Ok(())
    }

    #[test]
    fn wire_is_private_by_default() -> io::Result<()> {
        let mut game = crate::fresh(12);
        for i in [0, 1, 2, 10, 11] {
            game.players[i].msg = format!("secret-{i}!");
            game.changes.insert(format!("places:{i}:pin"), i as i32);
            game.changes.insert(format!("jobs:{i}:clock"), 99);
        }
        game.changes.insert("light/1/2/3/4".into(), 1);
        game.changes.insert("service/24/27/3".into(), 1);
        game.changes.insert("net:v1:verifier".into(), 1);
        game.changes.insert("unknown".into(), 7);
        game.changes.insert("city/first-rise/stock".into(), 8);
        let frame = observation(&game, &[1, 2], public_frame(&game)?)?;
        let mut wire = Vec::new();
        send(&mut wire, &frame.public, SNAPSHOT)?;
        send(&mut wire, &frame.private, SNAPSHOT)?;
        for hidden in [
            "secret-0!",
            "secret-10!",
            "secret-11!",
            "verifier",
            "unknown",
            "places:10:",
            "jobs:0:",
        ] {
            assert!(!String::from_utf8_lossy(&wire).contains(hidden));
        }
        let (view, seats) = client::read_frame(&mut &wire[..])?;
        assert_eq!(seats, [1, 2]);
        assert_eq!(view.players[2].msg, "secret-2!");
        assert_eq!(view.players[10].pos, game.players[10].pos);
        assert_eq!(view.players[10].cash, 0);
        assert_eq!(view.changes.len(), 7);
        assert_eq!(view.changes["service/24/27/3"], 1);
        assert_eq!(view.changes["city/first-rise/stock"], 8);
        assert_eq!(view.changes["jobs:1:clock"], 99);
        assert_eq!(view.changes["places:2:pin"], 2);
        Ok(())
    }

    fn concurrent(n: usize, duration: Duration) -> io::Result<()> {
        let root = env::temp_dir().join(format!(
            "gtt-load-{}-{n}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        server_config(&root)?;
        let cert = fs::read(root.join("server.der"))?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?.to_string();
        let dir = root.clone();
        let host = thread::spawn(move || run(listener, &dir, crate::fresh(0), "test".into(), n));
        let result = (|| -> io::Result<()> {
            let mut clients = vec![];
            for first in (0..n).step_by(8) {
                let mut joins = vec![];
                for i in first..(first + 8).min(n) {
                    let addr = addr.clone();
                    let cert = cert.clone();
                    joins.push(thread::spawn(move || {
                        Remote::join(&addr, 1, "test".into(), cert, [i as u8; 32])
                    }));
                }
                for join in joins {
                    let (remote, _, seats) = join.join().unwrap()?;
                    clients.push((seats[0], remote));
                }
            }
            clients.sort_by_key(|(i, _)| *i);
            // An idle handshake must not hold up shutdown until the I/O timeout.
            let mut stalled = TcpStream::connect(&addr)?;
            stalled.set_read_timeout(Some(Duration::from_secs(1)))?;
            let mut ticks = vec![0; n];
            let mut frames = vec![0; n];
            let mut first_tick = None;
            let start = Instant::now();
            while start.elapsed() < duration {
                for (i, (id, remote)) in clients.iter_mut().enumerate() {
                    assert_eq!(*id, i);
                    if let Some(game) = remote.step(vec![Input {
                        turn: 0.5,
                        ..Default::default()
                    }])? {
                        if game.players.len() != n {
                            continue;
                        }
                        first_tick.get_or_insert(game.tick);
                        assert!(game.tick > ticks[i]);
                        ticks[i] = game.tick;
                        frames[i] += 1;
                        assert!(game.players[i].cash > 0);
                        assert_eq!(game.players[(i + 1) % n].cash, 0);
                    }
                }
                thread::sleep(Duration::from_millis(25));
            }
            eprintln!(
                "{n} clients over {:?}: first full tick {:?}, last {:?}..{:?}, observed frames/client {:?}..{:?}",
                start.elapsed(),
                first_tick,
                ticks.iter().min(),
                ticks.iter().max(),
                frames.iter().min(),
                frames.iter().max()
            );
            assert!(frames.iter().all(|&f| f >= 2));
            fs::write(root.join("STOP"), [])?;
            let deadline = Instant::now() + Duration::from_secs(2);
            while !host.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
            assert!(host.is_finished());
            match stalled.read(&mut [0; 1]) {
                Ok(0) => (),
                Err(e) if e.kind() == io::ErrorKind::ConnectionReset => (),
                other => panic!("stalled connection survived shutdown: {other:?}"),
            }
            let saved = crate::store::load(&root)?.unwrap();
            assert!(saved.tick >= *ticks.iter().max().unwrap());
            assert_eq!(saved.players.len(), n);
            let sample = observation(&saved, &[0], public_frame(&saved)?)?;
            eprintln!(
                "Final seat 0 snapshot: {} bytes public + {} bytes private (JSON); full save JSON {} bytes",
                sample.public.len(),
                sample.private.len(),
                serde_json::to_vec(&saved)?.len()
            );
            assert!(
                saved
                    .players
                    .iter()
                    .all(|p| p.yaw != crate::new_player(0).yaw)
            );
            Ok(())
        })();
        if result.is_err() {
            fs::write(root.join("STOP"), [])?;
        }
        host.join().unwrap()?;
        fs::remove_dir_all(root)?;
        result
    }
    #[test]
    fn concurrent_join_and_stop() -> io::Result<()> {
        concurrent(4, Duration::from_secs(1))
    }
    #[test]
    #[ignore = "manual load check: requires hundreds of sockets and threads"]
    fn hundred_loopback() -> io::Result<()> {
        concurrent(100, Duration::from_secs(5))
    }

    #[test]
    fn pinned_loopback_split_and_restart() -> io::Result<()> {
        let root = env::temp_dir().join(format!(
            "gtt-net-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root)?;
        let path = root.join("client.id");
        let secret = identity(&path)?;
        assert_eq!(identity(&path)?, secret);
        let other = identity(&root.join("other.id"))?;
        assert_ne!(secret, other);
        server_config(&root)?;
        let cert = fs::read(root.join("server.der"))?;
        server_config(&root.join("wrong"))?;
        let wrong = fs::read(root.join("wrong/server.der"))?;
        for restart in [false, true] {
            let mut game = crate::store::load(&root)?.unwrap_or_else(|| crate::fresh(0));
            if !restart {
                game.cars = vec![Car {
                    pos: crate::new_player(0).pos,
                    ..Default::default()
                }];
            }
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let addr = listener.local_addr()?.to_string();
            let dir = root.clone();
            let host = thread::spawn(move || run(listener, &dir, game, "test".into(), 3));
            let result = (|| -> io::Result<()> {
                let join = |n, id| Remote::join(&addr, n, "test".into(), cert.clone(), id);
                if !restart {
                    assert!(Remote::join(&addr, 1, "test".into(), wrong.clone(), secret).is_err());
                    assert!(Remote::join(&addr, 1, "bad".into(), cert.clone(), secret).is_err());
                }
                let (mut split, base, seats) = join(2, secret)?;
                assert_eq!(seats, [0, 1]);
                assert!(base.changes.keys().all(|k| !k.starts_with(PREFIX)));
                if restart {
                    assert_eq!(base.players.len(), 3);
                    assert_ne!(base.players[0].yaw, base.players[1].yaw);
                    return Ok(());
                }
                assert!(join(1, secret).is_err());
                let (mut single, view, seats) = join(1, other)?;
                assert_eq!(seats, [2]);
                assert_eq!(view.players[0].cash, 0);
                assert!(view.players[1].msg.is_empty());
                assert!(view.players[2].cash > 0);
                assert!(join(1, [34; 32]).is_err());
                split.step(vec![
                    Input {
                        action: 'b',
                        ..Default::default()
                    },
                    Input::default(),
                ])?;
                let purchase = Instant::now();
                loop {
                    if let Some(frame) = split.step(vec![Input::default(); 2])?
                        && frame.players[0].cash < base.players[0].cash
                    {
                        let saved = crate::store::load(&root)?.unwrap();
                        assert_eq!(saved.players[0].cash, frame.players[0].cash);
                        assert_eq!(saved.players[0].owned, [0]);
                        break;
                    }
                    assert!(purchase.elapsed() < Duration::from_secs(3));
                    thread::sleep(Duration::from_millis(10));
                }
                let start = Instant::now();
                loop {
                    split.step(vec![
                        Input::default(),
                        Input {
                            turn: 1.,
                            ..Default::default()
                        },
                    ])?;
                    if let Some(frame) = single.step(vec![Input::default()])? {
                        assert_eq!(frame.players[0].yaw, base.players[0].yaw);
                        if frame.players[1].yaw != base.players[1].yaw {
                            break;
                        }
                    }
                    assert!(start.elapsed() < TIMEOUT);
                    thread::sleep(Duration::from_millis(10));
                }
                let (_replacement, frame, seats) = join(2, secret)?;
                assert_eq!(frame.players.len(), 3);
                assert_eq!(seats, [0, 1]);
                Ok(())
            })();
            fs::write(root.join("STOP"), [])?;
            host.join().unwrap()?;
            assert!(!root.join("STOP").exists());
            result?;
        }
        fs::remove_dir_all(root)
    }
}
