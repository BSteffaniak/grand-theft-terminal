//! Operator-only snapshot. Read again before processing peers; propagate errors.
use super::{Game, MAX_CAP, PREFIX};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

const MAX_BYTES: usize = 4096;

pub(super) struct Policy {
    pub(super) locked: bool,
    denied: [bool; MAX_CAP],
}

// Only absence means unset. Reject links and special files before opening DENY.
fn present(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => Err(io::Error::other("expected regular policy file")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

impl Policy {
    pub(super) fn read(dir: &Path) -> io::Result<Self> {
        if !fs::metadata(dir)?.is_dir() {
            return Err(io::Error::other("expected world directory"));
        }
        let mut policy = Self {
            locked: present(&dir.join("LOCK"))?,
            denied: [false; MAX_CAP],
        };
        let path = dir.join("DENY");
        if present(&path)? {
            let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid DENY file");
            let mut text = String::new();
            fs::File::open(path)?
                .take(MAX_BYTES as u64 + 1)
                .read_to_string(&mut text)?;
            if text.len() > MAX_BYTES {
                return Err(invalid());
            }
            for line in text.lines() {
                if !line.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(invalid());
                }
                let seat = line.parse::<usize>().map_err(|_| invalid())?;
                *policy.denied.get_mut(seat).ok_or_else(invalid)? = true;
            }
        }
        Ok(policy)
    }

    pub(super) fn allows(&self, game: &Game, id: &str, count: usize) -> bool {
        let Some(start) = super::seat_start(game, &format!("{PREFIX}{id}"), count, self.locked)
        else {
            return false;
        };
        start <= MAX_CAP - count && !self.denied[start..start + count].contains(&true)
    }

    pub(super) fn blocked(&self, seats: &[usize]) -> bool {
        seats
            .iter()
            .any(|&seat| seat >= MAX_CAP || self.denied[seat])
    }
}

// Consent is an active, per-seat Duel selection, not a property of an identity.
// Resolve withdrawal before actor order can give another seat priority.
pub(super) fn withdraw(player: &mut crate::model::Player, tick: u64) {
    if player.job == "Duel" {
        player.job.clear();
        player.goal = None;
        player.job_start = 0;
        player.say(tick, "Free roam • Duel ended");
    }
}

pub(super) fn consent(game: &mut Game, peers: &[super::Peer], inputs: &[super::Input]) {
    let mut live = [false; MAX_CAP];
    for peer in peers {
        if game.pvp && peer.last.elapsed() < super::STALE {
            for &i in &peer.seats {
                live[i] = true;
            }
        }
    }
    for (i, p) in game.players.iter_mut().enumerate() {
        if !live[i] || matches!(inputs[i].action, 'x' | 'j') {
            withdraw(p, game.tick);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::assign;

    fn world(name: &str, test: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("gtt-policy-{name}-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let result = test(&dir);
        fs::remove_dir_all(dir)?;
        result
    }

    #[test]
    fn spawn_withdrawal_and_stale_seats_are_protected() {
        use crate::net::{Input, Instant, Peer, STALE, mpsc};
        let mut game = crate::fresh(2);
        game.pvp = true;
        let (_, commands) = mpsc::sync_channel(1);
        let (replies, _) = mpsc::sync_channel(1);
        let mut peer = Peer {
            id: "pair".into(),
            count: 2,
            seats: vec![0, 1],
            commands,
            replies,
            held: vec![Input::default(); 2],
            last: Instant::now(),
            waiting: false,
        };
        let mut inputs = [Input::default(); 2];
        inputs[0].action = 'f';
        for (distance, cancel, stale, expected) in [
            (35., false, false, 100),
            (40., true, false, 100),
            (40., false, true, 100),
            (40., false, false, 75),
        ] {
            let spawn = crate::world::spawn();
            game.tick += 60;
            for (i, p) in game.players.iter_mut().enumerate() {
                p.job = "Duel".into();
                p.pos = spawn;
                p.pos.x += distance + (1 - i) as f32;
            }
            inputs[1].action = if cancel { 'x' } else { '\0' };
            peer.last = Instant::now();
            if stale {
                peer.last -= STALE;
            }
            consent(&mut game, std::slice::from_ref(&peer), &inputs);
            crate::jobs::act(&mut game, 0, inputs[0].action);
            assert_eq!(game.players[1].hp, expected);
            assert_eq!(game.players[1].job.is_empty(), cancel || stale);
        }
    }

    #[test]
    fn live_ban_covers_split_and_prospective_seats() -> io::Result<()> {
        world("ban", |dir| {
            let mut game = Game::default();
            let pair = assign(&mut game, "pair", 2, MAX_CAP).unwrap();
            let solo = assign(&mut game, "solo", 1, MAX_CAP).unwrap();
            assert!(Policy::read(dir)?.allows(&game, "pair", 2));
            fs::write(dir.join("DENY"), "1\r\n4\r\n")?;
            let policy = Policy::read(dir)?;
            assert!(policy.blocked(&pair));
            assert!(!policy.blocked(&solo));
            assert!(!policy.allows(&game, "pair", 2));
            assert!(!policy.allows(&game, "pair", 1));
            assert!(policy.allows(&game, "solo", 1));
            assert!(!policy.allows(&game, "new", 2));
            assert!(policy.allows(&game, "new", 1));
            fs::remove_file(dir.join("DENY"))?;
            assert!(Policy::read(dir)?.allows(&game, "pair", 2));
            assert_eq!(assign(&mut game, "pair", 2, MAX_CAP), Some(pair));
            Ok(())
        })
    }

    #[test]
    fn lock_only_admits_returning_owners_and_deny_wins() -> io::Result<()> {
        world("lock", |dir| {
            let mut game = Game::default();
            let seats = assign(&mut game, "owner", 1, MAX_CAP).unwrap();
            fs::write(dir.join("LOCK"), "")?;
            let policy = Policy::read(dir)?;
            assert!(!policy.blocked(&seats));
            assert!(policy.allows(&game, "owner", 1));
            assert!(!policy.allows(&game, "owner", 2));
            assert!(!policy.allows(&game, "new", 1));
            fs::write(dir.join("DENY"), "0")?;
            assert!(!Policy::read(dir)?.allows(&game, "owner", 1));
            Ok(())
        })
    }

    #[test]
    fn malformed_or_unreadable_policy_is_not_an_empty_policy() -> io::Result<()> {
        world("bad", |dir| {
            let path = dir.join("DENY");
            for bad in ["0\nbad", "-1", "+1", "128", "1 2", "\n"] {
                fs::write(&path, bad)?;
                assert!(Policy::read(dir).is_err());
            }
            fs::write(&path, [0xff])?;
            assert!(Policy::read(dir).is_err());
            fs::write(&path, "0\n".repeat(MAX_BYTES / 2 + 1))?;
            assert!(Policy::read(dir).is_err());
            fs::remove_file(&path)?;
            fs::create_dir(path)?;
            assert!(Policy::read(dir).is_err());
            Ok(())
        })
    }
}
