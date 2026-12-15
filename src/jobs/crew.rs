//! Two-seat dispatch. The observer only receives its own jobs:* keys and
//! public poses, so each member owns a link and the escort's copy of the gate.
use super::{Block, Game, HZ, near};

fn key(i: usize) -> String {
    format!("jobs:{i}:partner")
}
fn offer(i: usize) -> String {
    format!("jobs:{i}:invite")
}
fn read(g: &Game, i: usize, k: String) -> Option<usize> {
    let s = *g.changes.get(&k)? as usize;
    (s != i && s < g.players.len()).then_some(s)
}
pub(super) fn partner(g: &Game, i: usize) -> Option<usize> {
    read(g, i, key(i))
}
// Keep public escort play for unaffiliated players. A private member can
// neither take a public baton nor share a stranger's payout.
pub(super) fn compatible(g: &Game, i: usize, s: usize) -> bool {
    match (partner(g, i), partner(g, s)) {
        (None, None) => true,
        (Some(a), Some(b)) => (a, b) == (s, i),
        _ => false,
    }
}
fn ready(g: &Game, i: usize) -> bool {
    let p = &g.players[i];
    p.job == "Crew"
        && p.train.is_none()
        && p.car.is_none()
        && p.heat == 0
        && p.hp > 0
        && !p.gait.airborne
        && !p.perched
        && partner(g, i).is_none()
}
fn pending(g: &Game, i: usize) -> Option<usize> {
    read(g, i, offer(i)).filter(|_| g.tick.saturating_sub(g.players[i].job_start) < 15 * HZ)
}
// One pending offer per seat: accept only the displayed inviter.
fn incoming(g: &Game, i: usize) -> Option<usize> {
    (0..g.players.len()).find(|&s| g.players[s].job == "Crew" && pending(g, s) == Some(i))
}
pub(super) fn invite(g: &mut Game, i: usize) {
    let t = g.tick;
    if !ready(g, i) {
        return g.players[i].say(t, "Pair on foot without heat");
    }
    if let Some(s) = pending(g, i) {
        return g.players[i].say(t, format!("Waiting for P{} • X withdraw", s + 1));
    }
    let a = g.players[i].pos;
    let candidate = incoming(g, i).or_else(|| {
        g.players
            .iter()
            .enumerate()
            .filter(|(s, q)| *s != i && near(a, q.pos, 8.) && ready(g, *s))
            .filter(|(s, _)| pending(g, *s).is_none() && incoming(g, *s).is_none())
            .min_by(|(_, q), (_, r)| a.dist(q.pos).total_cmp(&a.dist(r.pos)))
            .map(|(s, _)| s)
    });
    let Some(s) = candidate else {
        return g.players[i].say(t, "Both select Crew within 8m • K pair • J for garage");
    };
    if !ready(g, s) || !near(a, g.players[s].pos, 8.) {
        return g.players[i].say(t, "Rejoin within 8m on foot to pair");
    }
    if pending(g, s) == Some(i) {
        for (a, b) in [(i, s), (s, i)] {
            g.changes.remove(&offer(a));
            g.changes.insert(key(a), b as i32);
            g.players[a].say(t, format!("Paired P{} • J work or escort • X leave", b + 1));
        }
    } else {
        g.changes.insert(offer(i), s as i32);
        g.players[i].job_start = t;
        g.players[i].say(t, format!("Invited P{} • wait for K • 15s", s + 1));
        g.players[s].say(
            t,
            format!("P{} invites • K pair within 15s • X decline", i + 1),
        );
    }
}
pub(super) fn withdraw(g: &mut Game, i: usize) {
    g.changes.remove(&offer(i));
    for s in 0..g.players.len() {
        if g.players[s].job == "Crew" && read(g, s, offer(s)) == Some(i) {
            g.changes.remove(&offer(s));
        }
    }
}
pub(super) fn leave(g: &mut Game, i: usize) {
    if let Some(s) = partner(g, i) {
        g.changes.remove(&key(i));
        if partner(g, s) == Some(i) {
            g.changes.remove(&key(s));
            let q = &mut g.players[s];
            if q.job == "Crew" {
                q.goal = None;
            }
            q.say(g.tick, "Pair ended • public play");
        }
    }
}
// Run after both seats' stage changes (including baton transfer, expiry,
// cancellation and payment). This is guidance, never a second contract.
pub(super) fn guide(g: &mut Game, i: usize) {
    if let Some(s) = partner(g, i) {
        for (escort, runner) in [(i, s), (s, i)] {
            if g.players[escort].job == "Crew" {
                g.players[escort].goal = (g.players[runner].job != "Crew")
                    .then_some(g.players[runner].goal)
                    .flatten();
            }
        }
    }
}
pub(super) fn prompt(g: &Game, i: usize) -> String {
    if let Some(s) = partner(g, i) {
        let p = &g.players[i];
        let pos = g.players[s].pos;
        let target = p.goal.unwrap_or(pos);
        let what = if p.goal.is_some() { "gate" } else { "meet" };
        return format!(
            "P{} {:.0}m • {what} ΔX{:+.0} Z{:+.0} • escort 12m • X leave",
            s + 1,
            p.pos.dist(pos),
            target.x - p.pos.x,
            target.z - p.pos.z
        );
    }
    "Crew • K pair 8m • F heal • escort 12m for half pay".into()
}
pub(super) fn marker(g: &Game, i: usize, out: &mut Vec<Block>) {
    if let Some(s) = partner(g, i) {
        let mut a = g.players[s].pos;
        a.y += 2.55;
        out.push(Block::new(a, 0.48, 0.16, 0.48, 0x29eaff));
        a.y -= 0.16;
        out.push(Block::new(a, 0.18, 0.16, 0.18, 0x29eaff));
    }
}
