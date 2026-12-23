use super::*;
use crate::autosave::Autosave;
use std::{
    process::{self, Command},
    sync::{Mutex, mpsc},
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(10);

enum Action {
    Commit,
    Panic,
}

struct Gate {
    dir: PathBuf,
    entered: mpsc::Sender<()>,
    resume: mpsc::Receiver<Action>,
}

// One shot per temporary world. Never block or inject a panic under the lock.
static GATES: Mutex<Vec<Gate>> = Mutex::new(Vec::new());

pub(in crate::store) fn before_commit(dir: &Path, tx: &rusqlite::Transaction<'_>) {
    let gate = {
        let mut gates = GATES.lock().unwrap();
        let Some(index) = gates.iter().position(|g| g.dir == dir) else {
            return;
        };
        gates.swap_remove(index)
    };
    // Spill dirty pages after both rotation and checkpoint replacement, so a
    // process exit exercises journal recovery, not just loss of cached writes.
    tx.cache_flush().unwrap();
    gate.entered.send(()).unwrap();
    match gate.resume.recv_timeout(TIMEOUT).unwrap() {
        Action::Commit => (),
        Action::Panic => panic!("injected autosave panic before commit"),
    }
}

fn snapshot(tick: u64) -> Game {
    Game { tick, ..sold() }
}

fn blocked_save(dir: &Path) -> io::Result<(Autosave, mpsc::Sender<Action>)> {
    let mut saves = SaveSession::default();
    for tick in 1..=3 {
        saves.save_local(dir, &snapshot(tick))?;
    }
    let writer = Autosave::new(dir.to_owned())?;
    let (entered, wait) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    GATES.lock().unwrap().push(Gate {
        dir: dir.to_owned(),
        entered,
        resume,
    });
    writer.submit(&snapshot(4));
    wait.recv_timeout(TIMEOUT).unwrap();
    Ok((writer, release))
}

fn verify(dir: &Path, [current, first, second]: [u64; 3]) -> io::Result<()> {
    assert_eq!(load(dir)?.unwrap().tick, current);
    assert_eq!(read_checkpoint(dir)?.unwrap(), encode(&snapshot(current))?);
    let file = dir.join("previous.gtt");
    for (generation, tick) in [(1, first), (2, second)] {
        backup_previous(dir, &file, generation)?;
        assert_eq!(fs::read(&file)?, encode(&snapshot(tick))?);
    }
    Ok(())
}

#[test]
fn interrupted_autosave_recovers_all_generations() -> io::Result<()> {
    const CHILD: &str = "GTT_TEST_INTERRUPT_AUTOSAVE";
    let world = Path::new("interrupted-world");
    if std::env::var_os(CHILD).is_some() {
        let cwd = std::env::current_dir()?.canonicalize()?;
        assert_eq!(
            cwd.parent(),
            Some(std::env::temp_dir().canonicalize()?.as_path())
        );
        fs::create_dir(world)?;
        let (_writer, _release) = blocked_save(world)?;
        // The worker still owns the uncommitted transaction. No Drop or close.
        process::exit(17);
    }
    let tmp = Temp::new();
    let status = Command::new(std::env::current_exe()?)
        .current_dir(&tmp.0)
        .arg("--exact")
        .arg("store::tests::autosave::interrupted_autosave_recovers_all_generations")
        .env(CHILD, "1")
        .status()?;
    assert_eq!(status.code(), Some(17));
    let dir = tmp.0.join(world);
    assert!(dir.join(format!("{DB}-journal")).metadata()?.len() > 512);
    verify(&dir, [3, 2, 1])?;
    Autosave::new(dir.clone())?.finish(Some(&snapshot(5)))?;
    verify(&dir, [5, 3, 2])
}

#[test]
fn shutdown_drains_latest_pending_after_in_flight_commit() -> io::Result<()> {
    let Temp(ref dir) = Temp::new();
    let (writer, release) = blocked_save(dir)?;
    writer.submit(&snapshot(5));
    writer.submit(&snapshot(6));
    release.send(Action::Commit).unwrap();
    writer.finish(None)?;
    verify(dir, [6, 4, 3])
}

#[test]
fn shutdown_orders_final_snapshot_after_in_flight_commit() -> io::Result<()> {
    let Temp(ref dir) = Temp::new();
    let (writer, release) = blocked_save(dir)?;
    release.send(Action::Commit).unwrap();
    writer.finish(Some(&snapshot(5)))?;
    verify(dir, [5, 4, 3])
}

#[test]
fn shutdown_reports_worker_panic_without_publishing_pending_or_final_save() -> io::Result<()> {
    let Temp(ref dir) = Temp::new();
    let (writer, release) = blocked_save(dir)?;
    writer.submit(&snapshot(5));
    release.send(Action::Panic).unwrap();
    let error = writer.finish(Some(&snapshot(6))).unwrap_err();
    assert_eq!(error.to_string(), "autosave worker panicked");
    verify(dir, [3, 2, 1])
}
