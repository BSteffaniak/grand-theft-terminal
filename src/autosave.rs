//! Local play only. One writer and one replaceable pending snapshot. Nothing
//! here holds the queue mutex while copying, dropping, encoding or writing a game.
use crate::{Game, store};
use std::{
    io,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex},
    thread::{self, JoinHandle},
};

#[derive(Default)]
struct Queue {
    pending: Option<Game>,
    closed: bool,
}

pub(crate) struct Autosave {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    writer: JoinHandle<io::Result<()>>,
}

impl Autosave {
    pub(crate) fn new(dir: PathBuf) -> io::Result<Self> {
        let mut saves = store::SaveSession::default();
        Self::start(move |game| saves.save_local(&dir, game))
    }

    fn start(mut save: impl FnMut(&Game) -> io::Result<()> + Send + 'static) -> io::Result<Self> {
        let queue = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let reader = queue.clone();
        let writer = thread::Builder::new()
            .name("autosave".into())
            .spawn(move || {
                let (lock, ready) = &*reader;
                loop {
                    let state = lock.lock().unwrap();
                    let mut state = ready
                        .wait_while(state, |q| !q.closed && q.pending.is_none())
                        .unwrap();
                    let Some(game) = state.pending.take() else {
                        return Ok(());
                    };
                    drop(state);
                    save(&game)?;
                }
            })?;
        Ok(Self { queue, writer })
    }

    pub(crate) fn failed(&self) -> bool {
        self.writer.is_finished()
    }

    pub(crate) fn submit(&self, game: &Game) {
        let snapshot = game.clone();
        let (lock, ready) = &*self.queue;
        let old = lock.lock().unwrap().pending.replace(snapshot);
        ready.notify_one();
        drop(old);
    }

    // Called before releasing owner.lock. Never race the writer with a final
    // synchronous save. A failed transaction or panic must reach the caller.
    pub(crate) fn finish(self, latest: Option<&Game>) -> io::Result<()> {
        if let Some(game) = latest {
            self.submit(game);
        }
        let (lock, ready) = &*self.queue;
        lock.lock().unwrap().closed = true;
        ready.notify_one();
        self.writer
            .join()
            .map_err(|_| io::Error::other("autosave worker panicked"))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn stalled_commit_never_blocks_submission_and_close_keeps_latest() {
        let (began, seen) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let writer = Autosave::start(move |g| {
            began.send(g.tick).unwrap();
            if g.tick == 1 {
                gate.recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap();
            }
            Ok(())
        })
        .unwrap();
        let mut game = Game {
            tick: 1,
            ..Default::default()
        };
        writer.submit(&game);
        assert_eq!(seen.recv().unwrap(), 1);
        for tick in 2..=500 {
            game.tick = tick;
            writer.submit(&game);
        }
        assert_eq!(
            writer
                .queue
                .0
                .lock()
                .unwrap()
                .pending
                .as_ref()
                .unwrap()
                .tick,
            500
        );
        release.send(()).unwrap();
        writer.finish(None).unwrap();
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), [500]);
    }

    #[test]
    fn close_flushes_even_without_a_periodic_save_and_reports_failures() {
        let writer = Autosave::start(|_| Err(io::Error::other("test storage failure"))).unwrap();
        assert_eq!(
            writer
                .finish(Some(&Game::default()))
                .unwrap_err()
                .to_string(),
            "test storage failure"
        );
    }
}
