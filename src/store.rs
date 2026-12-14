//! Single-writer checkpoints. A successful save commits the entire Game, including
//! ownership and balances. Backups contain only that checkpoint, never server keys
//! or identities. Stop the simulation before restore, then reload before resuming.
use crate::model::{Game, Pos};
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};

const DB: &str = "world.sqlite3";
// Bump for incompatible Game or world ID changes. Never use database-wide user_version.
const MAGIC: &[u8; 4] = b"GTT\x01";
const MAX_BYTES: usize = 64 * 1024 * 1024;

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

fn validate(game: &Game) -> io::Result<()> {
    let finite = |p: Pos| p.x.is_finite() && p.y.is_finite() && p.z.is_finite();
    for car in &game.cars {
        if !finite(car.pos) || !car.yaw.is_finite() || !car.speed.is_finite() {
            return Err(invalid("non-finite vehicle state"));
        }
    }
    // Version 1 uses transit's 20 stable run IDs. Reserve arithmetic headroom
    // for simulation deadlines and reject impossible clocks.
    if game.tick > i64::MAX as u64 {
        return Err(invalid("invalid game clock"));
    }
    let mut owners = std::collections::HashSet::new();
    let mut drivers = std::collections::HashSet::new();
    for p in &game.players {
        if p.train.is_some_and(|id| id >= 20) {
            return Err(invalid("invalid train ID"));
        }
        for &id in &p.owned {
            if id >= game.cars.len() || !owners.insert(id) {
                return Err(invalid("invalid or duplicate vehicle ownership"));
            }
        }
        if !finite(p.pos)
            || !p.yaw.is_finite()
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

fn encode(game: &Game) -> io::Result<Vec<u8>> {
    validate(game)?;
    let mut bytes = MAGIC.to_vec();
    serde_json::to_writer(&mut bytes, game)?;
    let sum = checksum(&bytes);
    bytes.extend_from_slice(&sum);
    if bytes.len() > MAX_BYTES {
        return Err(invalid("checkpoint too large"));
    }
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> io::Result<Game> {
    if bytes.len() < MAGIC.len() + 8 || bytes.len() > MAX_BYTES || !bytes.starts_with(MAGIC) {
        return Err(invalid("invalid or incompatible GTT checkpoint"));
    }
    let (body, sum) = bytes.split_at(bytes.len() - 8);
    if checksum(body) != sum {
        return Err(invalid("checkpoint checksum mismatch"));
    }
    let game = serde_json::from_slice(&body[MAGIC.len()..])
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    validate(&game)?;
    Ok(game)
}

fn read_checkpoint(dir: &Path) -> io::Result<Option<Vec<u8>>> {
    let path = dir.join(DB);
    if !path.try_exists()? {
        return Ok(None);
    }
    // A writable handle allows SQLite to recover a hot rollback journal on restart.
    let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(io::Error::other)?;
    let tx = db.transaction().map_err(io::Error::other)?;
    let exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='gtt_checkpoint')",
            [],
            |r| r.get(0),
        )
        .map_err(io::Error::other)?;
    if !exists {
        return Ok(None);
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
    read_checkpoint(dir)?.as_deref().map(decode).transpose()
}

fn commit(dir: &Path, bytes: &[u8]) -> io::Result<()> {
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
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(io::Error::other)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS gtt_checkpoint (
        slot INTEGER PRIMARY KEY CHECK(slot=1), data BLOB NOT NULL
    ) STRICT;",
    )
    .map_err(io::Error::other)?;
    // Prevent an older binary from silently downgrading a newer world.
    let changed = tx
        .execute(
            "INSERT INTO gtt_checkpoint(slot,data) VALUES(1,?1)
        ON CONFLICT(slot) DO UPDATE SET data=excluded.data WHERE substr(data,1,4)=?2",
            rusqlite::params![bytes, MAGIC.as_slice()],
        )
        .map_err(io::Error::other)?;
    if changed != 1 {
        return Err(invalid("refusing to overwrite incompatible checkpoint"));
    }
    tx.commit().map_err(io::Error::other)
}

pub fn save(dir: &Path, game: &Game) -> io::Result<()> {
    commit(dir, &encode(game)?)
}

pub fn backup(dir: &Path, to: &Path) -> io::Result<()> {
    let bytes = read_checkpoint(dir)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no saved game"))?;
    decode(&bytes)?;
    // Only replace our own backup files (in particular, never rename over the DB).
    if to.try_exists()? {
        let mut magic = [0; 4];
        File::open(to)?.read_exact(&mut magic)?;
        if &magic != MAGIC {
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
        out.write_all(&bytes)?;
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
    decode(&bytes)?;
    commit(dir, &bytes)
}

#[cfg(test)]
mod tests {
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
        let mut bytes = encode(&Game::default()).unwrap();
        for idx in [3, 10] {
            bytes[idx] ^= 1;
            fs::write(&path, &bytes).unwrap();
            assert!(restore(dir, &path).is_err());
            bytes[idx] ^= 1;
        }
        assert_eq!(load(dir).unwrap().unwrap().tick, sold().tick);
        bytes[3] = 2;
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
