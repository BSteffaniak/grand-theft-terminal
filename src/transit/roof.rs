//! The roof is a second walking surface of the same scheduled carriage.
//! As in the cabin, the train ID and world-space feet are the entire save state.
use super::*;

pub(super) const DECK: f32 = 3.12;
pub(super) const HATCH: f32 = 7.;
const SIDE: f32 = 1.2;
const END_STOP: f32 = 8.4;

// Allow for the whole car and the half-length of the portal slab. Keep both
// hatches locked until the trailing end clears, in either direction.
fn clear(r: Run) -> bool {
    if r.line != Line::Ridge {
        return true;
    }
    let a = r.along();
    ![a - 14., a, a + 14.].into_iter().any(track::covered)
}

fn within(x: f32, along: f32) -> bool {
    // Allow for f32 round trips near the ends of the map.
    x.abs() <= SIDE + 0.001 && along.abs() <= END_STOP + 0.001
}

/// Standing height at this world X/Z on a specific run's usable roof.
/// A vertical query must not slide along a pitched car as the probe Y changes.
pub fn support(tick: u64, id: usize, p: Pos) -> Option<f32> {
    if id >= TRAIN_COUNT {
        return None;
    }
    let r = Run::at(tick, id);
    let frame = r.body().0;
    let q = frame.local(Pos::new(p.x, frame.origin.y, p.z));
    let dy = (DECK - q.y) / frame.pitch.cos();
    let along = q.z + dy * frame.pitch.sin();
    if !within(q.x, along) || !clear(r) {
        return None;
    }
    Some(frame.origin.y + dy)
}

/// Distinguish a roof rider from a passenger directly below them.
pub fn on_roof(tick: u64, id: usize, p: Pos) -> bool {
    support(tick, id, p).is_some_and(|y| (p.y - y).abs() < 0.02)
}

pub(super) fn prompt(g: &Game, i: usize) -> Option<String> {
    let p = g.players.get(i)?;
    let id = p.train.filter(|&id| id < TRAIN_COUNT)?;
    let r = Run::at(g.tick, id);
    let local = r.body().0.local(p.pos);
    if !within(local.x, local.z) {
        return None;
    }
    let hatch = local.z.abs() >= HATCH;
    let cue = if on_roof(g.tick, id, p.pos) {
        if hatch {
            "Roof · Jump to climb down"
        } else {
            "Roof · Jump at either end to descend"
        }
    } else if hatch && local.y.abs() < 0.02 && clear(r) {
        "Jump to climb onto roof"
    } else {
        return None;
    };
    let exit = if r.open() { " · E exit" } else { "" };
    Some(format!(
        "{} | {cue}{exit} | {} to {}",
        r.line.label(),
        r.direction(),
        r.next()
    ))
}

pub(super) fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    let Some(p) = g.players.get_mut(i) else {
        return false;
    };
    let Some(id) = p.train.filter(|&id| id < TRAIN_COUNT) else {
        return false;
    };
    let r = Run::at(g.tick, id);
    // Let the normal handler own all alighting, including its transfer cues.
    if input.action == 'e' && r.open() {
        return false;
    }
    let prev = g.tick.saturating_sub(1);
    let old = Run::at(prev, id).body().0;
    let local = old.rider(p.pos);
    if !within(local.x, local.z) {
        return false;
    }
    let climb = input.handbrake && !p.jump_held && local.z.abs() >= HATCH;
    let above = (local.y - DECK).abs() < 0.02;
    if !(above || climb && local.y.abs() < 0.02 && clear(r)) {
        return false;
    }
    p.jump_held = input.handbrake;

    let now = r.body().0;
    if climb || !clear(r) {
        let y = if above { 0. } else { DECK };
        p.pos = now.world(Pos::new(local.x, y, local.z));
        if !climb {
            p.say(g.tick, "Low tunnel · back inside");
        }
        return true;
    }

    let (s, c) = p.yaw.sin_cos();
    let step =
        (if input.run { 6. } else { 3. }) / HZ as f32 / input.forward.hypot(input.strafe).max(1.);
    let walk = Pos::new(
        step * (s * input.forward + c * input.strafe),
        0.,
        step * (c * input.forward - s * input.strafe),
    )
    .unrotated(now.yaw, now.pitch, 0.);
    p.pos = now.world(Pos::new(
        (local.x + walk.x).clamp(-SIDE, SIDE),
        DECK,
        (local.z + walk.z).clamp(-END_STOP, END_STOP),
    ));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Player;

    fn rider(tick: u64, id: usize, along: f32) -> Game {
        let frame = Run::at(tick, id).body().0;
        Game {
            tick,
            players: vec![Player {
                train: Some(id),
                pos: frame.world(Pos::new(0., 0., along)),
                yaw: frame.yaw,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn jump() -> Input {
        Input {
            handbrake: true,
            ..Default::default()
        }
    }

    #[test]
    fn end_hatches_use_jump_edges_and_leave_exit_to_normal_doors() {
        let mut g = rider(0, 0, 0.);
        assert!(prompt(&g, 0).is_none());
        assert!(!ride(&mut g, 0, jump()));
        g = rider(0, 0, -8.);
        assert!(prompt(&g, 0).unwrap().contains("climb onto roof"));
        for input in [jump(), jump(), Input::default()] {
            g.tick += 1;
            assert!(ride(&mut g, 0, input));
            assert!(on_roof(g.tick, 0, g.players[0].pos));
        }
        for _ in 0..90 {
            g.tick += 1;
            assert!(ride(
                &mut g,
                0,
                Input {
                    run: true,
                    forward: 1.,
                    ..Default::default()
                }
            ));
        }
        let local = Run::at(g.tick, 0).body().0.local(g.players[0].pos);
        assert!((local.z - END_STOP).abs() < 0.001);
        assert!(prompt(&g, 0).unwrap().contains("climb down"));
        g.tick += 1;
        assert!(ride(&mut g, 0, jump()));
        assert!(!on_roof(g.tick, 0, g.players[0].pos));
        g.players[0].jump_held = false;
        g.tick += 1;
        assert!(ride(&mut g, 0, jump()));
        let e = Input {
            action: 'e',
            ..Default::default()
        };
        assert!(!ride(&mut g, 0, e));
        assert!(crate::transit::ride(&mut g, 0, e));
        assert_eq!(g.players[0].train, None);
    }

    #[test]
    fn support_tracks_pitched_deck_after_snapshot() {
        for line in LINES {
            let id = line.first();
            let mut g = rider(0, id, 7.6);
            for tick in 1..=LEG {
                g.tick = tick;
                assert!(ride(
                    &mut g,
                    0,
                    if tick == 1 { jump() } else { Input::default() }
                ));
                if tick == 680 {
                    g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
                }
                let feet = g.players[0].pos;
                let frame = Run::at(tick, id).body().0;
                let q = frame.local(feet);
                assert!(
                    (q.z - 7.6).abs() < 0.04 && q.x.abs() < 0.04,
                    "{tick}: {q:?}"
                );
                assert!(on_roof(tick, id, feet));
                let probe = Pos::new(feet.x, -100., feet.z);
                assert!((support(tick, id, probe).unwrap() - feet.y).abs() < 0.001);
                for off in [Pos::new(1.9, DECK, 0.), Pos::new(0., DECK, -9.1)] {
                    assert_eq!(support(tick, id, frame.world(off)), None);
                }
            }
        }
        assert_eq!(support(0, TRAIN_COUNT, Pos::default()), None);
    }

    #[test]
    fn tunnel_returns_rider_to_cabin_and_locks_hatches() {
        let mut g = rider(LEG, 0, -8.);
        g.tick += 1;
        assert!(ride(&mut g, 0, jump()));
        while clear(Run::at(g.tick, 0)) {
            g.tick += 1;
            assert!(g.tick < 2 * LEG);
            assert!(ride(&mut g, 0, Input::default()));
        }
        let r = Run::at(g.tick, 0);
        assert!(!track::covered(r.along()));
        assert!(r.body().0.local(g.players[0].pos).y.abs() < 0.001);
        assert_eq!(support(g.tick, 0, g.players[0].pos), None);
        g.tick += 1;
        assert!(!ride(&mut g, 0, jump()));
        assert_eq!(g.players[0].train, Some(0));
    }
}
