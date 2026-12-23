//! Single-writer checkpoints. A successful save commits the entire Game, including
//! ownership and balances. Backups contain only that checkpoint, never server keys
//! or identities. Stop the simulation before restore, then reload before resuming.
use crate::{
    model::{Game, Pos},
    world,
};
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};

#[cfg(test)]
use std::time::{Duration, Instant};

mod expanded;
mod riders;

const DB: &str = "world.sqlite3";
// Bump for incompatible Game or world ID changes. Never use database-wide user_version.
const LEGACY: &[u8; 4] = b"GTT\x01";
const V2: &[u8; 4] = b"GTT\x02";
const V3: &[u8; 4] = b"GTT\x03";
const V4: &[u8; 4] = b"GTT\x04";
const V5: &[u8; 4] = b"GTT\x05";
const V6: &[u8; 4] = b"GTT\x06";
// Same Game schema, new street survey. Older readers must not overwrite it.
const MAGIC: &[u8; 4] = b"GTT\x07";
const MAX_BYTES: usize = 64 * 1024 * 1024;

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

// The change log is ordered. Validate just the relevant namespaces, preserving
// the same key order (and hence the first error) as a full scan.
fn changes_with_prefix<'a>(
    game: &'a Game,
    prefix: &'static str,
) -> impl Iterator<Item = (&'a String, &'a i32)> {
    use std::ops::Bound::{Included, Unbounded};
    game.changes
        .range::<str, _>((Included(prefix), Unbounded))
        .take_while(move |(key, _)| key.starts_with(prefix))
}

fn validate(game: &Game) -> io::Result<()> {
    // Current checkpoints store absolute positions, not a particular map's extents.
    let finite = |p: Pos| p.x.is_finite() && p.y.is_finite() && p.z.is_finite();
    for car in &game.cars {
        if !finite(car.pos)
            || ![
                car.yaw,
                car.speed,
                car.pitch,
                car.roll,
                car.lateral,
                car.yaw_rate,
                car.steer,
                car.vertical,
                car.spin,
            ]
            .into_iter()
            .chain(car.suspension)
            .all(f32::is_finite)
        {
            return Err(invalid("non-finite vehicle state"));
        }
    }
    // Reserve arithmetic headroom
    // for simulation deadlines and reject impossible clocks.
    if game.tick > i64::MAX as u64 {
        return Err(invalid("invalid game clock"));
    }
    // Match net::seat_start's packed split ranges. Local seats can be unclaimed,
    // but two returning identities must never control the same actor.
    let mut claimed = std::collections::HashSet::new();
    for (_, &packed) in changes_with_prefix(game, "net:v1:") {
        let packed = usize::try_from(packed).map_err(|_| invalid("invalid saved seat range"))?;
        let (start, count) = (packed / 4, packed % 4);
        if !(1..=2).contains(&count) || start + count > game.players.len() {
            return Err(invalid("invalid saved seat range"));
        }
        if (start..start + count).any(|seat| !claimed.insert(seat)) {
            return Err(invalid("overlapping saved seat ranges"));
        }
    }
    let mut owners = std::collections::HashSet::new();
    let mut drivers = std::collections::HashSet::new();
    for p in &game.players {
        if p.train.is_some_and(|id| id >= crate::transit::TRAIN_COUNT) {
            return Err(invalid("invalid train ID"));
        }
        for &id in &p.owned {
            if id >= game.cars.len() || !owners.insert(id) {
                return Err(invalid("invalid or duplicate vehicle ownership"));
            }
        }
        if !finite(p.pos)
            || !p.yaw.is_finite()
            || !p.vertical_speed.is_finite()
            || !p.drift.iter().all(|v| v.is_finite())
            || !p.jump_floor.is_none_or(f32::is_finite)
            || !p.home.is_none_or(finite)
            || !p.goal.is_none_or(finite)
        {
            return Err(invalid("non-finite player state"));
        }
        if p.car
            .is_some_and(|id| id >= game.cars.len() || p.train.is_some() || !drivers.insert(id))
        {
            return Err(invalid("invalid vehicle attachment"));
        }
    }
    Ok(())
}

// FNV-1a detects accidental damage (even changes that leave valid JSON); not authentication.
fn checksum(bytes: &[u8]) -> [u8; 8] {
    bytes
        .iter()
        .fold(0xcbf29ce484222325_u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        })
        .to_le_bytes()
}

fn encode_into(game: &Game, bytes: &mut Vec<u8>) -> io::Result<()> {
    validate(game)?;
    riders::validate(game)?;
    bytes.clear();
    // A bounded initial hint for one-shot saves; variable strings and escaped
    // keys can still grow the buffer. Only the actual encoded size is binding.
    if bytes.capacity() == 0 {
        let hint = 128 + 256 * game.cars.len() + 512 * game.players.len() + 32 * game.changes.len();
        bytes.reserve(hint.min(1024 * 1024));
    }
    bytes.extend_from_slice(MAGIC);
    serde_json::to_writer(&mut *bytes, game)?;
    let sum = checksum(bytes);
    bytes.extend_from_slice(&sum);
    if bytes.len() > MAX_BYTES {
        return Err(invalid("checkpoint too large"));
    }
    Ok(())
}

#[cfg(test)]
fn encode(game: &Game) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    encode_into(game, &mut bytes)?;
    Ok(bytes)
}

// V1–V5 orphaned anchors must not acquire new addresses as the region grows.
// This is the source map's footprint, not a limit for current saves.
fn legacy_region(p: Pos) -> bool {
    p.x.abs() <= 5000. && p.z.abs() <= 4000.
}

// Frozen terrace profile from c42236b. Floors and job markers are stored as
// absolute positions; retain their offset from the old surface, not absolute Y.
fn legacy_height(x: f32, z: f32) -> f32 {
    fn terrace(a: f32) -> f32 {
        let n = (a / 80.).round();
        (n + ((a - n * 80.) / 20. + 0.5).clamp(0., 1.) - 1.).max(0.)
    }
    if z.abs() <= 70. {
        return 0.;
    }
    let t = terrace(z.abs());
    let u = terrace(x.abs());
    let ridge = (u * 0.11).sin() * 12.
        + if x > 0. {
            (u * 1.4).min(22.)
        } else {
            -(u * 0.65).min(11.)
        };
    (t * 0.105).sin() * 23. + ridge * (t / 20.).min(1.)
}

// Called only after validating references. Car's serde defaults initialize the
// new dynamics to rest without losing forward speed or heading.
fn migrate_v1(game: &mut Game) {
    fn rebase(p: &mut Pos) {
        // Leave orphans for the vehicle fallback or player respawn below.
        if !legacy_region(*p) {
            return;
        }
        let offset = p.y - legacy_height(p.x, p.z);
        p.y = crate::world::height(p.x, p.z) + offset;
    }
    for car in &mut game.cars {
        rebase(&mut car.pos);
    }
    for p in &mut game.players {
        if let Some(home) = &mut p.home {
            rebase(home);
        }
        if let Some(goal) = &mut p.goal {
            rebase(goal);
        }
        if let Some(id) = p.car {
            let car = &game.cars[id];
            p.pos = car.pos;
            p.yaw = car.yaw;
        } else if let Some(id) = p.train {
            p.pos = crate::transit::train_pos(game.tick, id);
        } else {
            rebase(&mut p.pos);
        }
    }
}

// Anywhere on the old map, a floor or street can now be open land,
// a trench or a wall. Prefer the same X/Z, then sample nearby clear ground.
fn clearance(origin: Pos, yaw: f32) -> Option<Pos> {
    let (l, step) = (2.5, 6.);
    let clear = |x: f32, z: f32| {
        // V1–V5 driving limits, including the historical margin at the edge.
        if x.abs() + l > 4960. || z.abs() + l > 3920. {
            return None;
        }
        footprint(Pos::new(x, origin.y, z), yaw, false)
    };
    if let Some(p) = clear(origin.x, origin.z) {
        return Some(p);
    }
    for radius in 1..=20 {
        for (dx, dz) in [
            (1., 0.),
            (-1., 0.),
            (0., 1.),
            (0., -1.),
            (1., 1.),
            (-1., 1.),
            (1., -1.),
            (-1., -1.),
        ] {
            let d = radius as f32 * step;
            if let Some(p) = clear(origin.x + dx * d, origin.z + dz * d) {
                return Some(p);
            }
        }
    }
    None
}

// Keep the entire body on one layer; allow the steepest approach (5 in 18).
fn footprint(origin: Pos, yaw: f32, expanded: bool) -> Option<Pos> {
    let (s, c) = yaw.sin_cos();
    let (w, l) = if expanded { (1.2, 3.) } else { (1., 2.5) };
    let Pos { x, z, .. } = origin;
    let y = world::drive_height(x, z, origin.y);
    for u in [-w, 0., w] {
        for v in [-l, -0.55 * l, 0., 0.55 * l, l] {
            let p = Pos::new(x + c * u + s * v, y + 0.6, z - s * u + c * v);
            if world::solid(p)
                || (world::drive_height(p.x, p.z, y) - y).abs() > 0.85
                || (expanded
                    && (world::water_level(p.x, p.z)
                        .is_some_and(|water| world::drive_height(p.x, p.z, y) <= water)
                        || crate::impact::rigid(p)))
            {
                return None;
            }
        }
    }
    Some(Pos::new(x, y, z))
}

fn migrate_map(game: &mut Game, reseed_routes: bool) -> io::Result<()> {
    let mut reserved = vec![false; game.cars.len()];
    for p in &game.players {
        for &id in p.owned.iter().chain(&p.car) {
            reserved[id] = true;
        }
    }
    // Never compact or append to the saved fleet: seat and garage keys are indices.
    let fleet = std::cell::LazyCell::new(crate::city::cars);
    for (id, car) in game.cars.iter_mut().enumerate() {
        let clear = clearance(car.pos, car.yaw);
        // V1 has already been rebased; V4 has suspension and route progress.
        // Keep a supported pose (including normal suspension travel) but not
        // a car floating above or buried in a regraded street at the same X/Z.
        let supported =
            |q: Pos| q.x == car.pos.x && q.z == car.pos.z && (q.y - car.pos.y).abs() <= 0.5;
        if !reseed_routes && clear.is_some_and(supported) {
            if reserved[id] {
                car.traffic = false;
            }
            continue;
        }
        if car.traffic
            && !reserved[id]
            && let Some(seed) = fleet.get(id)
        {
            *car = seed.clone();
            continue;
        }
        // A claimed taxi (or a retired route without a new seed) must not be driven by AI.
        car.traffic = false;
        let (safe, yaw) = clear
            .map(|p| (p, car.yaw))
            .or_else(|| fleet.get(id).map(|seed| (seed.pos, seed.yaw)))
            .ok_or_else(|| invalid("no safe vehicle placement for old world"))?;
        // A vertical displacement also invalidates the saved wheel contacts.
        if !supported(safe) {
            *car = crate::model::Car {
                pos: safe,
                yaw,
                color: car.color,
                ..Default::default()
            };
        } else {
            car.pos = safe;
        }
    }
    let rehome = |p: &mut Pos| {
        *p = if legacy_region(*p) {
            world::relocate_live(*p, game.tick, &game.changes)
        } else {
            world::spawn()
        };
    };
    for (seat, p) in game.players.iter_mut().enumerate() {
        if let Some(home) = &mut p.home {
            rehome(home);
        }
        if let Some(goal) = &mut p.goal {
            rehome(goal);
        }
        if let Some(id) = p.car {
            let car = &game.cars[id];
            p.pos = car.pos;
            p.yaw = car.yaw;
        } else if p.train.is_none()
            && !game.changes.contains_key(&format!("places:{seat}:jade"))
            && !game.changes.contains_key(&format!("service/ferry/{seat}"))
        {
            rehome(&mut p.pos);
        }
    }
    Ok(())
}

fn decode(bytes: &[u8]) -> io::Result<Game> {
    let legacy = bytes.starts_with(LEGACY);
    let old_map = bytes.starts_with(V2) || bytes.starts_with(V3);
    if bytes.len() < MAGIC.len() + 8
        || bytes.len() > MAX_BYTES
        || !(legacy
            || old_map
            || bytes.starts_with(V4)
            || bytes.starts_with(V5)
            || bytes.starts_with(V6)
            || bytes.starts_with(MAGIC))
    {
        return Err(invalid("invalid or incompatible GTT checkpoint"));
    }
    let (body, sum) = bytes.split_at(bytes.len() - 8);
    if checksum(body) != sum {
        return Err(invalid("checkpoint checksum mismatch"));
    }
    let mut game = serde_json::from_slice(&body[MAGIC.len()..])
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    validate(&game)?;
    if bytes.starts_with(V6) {
        expanded::migrate(&mut game)?;
    } else if !bytes.starts_with(MAGIC) {
        if legacy {
            migrate_v1(&mut game);
            validate(&game)?;
        }
        migrate_map(&mut game, old_map)?;
    }
    riders::restore(&mut game)?;
    validate(&game)?;
    Ok(game)
}

fn read_checkpoint(dir: &Path) -> io::Result<Option<Vec<u8>>> {
    read_slot(dir, None)
}

fn read_slot(dir: &Path, generation: Option<u8>) -> io::Result<Option<Vec<u8>>> {
    let path = dir.join(DB);
    if !path.try_exists()? {
        return Ok(None);
    }
    // A writable handle allows SQLite to recover a hot rollback journal on restart.
    let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(io::Error::other)?;
    let tx = db.transaction().map_err(io::Error::other)?;
    let table = if generation.is_some() {
        "gtt_local_history"
    } else {
        "gtt_checkpoint"
    };
    if !table_exists(&tx, table)? {
        return Ok(None);
    }
    if let Some(n) = generation {
        use rusqlite::OptionalExtension;
        return tx
            .query_row(
                "SELECT CASE WHEN length(data)<=?1 THEN data END FROM gtt_local_history
             ORDER BY id DESC LIMIT 1 OFFSET ?2",
                rusqlite::params![MAX_BYTES as i64, i64::from(n) - 1],
                |r| r.get::<_, Option<Vec<u8>>>(0),
            )
            .optional()
            .map_err(io::Error::other)?
            .map(|row| row.ok_or_else(|| invalid("oversized checkpoint")))
            .transpose();
    }
    // Table creation and the first insert commit together. A missing row is damage.
    let bytes = tx
        .query_row(
            "SELECT data FROM gtt_checkpoint WHERE slot=1 AND length(data)<=?1",
            [MAX_BYTES as i64],
            |r| r.get(0),
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => invalid("missing or oversized checkpoint"),
            _ => io::Error::other(e),
        })?;
    Ok(Some(bytes))
}

pub fn load(dir: &Path) -> io::Result<Option<Game>> {
    let Some(bytes) = read_checkpoint(dir)? else {
        return Ok(None);
    };
    let mut game = decode(&bytes)?;
    // Local play can open a restored hosted world without going through net::serve.
    // Withdraw only on session load, never by rewriting the backup or saved policy.
    for player in &mut game.players {
        if player.job == "Duel" {
            player.job.clear();
            player.goal = None;
            player.job_start = 0;
            player.say(game.tick, "Free roam • Duel ended");
        }
    }
    Ok(Some(game))
}

fn table_exists(db: &Connection, name: &str) -> io::Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name=?1)",
        [name],
        |r| r.get(0),
    )
    .map_err(io::Error::other)
}

enum History {
    Keep,
    #[cfg(feature = "client")]
    Rotate,
    Clear,
}

#[cfg(feature = "client")]
fn rotate(tx: &rusqlite::Transaction<'_>, bytes: &[u8]) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS gtt_local_history (
        id INTEGER PRIMARY KEY, data BLOB NOT NULL
    ) STRICT;",
    )?;
    // Repeated saves (including shutdown) don't consume a generation. When
    // revisiting an older state, retain the other distinct predecessor.
    tx.execute(
        "DELETE FROM gtt_local_history WHERE data=?1
        OR data=(SELECT data FROM gtt_checkpoint WHERE slot=1)",
        [bytes],
    )?;
    tx.execute(
        "INSERT INTO gtt_local_history(data)
        SELECT data FROM gtt_checkpoint WHERE slot=1 AND data<>?1",
        [bytes],
    )?;
    tx.execute_batch(
        "DELETE FROM gtt_local_history WHERE id IN (
        SELECT id FROM gtt_local_history ORDER BY id DESC LIMIT -1 OFFSET 2
    )",
    )
}

#[cfg(test)]
fn commit(dir: &Path, bytes: &[u8]) -> io::Result<()> {
    commit_with_history(dir, bytes, History::Keep)
}

fn commit_with_history(dir: &Path, bytes: &[u8], history: History) -> io::Result<()> {
    write_checkpoint(
        dir,
        bytes,
        history,
        #[cfg(test)]
        None,
    )
}

fn write_checkpoint(
    dir: &Path,
    bytes: &[u8],
    history: History,
    #[cfg(test)] phases: Option<&mut SavePhases>,
) -> io::Result<()> {
    #[cfg(test)]
    let opening = phases.as_ref().map(|_| Instant::now());
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(dir)?;
    let mut db = Connection::open(dir.join(DB)).map_err(io::Error::other)?;
    db.execute_batch("PRAGMA synchronous=FULL; PRAGMA fullfsync=ON;")
        .map_err(io::Error::other)?;
    // Include BEGIN IMMEDIATE (and any lock wait) in the transaction body.
    #[cfg(test)]
    let body = opening.map(|_| Instant::now());
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(io::Error::other)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS gtt_checkpoint (
        slot INTEGER PRIMARY KEY CHECK(slot=1), data BLOB NOT NULL
    ) STRICT;",
    )
    .map_err(io::Error::other)?;
    // Keep the original bytes for rollback in the same transaction as the upgrade.
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS gtt_before_migration (
        version INTEGER PRIMARY KEY, data BLOB NOT NULL
    ) STRICT;",
    )
    .map_err(io::Error::other)?;
    // Four-byte BLOB prefixes GTT\x01 through GTT\x06 are contiguous. Range
    // comparisons avoid building SQLite's temporary IN indices on every save.
    tx.execute(
        "INSERT OR IGNORE INTO gtt_before_migration(version,data)
        SELECT CASE substr(data,1,4) WHEN ?1 THEN 1 WHEN ?2 THEN 2 WHEN ?3 THEN 3 WHEN ?4 THEN 4 WHEN ?5 THEN 5 ELSE 6 END,data
        FROM gtt_checkpoint WHERE slot=1 AND substr(data,1,4) BETWEEN ?1 AND ?6",
        [
            LEGACY.as_slice(),
            V2.as_slice(),
            V3.as_slice(),
            V4.as_slice(), V5.as_slice(), V6.as_slice(),
        ],
    )
    .map_err(io::Error::other)?;
    match history {
        #[cfg(feature = "client")]
        History::Rotate => rotate(&tx, bytes).map_err(io::Error::other)?,
        History::Clear if table_exists(&tx, "gtt_local_history")? => {
            tx.execute_batch("DELETE FROM gtt_local_history")
                .map_err(io::Error::other)?;
        }
        _ => {}
    }
    // Prevent an older binary from silently downgrading a newer world.
    let changed = tx
        .execute(
            "INSERT INTO gtt_checkpoint(slot,data) VALUES(1,?1)
        ON CONFLICT(slot) DO UPDATE SET data=excluded.data WHERE substr(data,1,4) BETWEEN ?2 AND ?3",
            [bytes, LEGACY.as_slice(), MAGIC.as_slice()],
        )
        .map_err(io::Error::other)?;
    if changed != 1 {
        return Err(invalid("refusing to overwrite incompatible checkpoint"));
    }
    #[cfg(all(test, feature = "client"))]
    tests::autosave::before_commit(dir, &tx);
    #[cfg(test)]
    let committing = body.map(|_| Instant::now());
    tx.commit().map_err(io::Error::other)?;
    #[cfg(test)]
    if let (Some(p), Some(start), Some(begin), Some(end)) = (phases, opening, body, committing) {
        p.open = begin - start;
        p.transaction_body = end - begin;
        p.commit = end.elapsed();
    }
    Ok(())
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SavePhases {
    encode: Duration,
    open: Duration,
    transaction_body: Duration,
    commit: Duration,
}

/// Optional per-session scratch space. No open file, pending save or Drop work:
/// every call resolves the path anew and commits synchronously, just like `save`.
#[derive(Default)]
pub(crate) struct SaveSession {
    bytes: Vec<u8>,
    #[cfg(test)]
    pub(crate) phases: Option<SavePhases>,
}

impl SaveSession {
    #[cfg(feature = "client")]
    pub(crate) fn save_local(&mut self, dir: &Path, game: &Game) -> io::Result<()> {
        encode_into(game, &mut self.bytes)?;
        commit_with_history(dir, &self.bytes, History::Rotate)
    }
    pub(crate) fn save(&mut self, dir: &Path, game: &Game) -> io::Result<()> {
        #[cfg(test)]
        let encoding = self.phases.as_ref().map(|_| Instant::now());
        encode_into(game, &mut self.bytes)?;
        #[cfg(test)]
        if let (Some(p), Some(start)) = (&mut self.phases, encoding) {
            p.encode = start.elapsed();
        }
        write_checkpoint(
            dir,
            &self.bytes,
            History::Keep,
            #[cfg(test)]
            self.phases.as_mut(),
        )
    }
}

#[cfg(test)]
pub fn save(dir: &Path, game: &Game) -> io::Result<()> {
    SaveSession::default().save(dir, game)
}

pub fn backup(dir: &Path, to: &Path) -> io::Result<()> {
    let bytes = read_checkpoint(dir)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no saved game"))?;
    write_backup(to, &bytes)
}

#[cfg(feature = "client")]
pub fn backup_previous(dir: &Path, to: &Path, generation: u8) -> io::Result<()> {
    if !matches!(generation, 1 | 2) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "generation must be 1 or 2",
        ));
    }
    let bytes = read_slot(dir, Some(generation))?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such previous checkpoint"))?;
    write_backup(to, &bytes)
}

fn write_backup(to: &Path, bytes: &[u8]) -> io::Result<()> {
    decode(bytes)?;
    // Only replace our own backup files (in particular, never rename over the DB).
    if to.try_exists()? {
        let mut magic = [0; 4];
        File::open(to)?.read_exact(&mut magic)?;
        if ![MAGIC, LEGACY, V2, V3, V4, V5, V6].contains(&&magic) {
            return Err(invalid("not a GTT backup destination"));
        }
    }
    let parent = to
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let tmp = parent.join(format!(
        ".gtt-backup-{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut out = options.write(true).create_new(true).open(&tmp)?;
    let result = (|| {
        out.write_all(bytes)?;
        out.sync_all()?;
        drop(out);
        fs::rename(&tmp, to)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result?;
    #[cfg(unix)]
    File::open(parent)?.sync_all()?;
    Ok(())
}

pub fn restore(dir: &Path, from: &Path) -> io::Result<()> {
    let mut bytes = Vec::new();
    File::open(from)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    let game = decode(&bytes)?;
    if !bytes.starts_with(MAGIC) {
        encode_into(&game, &mut bytes)?;
    }
    commit_with_history(dir, &bytes, History::Clear)
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "client")]
    pub(super) mod autosave;

    use super::*;
    use crate::model::{Car, Player};
    use std::path::PathBuf;

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            static ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "gtt-store-{}-{}",
                std::process::id(),
                ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    // Same downtown lane as perf_tour, but stationary until live input.
    fn drive_start() -> Game {
        let mut game = crate::fresh(1);
        let pos = Pos::new(2., world::height(2., 132.), 132.);
        game.cars[2] = Car {
            pos,
            color: game.cars[2].color,
            ..Default::default()
        };
        let seat = &mut game.players[0];
        seat.car = Some(2);
        seat.pos = pos;
        seat.yaw = 0.;
        game
    }

    #[test]
    fn drive_start_round_trip() -> io::Result<()> {
        let tmp = Temp::new();
        let file = tmp.0.join("drive.gtt");
        let bytes = encode(&drive_start())?;
        assert_eq!(bytes, encode(&drive_start())?);
        fs::write(&file, bytes)?;
        restore(&tmp.0, &file)?;
        let mut game = load(&tmp.0)?.unwrap();
        let start = game.cars[2].pos;
        assert_eq!(game.cars[2].speed, 0.);
        for tick in 0..90 {
            let input = crate::model::Input {
                forward: if tick < 30 { 0. } else { 1. },
                ..Default::default()
            };
            crate::advance(&mut game, &[input]);
            assert_eq!(game.players[0].car, Some(2));
            if tick == 29 {
                assert!(game.cars[2].pos.dist(start) < 0.01);
            }
        }
        assert!(game.cars[2].pos.z > start.z + 1.);
        Ok(())
    }

    #[test]
    #[ignore = "set GTT_DRIVE_OUT to a new fixture file"]
    fn export_drive_start() -> io::Result<()> {
        let path = std::env::var_os("GTT_DRIVE_OUT").expect("missing GTT_DRIVE_OUT");
        let bytes = encode(&drive_start())?;
        File::create_new(path)?.write_all(&bytes)
    }

    // Frozen output from the named revisions' own Game definitions and encode
    // functions, using controlled data, not anyone's real save. See NET.md.
    #[test]
    fn historical_writers_through_sqlite_and_backup() -> io::Result<()> {
        let fixtures: [(&[u8; 4], &[u8]); 7] = [
            (LEGACY, include_bytes!("store/fixtures/6876484.gtt")),
            (V2, include_bytes!("store/fixtures/0d9355f.gtt")),
            (V3, include_bytes!("store/fixtures/ac72c2c.gtt")),
            (V4, include_bytes!("store/fixtures/3ab7bbe.gtt")),
            (V5, include_bytes!("store/fixtures/943974a.gtt")),
            (V5, include_bytes!("store/fixtures/5cae2a6.gtt")),
            (V6, include_bytes!("store/fixtures/031adbd.gtt")),
        ];
        for (magic, bytes) in fixtures {
            let Temp(ref dir) = Temp::new();
            assert!(bytes.starts_with(magic));
            commit(dir, bytes)?;
            let g = load(dir)?.unwrap();
            let file = dir.join("historical.gtt");
            backup(dir, &file)?;
            assert_eq!(fs::read(&file)?, bytes);
            assert_eq!(g.tick, 330);
            assert_eq!(g.changes[&format!("net:v1:{}", "0".repeat(64))], 2);
            assert_eq!(g.players[0].owned, [0]);
            assert_eq!(g.cars[0].color, 42);
            for p in &g.players {
                assert_eq!(p.home, Some(world::spawn()));
                assert_eq!((p.cash, p.score), (970, 2));
            }
            if magic[3] < 5 {
                assert_eq!(g.players[1].car, Some(0));
                assert_eq!(g.players[1].pos, g.cars[0].pos);
            } else if bytes == include_bytes!("store/fixtures/943974a.gtt") {
                assert_eq!(g.changes["service/bus/0/load"], 2);
            } else {
                assert_eq!(g.changes["places:0:jade"], 0);
                assert_eq!(g.changes["service/ferry/1"], 0);
                assert_eq!(g.changes["service/district/workshop"], 5);
                assert_eq!(g.changes[crate::places::STALL], 0);
            }
            save(dir, &g)?;
            let current = encode(&g)?;
            assert_eq!(read_checkpoint(dir)?.unwrap(), current);
            if magic != MAGIC {
                let original: Vec<u8> = Connection::open(dir.join(DB))
                    .unwrap()
                    .query_row(
                        "SELECT data FROM gtt_before_migration WHERE version=?1",
                        [magic[3]],
                        |row| row.get(0),
                    )
                    .unwrap();
                assert_eq!(original, bytes);
            }
            save(dir, &Game::default())?;
            restore(dir, &file)?;
            assert_eq!(encode(&load(dir)?.unwrap())?, current);
        }
        Ok(())
    }

    fn sold() -> Game {
        Game {
            tick: 98765,
            pvp: true,
            changes: [("room:6".into(), 1)].into(),
            cars: vec![Car::default()],
            players: vec![Player {
                pos: Pos::new(-125.25, 4., 12.),
                cash: 150,
                owned: vec![0],
                train: Some(2),
                ..Player::default()
            }],
        }
    }

    #[test]
    fn scoped_saves_match_original_writer_and_reopen_the_path() -> io::Result<()> {
        let Temp(ref dir) = Temp::new();
        let mut session = SaveSession::default();
        let mut large = sold();
        for i in 0..2048 {
            large.changes.insert(format!("room:\"\n雪:{i}"), i);
        }
        let mut original = MAGIC.to_vec();
        serde_json::to_writer(&mut original, &large)?;
        let sum = checksum(&original);
        original.extend_from_slice(&sum);
        session.save(dir, &large)?;
        assert_eq!(read_checkpoint(dir)?.unwrap(), original);
        let capacity = session.bytes.capacity();

        let archived = dir.join("previous");
        fs::create_dir(&archived)?;
        fs::rename(dir.join(DB), archived.join(DB))?;
        session.save(dir, &sold())?;
        assert_eq!(session.bytes.capacity(), capacity);
        assert_eq!(read_checkpoint(dir)?.unwrap(), encode(&sold())?);
        assert_eq!(read_checkpoint(&archived)?.unwrap(), original);
        Ok(())
    }

    #[test]
    fn timed_host_saves_reuse_scratch_after_rollback() -> io::Result<()> {
        let Temp(ref dir) = Temp::new();
        let mut session = SaveSession {
            phases: Some(SavePhases::default()),
            ..Default::default()
        };
        let mut game = sold();
        session.save(dir, &game)?;
        let capacity = session.bytes.capacity();
        let db = Connection::open(dir.join(DB)).map_err(io::Error::other)?;
        db.execute_batch(
            "CREATE TRIGGER reject BEFORE UPDATE ON gtt_checkpoint
             BEGIN SELECT RAISE(ABORT,'rejected'); END;",
        )
        .map_err(io::Error::other)?;
        game.tick += 1;
        assert!(session.save(dir, &game).is_err());
        assert_eq!(read_checkpoint(dir)?.unwrap(), encode(&sold())?);
        db.execute_batch("DROP TRIGGER reject")
            .map_err(io::Error::other)?;
        for _ in 0..2 {
            game.tick += 1;
            let start = Instant::now();
            session.save(dir, &game)?;
            let p = session.phases.unwrap();
            assert!(p.encode + p.open + p.transaction_body + p.commit <= start.elapsed());
            assert_eq!(session.bytes.capacity(), capacity);
            assert_eq!(read_checkpoint(dir)?.unwrap(), encode(&game)?);
        }
        Ok(())
    }

    #[test]
    fn scoped_save_propagates_errors_without_replacing_or_deferring() -> io::Result<()> {
        let Temp(ref dir) = Temp::new();
        let mut session = SaveSession::default();
        let mut bad = sold();
        bad.changes.insert("service/bus/rail/42".into(), 2);
        let err = session.save(dir, &bad).unwrap_err();
        assert_eq!(err.to_string(), "invalid Jade transfer vehicle");
        assert!(!dir.join(DB).exists());

        for header in [b"GTT".as_slice(), b"GTT\x00", b"GTT\x08", b"GTU\x01"] {
            commit(dir, header)?;
            let err = session.save(dir, &sold()).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
            assert_eq!(read_checkpoint(dir)?.unwrap(), header);
            fs::remove_file(dir.join(DB))?;
        }
        session.save(dir, &sold())?;
        let db = Connection::open(dir.join(DB)).unwrap();
        db.execute_batch(
            "CREATE TRIGGER reject BEFORE UPDATE ON gtt_checkpoint
             BEGIN SELECT RAISE(ABORT,'rejected'); END;",
        )
        .unwrap();
        let err = session.save(dir, &Game::default()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Other);
        drop(session);
        assert_eq!(read_checkpoint(dir)?.unwrap(), encode(&sold())?);
        Ok(())
    }

    #[cfg(feature = "client")]
    #[test]
    fn local_history_is_distinct_atomic_and_reset_by_restore() -> io::Result<()> {
        let Temp(ref dir) = Temp::new();
        let file = dir.join("previous.gtt");
        let mut session = SaveSession::default();
        let game = |tick| Game { tick, ..sold() };
        let check = |generation, tick| -> io::Result<()> {
            backup_previous(dir, &file, generation)?;
            assert_eq!(fs::read(&file)?, encode(&game(tick))?);
            Ok(())
        };
        for n in [0, 3, 255] {
            assert_eq!(
                backup_previous(dir, &file, n).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
        }
        session.save(dir, &game(1))?;
        session.save(dir, &game(2))?;
        assert_eq!(
            backup_previous(dir, &file, 1).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        for tick in [3, 4, 5, 5] {
            session.save_local(dir, &game(tick))?;
        }
        check(1, 4)?;
        check(2, 3)?;
        session.save_local(dir, &game(4))?;
        check(1, 5)?;
        check(2, 3)?;

        let db = Connection::open(dir.join(DB)).unwrap();
        db.execute_batch(
            "CREATE TRIGGER reject BEFORE UPDATE ON gtt_checkpoint
            BEGIN SELECT RAISE(ABORT,'reject'); END;",
        )
        .unwrap();
        assert!(session.save_local(dir, &game(6)).is_err());
        assert!(restore(dir, &file).is_err());
        assert_eq!(read_checkpoint(dir)?.unwrap(), encode(&game(4))?);
        check(1, 5)?;
        check(2, 3)?;
        db.execute_batch("DROP TRIGGER reject").unwrap();
        restore(dir, &file)?;
        assert_eq!(read_checkpoint(dir)?.unwrap(), encode(&game(3))?);
        for n in [1, 2] {
            assert_eq!(
                backup_previous(dir, &file, n).unwrap_err().kind(),
                io::ErrorKind::NotFound
            );
        }
        Ok(())
    }

    fn legacy_checkpoint() -> Vec<u8> {
        // (200, 280) sits on the second east / third north terrace at c42236b.
        let floor = Pos::new(200., 7.938592 + 15., 280.);
        let mut game = sold();
        game.players.push(Player {
            car: Some(0),
            ..Player::default()
        });
        game.players.push(Player {
            pos: floor,
            home: Some(floor),
            goal: Some(Pos::new(-20., 2., 40.)),
            ..Player::default()
        });
        let mut json = serde_json::to_value(game).unwrap();
        json["cars"][0] = serde_json::json!({"pos":{"x":200.,"y":7.938592,"z":280.},"yaw":1.5,"speed":12.,"traffic":false,"color":42});
        let mut bytes = LEGACY.to_vec();
        serde_json::to_writer(&mut bytes, &json).unwrap();
        bytes.extend_from_slice(&checksum(&bytes));
        bytes
    }

    #[test]
    fn v1_upgrade_preserves_floor_assets_and_run() {
        let Temp(ref dir) = Temp::new();
        let bytes = legacy_checkpoint();
        save(dir, &Game::default()).unwrap();
        let db = Connection::open(dir.join(DB)).unwrap();
        db.execute("UPDATE gtt_checkpoint SET data=?1", [&bytes])
            .unwrap();
        let game = load(dir).unwrap().unwrap();
        assert_eq!(read_checkpoint(dir).unwrap().unwrap(), bytes);
        let ground = crate::world::height(200., 280.);
        // The new site obstructs this terrace. Check the original rebasing
        // independently of the subsequent safe placement and stop.
        let mut rebased: Game = serde_json::from_slice(&bytes[4..bytes.len() - 8]).unwrap();
        migrate_v1(&mut rebased);
        let before = &rebased.cars[0];
        assert!((before.pos.y - ground).abs() < 0.0001);
        assert_eq!((before.yaw, before.speed, before.color), (1.5, 12., 42));
        let car = &game.cars[0];
        assert!(car.pos.dist(before.pos) > 0.);
        assert_eq!(car.pos.y, world::height(car.pos.x, car.pos.z));
        assert_eq!(clearance(car.pos, car.yaw), Some(car.pos));
        assert_eq!((car.yaw, car.speed, car.color), (1.5, 0., 42));
        assert_eq!(car.suspension, [0.; 4]);
        let rider = &game.players[0];
        assert_eq!(rider.train, Some(2));
        assert_eq!(rider.pos, crate::transit::train_pos(game.tick, 2));
        assert_eq!(rider.cash, 150);
        assert_eq!(rider.owned, [0]);
        let driver = &game.players[1];
        assert_eq!((driver.pos, driver.yaw), (car.pos, car.yaw));
        let original = &rebased.players[2];
        assert!((original.pos.y - ground - 15.).abs() < 0.0001);
        assert_eq!(original.goal.unwrap().y, world::height(-20., 40.) + 2.);
        let walker = &game.players[2];
        assert_eq!(walker.pos, world::relocate(original.pos, game.tick));
        assert_eq!(walker.home, Some(walker.pos));
        assert_eq!(
            walker.goal,
            original.goal.map(|p| world::relocate(p, game.tick))
        );
        let path = dir.join("legacy.gtt");
        backup(dir, &path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let clean = dir.join("restored");
        restore(&clean, &path).unwrap();
        // Abort the upgrade after staging the archive; neither write may survive.
        db.execute_batch("CREATE TRIGGER abort_upgrade BEFORE UPDATE ON gtt_checkpoint BEGIN SELECT RAISE(ABORT,'interrupted'); END;").unwrap();
        assert!(save(dir, &game).is_err());
        assert_eq!(read_checkpoint(dir).unwrap().unwrap(), bytes);
        assert_eq!(
            db.query_row("SELECT count(*) FROM gtt_before_migration", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        db.execute_batch("DROP TRIGGER abort_upgrade").unwrap();
        save(dir, &game).unwrap();
        let archive: Vec<u8> = db
            .query_row(
                "SELECT data FROM gtt_before_migration WHERE version=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(archive, bytes);
        for dest in [dir, &clean] {
            assert_eq!(
                read_checkpoint(dest).unwrap().unwrap(),
                encode(&game).unwrap()
            );
            assert_eq!(
                encode(&load(dest).unwrap().unwrap()).unwrap(),
                encode(&game).unwrap()
            );
        }
    }

    #[test]
    fn v2_map_upgrade_keeps_seats_and_archives_original() {
        let Temp(ref dir) = Temp::new();
        let fleet = crate::city::cars();
        let offroad = (900..3000)
            .step_by(40)
            .map(|x| Pos::new(x as f32, 999., 1100.))
            .find(|p| {
                world::road_distance(p.x, p.z) > 20.
                    && clearance(*p, 0.).is_some_and(|q| q.dist(*p) == 0.)
            })
            .unwrap();
        let mut old = sold();
        let mut rider = crate::transit::train_pos(old.tick, 2);
        rider.x += 0.25;
        old.players[0].pos = rider;
        old.players[0].visited.push("stamp".into());
        old.players.push(Player {
            car: Some(1),
            ..Default::default()
        });
        let orphan = Pos::new(5100., 140., 1600.);
        old.players.push(Player {
            pos: orphan,
            home: Some(offroad),
            goal: Some(orphan),
            ..Default::default()
        });
        old.players.push(Player {
            pos: world::spawn(),
            ..Default::default()
        });
        old.cars = vec![
            Car {
                traffic: true,
                pos: offroad,
                color: 123,
                ..Default::default()
            },
            Car {
                traffic: true,
                pos: orphan,
                color: 456,
                ..Default::default()
            },
            Car {
                traffic: true,
                pos: orphan,
                ..Default::default()
            },
        ];
        old.changes.insert("account:seat".into(), 1234);
        let mut bytes = V2.to_vec();
        serde_json::to_writer(&mut bytes, &old).unwrap();
        bytes.extend_from_slice(&checksum(&bytes));
        save(dir, &Game::default()).unwrap();
        let db = Connection::open(dir.join(DB)).unwrap();
        db.execute("UPDATE gtt_checkpoint SET data=?1", [&bytes])
            .unwrap();
        let migrated = load(dir).unwrap().unwrap();
        assert_eq!(read_checkpoint(dir).unwrap().unwrap(), bytes);
        assert_eq!(migrated.changes, old.changes);
        assert_eq!(migrated.players.len(), old.players.len());
        assert_eq!(
            serde_json::to_vec(&migrated.players[0]).unwrap(),
            serde_json::to_vec(&old.players[0]).unwrap()
        );
        assert_eq!(migrated.players[3].pos, world::spawn());
        assert_eq!(migrated.players[2].pos, world::spawn());
        assert_eq!(migrated.players[2].goal, Some(world::spawn()));
        assert_eq!(migrated.cars.len(), 3);
        assert_eq!(migrated.cars[0].pos.dist(offroad), 0.);
        assert_eq!(migrated.cars[0].pos.y, world::height(offroad.x, offroad.z));
        assert_eq!(migrated.players[2].home, Some(migrated.cars[0].pos));
        assert_eq!(migrated.cars[0].color, 123);
        assert_eq!(migrated.cars[1].color, 456);
        assert!(!migrated.cars[0].traffic && !migrated.cars[1].traffic);
        assert_eq!(migrated.players[1].pos, migrated.cars[1].pos);
        assert_eq!(migrated.cars[2].pos, fleet[2].pos);
        let path = dir.join("v2.gtt");
        backup(dir, &path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        restore(dir, &path).unwrap();
        let saved = read_checkpoint(dir).unwrap().unwrap();
        assert_eq!(saved, encode(&migrated).unwrap());
        assert_eq!(encode(&decode(&saved).unwrap()).unwrap(), saved);
        let original: Vec<u8> = db
            .query_row(
                "SELECT data FROM gtt_before_migration WHERE version=2",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(original, bytes);
    }

    #[test]
    fn v2_reseeds_each_unclaimed_route_and_rehomes_blocked_walker() {
        let fresh = crate::city::cars();
        let mut old = Game {
            cars: fresh.clone(),
            ..Default::default()
        };
        for car in &mut old.cars {
            car.traffic = true;
            car.pos = Pos::new(999., 900., 888.);
        }
        let blocked = (800..4000)
            .step_by(5)
            .map(|x| Pos::new(x as f32, 200., 0.))
            .find(|p| crate::transit::trench(p.x, p.z))
            .unwrap();
        old.players.push(Player {
            pos: blocked,
            ..Default::default()
        });
        migrate_map(&mut old, true).unwrap();
        assert_eq!(
            serde_json::to_vec(&old.cars).unwrap(),
            serde_json::to_vec(&fresh).unwrap()
        );
        let moved = old.players[0].pos;
        assert_ne!(moved, blocked);
        assert!(!world::solid(moved));
        assert_eq!(moved.y, world::height(moved.x, moved.z));
    }

    #[test]
    fn v3_rechecks_downtown_and_defaults_gait_without_rewriting_source() {
        let Temp(ref dir) = Temp::new();
        let mut game = sold();
        let old_floor = Pos::new(216., 99., 53.);
        let stop = Pos::new(504., 3.6, 27.);
        game.players.push(Player {
            pos: old_floor,
            home: Some(world::spawn()),
            goal: Some(stop),
            ..Default::default()
        });
        game.cars[0].pos = old_floor;
        game.cars[0].traffic = true;
        game.cars[0].color = 12345;
        game.cars.push(Car {
            pos: old_floor,
            traffic: true,
            ..Default::default()
        });
        let mut json = serde_json::to_value(&game).unwrap();
        for player in json["players"].as_array_mut().unwrap() {
            let fields = player.as_object_mut().unwrap();
            fields.remove("moving");
            fields.remove("stride");
        }
        let mut source = V3.to_vec();
        serde_json::to_writer(&mut source, &json).unwrap();
        source.extend_from_slice(&checksum(&source));
        save(dir, &Game::default()).unwrap();
        let db = Connection::open(dir.join(DB)).unwrap();
        db.execute("UPDATE gtt_checkpoint SET data=?1", [&source])
            .unwrap();
        let mut upgraded = load(dir).unwrap().unwrap();
        assert_eq!(read_checkpoint(dir).unwrap().unwrap(), source);
        let rider = &upgraded.players[0];
        assert_eq!(rider.pos, game.players[0].pos);
        assert_eq!(rider.owned, [0]);
        assert_eq!(upgraded.cars[0].color, 12345);
        assert!(!upgraded.cars[0].traffic);
        assert_ne!(upgraded.cars[0].pos, old_floor);
        assert_eq!(upgraded.cars[1].pos, crate::city::cars()[1].pos);
        let walker = &mut upgraded.players[1];
        assert_eq!((walker.stride, walker.moving), (0, false));
        assert_ne!(walker.pos, old_floor);
        assert_eq!(walker.home, Some(world::spawn()));
        assert_eq!(walker.goal, Some(stop));
        walker.stride = 321;
        walker.moving = true;
        let path = dir.join("v3.gtt");
        backup(dir, &path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), source);
        save(dir, &upgraded).unwrap();
        let archived: Vec<u8> = db
            .query_row(
                "SELECT data FROM gtt_before_migration WHERE version=3",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(archived, source);
        let reloaded = load(dir).unwrap().unwrap();
        assert_eq!(encode(&reloaded).unwrap(), encode(&upgraded).unwrap());
        restore(dir, &path).unwrap();
        assert!(read_checkpoint(dir).unwrap().unwrap().starts_with(MAGIC));
        assert_eq!(load(dir).unwrap().unwrap().players[1].stride, 0);
    }

    #[test]
    fn v4_upgrades_supports_without_reassigning_seats_or_assets() {
        let Temp(ref dir) = Temp::new();
        let mut old = sold();
        old.tick = 100;
        old.changes.insert("net:v1:retained".into(), 1);
        old.changes.insert("light/24/27/5/0".into(), 1);
        old.players[0].pos = crate::transit::train_pos(old.tick, 2);
        old.players[0].pos.x += 0.25;
        let home = world::spawn();
        let orphan = Pos::new(160., 108., 0.);
        for pos in [
            home,
            Pos::new(14., 1.8, 27.),
            Pos::new(33., 1.2, 26.),
            Pos::new(24., 21.6, 27.),
            orphan,
        ] {
            old.players.push(Player {
                pos,
                home: Some(home),
                goal: Some(orphan),
                ..Default::default()
            });
        }
        old.cars[0].pos = home;
        old.cars[0].color = 42;
        old.players.push(Player {
            car: Some(0),
            pos: home,
            ..Default::default()
        });
        let mut bytes = V4.to_vec();
        serde_json::to_writer(&mut bytes, &old).unwrap();
        bytes.extend_from_slice(&checksum(&bytes));
        commit(dir, &bytes).unwrap();
        let game = load(dir).unwrap().unwrap();
        let backup_path = dir.join("old.gtt");
        backup(dir, &backup_path).unwrap();
        assert_eq!(fs::read(&backup_path).unwrap(), bytes);
        assert_eq!(game.changes, old.changes);
        assert_eq!(game.players[0].owned, [0]);
        assert_eq!(game.players[0].train, Some(2));
        for (saved, migrated) in old.players.iter().zip(&game.players).take(5) {
            assert_eq!(saved.pos, migrated.pos);
        }
        let walker = &game.players[5];
        assert_eq!(walker.pos, Pos::new(160., world::height(160., 0.), 0.));
        assert_eq!(walker.home, Some(home));
        assert_eq!(walker.goal, Some(walker.pos));
        assert_eq!(game.cars[0].color, 42);
        assert_eq!(game.players[6].car, Some(0));
        assert_eq!(game.players[6].pos, game.cars[0].pos);
        assert!(!world::solid(game.cars[0].pos));
        save(dir, &game).unwrap();
        let archived: Vec<u8> = Connection::open(dir.join(DB))
            .unwrap()
            .query_row(
                "SELECT data FROM gtt_before_migration WHERE version=4",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(archived, bytes);
        restore(dir, &backup_path).unwrap();
        assert_eq!(
            read_checkpoint(dir).unwrap().unwrap(),
            encode(&game).unwrap()
        );
        backup(dir, &backup_path).unwrap();
        assert_eq!(fs::read(backup_path).unwrap(), encode(&game).unwrap());
    }

    #[test]
    fn legacy_clearance_rejects_a_body_straddling_the_freight_deck_edge() {
        // The rail falls between the centre and first forward body probes.
        // All probes miss the rail, but the front wheels have no deck.
        let edge = Pos::new(4680., 5.8, 105.4);
        let safe = clearance(edge, 0.).unwrap();
        assert!(safe.dist(edge) > 0.);
        assert_eq!(clearance(safe, 0.), Some(safe));
    }

    #[test]
    fn v4_retains_supported_regional_layers_and_suspension() {
        let mut old = sold();
        let east = std::f32::consts::FRAC_PI_2;
        // Both levels of Quay bypass, Stonecut bore and summit, Harbor deck.
        old.cars = [
            (Pos::new(4680., 0.03, 100.), 0.),
            (Pos::new(4680., 5.78, 100.), east),
            (Pos::new(4708., 0.02, 390.), east),
            (Pos::new(4708., 7.18, 414.), east),
            (Pos::new(4880., 6.01, 240.), 0.),
        ]
        .into_iter()
        .map(|(pos, yaw)| Car {
            pos,
            yaw,
            speed: 9.,
            suspension: [0.02; 4],
            ..Default::default()
        })
        .collect();
        let mut bytes = V4.to_vec();
        serde_json::to_writer(&mut bytes, &old).unwrap();
        bytes.extend_from_slice(&checksum(&bytes));
        let game = decode(&bytes).unwrap();
        assert_eq!(
            serde_json::to_value(&game.cars).unwrap(),
            serde_json::to_value(&old.cars).unwrap()
        );
    }

    #[test]
    fn v4_recovers_regraded_and_flooded_cars_with_their_drivers() {
        let Temp(ref dir) = Temp::new();
        let mut old = sold();
        old.cars.clear();
        for (id, pos) in [Pos::new(4680., 3., 100.), Pos::new(4750., 0., 240.)]
            .into_iter()
            .enumerate()
        {
            old.cars.push(Car {
                pos,
                color: 100 + id as u32,
                speed: 12.,
                vertical: -2.,
                suspension: [0.1; 4],
                traffic: true,
                ..Default::default()
            });
            old.players.push(Player {
                car: Some(id),
                pos,
                home: Some(world::spawn()),
                ..Default::default()
            });
        }
        let mut bytes = V4.to_vec();
        serde_json::to_writer(&mut bytes, &old).unwrap();
        bytes.extend_from_slice(&checksum(&bytes));
        commit(dir, &bytes).unwrap();
        let game = load(dir).unwrap().unwrap();
        assert_eq!(read_checkpoint(dir).unwrap().unwrap(), bytes);
        assert_eq!(game.players[0].owned, [0]);
        assert_eq!(game.cars.len(), 2);
        // A stale height below the span must not lift the driver onto the deck.
        assert_eq!(game.cars[0].pos, Pos::new(4680., 0., 100.));
        assert!(game.cars[1].pos.dist(old.cars[1].pos) > 0.);
        for (id, car) in game.cars.iter().enumerate() {
            assert_eq!(clearance(car.pos, car.yaw), Some(car.pos));
            assert_eq!(car.color, old.cars[id].color);
            assert!(!car.traffic);
            assert_eq!((car.speed, car.vertical, car.suspension), (0., 0., [0.; 4]));
            let driver = &game.players[id + 1];
            assert_eq!(driver.car, Some(id));
            assert_eq!((driver.pos, driver.yaw), (car.pos, car.yaw));
            assert_eq!(driver.home, Some(world::spawn()));
        }
        save(dir, &game).unwrap();
        assert_eq!(
            encode(&load(dir).unwrap().unwrap()).unwrap(),
            encode(&game).unwrap()
        );
    }

    #[test]
    fn v5_regrades_parked_cars_and_preserves_public_service_riders() {
        let Temp(ref dir) = Temp::new();
        let mut old = crate::fresh(2);
        old.players[0].pos = Pos::new(25., 0., 87.6);
        old.players[1].pos = crate::ferry::landing();
        let board = crate::model::Input {
            action: 'e',
            ..Default::default()
        };
        crate::advance(&mut old, &[board, board]);
        for _ in 0..400 {
            crate::advance(&mut old, &[]);
        }
        assert!(
            old.changes.contains_key("places:0:jade")
                && old.changes.contains_key("service/ferry/1")
        );
        old.cars = vec![Car {
            pos: Pos::new(4680., 8., 100.),
            yaw: std::f32::consts::FRAC_PI_2,
            ..Default::default()
        }];
        let mut bytes = V5.to_vec();
        serde_json::to_writer(&mut bytes, &old).unwrap();
        bytes.extend_from_slice(&checksum(&bytes));
        commit(dir, &bytes).unwrap();
        let upgraded = load(dir).unwrap().unwrap();
        assert_eq!(upgraded.cars[0].pos.y, 5.8);
        for i in 0..2 {
            assert_eq!(old.players[i].pos, upgraded.players[i].pos);
        }
        assert_eq!(upgraded.changes, old.changes);
        save(dir, &upgraded).unwrap();
        let archive: Vec<u8> = rusqlite::Connection::open(dir.join(DB))
            .unwrap()
            .query_row(
                "SELECT data FROM gtt_before_migration WHERE version=5",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(archive, bytes);
    }

    // Synthetic, frozen against 5cae2a6's v5 schema, not an exported player
    // save. Don't use today's Game serializer to construct the old payload.
    #[test]
    fn v5_workshop_and_receipts_survive_upgrade_and_restore() -> io::Result<()> {
        let Temp(ref dir) = Temp::new();
        let mut bytes = b"GTT\x05".to_vec();
        bytes.extend_from_slice(
            br#"{
            "tick":72000,"cars":[],"pvp":false,
            "players":[{"pos":{"x":25.0,"y":0.0,"z":87.6},"yaw":0.0,
              "vertical_speed":0.0,"jump_held":false,"jump_floor":null,"perched":false,
              "drift":[0.0,0.0],"gait":{"airborne":false,"weight":0,"run":0,"heading":0},
              "stride":0,"moving":false,"cash":970,"hp":100,"heat":0,"car":null,
              "train":null,"msg":"","until":0,"owned":[],"job":"","goal":null,
              "score":2,"home":null,"cooldown":0,"job_start":0,"visited":[]}],
            "changes":{"service/district/workshop":5,"service/rooftop-market/setup":0,
                "jobs:0:quay":0,"service/street/incident":315,"service/street/site":48}
        }"#,
        );
        bytes.extend_from_slice(&checksum(&bytes));
        commit(dir, &bytes)?;
        let game = load(dir)?.unwrap();
        assert_eq!(read_checkpoint(dir)?.unwrap(), bytes);
        assert_eq!(game.players[0].pos, Pos::new(25., 0., 87.6));
        save(dir, &game)?;
        let slot = dir.join("upgraded.bak");
        backup(dir, &slot)?;
        save(dir, &Game::default())?;
        restore(dir, &slot)?;
        let mut restored = load(dir)?.unwrap();
        assert_eq!(encode(&restored)?, encode(&game)?);
        assert_eq!(restored.changes["service/district/workshop"], 5);
        assert_eq!(restored.changes["jobs:0:quay"], 0);
        assert_eq!(restored.changes[crate::places::STALL], 0);
        assert_eq!(restored.changes["service/street/site"], 48);
        // A retry during the same open morning cannot redeem an old receipt.
        let p = &mut restored.players[0];
        p.pos = crate::places::market_roof();
        p.goal = Some(p.pos);
        p.job = "Raise stall".into();
        p.job_start = restored.tick - 100;
        crate::advance(
            &mut restored,
            &[crate::model::Input {
                action: 'f',
                ..Default::default()
            }],
        );
        let p = &restored.players[0];
        assert_eq!((p.cash, p.score, p.job.as_str()), (970, 2, "Return crate"));
        assert_eq!(restored.changes["service/street/incident"], 314);
        Ok(())
    }

    #[test]
    fn restored_turn_continues_with_the_same_tyre_and_body_momentum() -> io::Result<()> {
        let Temp(ref dir) = Temp::new();
        let mut live = crate::fresh(1);
        live.cars.truncate(1);
        live.players[0].car = Some(0);
        live.players[0].pos = live.cars[0].pos;
        live.cars[0].speed = 9.;
        let input = [crate::model::Input {
            forward: 0.8,
            turn: 0.6,
            ..Default::default()
        }];
        for _ in 0..12 {
            crate::advance(&mut live, &input);
        }
        let keys = [
            "drive/body/0",
            "drive/0/0",
            "drive/1/0",
            "drive/fraction/0",
            "service/wheels/0",
        ];
        assert_ne!(live.changes["drive/0/0"], 0);
        assert_ne!(live.changes["drive/fraction/0"], 0);
        save(dir, &live)?;
        let slot = dir.join("turn.gtt");
        backup(dir, &slot)?;
        let target = dir.join("restart");
        restore(&target, &slot)?;
        let mut resumed = load(&target)?.unwrap();
        for _ in 0..8 {
            assert_eq!(
                serde_json::to_vec(&live.cars)?,
                serde_json::to_vec(&resumed.cars)?
            );
            for key in keys {
                assert_eq!(live.changes[key], resumed.changes[key], "{key}");
            }
            crate::advance(&mut live, &input);
            crate::advance(&mut resumed, &input);
        }
        Ok(())
    }

    #[test]
    fn expanded_region_survives_save_backup_and_restore() -> io::Result<()> {
        let Temp(ref dir) = Temp::new();
        let path = dir.join("region.gtt");
        let mut game = sold();
        game.cars[0].pos = Pos::new(6200.25, 18., -4800.5);
        game.players[0] = Player {
            pos: game.cars[0].pos,
            car: Some(0),
            owned: vec![0],
            home: Some(Pos::new(-5100., 12., 1600.)),
            goal: Some(Pos::new(0., 24., 4200.75)),
            ..Default::default()
        };
        game.players.push(Player {
            pos: Pos::new(-5300., 3.5, 4400.),
            ..Default::default()
        });
        save(dir, &game)?;
        backup(dir, &path)?;
        save(dir, &Game::default())?;
        restore(dir, &path)?;
        assert_eq!(encode(&load(dir)?.unwrap())?, encode(&game)?);

        for field in 0..4 {
            let mut bad = game.clone();
            match field {
                0 => bad.cars[0].pos.x = f32::INFINITY,
                1 => bad.players[0].pos.z = f32::NEG_INFINITY,
                2 => bad.players[0].home.as_mut().unwrap().y = f32::NAN,
                _ => bad.players[0].goal.as_mut().unwrap().x = f32::NAN,
            }
            assert_eq!(
                save(dir, &bad).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
        assert_eq!(read_checkpoint(dir)?.unwrap(), fs::read(path)?);
        Ok(())
    }

    #[test]
    fn legacy_orphans_stay_orphans_after_region_growth() -> io::Result<()> {
        let mut old = sold();
        let p = &mut old.players[0];
        p.train = None;
        p.pos = Pos::new(5100., 0., 1600.);
        p.home = Some(Pos::new(-5100., 12., 1600.));
        p.goal = Some(Pos::new(0., 24., 4200.75));
        for version in [LEGACY, V2, V3, V4, V5] {
            let mut bytes = version.to_vec();
            serde_json::to_writer(&mut bytes, &old)?;
            bytes.extend_from_slice(&checksum(&bytes));
            let game = decode(&bytes)?;
            let p = &game.players[0];
            assert_eq!(p.pos, world::spawn());
            assert_eq!(p.home, Some(world::spawn()));
            assert_eq!(p.goal, Some(world::spawn()));
            assert_eq!(p.owned, vec![0]);
        }
        Ok(())
    }

    #[test]
    fn v6_recovers_town_walkers_and_flooded_riverbed() -> io::Result<()> {
        let mut g = Game::default();
        for (x, z) in [
            (-7300., 3650.),
            (4300., 6000.),
            (-2350., 5450.),
            (1700., 5150.),
            (-7120., -1950.),
            (-4800., 5400.),
            (-220., 6750.),
            (-5500., -3550.),
            (330., -7300.),
            (500., -4930.),
            (-6592., 141.),
        ] {
            g.players.push(Player {
                pos: Pos::new(x, -200., z),
                ..Default::default()
            });
        }
        let mut bytes = V6.to_vec();
        serde_json::to_writer(&mut bytes, &g)?;
        bytes.extend_from_slice(&checksum(&bytes));
        let next = decode(&bytes)?;
        for (old, p) in g.players.iter().zip(&next.players) {
            assert!(p.pos.dist(old.pos) < 500. && p.pos.y != old.pos.y);
            assert!(world::water_level(p.pos.x, p.pos.z).is_none_or(|level| p.pos.y > level));
            assert_eq!(world::relocate(p.pos, 0), p.pos);
        }
        Ok(())
    }

    #[test]
    fn expanded_v6_upgrades_once_without_replaying_services() -> io::Result<()> {
        let Temp(ref dir) = Temp::new();
        let sun = Pos::new(3200., 900., -6500.);
        let red = Pos::new(-7200., -900., 800.);
        let mut g = sold();
        g.cars.push(Car {
            pos: sun,
            speed: 12.,
            color: 42,
            ..Default::default()
        });
        g.players.push(Player {
            pos: sun,
            car: Some(1),
            owned: vec![1],
            home: Some(red),
            goal: Some(sun),
            job: "Taxi".into(),
            ..Default::default()
        });
        g.players.push(Player {
            pos: red,
            jump_floor: Some(-900.),
            drift: [2., 1.],
            ..Default::default()
        });
        for (k, v) in [
            ("service/tune/1", 2),
            ("service/damage/1", 7),
            ("service/street/regional-assisted", 8),
            ("service/ice/market/Sunhaven/visit", -4),
            ("service/district/workshop", 5),
        ] {
            g.changes.insert(k.into(), v);
        }
        let receipts = g.changes.clone();
        g.changes.insert("drive/body/1".into(), 42);
        g.changes
            .insert("service/street/closure/32000/9000/-65000".into(), 100);
        g.changes
            .insert("service/street/responder/32000/9000/-65000".into(), 1);
        g.changes.insert(
            "service/street/responder/32000/9000/-65000/progress".into(),
            181,
        );
        for (axis, v) in [('x', sun.x), ('y', sun.y), ('z', sun.z)] {
            g.changes.insert(
                format!("service/ice/market/Sunhaven/{axis}"),
                v.to_bits() as i32,
            );
        }
        let mut bytes = V6.to_vec();
        serde_json::to_writer(&mut bytes, &g)?;
        bytes.extend_from_slice(&checksum(&bytes));
        commit(dir, &bytes)?;
        let mut next = load(dir)?.unwrap();
        assert_eq!(read_checkpoint(dir)?.unwrap(), bytes);
        assert_eq!(
            serde_json::to_vec(&next.players[0])?,
            serde_json::to_vec(&g.players[0])?
        );
        assert_eq!(next.players[1].owned, [1]);
        assert_eq!(next.players[1].car, Some(1));
        assert_eq!(next.players[1].pos, next.cars[1].pos);
        assert_eq!((next.cars[1].speed, next.cars[1].color), (0., 42));
        assert_eq!(
            footprint(next.cars[1].pos, next.cars[1].yaw, true),
            Some(next.cars[1].pos)
        );
        assert_eq!(next.players[2].jump_floor, None);
        assert_eq!(next.players[1].home, Some(next.players[2].pos));
        assert!(next.players[2].pos.dist(red) < 500. && next.players[2].pos.y != red.y);
        let goal = next.players[1].goal.unwrap();
        assert!(goal.dist(sun) < 500. && goal.y != sun.y && !world::solid(goal));
        assert_eq!(
            next.changes["service/ice/market/Sunhaven/y"],
            goal.y.to_bits() as i32
        );
        assert!(!next.changes.contains_key("drive/body/1"));
        assert!(
            !next
                .changes
                .keys()
                .any(|k| k.starts_with("service/street/responder/"))
        );
        assert!(
            next.changes
                .iter()
                .any(|(k, &v)| k.starts_with("service/street/closure/") && v == 100)
        );
        for (k, v) in receipts {
            assert_eq!(next.changes[&k], v);
        }
        save(dir, &next)?;
        next.players[2].pos.y += 2.;
        next.players[2].vertical_speed = 3.;
        next.cars[1].vertical = 4.;
        save(dir, &next)?;
        assert_eq!(encode(&load(dir)?.unwrap())?, encode(&next)?);
        Ok(())
    }

    #[test]
    fn v6_retains_rider_offset_and_dynamics() {
        let mut game = sold();
        game.cars[0] = Car {
            pitch: 0.25,
            roll: 0.125,
            lateral: 3.,
            yaw_rate: 1.,
            steer: -0.25,
            vertical: 2.,
            spin: 0.5,
            suspension: [0., 1., 2., 3.],
            ..Car::default()
        };
        let bytes = encode(&game).unwrap();
        let mut old = V6.to_vec();
        serde_json::to_writer(&mut old, &game).unwrap();
        old.extend_from_slice(&checksum(&old));
        assert_eq!(encode(&decode(&old).unwrap()).unwrap(), bytes);
        assert_eq!(encode(&decode(&bytes).unwrap()).unwrap(), bytes);
        game.cars[0].suspension[3] = f32::INFINITY;
        assert!(encode(&game).is_err());
        game.cars[0].suspension[3] = 0.;
        game.cars[0].yaw_rate = f32::NAN;
        assert!(encode(&game).is_err());
    }

    #[test]
    fn restored_split_keeps_jobs_and_ownership_but_not_duel_consent() -> io::Result<()> {
        let Temp(ref dir) = Temp::new();
        let mut game = sold();
        game.players[0].job = "Rail mail".into();
        game.players[0].goal = Some(world::spawn());
        game.players.push(Player {
            job: "Duel".into(),
            job_start: 42,
            ..Default::default()
        });
        game.changes.insert(format!("net:v1:{}", "a".repeat(64)), 2);
        save(dir, &game)?;
        let file = dir.join("split.gtt");
        backup(dir, &file)?;
        let restored = dir.join("restored");
        restore(&restored, &file)?;
        let resumed = load(&restored)?.unwrap();
        assert!(resumed.pvp);
        assert_eq!(resumed.changes, game.changes);
        assert_eq!(resumed.players[0].owned, [0]);
        assert_eq!(resumed.players[0].job, "Rail mail");
        assert_eq!(resumed.players[0].goal, game.players[0].goal);
        assert!(resumed.players[1].job.is_empty());
        assert_eq!(resumed.players[1].job_start, 0);
        assert_eq!(read_checkpoint(&restored)?.unwrap(), encode(&game)?);
        Ok(())
    }

    #[test]
    fn invalid_saved_ranges_cannot_replace_a_split() -> io::Result<()> {
        let Temp(ref dir) = Temp::new();
        let mut game = sold();
        game.players.extend([Player::default(), Player::default()]);
        game.changes.insert(format!("net:v1:{}", "a".repeat(64)), 2);
        let key = format!("net:v1:{}", "b".repeat(64));
        game.changes.insert(key.clone(), 9); // seat 2, solo
        save(dir, &game)?;
        let original = encode(&game)?;
        let path = dir.join("invalid.gtt");
        for packed in [-1, 0, 3, 5, 6, 10, 13] {
            game.changes.insert(key.clone(), packed);
            assert!(save(dir, &game).is_err());
            // Valid checksum, but an ambiguous or out-of-bounds roster.
            let mut bytes = MAGIC.to_vec();
            serde_json::to_writer(&mut bytes, &game)?;
            bytes.extend_from_slice(&checksum(&bytes));
            fs::write(&path, bytes)?;
            assert!(restore(dir, &path).is_err());
            assert_eq!(read_checkpoint(dir)?.unwrap(), original);
        }
        Ok(())
    }

    #[test]
    fn restore_preserves_other_tables() {
        let Temp(ref dir) = Temp::new();
        let backup_path = dir.join("slot.bak");
        assert!(load(dir).unwrap().is_none());
        assert!(backup(dir, &backup_path).is_err());
        let db = Connection::open(dir.join(DB)).unwrap();
        db.execute_batch(
            "CREATE TABLE identities(name TEXT); INSERT INTO identities VALUES('Ada');",
        )
        .unwrap();
        assert!(load(dir).unwrap().is_none());
        save(dir, &sold()).unwrap();
        backup(dir, &backup_path).unwrap();
        save(dir, &Game::default()).unwrap();
        db.execute_batch("UPDATE identities SET name='Bea'")
            .unwrap();
        restore(dir, &backup_path).unwrap();
        assert_eq!(
            serde_json::to_value(load(dir).unwrap().unwrap()).unwrap(),
            serde_json::to_value(sold()).unwrap()
        );
        assert_eq!(
            db.query_row("SELECT name FROM identities", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "Bea"
        );
        let clean = dir.join("clean");
        restore(&clean, &backup_path).unwrap();
        assert_eq!(load(&clean).unwrap().unwrap().players[0].owned, [0]);
    }

    #[test]
    fn rejected_replacements_keep_last_commit() {
        let Temp(ref dir) = Temp::new();
        let path = dir.join("world.bak");
        save(dir, &sold()).unwrap();
        assert!(backup(dir, &dir.join(DB)).is_err());
        let mut game = sold();
        game.players[0].owned.push(4);
        assert!(save(dir, &game).is_err());
        game.players[0].owned.clear();
        game.cars[0].speed = f32::NAN;
        assert!(save(dir, &game).is_err());
        // JSON would silently write non-finite motion as null (and even
        // erase a Some jump floor). Reject it before replacing the slot.
        for field in 0..4 {
            let mut bad = sold();
            let p = &mut bad.players[0];
            match field {
                0 => p.vertical_speed = f32::INFINITY,
                1 => p.jump_floor = Some(f32::NAN),
                _ => p.drift[field - 2] = f32::NEG_INFINITY,
            }
            assert!(save(dir, &bad).is_err());
            assert_eq!(
                read_checkpoint(dir).unwrap().unwrap(),
                encode(&sold()).unwrap()
            );
        }
        let mut bytes = encode(&Game::default()).unwrap();
        for idx in [3, 10] {
            bytes[idx] ^= 1;
            fs::write(&path, &bytes).unwrap();
            assert!(restore(dir, &path).is_err());
            bytes[idx] ^= 1;
        }
        assert_eq!(load(dir).unwrap().unwrap().tick, sold().tick);
        bytes[3] = MAGIC[3] + 1;
        Connection::open(dir.join(DB))
            .unwrap()
            .execute("UPDATE gtt_checkpoint SET data=?1", [bytes])
            .unwrap();
        assert!(load(dir).is_err());
        assert!(save(dir, &sold()).is_err());
    }

    #[test]
    fn restart_after_interrupted_sale() {
        const CHILD: &str = "GTT_STORE_TEST_CHILD_DIR";
        if let Some(path) = std::env::var_os(CHILD) {
            let dir = Path::new(&path);
            save(dir, &sold()).unwrap();
            let db = Connection::open(dir.join(DB)).unwrap();
            db.execute_batch("PRAGMA cache_size=1; BEGIN IMMEDIATE; UPDATE gtt_checkpoint SET data=zeroblob(262144);").unwrap();
            // No SQLite close or Rust destructors. Recovery must retain the sale.
            std::process::exit(17);
        }
        let Temp(ref dir) = Temp::new();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("restart_after_interrupted_sale")
            .env(CHILD, dir)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(17));
        let game = load(dir).unwrap().unwrap();
        assert_eq!(game.players[0].cash, 150);
        assert_eq!(game.players[0].owned, [0]);
        assert_eq!(game.players[0].train, Some(2));
    }
}
