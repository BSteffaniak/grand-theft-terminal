//! Seat preferences stay with the driver. Bodywork and signals follow the
//! vehicle handle and travel in the existing public service snapshot.
use super::*;
use std::borrow::Cow;
use std::collections::BTreeMap;

const MODES: [Mode; 4] = [Mode::Street, Mode::Sport, Mode::Drift, Mode::Simulation];
pub(super) fn mode(g: &Game, seat: usize) -> Mode {
    MODES
        .get(state::package(g, seat, "drive/mode/") as usize)
        .copied()
        .unwrap_or_default()
}

pub(super) fn damage(changes: &mut BTreeMap<String, i32>, id: usize, speed: f32) {
    if speed > 7. {
        let value = changes.entry(format!("service/damage/{id}")).or_default();
        *value = (*value)
            .clamp(0, 100)
            .saturating_add(((speed - 7.) * 3.).ceil() as i32)
            .min(100);
    }
}

fn door(changes: &mut BTreeMap<String, i32>, id: usize) {
    if catalog::model(id).class != catalog::Class::Bike {
        changes.insert(format!("service/door/{id}"), 18);
    }
}

pub(super) fn update<'a>(g: &mut Game, inputs: &'a [Input]) -> Cow<'a, [Input]> {
    let mut inputs = Cow::Borrowed(inputs);
    // Only active hinges have timers. Don't scan unrelated job or terrain state.
    let mut expired = Vec::new();
    for (key, ticks) in g
        .changes
        .range_mut("service/door/".to_owned()..)
        .take_while(|(k, _)| k.starts_with("service/door/"))
    {
        *ticks = ticks.saturating_sub(1);
        if *ticks <= 0 {
            expired.push(key.clone());
        }
    }
    for key in expired {
        g.changes.remove(&key);
    }
    for i in 0..g.players.len() {
        let id = g.players[i].car.filter(|&id| id < g.cars.len());
        let prev = state::package(g, i, "drive/seat/");
        let changed = id.map_or(0, |n| n as i32 + 1) != prev;
        if changed {
            if prev > 0 {
                let old = prev as usize - 1;
                if old < g.cars.len() {
                    door(&mut g.changes, old);
                    g.changes.remove(&format!("service/brake/{old}"));
                }
            }
            let key = format!("drive/seat/{i}");
            if let Some(n) = id {
                door(&mut g.changes, n);
                g.changes.insert(key, n as i32 + 1);
            } else {
                g.changes.remove(&key);
            }
        }
        let latch = format!("drive/chord/{i}");
        let Some(n) = id else {
            if changed {
                g.changes.remove(&latch);
            }
            continue;
        };
        let c = &g.cars[n];
        let cmd = inputs.get(i).copied().unwrap_or_default();
        // Boarding parks the car before the tyre step. Keep that brake for
        // the transfer tick so uneven axle heights cannot roll it off a curb.
        // Never suppress a launch or infer boarding from a restored seat alone.
        let boarding =
            changed && cmd.action == 'e' && cmd.forward == 0. && c.speed == 0. && c.lateral == 0.;
        if boarding {
            inputs.to_mut()[i].handbrake = true;
        }
        let braking = boarding || cmd.handbrake || cmd.forward * c.speed < 0.;
        let key = format!("service/brake/{n}");
        if braking {
            g.changes.insert(key, 1);
        } else {
            g.changes.remove(&key);
        }
        // Opposite axes cancel in the rack. No moving handbrake manoeuvre
        // or normal steering input should ever toggle a preference.
        let chord = cmd.handbrake && cmd.forward == 0. && cmd.turn < -0.9 && cmd.strafe > 0.9;
        let cycle = if chord {
            g.changes.insert(latch, 1).is_none() && c.speed.hypot(c.lateral) < 0.25
        } else {
            g.changes.remove(&latch);
            false
        };
        if cycle {
            let index = (mode(g, i) as usize + 1) % MODES.len();
            g.changes.insert(format!("drive/mode/{i}"), index as i32);
        }
        if changed || cycle {
            let model = catalog::model(n);
            let mode = mode(g, i);
            let p = &mut g.players[i];
            let mut msg = format!("{} · {mode:?}", model.name);
            if changed && p.until > g.tick && !p.msg.is_empty() {
                msg.push_str(" · ");
                msg.push_str(&p.msg);
            }
            msg.push_str(" · stopped: handbrake + left + strafe right");
            p.say(g.tick, msg);
        }
    }
    inputs
}
