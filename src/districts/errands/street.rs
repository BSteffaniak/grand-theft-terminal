//! Outdoor turns use the same reservation, expiry and daily receipt as deliveries.
use super::*;

// Above the old dwell counters: a saved half-finished dwell starts at zero,
// not with a free beat or a full bag.
const PLAY: i32 = CLAIM + 32;

#[derive(Clone, Copy)]
pub(super) enum Round {
    Chorus(i32),   // hits
    SweepBag(i32), // one bit per scrap
}

fn on_beat(p: &Program) -> bool {
    p.time.now % 60 < 30
}

fn pad(p: &Program, hits: i32) -> Pos {
    // Swap the lead on Sunday.
    let right = (p.time.day + hits) % 2 == 0;
    p.site.point(if right { 3.2 } else { 0. }, 3.65)
}

fn scraps(p: &Program) -> [(i32, Pos); 2] {
    [(1, p.site.point(-1.6, 3.65)), (2, p.site.point(1.6, 3.65))]
}

impl Round {
    pub(super) fn active(p: &Program, progress: i32) -> Option<Self> {
        if progress < CLAIM {
            return None;
        }
        let n = (progress - PLAY).max(0);
        match p.activity() {
            Fair => Some(Self::Chorus(n)),
            Sweep => Some(Self::SweepBag(n)),
            _ => None,
        }
    }

    pub(super) fn cue(self, p: &Program) -> String {
        match self {
            Self::Chorus(n) => {
                let phase = if on_beat(p) { "GO" } else { "wait" };
                format!("Move across mint · {phase} · {n}/3 beats")
            }
            Self::SweepBag(3) => "Bag full · stop at mint bin".into(),
            Self::SweepBag(mask) => format!("Stop on each mint scrap · {}/2", mask.count_ones()),
        }
    }

    pub(super) fn play(self, g: &mut Game, i: usize, p: &Program, keys: &Keys) -> bool {
        let next = match self {
            Self::Chorus(n) => {
                let a = &g.players[i];
                if !on_beat(p) || !a.moving || a.pos.dist(pad(p, n)) >= 0.94 {
                    return false;
                }
                if n == 2 {
                    return true;
                }
                n + 1
            }
            Self::SweepBag(3) => return stopped(g, i, mark(p, true)),
            Self::SweepBag(mask) => {
                let Some((bit, _)) = scraps(p)
                    .into_iter()
                    .find(|&(bit, pos)| mask & bit == 0 && stopped(g, i, pos))
                else {
                    return false;
                };
                mask | bit
            }
        };
        g.changes.insert(keys.progress.clone(), PLAY + next);
        if matches!(self, Self::SweepBag(_)) {
            g.players[i].say(g.tick, Self::SweepBag(next).cue(p));
        }
        false
    }

    pub(super) fn draw(self, p: &Program, busy: bool, mut put: impl FnMut(Pos, f32, Pos, u32)) {
        let tint = if busy { 0xb75949 } else { MINT };
        match self {
            Self::Chorus(n) => {
                let lit = on_beat(p);
                let color = if lit || busy { tint } else { AMBER };
                let width = if lit { 1.6 } else { 1. };
                put(pad(p, n), 0.04, Pos::new(width, 0.05, width), color);
            }
            Self::SweepBag(3) => {
                let bin = mark(p, true);
                put(bin, 0.24, Pos::new(0.55, 0.48, 0.55), 0x29373b);
                put(bin, 0.51, Pos::new(0.63, 0.06, 0.63), tint);
            }
            Self::SweepBag(mask) => {
                for (bit, pos) in scraps(p) {
                    if mask & bit == 0 {
                        put(pos, 0.04, Pos::new(1., 0.05, 1.), tint);
                        put(pos, 0.11, Pos::new(0.35, 0.09, 0.22), 0xf1e5c9);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
