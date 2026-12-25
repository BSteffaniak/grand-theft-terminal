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

// Map coordinates, traffic routes and interior collision must match the host.
const VERSION: u8 = 9;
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

fn sha256(bytes: &[u8]) -> [u8; 32] {
    let sha256 = ring::cipher_suite::TLS13_AES_128_GCM_SHA256
        .tls13()
        .unwrap()
        .common
        .hash_provider;
    sha256.hash(bytes).as_ref().try_into().unwrap()
}

fn digest(bytes: &[u8]) -> String {
    sha256(bytes).iter().map(|b| format!("{b:02x}")).collect()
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

impl Hello {
    fn admitted(&self, password: &str) -> bool {
        self.version == VERSION
            && (1..=2).contains(&self.count)
            && digest(self.token.as_bytes()) == digest(password.as_bytes())
    }
}

fn receive<T: serde::de::DeserializeOwned>(stream: &mut impl Read, limit: usize) -> io::Result<T> {
    serde_json::from_slice(&receive_bytes(stream, limit)?).map_err(|_| invalid())
}

fn receive_bytes(stream: &mut impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let mut header = [0; 4];
    stream.read_exact(&mut header)?;
    let n = u32::from_be_bytes(header) as usize;
    if n == 0 || n > limit {
        return Err(invalid());
    }
    let mut body = vec![0; n];
    stream.read_exact(&mut body)?;
    Ok(body)
}

#[cfg(any(feature = "client", test))]
fn send(stream: &mut impl Write, body: &[u8], limit: usize) -> io::Result<()> {
    if body.len() > limit {
        return Err(invalid());
    }
    // A rustls Stream flushes even tiny writes to the socket. Keep the length
    // with its payload; the receiver still sees the same v9 byte stream.
    let mut packet = Vec::with_capacity(4 + body.len());
    packet.extend_from_slice(&(body.len() as u32).to_be_bytes());
    packet.extend_from_slice(body);
    stream.write_all(&packet)?;
    stream.flush()
}

#[cfg(any(feature = "client", test))]
fn wrap_yaw(delta: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let angle = delta % TAU;
    if angle > PI {
        angle - TAU
    } else if angle < -PI {
        angle + TAU
    } else {
        angle
    }
}

fn sample_held(cmd: &mut Input) -> Input {
    let sample = *cmd;
    cmd.action = '\0';
    cmd.look_yaw = 0.;
    sample
}

fn validate(inputs: &[Input], count: usize) -> io::Result<()> {
    if inputs.len() != count
        || inputs.iter().any(|i| {
            ![i.forward, i.strafe, i.turn]
                .iter()
                .all(|v| (-1.0..=1.0).contains(v))
                || !(-std::f32::consts::PI..=std::f32::consts::PI).contains(&i.look_yaw)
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
    commands: Receiver<(Instant, Vec<Input>)>,
    replies: SyncSender<Observation>,
    held: Vec<Input>,
    last: Instant,
    waiting: bool,
}

impl Peer {
    fn sample(&mut self, inputs: &mut [Input]) -> bool {
        match self.commands.try_recv() {
            Ok((received, cmd)) => {
                // A slow host tick must not renew controls queued before the stall.
                self.last = received;
                self.held = cmd;
                self.waiting = true;
            }
            Err(mpsc::TryRecvError::Disconnected) => return false,
            Err(mpsc::TryRecvError::Empty) => (),
        }
        if self.last.elapsed() < STALE {
            for (&seat, cmd) in self.seats.iter().zip(&mut self.held) {
                inputs[seat] = sample_held(cmd);
            }
        }
        true
    }
}

mod delta;
mod interest;
#[cfg(any(feature = "client", test))]
mod interpolate;
mod policy;
mod shared;

fn frame_packet(packet: &mut Vec<u8>, frame: &Observation, base: Option<&[u8]>) -> io::Result<()> {
    if frame.public.len() > SNAPSHOT || frame.private.len() > SNAPSHOT - frame.public.len() {
        return Err(invalid());
    }
    packet.clear();
    if base.is_none() {
        packet.reserve(8 + 1 + frame.public.len() + frame.private.len());
    }
    packet.extend_from_slice(&[0; 4]);
    delta::append(packet, base, &frame.public)?;
    let len = (packet.len() - 4) as u32;
    packet[..4].copy_from_slice(&len.to_be_bytes());
    packet.extend_from_slice(&(frame.private.len() as u32).to_be_bytes());
    packet.extend_from_slice(&frame.private);
    Ok(())
}

// A validated command advances the sender's baseline in stream order. A
// pipelined client need not have received that baseline yet.
// [] requests one repair of that exact observation, never a second simulation step.
fn reply(
    stream: &mut (impl Read + Write),
    frame: &Observation,
    mut base: Option<&[u8]>,
    count: usize,
    packet: &mut Vec<u8>,
) -> io::Result<Vec<Input>> {
    loop {
        frame_packet(packet, frame, base)?;
        stream.write_all(packet)?;
        stream.flush()?;
        let inputs: Vec<Input> = receive(stream, COMMAND)?;
        if inputs.is_empty() && packet[4] == delta::DELTA {
            base = None;
            continue;
        }
        validate(&inputs, count)?;
        return Ok(inputs);
    }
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
    if !hello.admitted(password) {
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
    let mut base: Option<Arc<Vec<u8>>> = None;
    // One connection-local scratch buffer, never shared with queued observations.
    let mut packet = Vec::new();
    loop {
        let frame = rx.recv_timeout(TIMEOUT).map_err(|_| closed())?;
        let input = reply(
            &mut tls,
            &frame,
            base.as_deref().map(Vec::as_slice),
            count,
            &mut packet,
        )?;
        base = Some(frame.public);
        tx.try_send((Instant::now(), input)).map_err(|_| closed())?;
    }
}

// Persist the verifier with the actors, so rollback/backup can't separate
// identity from ownership. No secret or verifier goes into observations.
// Low two bits store the original split count. Admission and assignment
// must agree on the exact range before any new actor is reserved.
fn seat_start(game: &Game, key: &str, count: usize, locked: bool) -> Option<usize> {
    if !(1..=2).contains(&count) {
        return None;
    }
    if let Some(&packed) = game.changes.get(key) {
        let packed = usize::try_from(packed).ok()?;
        let start = packed / 4;
        return (packed % 4 == count && start + count <= game.players.len()).then_some(start);
    }
    (!locked).then_some(game.players.len())
}

fn assign(game: &mut Game, id: &str, count: usize, cap: usize) -> Option<Vec<usize>> {
    let key = format!("{PREFIX}{id}");
    let start = seat_start(game, &key, count, false)?;
    if start + count > cap {
        return None;
    }
    let seats: Vec<_> = (start..start + count).collect();
    if start < game.players.len() {
        return Some(seats);
    }
    game.players
        .extend(seats.iter().copied().map(crate::new_player));
    game.changes.insert(key, (start * 4 + count) as i32);
    Some(seats)
}

// Explicit public allowlist. Positions retain the actor index, not the
// actor's inventory, finances, messages, task state or reconnect identity.
type Pose = (
    Pos,
    f32,
    Option<usize>,
    Option<usize>,
    u16,
    bool,
    crate::model::Gait,
);
#[cfg(any(feature = "client", test))]
#[derive(Serialize, Deserialize)]
struct Public {
    tick: u64,
    pvp: bool,
    poses: Vec<Pose>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    perched: Vec<usize>,
    world: BTreeMap<String, i32>,
}
struct Observation {
    public: Arc<Vec<u8>>,
    private: Vec<u8>,
}
// V3: car count, fixed-size car records, then the public JSON object.
// Preserve every float exactly without repeating field names per car.
const CAR_BYTES: usize = 16 * 4 + 4 + 1;
fn write_car(out: &mut Vec<u8>, c: &Car) -> io::Result<()> {
    let Car {
        pos,
        yaw,
        speed,
        pitch,
        roll,
        lateral,
        yaw_rate,
        steer,
        vertical,
        spin,
        suspension,
        color,
        traffic,
    } = *c;
    for value in [
        pos.x, pos.y, pos.z, yaw, speed, pitch, roll, lateral, yaw_rate, steer, vertical, spin,
    ]
    .into_iter()
    .chain(suspension)
    {
        if !value.is_finite() {
            return Err(invalid());
        }
        out.extend(value.to_be_bytes());
    }
    out.extend(color.to_be_bytes());
    out.push(traffic.into());
    Ok(())
}
// Keep the v9 indices stable across interest changes. Never retain a hidden
// actor's support, gait or orientation, or a hidden car's dynamics.
const HIDDEN: Pos = Pos {
    x: 1_000_000.,
    y: 0.,
    z: 1_000_000.,
};

#[cfg(test)]
fn public_frame(game: &Game) -> io::Result<Arc<Vec<u8>>> {
    encode_public(game, None)
}

#[cfg(test)]
fn encode_public(game: &Game, visible: Option<&interest::Mask>) -> io::Result<Arc<Vec<u8>>> {
    Publication::new(game)?.encode(visible)
}

// Borrow only this tick's public candidates. Classify wheel keys once, but
// decide visibility for each mask, never for the union of waiting peers.
struct Publication<'a> {
    game: &'a Game,
    world: Vec<(&'a str, i32, Audience)>,
    sites: Vec<Pos>,
    hidden_car: Vec<u8>,
    poses: Vec<u8>,
    pose_ranges: Vec<std::ops::Range<usize>>,
    hidden_pose: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Audience {
    All,
    Site(usize),
    Car(usize),
    Rider(usize),
}

impl Audience {
    fn visible(self, mask: &interest::Mask) -> bool {
        match self {
            Self::All => true,
            Self::Site(i) => mask.sites[i],
            Self::Car(i) => mask.car(i),
            Self::Rider(i) => mask.player(i),
        }
    }
}

struct VisibleWorld<'a> {
    entries: &'a [(&'a str, i32, Audience)],
    mask: Option<&'a interest::Mask>,
}

impl Serialize for VisibleWorld<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Filtering in BTreeMap order preserves the exact delta baseline.
        serializer.collect_map(
            self.entries
                .iter()
                .filter_map(|&(key, value, ref audience)| {
                    self.mask
                        .is_none_or(|mask| audience.visible(mask))
                        .then_some((key, value))
                }),
        )
    }
}

impl<'a> Publication<'a> {
    fn new(game: &'a Game) -> io::Result<Self> {
        if game.cars.len() > (SNAPSHOT - 4) / CAR_BYTES {
            return Err(invalid());
        }
        // Parse coordinates once per publication. Masks use the same ordered
        // site indices, without copying keys for every waiting connection.
        let mut sites = Vec::new();
        let world = game
            .changes
            .iter()
            .filter_map(|(key, &value)| {
                let audience = if let Some(id) = key
                    .strip_prefix("service/wheels/")
                    .or_else(|| key.strip_prefix("service/stripe/"))
                    .or_else(|| key.strip_prefix("service/tune/"))
                    .or_else(|| key.strip_prefix("service/brake/"))
                    .or_else(|| key.strip_prefix("service/door/"))
                    .or_else(|| key.strip_prefix("service/damage/"))
                {
                    let i = id.parse::<usize>().ok()?;
                    if i >= game.cars.len() {
                        return None;
                    }
                    Audience::Car(i)
                } else if let Some(flight) = key.strip_prefix("flight:") {
                    let (seat, field) = flight.split_once(':')?;
                    let i = seat.parse::<usize>().ok()?;
                    if i >= game.players.len() {
                        return None;
                    }
                    // A distant aircraft still occupies its home berth. Navigation
                    // belongs only to its pilot; motion follows pose visibility.
                    match field {
                        "mode" | "origin" => Audience::All,
                        "speed" => Audience::Rider(i),
                        _ => return None,
                    }
                } else if let Some(trial) = key.strip_prefix("service/street/trial/") {
                    // Station occupancy stays global via street/rider. Spectators
                    // only need animation channels for riders they can see.
                    let (seat, field) = trial.split_once('/')?;
                    let i = seat.parse::<usize>().ok()?;
                    if i >= game.players.len() || !matches!(field, "speed" | "bank" | "spin") {
                        return None;
                    }
                    Audience::Rider(i)
                } else if let Some(rec) = key.strip_prefix("service/rec/") {
                    // Occupancy is global; only spectators in range need the
                    // up to 29 live simulation fields for the active player.
                    let (seat, field) = rec.split_once('/').unzip();
                    let i = seat.unwrap_or(rec).parse::<usize>().ok()?;
                    if i >= game.players.len() {
                        return None;
                    }
                    match field {
                        None => Audience::All,
                        Some(n) if n.parse::<usize>().ok()? < 29 => Audience::Rider(i),
                        _ => return None,
                    }
                } else if key.starts_with("service/pb/")
                    || key.starts_with("service/lookout/select/")
                    || key.starts_with("service/enc/arts/")
                    || key.starts_with("service/enc/race/")
                    || key.starts_with("service/marine/log/")
                    || key.starts_with("service/street/plaza/ring/")
                {
                    // Seat-specific progress, selections and inventory are private.
                    return None;
                } else if key.starts_with("light/")
                    || key.starts_with("service/district/gallery/")
                    || key.starts_with("service/impact/")
                {
                    sites.push(interest::site(key)?);
                    Audience::Site(sites.len() - 1)
                } else if key.starts_with("service/") || key == "city/first-rise/stock" {
                    Audience::All
                } else {
                    return None;
                };
                Some((key.as_str(), value, audience))
            })
            .collect();
        let mut hidden_car = Vec::with_capacity(CAR_BYTES);
        write_car(
            &mut hidden_car,
            &Car {
                pos: HIDDEN,
                ..Default::default()
            },
        )?;
        // A dispersed lobby can have a different mask for every peer. Encode
        // each public tuple once into a tick-local arena, not once per mask.
        let hidden: Pose = (HIDDEN, 0., None, None, 0, false, Default::default());
        let hidden_pose = serde_json::to_vec(&hidden)?;
        let mut poses = Vec::with_capacity(160 * game.players.len().min(MAX_CAP));
        let mut pose_ranges = Vec::with_capacity(game.players.len().min(MAX_CAP));
        for p in &game.players {
            let start = poses.len();
            let pose: Pose = (p.pos, p.yaw, p.car, p.train, p.stride, p.moving, p.gait);
            append_json(&mut poses, &pose, SNAPSHOT)?;
            pose_ranges.push(start..poses.len());
        }
        Ok(Self {
            game,
            poses,
            pose_ranges,
            hidden_pose,
            world,
            sites,
            hidden_car,
        })
    }

    fn mask(&self, seats: &[usize]) -> interest::Mask {
        interest::Interest::new(self.game, seats).mask(&self.sites)
    }

    #[cfg(test)]
    fn encode(&self, visible: Option<&interest::Mask>) -> io::Result<Arc<Vec<u8>>> {
        self.assemble(visible, None)
    }

    fn assemble(
        &self,
        visible: Option<&interest::Mask>,
        shared: Option<&shared::Shared>,
    ) -> io::Result<Arc<Vec<u8>>> {
        let cached = shared.zip(visible);
        let game = self.game;
        // Reserve room for typical pose JSON as well as the binary prefix so
        // the first JSON token doesn't force a reallocation of the whole fleet.
        let capacity = 4
            + CAR_BYTES * game.cars.len()
            + self
                .poses
                .len()
                .max(self.hidden_pose.len() * self.pose_ranges.len())
            + 512;
        let mut body = Vec::with_capacity(capacity.min(SNAPSHOT));
        body.extend((game.cars.len() as u32).to_be_bytes());
        if let Some((parts, mask)) = cached {
            parts.fleet(&mut body, game, mask)?;
        } else {
            for (i, car) in game.cars.iter().enumerate() {
                if visible.is_none_or(|m| m.car(i)) {
                    write_car(&mut body, car)?;
                } else {
                    body.extend_from_slice(&self.hidden_car);
                }
            }
        }
        // Match Public's compact v9 field order and omitted empty perched list.
        // Only copy complete serde-generated values; never patch a visible
        // frame in place (a shorter replacement could leak stale pose bytes).
        let mut frame = Frame(&mut body, SNAPSHOT);
        write!(
            frame,
            r#"{{"tick":{},"pvp":{},"poses":["#,
            game.tick, game.pvp
        )?;
        let mut perched = Vec::new();
        for (i, range) in self.pose_ranges.iter().enumerate() {
            if i != 0 {
                frame.write_all(b",")?;
            }
            if visible.is_none_or(|mask| mask.player(i)) {
                frame.write_all(&self.poses[range.clone()])?;
                if game.players[i].perched {
                    perched.push(i);
                }
            } else {
                frame.write_all(&self.hidden_pose)?;
            }
        }
        frame.write_all(b"]")?;
        if !perched.is_empty() {
            frame.write_all(br#","perched":"#)?;
            serde_json::to_writer(&mut frame, &perched)?;
        }
        frame.write_all(br#","world":"#)?;
        if let Some((parts, mask)) = cached {
            parts.world(&mut frame, mask)?;
        } else {
            serde_json::to_writer(
                &mut frame,
                &VisibleWorld {
                    entries: &self.world,
                    mask: visible,
                },
            )?;
        }
        frame.write_all(b"}")?;
        Ok(Arc::new(body))
    }
}

fn observation(game: &Game, seats: &[usize], public: Arc<Vec<u8>>) -> io::Result<Observation> {
    let mut players = Vec::with_capacity(seats.len());
    let mut changes = BTreeMap::new();
    for &i in seats {
        players.push((i, &game.players[i]));
        for prefix in [
            "lift/panel/",
            "drive/mode/",
            "service/marine/log/",
            "service/enc/arts/jade/",
            "service/enc/arts/duo/",
            "service/enc/arts/ridge/",
            "service/enc/race/meet/",
            "service/enc/race/grid/",
            "service/street/plaza/ring/",
        ] {
            if let Some((key, value)) = game.changes.get_key_value(&format!("{prefix}{i}")) {
                changes.insert(key, value);
            }
        }
        if let Some((key, value)) = game.changes.get_key_value(&format!("flight:{i}:nav")) {
            changes.insert(key, value);
        }
        // Never put progress or personal bests into the shared delta base.
        for prefix in [
            format!("jobs:{i}:"),
            format!("places:{i}:"),
            format!("service/pb/{i}/"),
            format!("service/lookout/select/{i}/"),
            format!("service/street/trial/{i}/"),
        ] {
            for (k, v) in game
                .changes
                .range::<str, _>((
                    std::ops::Bound::Included(prefix.as_str()),
                    std::ops::Bound::Unbounded,
                ))
                .take_while(|(k, _)| k.starts_with(&prefix))
            {
                if !prefix.starts_with("service/street/trial/")
                    || matches!(
                        &k[prefix.len()..],
                        "time" | "gate" | "jade-best" | "mill-best"
                    )
                {
                    changes.insert(k, v);
                }
            }
        }
    }
    let limit = SNAPSHOT - public.len();
    let mut private = Vec::with_capacity((512 * seats.len()).min(limit));
    append_json(&mut private, &(players, changes), limit)?;
    Ok(Observation { public, private })
}

struct Frame<'a>(&'a mut Vec<u8>, usize);
impl Write for Frame<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.1.saturating_sub(self.0.len()) {
            return Err(io::Error::other("world exceeds GTT snapshot limit"));
        }
        self.0.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn append_json(body: &mut Vec<u8>, view: &impl Serialize, limit: usize) -> io::Result<()> {
    serde_json::to_writer(Frame(body, limit), view)?;
    Ok(())
}

#[derive(Default)]
pub struct HostOptions {
    pub pause_when_empty: bool,
    pub locked_roster: bool,
}

struct HostListener {
    socket: TcpListener,
    tls: Arc<ServerConfig>,
}

impl HostListener {
    fn bind(addr: &str, dir: &Path) -> io::Result<Self> {
        // TCP connects can complete as soon as we bind, before the first
        // accept. Build the route survey needed by buses::advance and sync
        // any new TLS credentials before clients start their socket clocks.
        let _ = crate::buses::lantern();
        let tls = Arc::new(server_config(dir)?);
        policy::Policy::read(dir)?;
        let socket = TcpListener::bind(addr)?;
        socket.set_nonblocking(true)?;
        Ok(Self { socket, tls })
    }
}

pub fn serve(addr: &str, dir: &Path, game: Game, options: HostOptions) -> io::Result<()> {
    let password = token()?;
    let setting = env::var_os("GTT_MAX_PLAYERS");
    let cap = player_cap(setting.as_ref().map(|s| s.to_str().unwrap_or("")))?;
    let listener = HostListener::bind(addr, dir)?;
    host_loop(
        listener,
        dir,
        game,
        password,
        cap,
        options,
        #[cfg(test)]
        None,
    )
}

#[cfg(test)]
mod play;
#[cfg(test)]
mod population;
#[cfg(test)]
mod publication_cpu;
#[cfg(test)]
mod recovery;
#[cfg(test)]
mod sustained;
#[cfg(test)]
pub(crate) use sustained::workers;

#[cfg(test)]
fn run(
    listener: HostListener,
    dir: &Path,
    game: Game,
    password: String,
    cap: usize,
) -> io::Result<()> {
    host_loop(
        listener,
        dir,
        game,
        password,
        cap,
        HostOptions::default(),
        None,
    )
}

fn publication_stride(connections: usize) -> u32 {
    match connections {
        0..=16 => 1,
        17..=48 => 2,
        _ => 3,
    }
}

// Only compare state E can commit. The full changes map also contains live
// wheel poses, traffic timers and job clocks that advance even on a miss.
fn interaction_state(game: &Game) -> impl Iterator<Item = (&str, i32)> {
    game.changes.iter().filter_map(|(key, &value)| {
        let key = key.as_str();
        let tracked = if let Some(service) = key.strip_prefix("service/") {
            matches!(
                service.split('/').next(),
                Some("ferry" | "lift" | "quay" | "bench")
            ) || service.starts_with(|c: char| c == '-' || c.is_ascii_digit())
                || matches!(service, "street/hail" | "lookout/rider")
                || service.starts_with("street/rider/")
                || service.starts_with("street/plaza/")
                || service.starts_with("lookout/select/")
        } else if key.starts_with("places:") {
            key.ends_with(":jade")
                || key.contains(":errand:")
                || key.ends_with(":bus:queue")
                || key.ends_with(":bus:bell")
        } else if key.starts_with("jobs:") {
            matches!(
                key.rsplit(':').next(),
                Some("cast" | "catch" | "water" | "stand-kit" | "meal")
            )
        } else {
            key.starts_with("light/") || key.starts_with("lift/panel/")
        };
        tracked.then_some((key, value))
    })
}

fn advance_host(game: &mut Game, inputs: &[Input]) -> bool {
    let before: Vec<_> = game
        .players
        .iter()
        .map(|p| (p.cash, p.car, p.train, p.hp, p.pos, p.home))
        .collect();
    const WALK: &str = "service/street/walk";
    let interactions = inputs.iter().any(|cmd| cmd.action == 'e').then(|| {
        let state = interaction_state(game)
            .map(|(key, value)| (key.to_owned(), value))
            .collect::<Vec<_>>();
        (game.changes.get(WALK).copied(), state)
    });
    // Free decal/tune removal and Quay repairs change no balance. Compare
    // only on B, not on the steady-state drive path or a menu selection.
    let garage = |g: &Game, i: usize| {
        let n = g.players[i].car?;
        Some(
            [
                format!("service/stripe/{n}"),
                format!("service/tune/{n}"),
                format!("jobs:{i}:wear:{n}"),
            ]
            .map(|key| g.changes.get(&key).copied()),
        )
    };
    let purchases: Vec<_> = inputs
        .iter()
        .enumerate()
        .filter(|(_, cmd)| cmd.action == 'b')
        .map(|(i, _)| (i, garage(game, i)))
        .collect();
    crate::advance(game, inputs);
    if purchases.into_iter().any(|(i, old)| garage(game, i) != old) {
        return true;
    }
    for (i, (cash, car, train, hp, pos, home)) in before.into_iter().enumerate() {
        let p = &game.players[i];
        if p.cash != cash || p.home != home {
            return true;
        }
        if inputs.get(i).is_some_and(|cmd| cmd.action == 'e') {
            // Lift and utility doors relocate on foot without changing a key.
            // Normal running covers at most 0.2 m per tick.
            if (p.car, p.train) != (car, train)
                || p.hp > hp
                || (car.is_none()
                    && train.is_none()
                    && pos.dist(p.pos) > 0.5
                    && (crate::world::inside(pos) || crate::world::inside(p.pos)))
            {
                return true;
            }
        }
    }
    interactions.is_some_and(|(walk, old)| {
        // A request starts a crossing countdown; ticking down isn't a request.
        game.changes.get(WALK).copied() > walk
            || interaction_state(game).ne(old.iter().map(|(k, v)| (k.as_str(), *v)))
    })
}

#[cfg(target_os = "macos")]
mod authority;

#[cfg(not(target_os = "macos"))]
use run_authority as host_loop;

#[cfg(target_os = "macos")]
fn host_loop(
    host: HostListener,
    dir: &Path,
    game: Game,
    password: String,
    cap: usize,
    options: HostOptions,
    #[cfg(test)] samples: Option<&mut Vec<sustained::Sample>>,
) -> io::Result<()> {
    authority::run(move || {
        run_authority(
            host,
            dir,
            game,
            password,
            cap,
            options,
            #[cfg(test)]
            samples,
        )
    })
}

fn run_authority(
    host: HostListener,
    dir: &Path,
    mut game: Game,
    password: String,
    cap: usize,
    options: HostOptions,
    #[cfg(test)] mut samples: Option<&mut Vec<sustained::Sample>>,
) -> io::Result<()> {
    if game.players.len() > cap {
        return Err(io::Error::other("saved players exceed GTT_MAX_PLAYERS"));
    }
    let HostListener {
        socket: listener,
        tls,
    } = host;
    let stop = dir.join("STOP");
    // A checkpoint carries jobs, never permission to resume a duel.
    for player in &mut game.players {
        policy::withdraw(player, game.tick);
    }
    eprintln!(
        "GTT listening on {} · {cap} seats · client pin: {}",
        listener.local_addr()?,
        dir.join("server.der").display()
    );
    let (joins, incoming) = mpsc::sync_channel(cap);
    let mut workers: Vec<(Arc<TcpStream>, thread::JoinHandle<()>)> = vec![];
    let mut peers: Vec<Peer> = vec![];
    let mut next = Instant::now();
    let mut saves = crate::store::SaveSession::default();
    #[cfg(test)]
    if samples.is_some() {
        saves.phases = Some(Default::default());
    }
    let mut saved = next;
    let mut policy_error = None;
    while !stop.try_exists()? {
        #[cfg(test)]
        let tick = sustained::Timer::start(samples.is_some());
        let mut policy = match policy::Policy::read(dir) {
            Ok(policy) => policy,
            Err(e) => {
                policy_error = Some(e);
                break;
            }
        };
        policy.locked |= options.locked_roster;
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
                #[cfg(target_os = "macos")]
                authority::connection_worker();
                let _ = worker(&socket, config, &token, tx);
            })?;
            workers.push((control, handle));
        }
        let was_occupied = !peers.is_empty();
        let mut dirty = false;
        peers.retain(|peer| !policy.blocked(&peer.seats));
        for mut peer in incoming.try_iter().take(cap) {
            if !policy.allows(&game, &peer.id, peer.count) {
                continue;
            }
            let before = game.players.len();
            let Some(seats) = assign(&mut game, &peer.id, peer.count, cap) else {
                continue;
            };
            dirty |= game.players.len() != before;
            // Possession of the secret supersedes a stale connection.
            peers.retain(|old| old.id != peer.id);
            for &seat in &seats {
                policy::withdraw(&mut game.players[seat], game.tick);
            }
            eprintln!("GTT admitted seats {seats:?}");
            peer.seats = seats;
            peers.push(peer);
        }
        let mut inputs = vec![Input::default(); game.players.len()];
        peers.retain_mut(|peer| peer.sample(&mut inputs));
        policy::consent(&mut game, &peers, &inputs);
        if options.pause_when_empty && peers.is_empty() {
            // Checkpoint the last live tick once, including any seat assigned
            // to a worker that disconnected before its first sample.
            if was_occupied || dirty {
                saves.save(dir, &game)?;
                saved = Instant::now();
            }
            // Keep polling admission and STOP without accumulating tick debt.
            thread::sleep(TICK);
            next = Instant::now();
            continue;
        }
        #[cfg(test)]
        let capture = samples.as_ref().map(|_| workers::Capture::start());
        #[cfg(test)]
        let sim = sustained::Timer::start(samples.is_some());
        dirty |= advance_host(&mut game, &inputs);
        #[cfg(test)]
        let simulation = sim.elapsed();
        #[cfg(test)]
        let drivers = capture.and_then(workers::Capture::finish);
        #[cfg(test)]
        let mut checkpoint = None;
        // Commit before any peer can observe the mutation.
        if dirty || saved.elapsed() >= Duration::from_secs(5) {
            #[cfg(test)]
            let saving = Instant::now();
            saves.save(dir, &game)?;
            saved = Instant::now();
            #[cfg(test)]
            {
                checkpoint = saves.phases.map(|phases| (saved - saving, phases));
            }
        }
        // Coalesce pending replies at high fanout; a stalled socket never
        // requests a second observation until its first one is consumed.
        let stride = u64::from(publication_stride(peers.len()));
        if game.tick.is_multiple_of(stride) && peers.iter().any(|p| p.waiting) {
            // Share only identical visibility sets, and only within this tick.
            let publication = Publication::new(&game)?;
            let mut frames = shared::Frames::new(&publication);
            for peer in peers.iter_mut().filter(|p| p.waiting) {
                let public = frames.get(&peer.seats)?;
                let frame = observation(&game, &peer.seats, public)?;
                peer.waiting = false;
                let _ = peer.replies.try_send(frame);
            }
        }
        #[cfg(test)]
        if let Some(log) = samples.as_mut() {
            log.push(sustained::Sample {
                started: tick.started,
                simulation,
                drivers,
                checkpoint,
                work: tick.elapsed(),
                late: tick.started.saturating_duration_since(next),
            });
        }
        // Keep phase through a slow checkpoint or a late wake-up instead of
        // permanently losing its overrun. Bound debt after a long suspension;
        // catch-up still samples inputs and runs every fixed simulation step.
        next += TICK;
        let now = Instant::now();
        if now.saturating_duration_since(next) > TICK * 3 {
            next = now - TICK * 3;
        }
        thread::sleep(next.saturating_duration_since(now));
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
    saves.save(dir, &game)?;
    if let Some(e) = policy_error {
        return Err(e);
    }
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
    fn read_car(bytes: &[u8; CAR_BYTES]) -> io::Result<Car> {
        let mut f = [0f32; 16];
        for (value, chunk) in f.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *value = f32::from_be_bytes(*chunk);
            if !value.is_finite() {
                return Err(invalid());
            }
        }
        let [
            x,
            y,
            z,
            yaw,
            speed,
            pitch,
            roll,
            lateral,
            yaw_rate,
            steer,
            vertical,
            spin,
            a,
            b,
            c,
            d,
        ] = f;
        let color = u32::from_be_bytes(bytes[64..68].try_into().unwrap());
        let traffic = match bytes[68] {
            0 => false,
            1 => true,
            _ => return Err(invalid()),
        };
        Ok(Car {
            pos: Pos::new(x, y, z),
            yaw,
            speed,
            pitch,
            roll,
            lateral,
            yaw_rate,
            steer,
            vertical,
            spin,
            suspension: [a, b, c, d],
            color,
            traffic,
        })
    }
    pub(super) fn snapshot(
        stream: &mut (impl Read + Write),
        base: &mut Option<Vec<u8>>,
    ) -> io::Result<(Game, Vec<usize>)> {
        ordered_snapshot(stream, base, 1).map(|(game, seats, _)| (game, seats))
    }

    // A repair request follows all previously sent batches. If a delta is
    // unusable, drain their replies and repair the newest one, never replay
    // input or attach an old private suffix to a newer public baseline.
    fn ordered_snapshot(
        stream: &mut (impl Read + Write),
        base: &mut Option<Vec<u8>>,
        outstanding: usize,
    ) -> io::Result<(Game, Vec<usize>, usize)> {
        let mut consumed = 1;
        let mut wire = receive_bytes(stream, SNAPSHOT + 1)?;
        let body = loop {
            match delta::decode(base.as_deref(), &wire)? {
                Some(body) => break body,
                None => {
                    // Never combine a private suffix with the wrong public frame.
                    receive_bytes(stream, SNAPSHOT - wire.len())?;
                    if consumed < outstanding {
                        consumed += 1;
                        wire = receive_bytes(stream, SNAPSHOT + 1)?;
                        *base = None;
                        continue;
                    }
                    send(stream, b"[]", COMMAND)?;
                    let full = receive_bytes(stream, SNAPSHOT + 1)?;
                    break delta::decode(None, &full)?.ok_or_else(invalid)?;
                }
            }
        };
        let (game, seats) = read_frame(stream, &body)?;
        *base = Some(body);
        Ok((game, seats, consumed))
    }

    fn read_frame(stream: &mut impl Read, body: &[u8]) -> io::Result<(Game, Vec<usize>)> {
        let (count, rest) = body.split_first_chunk::<4>().ok_or_else(invalid)?;
        let size = (u32::from_be_bytes(*count) as usize)
            .checked_mul(CAR_BYTES)
            .ok_or_else(invalid)?;
        let (records, json) = rest.split_at_checked(size).ok_or_else(invalid)?;
        let public: Public = serde_json::from_slice(json).map_err(|_| invalid())?;
        let cars = records
            .as_chunks::<CAR_BYTES>()
            .0
            .iter()
            .map(read_car)
            .collect::<io::Result<Vec<_>>>()?;
        if public.poses.len() > MAX_CAP {
            return Err(invalid());
        }
        type Private = (Vec<(usize, Player)>, BTreeMap<String, i32>);
        let (owners, changes): Private = receive(stream, SNAPSHOT - body.len())?;
        let mut game = Game {
            tick: public.tick,
            pvp: public.pvp,
            cars,
            changes: public.world,
            players: public
                .poses
                .into_iter()
                .map(|(pos, yaw, car, train, stride, moving, gait)| Player {
                    gait,
                    stride,
                    moving,
                    pos,
                    yaw,
                    car,
                    train,
                    ..Default::default()
                })
                .collect(),
        };
        for i in public.perched {
            game.players.get_mut(i).ok_or_else(invalid)?.perched = true;
        }
        game.changes.extend(changes);
        let mut seats = Vec::new();
        for (i, p) in owners {
            *game.players.get_mut(i).ok_or_else(invalid)? = p;
            seats.push(i);
        }
        Ok((game, seats))
    }

    // TCP preserves request order. A reply retires only the yaw included
    // in its own batch, not subsequent split-seat turns or unsent input.
    struct Mailbox {
        held: Vec<Input>,
        actions: Vec<VecDeque<(Instant, char)>>,
        last: Instant,
        in_flight: VecDeque<[f32; 2]>,
        newest: Option<u64>,
        latest: Option<Game>,
        disconnected: bool,
    }
    impl Mailbox {
        fn new(count: usize) -> Self {
            Self {
                held: vec![Input::default(); count],
                actions: vec![VecDeque::new(); count],
                last: Instant::now(),
                in_flight: VecDeque::new(),
                newest: None,
                latest: None,
                disconnected: false,
            }
        }
        fn submit(&mut self, inputs: &[Input]) {
            self.last = Instant::now();
            for ((held, q), cmd) in self.held.iter_mut().zip(&mut self.actions).zip(inputs) {
                // Withdrawal supersedes queued actions, even at capacity.
                if cmd.action == 'x' {
                    q.clear();
                }
                if cmd.action != '\0' && q.len() < 8 {
                    q.push_back((self.last, cmd.action));
                }
                let look_yaw = wrap_yaw(held.look_yaw + cmd.look_yaw);
                *held = Input {
                    look_yaw,
                    action: '\0',
                    ..*cmd
                };
            }
        }
        fn take_batch(&mut self) -> Vec<Input> {
            let mut angles = [0.; 2];
            let stale = self.last.elapsed() > STALE;
            let mut batch = Vec::with_capacity(self.held.len());
            for (i, (held, q)) in self.held.iter_mut().zip(&mut self.actions).enumerate() {
                let mut cmd = sample_held(held);
                if stale {
                    cmd = Input {
                        look_yaw: cmd.look_yaw,
                        ..Default::default()
                    };
                }
                q.retain(|(at, _)| at.elapsed() < STALE);
                cmd.action = q.pop_front().map_or('\0', |(_, key)| key);
                angles[i] = cmd.look_yaw;
                batch.push(cmd);
            }
            self.in_flight.push_back(angles);
            batch
        }
        fn acknowledge(&mut self, game: Game) -> bool {
            // Keep the watermark even after the UI has consumed `latest`.
            if self.newest.is_some_and(|tick| game.tick <= tick) {
                return false;
            }
            self.newest = Some(game.tick);
            self.latest = Some(game);
            self.in_flight.pop_front();
            true
        }
    }
    // Count actual encrypted socket I/O, not estimated JSON or UI polls.
    #[cfg(test)]
    mod meter {
        use super::*;
        use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

        #[derive(Default)]
        pub struct Bytes {
            sent: AtomicU64,
            received: AtomicU64,
        }
        impl Bytes {
            pub fn totals(&self) -> (u64, u64) {
                (self.sent.load(Relaxed), self.received.load(Relaxed))
            }
        }
        pub struct Socket(pub TcpStream, pub Arc<Bytes>);
        impl Read for Socket {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                let n = self.0.read(buf)?;
                self.1.received.fetch_add(n as u64, Relaxed);
                Ok(n)
            }
        }
        impl Write for Socket {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                let n = self.0.write(buf)?;
                self.1.sent.fetch_add(n as u64, Relaxed);
                Ok(n)
            }
            fn flush(&mut self) -> io::Result<()> {
                self.0.flush()
            }
        }
    }
    pub struct Remote {
        #[cfg(test)]
        pub(super) bytes: Arc<meter::Bytes>,
        socket: TcpStream,
        mailbox: Arc<Mutex<Mailbox>>,
        seats: Vec<usize>,
        base: Game,
        transition: Option<(Game, Instant, Duration)>,
        deferred: [f32; 2],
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
            Self::open(
                addr,
                count,
                token,
                cert,
                secret,
                #[cfg(test)]
                false,
            )
        }

        #[cfg(test)]
        pub(super) fn join_impaired(
            addr: &str,
            count: usize,
            token: String,
            cert: Vec<u8>,
            secret: [u8; 32],
        ) -> io::Result<(Self, Game, Vec<usize>)> {
            Self::open(addr, count, token, cert, secret, true)
        }

        fn open(
            addr: &str,
            count: usize,
            token: String,
            cert: Vec<u8>,
            secret: [u8; 32],
            #[cfg(test)] impaired: bool,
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
            let conn = ClientConnection::new(Arc::new(config), "gtt.local".try_into().unwrap())
                .map_err(io::Error::other)?;
            let socket = addr
                .to_socket_addrs()?
                .take(4)
                .find_map(|a| TcpStream::connect_timeout(&a, TIMEOUT).ok())
                .ok_or_else(closed)?;
            configure(&socket)?;
            let transport = socket.try_clone()?;
            #[cfg(test)]
            let bytes = Arc::new(meter::Bytes::default());
            #[cfg(test)]
            let transport = meter::Socket(transport, bytes.clone());
            let mut tls = StreamOwned::new(conn, transport);
            while tls.conn.is_handshaking() {
                tls.conn.complete_io(&mut tls.sock)?;
            }
            if tls.conn.peer_certificates().and_then(|c| c.first()) != Some(&pin) {
                return Err(invalid());
            }
            let hello = Hello {
                version: VERSION,
                token,
                secret,
                count,
            };
            send(&mut tls, &serde_json::to_vec(&hello)?, COMMAND)?;
            let mut base = None;
            let (game, seats) = snapshot(&mut tls, &mut base)?;
            if seats.len() != count
                || seats.iter().any(|&i| i >= game.players.len())
                || !seats.is_sorted_by(|a, b| a < b)
            {
                return Err(invalid());
            }
            let mut state = Mailbox::new(count);
            state.newest = Some(game.tick);
            let interval = TICK * publication_stride(game.players.len());
            let mailbox = Arc::new(Mutex::new(state));
            let output = mailbox.clone();
            let timer = socket.try_clone()?;
            let assigned = seats.clone();
            thread::Builder::new().spawn(move || {
                let _ = exchange(
                    &mut tls,
                    &timer,
                    interval,
                    &output,
                    assigned,
                    base,
                    #[cfg(test)]
                    impaired,
                );
                if let Ok(mut state) = output.lock() {
                    state.disconnected = true;
                }
            })?;
            Ok((
                Self {
                    socket,
                    #[cfg(test)]
                    bytes,
                    mailbox,
                    seats: seats.clone(),
                    base: game.clone(),
                    transition: None,
                    deferred: [0.; 2],
                },
                game,
                seats,
            ))
        }

        // Both BMUX and native sessions poll this on their own clock. The
        // mailbox and delta decoder only ever hold authoritative endpoints.
        pub fn step(&mut self, inputs: Vec<Input>) -> io::Result<Option<Game>> {
            self.sample(inputs, Instant::now())
        }

        fn sample(&mut self, mut inputs: Vec<Input>, now: Instant) -> io::Result<Option<Game>> {
            // Fast-forward is a solo-only UI command.
            for input in &mut inputs {
                if input.action == 'c' {
                    input.action = '\0';
                }
            }
            for input in &mut inputs {
                input.look_yaw = wrap_yaw(input.look_yaw);
            }
            validate(&inputs, self.seats.len())?;
            for (cmd, delta) in inputs.iter_mut().zip(&mut self.deferred) {
                *delta = wrap_yaw(*delta + cmd.look_yaw);
                cmd.look_yaw = *delta;
            }
            let mut state = match self.mailbox.try_lock() {
                Ok(state) => state,
                // Never lose a one-shot press just because the network thread
                // is swapping a frame. It holds no lock during socket I/O.
                Err(std::sync::TryLockError::WouldBlock)
                    if inputs.iter().any(|i| i.action != '\0') =>
                {
                    self.mailbox.lock().map_err(|_| closed())?
                }
                Err(std::sync::TryLockError::WouldBlock) => return Ok(None),
                Err(_) => return Err(closed()),
            };
            if state.disconnected {
                return Err(closed());
            }
            state.submit(&inputs);
            self.deferred = [0.; 2];
            let frame = state.latest.take();
            let mut pending = [0.; 2];
            for angles in &state.in_flight {
                for (sum, angle) in pending.iter_mut().zip(angles) {
                    *sum = wrap_yaw(*sum + angle);
                }
            }
            for (angle, cmd) in pending.iter_mut().zip(&state.held) {
                *angle = wrap_yaw(*angle + cmd.look_yaw);
            }
            drop(state);
            if let Some(frame) = frame {
                let prior = std::mem::replace(&mut self.base, frame);
                let gap = self.base.tick.saturating_sub(prior.tick);
                // One source interval of delay at most. Never extrapolate or
                // interpolate through an extended stall, loss or suspension.
                self.transition = (1..=6)
                    .contains(&gap)
                    .then(|| (prior, now, TICK * gap as u32));
            } else if self.transition.is_none() && inputs.iter().all(|i| i.look_yaw == 0.) {
                return Ok(None);
            }
            let mut view = self.base.clone();
            if let Some((prior, start, span)) = &self.transition {
                let elapsed = now.saturating_duration_since(*start);
                if elapsed >= *span {
                    self.transition = None;
                } else {
                    interpolate::blend(
                        &mut view,
                        prior,
                        &self.seats,
                        elapsed.div_duration_f32(*span),
                    );
                }
            }
            // Predict only the local unacknowledged camera turn, never feed
            // an already predicted pose back into the next frame.
            for (&seat, angle) in self.seats.iter().zip(pending) {
                let p = &mut view.players[seat];
                if p.car.is_none() && angle != 0. {
                    p.yaw = (p.yaw + angle).rem_euclid(std::f32::consts::TAU);
                }
            }
            Ok(Some(view))
        }
    }

    #[cfg(test)]
    #[test]
    fn remote_poll_presents_between_replies_without_feeding_back() -> io::Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let socket = TcpStream::connect(listener.local_addr()?)?;
        let mut first = crate::fresh(3);
        first.players[2].moving = true;
        let mut last = first.clone();
        last.tick += 3;
        last.players[0].cash += 1;
        last.players[1].pos.x += 1.;
        last.players[2].pos.x += 0.75;
        let mut mailbox = Mailbox::new(2);
        assert!(mailbox.acknowledge(last.clone()));
        let mut remote = Remote {
            bytes: Arc::default(),
            socket,
            mailbox: Arc::new(Mutex::new(mailbox)),
            seats: vec![0, 1],
            base: first.clone(),
            transition: None,
            deferred: [0.; 2],
        };
        let now = Instant::now();
        let mut inputs = vec![Input::default(); 2];
        inputs[0].look_yaw = 0.5;
        let start = remote.sample(inputs, now)?.unwrap();
        assert_eq!(start.players[2].pos, first.players[2].pos);
        let poll = |r: &mut Remote, ticks| r.sample(vec![Input::default(); 2], now + TICK * ticks);
        let mid = poll(&mut remote, 1u32)?.unwrap();
        assert_eq!(mid.tick, last.tick);
        assert_eq!(mid.players[2].pos.x, first.players[2].pos.x + 0.25);
        assert_eq!(mid.players[0].cash, last.players[0].cash);
        assert_eq!(mid.players[0].yaw, first.players[0].yaw + 0.5);
        assert_eq!(mid.players[1].pos, last.players[1].pos);
        assert_eq!(
            poll(&mut remote, 3)?.unwrap().players[2].pos,
            last.players[2].pos
        );
        assert!(poll(&mut remote, 4)?.is_none());
        assert_eq!(
            serde_json::to_vec(&remote.base)?,
            serde_json::to_vec(&last)?
        );
        Ok(())
    }

    #[cfg(test)]
    #[test]
    fn second_split_batch_precedes_first_reply_over_tls() -> io::Result<()> {
        // Deliberately withhold the first reply. Stop-and-wait deadlocks here.
        let dir = env::temp_dir().join(format!("gtt-window-{}", std::process::id()));
        let config = Arc::new(server_config(&dir)?);
        let pin = fs::read(dir.join("server.der"))?;
        fs::remove_dir_all(dir)?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?.to_string();
        let host = thread::spawn(move || -> io::Result<()> {
            let (socket, _) = listener.accept()?;
            configure(&socket)?;
            let mut tls = StreamOwned::new(
                ServerConnection::new(config).map_err(io::Error::other)?,
                socket,
            );
            let hello: Hello = receive(&mut tls, COMMAND)?;
            assert!(hello.admitted("test"));
            let game = crate::fresh(2);
            let first = observation(&game, &[0, 1], public_frame(&game)?)?;
            validate(&reply(&mut tls, &first, None, 2, &mut Vec::new())?, 2)?;
            let next: Vec<Input> = receive(&mut tls, COMMAND)?;
            validate(&next, 2)?;
            Ok(())
        });
        let (_remote, _, _) = Remote::join(&addr, 2, "test".into(), pin, [19; 32])?;
        host.join().unwrap()
    }

    #[cfg(test)]
    #[test]
    fn pipelined_repair_drains_old_suffix_and_retires_split_turns_in_order() -> io::Result<()> {
        let mut state = Mailbox::new(2);
        let turn = |look_yaw| Input {
            look_yaw,
            ..Default::default()
        };
        state.submit(&[turn(0.25), turn(-0.5)]);
        state.take_batch();
        state.submit(&[turn(0.5), turn(-0.25)]);
        state.take_batch();
        assert!(state.acknowledge(Game::default()));
        assert!(!state.acknowledge(Game::default()));
        assert_eq!(state.in_flight.front(), Some(&[0.5, -0.25]));
        assert_eq!(state.in_flight.len(), 1);

        let mut game = crate::fresh(2);
        let old = public_frame(&game)?;
        game.tick += 1;
        game.players[0].msg = "old suffix".into();
        let one = observation(&game, &[0, 1], public_frame(&game)?)?;
        game.tick += 1;
        game.players[0].msg = "latest suffix".into();
        let two = observation(&game, &[0, 1], public_frame(&game)?)?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let mut socket = TcpStream::connect(listener.local_addr()?)?;
        let (mut server, _) = listener.accept()?;
        configure(&socket)?;
        configure(&server)?;
        let worker = thread::spawn(move || -> io::Result<()> {
            for (prior, frame) in [(old.as_slice(), &one), (one.public.as_slice(), &two)] {
                let delta = delta::encode(Some(prior), &frame.public)?;
                assert_eq!(delta[0], delta::DELTA);
                send(&mut server, &delta, SNAPSHOT + 1)?;
                send(&mut server, &frame.private, SNAPSHOT)?;
            }
            assert_eq!(receive_bytes(&mut server, COMMAND)?, b"[]");
            send(
                &mut server,
                &delta::encode(None, &two.public)?,
                SNAPSHOT + 1,
            )?;
            send(&mut server, &two.private, SNAPSHOT)
        });
        let mut base = None;
        let (view, seats, n) = ordered_snapshot(&mut socket, &mut base, 2)?;
        worker.join().unwrap()?;
        assert_eq!(n, 2);
        assert_eq!(seats, [0, 1]);
        assert_eq!(view.tick, game.tick);
        assert_eq!(view.players[0].msg, "latest suffix");
        assert_eq!(base.as_deref(), Some(public_frame(&game)?.as_slice()));
        Ok(())
    }

    #[cfg(test)]
    #[test]
    fn withdrawal_supersedes_only_its_own_seats_queued_actions() {
        let mut state = Mailbox::new(2);
        let action = |action| Input {
            action,
            ..Default::default()
        };
        for _ in 0..8 {
            state.submit(&[action('j'), action('l')]);
        }
        state.submit(&[action('x'), Input::default()]);
        assert_eq!(
            state
                .take_batch()
                .iter()
                .map(|i| i.action)
                .collect::<Vec<_>>(),
            ['x', 'l']
        );
        assert_eq!(state.take_batch()[0].action, '\0');
    }

    #[cfg(test)]
    #[test]
    fn coalesced_yaw_is_consumed_once_and_brake_expires() {
        let mut state = Mailbox::new(2);
        for _ in 0..32 {
            state.submit(&[
                Input {
                    look_yaw: 0.125,
                    handbrake: true,
                    ..Default::default()
                },
                Input {
                    look_yaw: -0.125,
                    ..Default::default()
                },
            ]);
        }
        let mut batch = state.take_batch();
        assert!((batch[0].look_yaw - (4. - std::f32::consts::TAU)).abs() < 1e-5);
        assert_eq!(batch[0].look_yaw, -batch[1].look_yaw);
        assert!(batch[0].handbrake && !batch[1].handbrake);
        assert_ne!(sample_held(&mut batch[0]).look_yaw, 0.);
        let repeat = sample_held(&mut batch[0]);
        assert_eq!(repeat.look_yaw, 0.);
        assert!(repeat.handbrake);
        state.acknowledge(Game::default());
        let repeat = state.take_batch();
        assert_eq!(repeat[0].look_yaw, 0.);
        assert!(repeat[0].handbrake);
        state.submit(&[
            Input {
                look_yaw: 0.7,
                handbrake: true,
                ..Default::default()
            },
            Input::default(),
        ]);
        state.last -= STALE;
        state.acknowledge(Game::default());
        let expired = state.take_batch();
        assert_eq!(expired[0].look_yaw, 0.7);
        assert!(!expired[0].handbrake);
    }

    // Impair whole application messages, never corrupt the reliable TLS stream.
    #[cfg(test)]
    #[derive(Default)]
    struct Script {
        round: usize,
        delayed: Option<Game>,
    }
    #[cfg(test)]
    impl Script {
        fn delay(&self) -> Duration {
            Duration::from_millis([50, 100, 65, 85][self.round % 4])
        }
        fn deliver(&mut self, state: &mut Mailbox, frame: Game) -> io::Result<()> {
            self.round += 1;
            match self.round % 4 {
                0 => (), // lose the entire reply; the next full snapshot repairs the gap
                2 => self.delayed = Some(frame),
                3 => {
                    if !state.acknowledge(frame.clone())
                        || state.acknowledge(frame)
                        || state.acknowledge(self.delayed.take().ok_or_else(invalid)?)
                    {
                        return Err(invalid());
                    }
                }
                _ => {
                    if !state.acknowledge(frame) {
                        return Err(invalid());
                    }
                }
            }
            Ok(())
        }
    }

    #[cfg(test)]
    mod virtual_time {
        use super::*;

        fn remote() -> io::Result<Remote> {
            // Remote owns a socket, but no worker runs or sends data in these tests.
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let mut base = crate::fresh(2);
            base.players[1].moving = true;
            Ok(Remote {
                bytes: Arc::default(),
                socket: TcpStream::connect(listener.local_addr()?)?,
                mailbox: Arc::new(Mutex::new(Mailbox::new(1))),
                seats: vec![0],
                base,
                transition: None,
                deferred: [0.; 2],
            })
        }

        fn poll(remote: &mut Remote, at: Instant) -> io::Result<Option<Game>> {
            remote.sample(vec![Input::default()], at)
        }

        #[test]
        fn jitter_reorder_and_loss_recover_without_extrapolation() -> io::Result<()> {
            let mut remote = remote()?;
            let initial = remote.base.clone();
            let start = Instant::now();
            let mut elapsed = Duration::ZERO;
            let mut script = Script::default();
            // Sample the source on request arrival, then deliver on reply arrival.
            // Both legs use the same jitter sequence as the impaired TLS exchange.
            for (arrival_ms, expected) in [
                (100, Some(1)),
                (300, None),
                (430, Some(10)),
                (600, None),
                (700, Some(19)),
            ] {
                elapsed += script.delay();
                let ticks = (elapsed.as_nanos() / TICK.as_nanos()) as u64;
                let mut frame = initial.clone();
                frame.tick += ticks;
                frame.players[1].pos.x += ticks as f32 / 16.;
                elapsed += script.delay();
                assert_eq!(elapsed, Duration::from_millis(arrival_ms));
                script.deliver(&mut remote.mailbox.lock().unwrap(), frame)?;
                let now = start + elapsed;
                let view = poll(&mut remote, now)?;
                assert_eq!(view.as_ref().map(|g| g.tick - initial.tick), expected);
                if let Some(tick) = expected {
                    let x = initial.players[1].pos.x + tick as f32 / 16.;
                    // The first interval blends; both nine-tick repairs snap.
                    let view = view.unwrap();
                    if tick == 1 {
                        assert_eq!(view.players[1].pos, initial.players[1].pos);
                        assert_eq!(poll(&mut remote, now + TICK)?.unwrap().players[1].pos.x, x);
                    } else {
                        assert_eq!(view.players[1].pos.x, x);
                    }
                }
                assert!(poll(&mut remote, now + TICK * 2)?.is_none());
            }
            Ok(())
        }

        #[test]
        fn six_tick_blend_expires_exactly_and_seven_tick_gap_cancels_it() -> io::Result<()> {
            let mut remote = remote()?;
            let start = Instant::now();
            let x = remote.base.players[1].pos.x;
            let mut frame = remote.base.clone();
            for offset in [0, 8] {
                let now = start + TICK * offset;
                let prior = frame.players[1].pos.x;
                frame.tick += 6;
                frame.players[1].pos.x += 1.;
                assert!(remote.mailbox.lock().unwrap().acknowledge(frame.clone()));
                assert_eq!(poll(&mut remote, now)?.unwrap().players[1].pos.x, prior);
                let mid = poll(&mut remote, now + TICK * 3)?.unwrap();
                assert_eq!(mid.players[1].pos.x, prior + 0.5);
                if offset == 0 {
                    let end = now + TICK * 6;
                    assert_eq!(poll(&mut remote, end)?.unwrap().players[1].pos.x, x + 1.);
                    assert!(poll(&mut remote, end)?.is_none());
                }
            }
            frame.tick += 7;
            frame.players[1].pos.x += 1.;
            assert!(remote.mailbox.lock().unwrap().acknowledge(frame));
            let snap = poll(&mut remote, start + TICK * 12)?.unwrap();
            assert_eq!(snap.players[1].pos.x, x + 3.);
            assert!(poll(&mut remote, start + TICK * 13)?.is_none());
            Ok(())
        }
    }

    #[cfg(test)]
    #[test]
    fn loss_reorder_and_duplicate_recover_on_full_snapshot() -> io::Result<()> {
        let mut script = Script::default();
        let mut state = Mailbox::new(1);
        for (tick, expected) in [
            (1, Some(1)),
            (2, None),
            (3, Some(3)),
            (4, None),
            (5, Some(5)),
        ] {
            script.deliver(
                &mut state,
                Game {
                    tick,
                    ..Default::default()
                },
            )?;
            assert_eq!(state.latest.take().map(|g| g.tick), expected);
        }
        assert!(!state.acknowledge(Game {
            tick: 5,
            ..Default::default()
        }));
        Ok(())
    }

    fn exchange(
        tls: &mut StreamOwned<ClientConnection, impl Read + Write>,
        timer: &TcpStream,
        mut interval: Duration,
        mailbox: &Mutex<Mailbox>,
        seats: Vec<usize>,
        mut base: Option<Vec<u8>>,
        #[cfg(test)] impaired: bool,
    ) -> io::Result<()> {
        use std::io::BufRead;
        #[cfg(test)]
        let mut script = Script::default();
        let mut outstanding = 0;
        loop {
            let batch = mailbox.lock().map_err(|_| closed())?.take_batch();
            #[cfg(test)]
            if impaired {
                thread::sleep(script.delay());
            }
            send(tls, &serde_json::to_vec(&batch)?, COMMAND)?;
            outstanding += 1;
            // Probe only before the first byte. Never retry read_exact after
            // a partial header/body. The clone shares the socket's timeout.
            // Give a normal LAN tick a chance to reply without queueing ahead.
            #[cfg(not(test))]
            let impaired = false;
            // At high fanout a publication takes two or three ticks even on
            // loopback. Don't queue a second command just for that cadence.
            if outstanding == 1 && !impaired {
                timer.set_read_timeout(Some(interval + Duration::from_millis(5)))?;
                let ready = tls.fill_buf().map(|bytes| !bytes.is_empty());
                timer.set_read_timeout(Some(TIMEOUT))?;
                match ready {
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                        ) =>
                    {
                        continue;
                    }
                    Err(e) => return Err(e),
                    Ok(false) => return Err(closed()),
                    Ok(true) => (),
                }
            }
            let (frame, ids, consumed) = ordered_snapshot(tls, &mut base, outstanding)?;
            outstanding -= consumed;
            interval = TICK * publication_stride(frame.players.len());
            if ids != seats {
                return Err(invalid());
            }
            #[cfg(test)]
            if impaired {
                thread::sleep(script.delay());
                let mut state = mailbox.lock().map_err(|_| closed())?;
                script.deliver(&mut state, frame)?;
                if script.round.is_multiple_of(4) {
                    base = None;
                }
                if matches!(script.round % 4, 1 | 3) {
                    state.in_flight.clear();
                }
                continue;
            }
            let mut state = mailbox.lock().map_err(|_| closed())?;
            if !state.acknowledge(frame) {
                return Err(invalid());
            }
            for _ in 1..consumed {
                state.in_flight.pop_front();
            }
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
    fn reused_packet_matches_separate_v9_writes() -> io::Result<()> {
        let old = [0u8; 513];
        let mut packet = Vec::new();
        let mut frame = Observation {
            public: Arc::new(old.to_vec()),
            private: vec![42; 64],
        };
        frame_packet(&mut packet, &frame, None)?;
        let capacity = packet.capacity();
        // A 38-byte identical body just fits a delta. Dense edits force a
        // full fallback after some runs have already been appended.
        for len in [513, 37, 38, 39, 127, 128, 129, 256, 512] {
            for step in [0, 1, 2, 127] {
                let mut current = old[..len].to_vec();
                if step != 0 {
                    for byte in current.iter_mut().skip(len / 4).step_by(step) {
                        *byte = 7;
                    }
                }
                frame.public = Arc::new(current);
                frame.private = vec![step as u8; 1 + len % 31];
                for base in [Some(old.as_slice()), Some(&old[..len / 2]), None] {
                    let mut expected = Vec::new();
                    send(
                        &mut expected,
                        &delta::encode(base, &frame.public)?,
                        SNAPSHOT + 1,
                    )?;
                    send(&mut expected, &frame.private, SNAPSHOT)?;
                    frame_packet(&mut packet, &frame, base)?;
                    assert_eq!(packet, expected, "len={len}, step={step}");
                    assert_eq!(packet.capacity(), capacity);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn publication_keeps_v9_bytes_separate_across_masks() -> io::Result<()> {
        let mut game = Game {
            players: vec![Default::default(); 2],
            cars: vec![Car::default(); 2],
            ..Default::default()
        };
        game.players[1].pos.x = 1000.;
        game.players[1].perched = true;
        game.cars[1].pos.x = 1000.;
        game.cars[1].speed = 17.;
        for key in [
            "city/first-rise/stock",
            "service/street/walk",
            "service/wheels/0",
            "service/wheels/1",
            "service/wheels/2",
            "service/wheels/bad",
            "light/0/0/1/0",
            "light/1000/0/1/0",
            "jobs:0:hidden",
            "net:v1:hidden",
        ] {
            game.changes.insert(key.into(), 42);
        }
        let publication = Publication::new(&game)?;
        assert_eq!(publication.world.len(), 6);
        for seat in [0, 1, 0] {
            let mask = publication.mask(&[seat]);
            let mut expected = 2u32.to_be_bytes().to_vec();
            let hidden = Car {
                pos: HIDDEN,
                ..Default::default()
            };
            for (i, car) in game.cars.iter().enumerate() {
                write_car(&mut expected, if i == seat { car } else { &hidden })?;
            }
            let mut poses: Vec<Pose> =
                vec![(HIDDEN, 0., None, None, 0, false, Default::default()); 2];
            let p = &game.players[seat];
            poses[seat] = (p.pos, p.yaw, p.car, p.train, p.stride, p.moving, p.gait);
            let public: Public = Public {
                tick: game.tick,
                pvp: game.pvp,
                poses,
                perched: if seat == 1 { vec![1] } else { vec![] },
                world: BTreeMap::from([
                    ("city/first-rise/stock".into(), 42),
                    ("service/street/walk".into(), 42),
                    (format!("service/wheels/{seat}"), 42),
                    (format!("light/{}/0/1/0", seat * 1000), 42),
                ]),
            };
            expected.extend(serde_json::to_vec(&public)?);
            assert_eq!(publication.encode(Some(&mask))?.as_slice(), expected);
        }
        Ok(())
    }

    #[test]
    fn dispersed_pose_bytes_match_v9_for_split_and_full_views() -> io::Result<()> {
        let mut game = Game {
            tick: u64::MAX,
            pvp: true,
            players: vec![Default::default(); 100],
            ..Default::default()
        };
        for (i, p) in game.players.iter_mut().enumerate() {
            p.pos.x = i as f32 * 500.;
            p.yaw = -(i as f32) / 3.;
            p.car = Some(i);
            p.moving = true;
            p.stride = i as u16;
            p.gait.heading = -(i as i8);
            p.perched = i % 2 == 0;
        }
        let publication = Publication::new(&game)?;
        for seats in [Some(&[98, 0][..]), Some(&[55][..]), None, Some(&[][..])] {
            let mask = seats.map(|seats| publication.mask(seats));
            let mut expected = Public {
                tick: game.tick,
                pvp: game.pvp,
                poses: Vec::new(),
                perched: Vec::new(),
                world: BTreeMap::new(),
            };
            for (i, p) in game.players.iter().enumerate() {
                if seats.is_none_or(|s| s.contains(&i)) {
                    expected
                        .poses
                        .push((p.pos, p.yaw, p.car, p.train, p.stride, p.moving, p.gait));
                    if p.perched {
                        expected.perched.push(i);
                    }
                } else {
                    expected
                        .poses
                        .push((HIDDEN, 0., None, None, 0, false, Default::default()));
                }
            }
            let body = publication.encode(mask.as_ref())?;
            assert_eq!(&body[4..], serde_json::to_vec(&expected)?);
        }
        Ok(())
    }

    #[test]
    fn json_limit_counts_existing_binary_prefix() -> io::Result<()> {
        let mut body = vec![0; 4 + CAR_BYTES];
        let limit = body.len() + 2;
        append_json(&mut body, &42, limit)?;
        assert_eq!(body.len(), limit);
        assert!(append_json(&mut body, &0, limit).is_err());
        assert_eq!(body.len(), limit);
        Ok(())
    }

    #[test]
    fn missed_interactions_do_not_checkpoint_motion_or_feedback() {
        let mut game = crate::fresh(1);
        game.cars.clear();
        game.changes.insert("service/street/walk".into(), 2);
        game.players[0].pos = Pos::new(160., crate::world::height(160., 0.), 0.);
        let miss = Input {
            action: 'e',
            forward: 1.,
            ..Default::default()
        };
        for _ in 0..4 {
            assert!(!advance_host(&mut game, &[miss]));
            assert_eq!(game.players[0].msg, "Move closer to a car");
        }
        assert!(game.players[0].moving);
    }

    #[test]
    fn checkpoint_ferry_ticket_changes_but_not_rejected_exit() {
        let mut game = crate::fresh(1);
        game.players[0].pos = crate::ferry::landing();
        let board = Input {
            action: 'e',
            ..Default::default()
        };
        assert!(advance_host(&mut game, &[board]));
        assert!(game.changes.contains_key("service/ferry/0"));
        assert!(advance_host(&mut game, &[board]));
        assert!(!game.changes.contains_key("service/ferry/0"));
        assert!(advance_host(&mut game, &[board]));
        game.tick = 330;
        assert!(!advance_host(&mut game, &[board]));
        assert!(game.changes.contains_key("service/ferry/0"));
    }

    #[test]
    fn checkpoint_room_toggle_and_lift_without_cash_change() {
        let mut game = crate::fresh(1);
        let press = Input {
            action: 'e',
            ..Default::default()
        };
        for expected in [1, 0] {
            assert!(advance_host(&mut game, &[press]));
            assert!(
                game.changes
                    .iter()
                    .any(|(k, &v)| k.starts_with("light/") && v == expected)
            );
        }
        game.players[0].pos = Pos::new(33., 0., 23.);
        assert!(advance_host(&mut game, &[press]));
        assert!(game.players[0].pos.z > 24.);
    }

    #[test]
    fn public_gait_matches_owner() -> io::Result<()> {
        let mut game = crate::fresh(2);
        crate::advance(
            &mut game,
            &[Input {
                strafe: 1.,
                run: true,
                ..Default::default()
            }; 2],
        );
        let frame = observation(&game, &[0], public_frame(&game)?)?;
        let mut wire = vec![];
        send(
            &mut wire,
            &delta::encode(None, &frame.public)?,
            SNAPSHOT + 1,
        )?;
        send(&mut wire, &frame.private, SNAPSHOT)?;
        let (view, _) = client::snapshot(&mut io::Cursor::new(&mut wire[..]), &mut None)?;
        for (a, b) in game.players.iter().zip(&view.players) {
            assert!(a.moving && a.gait.run > 0);
            assert_eq!((a.stride, a.moving, a.gait), (b.stride, b.moving, b.gait));
        }
        Ok(())
    }

    #[test]
    fn car_wire_round_trip_and_bounds() -> io::Result<()> {
        let mut game = crate::fresh(1);
        game.cars = vec![
            Car {
                pos: Pos::new(1., 2., 3.),
                yaw: -2.1,
                speed: 10.,
                pitch: 0.1,
                roll: -0.1,
                lateral: 1.5,
                yaw_rate: 0.6,
                steer: 0.4,
                vertical: 0.2,
                spin: 0.9,
                suspension: [0., 1., 2., 3.],
                color: 0xaabbcc,
                traffic: true,
            },
            Car::default(),
        ];
        let frame = observation(&game, &[0], public_frame(&game)?)?;
        let mut wire = vec![];
        send(
            &mut wire,
            &delta::encode(None, &frame.public)?,
            SNAPSHOT + 1,
        )?;
        send(&mut wire, &frame.private, SNAPSHOT)?;
        let (view, _) = client::snapshot(&mut io::Cursor::new(&mut wire[..]), &mut None)?;
        assert_eq!(
            serde_json::to_vec(&view.cars)?,
            serde_json::to_vec(&game.cars)?
        );
        for (offset, bad) in [(5, u32::MAX), (9, f32::NAN.to_bits())] {
            let mut corrupt = wire.clone();
            corrupt[offset..offset + 4].copy_from_slice(&bad.to_be_bytes());
            assert!(client::snapshot(&mut io::Cursor::new(&mut corrupt[..]), &mut None).is_err());
        }
        game.cars[1].suspension[3] = f32::INFINITY;
        assert!(public_frame(&game).is_err());
        Ok(())
    }

    #[test]
    fn queued_controls_expire_before_host_sampling() {
        let (tx, commands) = mpsc::sync_channel(1);
        let (replies, _rx) = mpsc::sync_channel(1);
        let mut peer = Peer {
            id: "split".into(),
            count: 2,
            seats: vec![0, 1],
            commands,
            replies,
            held: vec![Input::default(); 2],
            last: Instant::now(),
            waiting: false,
        };
        let cmd = Input {
            forward: 1.,
            action: 'f',
            ..Default::default()
        };
        tx.send((Instant::now() - STALE, vec![cmd; 2])).unwrap();
        let mut inputs = [Input::default(); 2];
        assert!(peer.sample(&mut inputs));
        assert!(peer.waiting, "expired commands still need a reply");
        for input in inputs {
            assert_eq!((input.forward, input.action), (0., '\0'));
        }
    }

    #[test]
    fn protocol_bounds_and_seat_ownership() -> io::Result<()> {
        let mut hello = Hello {
            version: VERSION - 1,
            count: 2,
            token: "test".into(),
            secret: [1; 32],
        };
        assert!(!hello.admitted("test"));
        hello.version = VERSION;
        assert!(hello.admitted("test"));
        hello.version += 1;
        assert!(!hello.admitted("test"));
        for look_yaw in [f32::NAN, f32::INFINITY, 3.15, -3.15] {
            assert!(
                validate(
                    &[Input {
                        look_yaw,
                        ..Default::default()
                    }],
                    1
                )
                .is_err()
            );
        }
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
        assert!(assign(&mut game, "0", 2, MAX_CAP).is_none());
        assert_eq!(assign(&mut game, "0", 1, MAX_CAP), Some(vec![0]));
        game.players[0].msg = "x".repeat(SNAPSHOT);
        assert!(observation(&game, &[0], public_frame(&game)?).is_err());
        Ok(())
    }

    #[test]
    fn jade_legacy_checkpoint_rebuilds_public_load_but_keeps_seat_private() -> io::Result<()> {
        let mut game = crate::fresh(2);
        game.changes.insert("places:0:jade".into(), 0);
        game.changes.insert("places:0:bus:bell".into(), 1);
        crate::advance(&mut game, &[]);
        for seat in [0, 1] {
            let frame = observation(&game, &[seat], public_frame(&game)?)?;
            let mut wire = Vec::new();
            send(
                &mut wire,
                &delta::encode(None, &frame.public)?,
                SNAPSHOT + 1,
            )?;
            send(&mut wire, &frame.private, SNAPSHOT)?;
            let (view, _) = client::snapshot(&mut io::Cursor::new(&mut wire[..]), &mut None)?;
            assert_eq!(view.players[0].pos, game.players[0].pos);
            assert_eq!(view.changes["service/bus/0/load"], 1);
            assert_eq!(view.changes.contains_key("places:0:jade"), seat == 0);
        }
        Ok(())
    }

    #[test]
    fn split_panel_choices_and_remote_crew_follow_visibility() -> io::Result<()> {
        let mut game = crate::fresh(4);
        for i in 0..4 {
            game.changes.insert(format!("lift/panel/{i}"), i);
        }
        for p in &mut game.players[2..] {
            p.pos.x = 6000.;
            p.perched = true;
        }
        game.changes.insert("jobs:1:partner".into(), 2);
        game.changes.insert("light/6000/0/1/1".into(), 1);
        for paired in [false, true, false] {
            if paired {
                game.changes.insert("jobs:2:partner".into(), 1);
            } else {
                game.changes.remove("jobs:2:partner");
            }
            let mask = Publication::new(&game)?.mask(&[0, 1]);
            let frame = observation(&game, &[0, 1], encode_public(&game, Some(&mask))?)?;
            let mut wire = Vec::new();
            send(
                &mut wire,
                &delta::encode(None, &frame.public)?,
                SNAPSHOT + 1,
            )?;
            send(&mut wire, &frame.private, SNAPSHOT)?;
            let (view, _) = client::snapshot(&mut io::Cursor::new(wire), &mut None)?;
            assert_eq!(view.changes["lift/panel/0"], 0);
            assert_eq!(view.changes["lift/panel/1"], 1);
            assert!(!view.changes.contains_key("lift/panel/2"));
            assert!(!view.changes.contains_key("jobs:2:partner"));
            assert!(!view.changes.contains_key("light/6000/0/1/1"));
            assert_eq!(view.players[2].pos != HIDDEN, paired);
            assert_eq!(view.players[2].perched, paired);
            assert_eq!(view.players[3].pos, HIDDEN);
            assert!(!view.players[3].perched);
        }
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
        send(
            &mut wire,
            &delta::encode(None, &frame.public)?,
            SNAPSHOT + 1,
        )?;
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
        let (view, seats) = client::snapshot(&mut io::Cursor::new(&mut wire[..]), &mut None)?;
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
        let listener = HostListener::bind("127.0.0.1:0", &root)?;
        let cert = fs::read(root.join("server.der"))?;
        let addr = listener.socket.local_addr()?.to_string();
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
            let volume = |clients: &[(usize, Remote)]| {
                clients
                    .iter()
                    .map(|(_, r)| r.bytes.totals())
                    .fold((0, 0), |(up, down), (u, d)| (up + u, down + d))
            };
            let (initial_up, initial_down) = volume(&clients);
            let start = Instant::now();
            while start.elapsed() < duration {
                for (i, (id, remote)) in clients.iter_mut().enumerate() {
                    assert_eq!(*id, i);
                    if let Some(game) = remote.step(vec![Input {
                        turn: 0.5,
                        ..Default::default()
                    }])? {
                        if game.players.len() != n || game.tick == ticks[i] {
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
            let (total_up, total_down) = volume(&clients);
            let elapsed = start.elapsed();
            let (up, down) = (total_up - initial_up, total_down - initial_down);
            assert!(up > 0 && down > 0);
            eprintln!(
                "TLS bytes client→host/host→client: through admission {initial_up}/{initial_down}, timed {up}/{down} ({:.3}/{:.3} MB/s), cumulative {total_up}/{total_down}",
                up as f64 / elapsed.as_secs_f64() / 1e6,
                down as f64 / elapsed.as_secs_f64() / 1e6
            );
            eprintln!(
                "{n} clients over {:?}: first full tick {:?}, last {:?}..{:?}, observed frames/client {:?}..{:?}",
                elapsed,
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
                "Final seat 0 snapshot: {} bytes public + {} bytes private (mixed binary/JSON); full save JSON {} bytes",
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

    // Start just before expiry, with no connected driver. A reconnect must
    // not revive the order. Pair F with a turn so we can wait for proof the
    // authority consumed that batch, not just an older mailbox snapshot.
    fn retry_expired(game: &Game, key: &str, secret: [u8; 32]) -> io::Result<()> {
        let root = env::temp_dir().join(format!("gtt-expiry-{}-{}", std::process::id(), game.tick));
        fs::create_dir(&root)?;
        crate::store::save(&root, game)?;
        let game = crate::store::load(&root)?.unwrap();
        let listener = HostListener::bind("127.0.0.1:0", &root)?;
        let cert = fs::read(root.join("server.der"))?;
        let addr = listener.socket.local_addr()?.to_string();
        let dir = root.clone();
        let host = thread::spawn(move || run(listener, &dir, game, "test".into(), 3));
        let result = (|| -> io::Result<_> {
            let (mut remote, base, seats) = Remote::join(&addr, 2, "test".into(), cert, secret)?;
            let deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < deadline {
                let input = Input {
                    action: 'f',
                    turn: 0.5,
                    ..Default::default()
                };
                if let Some(frame) = remote.step(vec![input; 2])?
                    && frame.players[0].yaw != base.players[0].yaw
                {
                    return Ok((seats, frame));
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(io::Error::other("late retry not acknowledged"))
        })();
        fs::write(root.join("STOP"), [])?;
        host.join().unwrap()?;
        let saved = crate::store::load(&root)?.unwrap();
        fs::remove_dir_all(root)?;
        let (seats, frame) = result?;
        assert_eq!(seats, [0, 1]);
        for view in [&frame, &saved] {
            assert!(!view.changes.contains_key(key));
            for p in &view.players[..2] {
                assert_eq!((p.job.as_str(), p.cash, p.score), ("Return crate", 350, 0));
                assert_eq!(p.goal, Some(crate::buses::lantern()));
            }
        }
        Ok(())
    }

    #[test]
    fn missed_delivery_windows_over_wire() -> io::Result<()> {
        use crate::{buses, jobs, places};
        let deliver = Input {
            action: 'f',
            ..Default::default()
        };
        for (name, open, close, key, amount) in [
            ("Market setup", 350, 540, places::STALL, 260),
            (
                "Noon parcel",
                690,
                750,
                "service/rooftop-market/parcel",
                175,
            ),
            (
                "Night food",
                1200,
                1360,
                "service/first-rise/night-food",
                135,
            ),
        ] {
            let secret = [42; 32];
            let mut ready = crate::fresh(0);
            assert_eq!(assign(&mut ready, &digest(&secret), 2, 3), Some(vec![0, 1]));
            ready.players.push(crate::new_player(2));
            ready.tick = (open - 350) * 450;
            for i in 0..2 {
                ready.players[i].pos = buses::lantern();
                for _ in 0..64 {
                    jobs::act(&mut ready, i, 'j');
                    if ready.players[i].job == name {
                        break;
                    }
                }
                assert_eq!(ready.players[i].job, name);
                jobs::act(&mut ready, i, 'f');
                if name == "Market setup" {
                    ready.players[i].pos = places::market_roof();
                    jobs::act(&mut ready, i, 'f');
                }
            }
            ready.tick += 3 * 30;
            for i in 0..2 {
                if name == "Noon parcel" {
                    jobs::act(&mut ready, i, 'f');
                }
                ready.players[i].pos = ready.players[i].goal.unwrap();
            }
            let end = (close - 350) * 450;
            for tick in [end - 1, end, (open + 1440 - 350) * 450] {
                let mut game = ready.clone();
                game.tick = tick - 1;
                if tick >= end {
                    retry_expired(&game, key, secret)?;
                }
                // Two contenders on the final payable tick, at closing, or
                // on reopening with yesterday's cargo; then retry both.
                for _ in 0..2 {
                    crate::advance(&mut game, &[deliver, deliver]);
                    let public = public_frame(&game)?;
                    for seats in [&[0, 1][..], &[2][..]] {
                        let frame = observation(&game, seats, public.clone())?;
                        let mut wire = Vec::new();
                        send(
                            &mut wire,
                            &delta::encode(None, &frame.public)?,
                            SNAPSHOT + 1,
                        )?;
                        send(&mut wire, &frame.private, SNAPSHOT)?;
                        let (view, ids) =
                            client::snapshot(&mut io::Cursor::new(&mut wire[..]), &mut None)?;
                        assert_eq!(ids, seats);
                        let paid = tick < end;
                        assert_eq!(
                            view.changes.get(key).copied(),
                            paid.then_some(0),
                            "{name} at {tick}"
                        );
                        for (i, p) in view.players[..2].iter().enumerate() {
                            if seats.contains(&i) {
                                let winner = paid && i == 0;
                                assert_eq!(p.cash, 350 + if winner { amount } else { 0 });
                                assert_eq!(p.score, u32::from(winner));
                                if !winner {
                                    assert_eq!(p.job, "Return crate");
                                    assert_eq!(p.goal, Some(buses::lantern()));
                                }
                            } else {
                                assert_eq!((p.cash, p.score), (0, 0));
                                assert!(p.msg.is_empty() && p.job.is_empty() && p.goal.is_none());
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn reconnect_split_during_two_moving_services() -> io::Result<()> {
        moving_services(0)
    }

    #[test]
    #[ignore = "serial TLS load: two split households and 98 other clients"]
    fn hundred_mixed_reconnect() -> io::Result<()> {
        moving_services(98)
    }

    fn moving_services(extra: usize) -> io::Result<()> {
        let root = env::temp_dir().join(format!(
            "gtt-services-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root)?;
        let secret = identity(&root.join("split.id"))?;
        let other = identity(&root.join("observer.id"))?;
        server_config(&root)?;
        let cert = fs::read(root.join("server.der"))?;
        let mut game = crate::fresh(0);
        assert_eq!(assign(&mut game, &digest(&secret), 2, 3), Some(vec![0, 1]));
        game.players[0].pos = Pos::new(25., crate::world::height(25., 87.6), 87.6);
        game.players[1].pos = crate::ferry::landing();
        let board = Input {
            action: 'e',
            ..Default::default()
        };
        crate::advance(&mut game, &[board, board]);
        // At 11s the pursuit passes Salt Exchange North and E reports
        // the plate instead of queueing. Wait until it has cleared the bay,
        // while Jade and the ferry are both still on their first leg.
        for _ in 0..13 * 30 {
            crate::advance(&mut game, &[]);
        }
        let tickets = ["places:0:jade", "service/ferry/1"].map(|key| game.changes[key]);
        assert_eq!(assign(&mut game, &digest(&other), 2, 4), Some(vec![2, 3]));
        game.players[2].pos = Pos::new(25., crate::world::height(25., 87.6), 87.6);
        let roof = crate::places::market_roof();
        let courier = &mut game.players[3];
        courier.pos = roof;
        courier.goal = Some(roof);
        courier.job = "Raise stall".into();
        courier.job_start = game.tick - 3 * 30;
        const QUEUE: &str = "places:2:bus:queue";
        const INCIDENT: &str = "service/street/incident";
        const SITE: &str = "service/street/site";
        game.changes.insert(INCIDENT.into(), 630);
        game.changes.insert(SITE.into(), 48);
        assert!(crate::encounters::prompt(&game, 2).is_none());
        assert!(crate::buses::prompt(&game, 2).is_some_and(|s| s.contains("E queue")));
        let started = game.tick;
        let listener = HostListener::bind("127.0.0.1:0", &root)?;
        let addr = listener.socket.local_addr()?.to_string();
        let dir = root.clone();
        let host = thread::spawn(move || run(listener, &dir, game, "test".into(), 4 + extra));
        let result = (|| -> io::Result<_> {
            let join = |id| Remote::join(&addr, 2, "test".into(), cert.clone(), id);
            let mut crowd = Vec::new();
            let mut occupied = vec![false; extra];
            // Bound each join wave so loading the crowd does not consume
            // the entire stop window or trigger the unrelated roof shift.
            for first in (0..extra).step_by(8) {
                let mut joins = Vec::new();
                for n in first..(first + 8).min(extra) {
                    let addr = addr.clone();
                    let cert = cert.clone();
                    joins.push(thread::spawn(move || {
                        Remote::join(&addr, 1, "test".into(), cert, [n as u8; 32])
                    }));
                }
                for join in joins {
                    let (client, view, seats) = join.join().unwrap()?;
                    assert_eq!(seats.len(), 1);
                    let seat = seats[0];
                    assert!((4..4 + extra).contains(&seat));
                    assert!(!std::mem::replace(&mut occupied[seat - 4], true));
                    assert!(!view.changes.contains_key("places:0:jade"));
                    crowd.push((client, seat));
                }
            }
            let (mut split, before, original) = join(secret)?;
            let (mut workers, _, household) = join(other)?;
            assert_eq!(original, [0, 1]);
            assert_eq!(household, [2, 3]);
            // The socket threads keep exchanging neutral frames even when
            // held controls expire. Require actual turns, not just byte counts.
            let mut active = vec![false; extra];
            let mut drive = |baseline: Option<&Game>| -> io::Result<bool> {
                for (client, seat) in &mut crowd {
                    let seat = *seat;
                    let frame = client.step(vec![Input {
                        turn: 0.25,
                        forward: if seat % 2 == 0 { 1. } else { 0. },
                        ..Default::default()
                    }])?;
                    if let (Some(base), Some(view)) = (baseline, frame)
                        && view.tick > base.tick
                    {
                        assert!(!view.changes.contains_key("places:0:jade"));
                        assert!(!view.changes.contains_key(QUEUE));
                        assert!(!view.changes.keys().any(|k| k.starts_with(PREFIX)));
                        let courier = &view.players[3];
                        assert_eq!((courier.cash, courier.score), (0, 0));
                        assert!(courier.msg.is_empty());
                        assert_eq!(view.changes[crate::places::STALL], 0);
                        assert_eq!(view.changes[SITE], 48);
                        assert_eq!(view.changes[INCIDENT], 630 - (view.tick - started) as i32);
                        active[seat - 4] |= view.players[seat].yaw != base.players[seat].yaw;
                    }
                }
                Ok(active.iter().all(|&turned| turned))
            };
            let deadline = Instant::now() + Duration::from_secs(4);
            // One press per seat. Repeated F while polling can replace the
            // payout notification with the next job prompt before delivery.
            workers.step(vec![
                board,
                Input {
                    action: 'f',
                    ..Default::default()
                },
            ])?;
            let paid = loop {
                if Instant::now() >= deadline {
                    return Err(io::Error::other("queue and payment not observed"));
                }
                drive(None)?;
                if let Some(view) = workers.step(vec![Input::default(); 2])?
                    && view.changes.contains_key(QUEUE)
                    && view.players[3].score == 1
                {
                    break view;
                }
                thread::sleep(Duration::from_millis(20));
            };
            // Replace live connections, not already closed sockets.
            let (_replacement, after, seats) = join(secret)?;
            let deadline = Instant::now() + Duration::from_secs(4);
            while !drive(Some(&after))? {
                if Instant::now() >= deadline {
                    return Err(io::Error::other("missing background turn during reconnect"));
                }
                thread::sleep(Duration::from_millis(20));
            }
            let (_workers, rejoined, ids) = join(other)?;
            let deadline = Instant::now() + Duration::from_secs(4);
            for old in [&mut split, &mut workers] {
                while old.step(vec![Input::default(); 2]).is_ok() {
                    if Instant::now() >= deadline {
                        return Err(io::Error::other("superseded split still connected"));
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            }
            let (up, down) = crowd
                .iter()
                .map(|(r, _)| r.bytes.totals())
                .fold((0, 0), |(a, b), (u, d)| (a + u, b + d));
            eprintln!(
                "moving reconnect: {extra} additional clients, TLS upload={up}, download={down}"
            );
            Ok((before, paid, after, seats, rejoined, ids))
        })();
        fs::write(root.join("STOP"), [])?;
        host.join().unwrap()?;
        let (before, paid, after, seats, rejoined, ids) = result?;
        assert_eq!(seats, [0, 1]);
        assert_eq!(ids, [2, 3]);
        let saved = crate::store::load(&root)?.unwrap();
        for view in [&paid, &rejoined, &saved] {
            assert_eq!(view.changes[QUEUE], paid.changes[QUEUE]);
            assert_eq!((view.players[3].cash, view.players[3].score), (610, 1));
        }
        assert!(paid.players[3].msg.contains("+$260"));
        assert!(!after.changes.contains_key(QUEUE));
        assert_eq!((after.players[3].cash, after.players[3].score), (0, 0));
        assert!(after.players[3].msg.is_empty());
        for view in [&paid, &rejoined] {
            assert!(!view.changes.contains_key("places:0:jade"));
        }
        for view in [&paid, &after, &rejoined, &saved] {
            assert_eq!(view.changes[crate::places::STALL], 0);
            assert_eq!(view.changes[SITE], 48);
            assert_eq!(view.changes[INCIDENT], 630 - (view.tick - started) as i32);
        }
        for view in [&before, &paid, &after, &rejoined, &saved] {
            assert_eq!(view.changes["service/bus/0/load"], 1);
            assert_eq!(view.changes["service/ferry/1"], tickets[1]);
        }
        assert_eq!(after.players.len(), 4 + extra);
        assert_eq!(saved.players.len(), 4 + extra);
        for (id, start) in [(secret, 0), (other, 2)] {
            assert_eq!(
                saved.changes[&format!("{PREFIX}{}", digest(&id))],
                start * 4 + 2
            );
        }
        assert_eq!(after.changes["places:0:jade"], tickets[0]);
        for seat in seats {
            assert_ne!(after.players[seat].pos, before.players[seat].pos);
        }
        fs::remove_dir_all(root)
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
                // The normal spawn is upstairs. Start the buyer and parked
                // car on a street so vehicle gravity cannot separate them.
                assert_eq!(assign(&mut game, &digest(&secret), 2, 3), Some(vec![0, 1]));
                let pos = Pos::new(160., crate::world::height(160., 0.), 0.);
                game.players[0].pos = pos;
                game.cars = vec![Car {
                    pos,
                    ..Default::default()
                }];
            }
            let listener = HostListener::bind("127.0.0.1:0", &root)?;
            let addr = listener.socket.local_addr()?.to_string();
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
                let expected = view.players[2].yaw + 0.375;
                let prediction = single.step(vec![Input {
                    look_yaw: std::f32::consts::TAU + 0.375,
                    ..Default::default()
                }])?;
                if let Some(frame) = prediction {
                    assert!((frame.players[2].yaw - expected).abs() < 1e-5);
                }
                let until = Instant::now() + TIMEOUT;
                let mut confirmations = 0;
                while confirmations < 4 {
                    assert!(Instant::now() < until);
                    if let Some(frame) = single.step(vec![Input::default()])? {
                        assert!((frame.players[2].yaw - expected).abs() < 1e-5);
                    }
                    if let Some(frame) = split.step(vec![Input::default(); 2])?
                        && (frame.players[2].yaw - expected).abs() < 1e-5
                    {
                        assert_ne!(frame.players[2].yaw, view.players[2].yaw);
                        confirmations += 1;
                    }
                    thread::sleep(Duration::from_millis(10));
                }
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
                // Seat 1 is still in the spawn room. Its no-cost light toggle
                // must already be durable on the first reply showing it.
                split.step(vec![
                    Input::default(),
                    Input {
                        action: 'e',
                        ..Default::default()
                    },
                ])?;
                let toggle = Instant::now();
                loop {
                    if let Some(frame) = split.step(vec![Input::default(); 2])?
                        && let Some((key, value)) =
                            frame.changes.iter().find(|(k, _)| k.starts_with("light/"))
                    {
                        let saved = crate::store::load(&root)?.unwrap();
                        assert_eq!(saved.changes.get(key), Some(value));
                        break;
                    }
                    assert!(toggle.elapsed() < Duration::from_secs(3));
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
