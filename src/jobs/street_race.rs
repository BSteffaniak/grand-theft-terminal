//! Thorn Run: chase the cyan coupe down Garden Crescent. Only the driver's
//! clock and next gate are state; the rival never enters traffic or physics.
use super::*;

// Persisted stage, survey stake (X,Z), cumulative rival seconds. Bramble
// doubles back west before the tight left onto the long Glass Mile exit.
const COURSE: &[(&str, f32, f32, u64)] = &[
    ("Thorn Run", 0., -160., 0),
    ("Thorn • Sweep", 89., -243., 15),
    ("Thorn • Flat out", 295., -266., 30),
    ("Thorn • Right", 429., -390., 46),
    ("Thorn • Brake", 398., -566., 63),
    ("Thorn • Bramble", 274., -636., 79),
    ("Thorn • Left", 343., -771., 96),
    ("Thorn • Slingshot", 559., -726., 114),
    ("Thorn • Glass Mile", 775., -734., 130),
    ("Thorn • Finish", 960., -880., 148),
];
const LAST: usize = COURSE.len() - 1;
const LIMIT: u64 = 195 * HZ;

fn index(job: &str) -> Option<usize> {
    COURSE.iter().position(|s| s.0 == job)
}
pub(super) fn active(job: &str) -> bool {
    index(job).is_some()
}
fn gate_pos(k: usize) -> Pos {
    street(COURSE[k].1, COURSE[k].2)
}
fn split(i: usize, k: usize) -> String {
    format!("jobs:{i}:thorn:{k}")
}
fn seconds(t: u64) -> f32 {
    t as f32 / HZ as f32
}

pub(super) fn start(g: &mut Game, i: usize) {
    let p = &mut g.players[i];
    p.job_start = 0;
    stage(p, COURSE[0].0, gate_pos(0), g.tick);
    p.say(
        g.tick,
        "Thorn Run • bring a car to Garden Crescent X0 Z−160 • F race",
    );
}

pub(super) fn interact(g: &mut Game, i: usize) {
    let p = &g.players[i];
    if p.job != COURSE[0].0 || p.car.is_none() || p.train.is_some() || !near(p.pos, gate_pos(0), 6.)
    {
        let hint = prompt(g, i);
        return g.players[i].say(g.tick, hint);
    }
    let p = &mut g.players[i];
    p.job_start = g.tick;
    stage(p, COURSE[1].0, gate_pos(1), g.tick);
    p.say(
        g.tick,
        "GO south! • drive through gold • beat cyan for +$150",
    );
}

pub(super) fn advance(g: &mut Game, i: usize) {
    let p = &g.players[i];
    let Some(k @ 1..) = index(&p.job) else { return };
    let elapsed = g.tick.saturating_sub(p.job_start);
    if p.car.is_none() || p.train.is_some() || p.job_start > g.tick || elapsed >= LIMIT {
        start(g, i);
        let why = if elapsed >= LIMIT {
            "Time up"
        } else {
            "Ride lost"
        };
        return g.players[i].say(g.tick, format!("{why} • return to Thorn grid • F retry"));
    }
    if !p.goal.is_some_and(|a| near(p.pos, a, 6.)) {
        return;
    }

    let best = g.changes.entry(split(i, k)).or_insert(i32::MAX);
    let record = (elapsed as i32) < *best;
    *best = (*best).min(elapsed as i32);
    let rival = COURSE[k].3 * HZ;
    let result = format!(
        "{:.2}s • cyan {:+.2}s • {} {:.2}s",
        seconds(elapsed),
        seconds(elapsed) - seconds(rival),
        if record { "PB!" } else { "best" },
        seconds(*best as u64)
    );
    if k == LAST {
        let win = elapsed < rival;
        pay(g, i, if win { 550 } else { 400 });
        let place = if win {
            "Won!"
        } else if elapsed == rival {
            "Tie"
        } else {
            "2nd"
        };
        let p = &mut g.players[i];
        p.msg = format!("{place} {result} • {}", p.msg);
    } else {
        let p = &mut g.players[i];
        stage(p, COURSE[k + 1].0, gate_pos(k + 1), g.tick);
        p.say(g.tick, format!("Split {k} • {result}"));
    }
}

pub(super) fn prompt(g: &Game, i: usize) -> String {
    let p = &g.players[i];
    let Some(k) = index(&p.job) else {
        return String::new();
    };
    let Some(a) = p.goal else {
        return String::new();
    };
    let best = g
        .changes
        .get(&split(i, if k == 0 { LAST } else { k }))
        .map_or_else(String::new, |&t| format!(" • PB {:.2}s", seconds(t as u64)));
    if k == 0 {
        let cue = if p.car.is_none() {
            "E get car"
        } else if near(p.pos, a, 6.) {
            "Face south • F start"
        } else {
            "Drive to grid"
        };
        return format!(
            "Thorn Run • {cue} • X0 Z−160 • cyan {}s{best}",
            COURSE[LAST].3
        );
    }
    let elapsed = g.tick.saturating_sub(p.job_start);
    format!(
        "{} {k}/{LAST} • {:.1}s left • ΔX{:+.0} Z{:+.0}{best}",
        p.job,
        seconds(LIMIT.saturating_sub(elapsed)),
        a.x - p.pos.x,
        a.z - p.pos.z
    )
}

// Follow adjacent samples, not chords through the gardens. The road survey
// includes each authored stake exactly and stores only planar coordinates.
fn road() -> &'static [Pos] {
    crate::world::road_routes()
        .find(|(name, _)| *name == "Garden Crescent")
        .expect("Garden Crescent survey")
        .1
}
fn ghost(t: u64) -> (Pos, f32) {
    let k = COURSE.partition_point(|s| s.3 * HZ <= t).min(LAST);
    let route = road();
    static STAKES: std::sync::OnceLock<[usize; COURSE.len()]> = std::sync::OnceLock::new();
    let stakes = STAKES.get_or_init(|| {
        std::array::from_fn(|j| {
            route
                .iter()
                .position(|p| p.x == COURSE[j].1 && p.z == COURSE[j].2)
                .expect("Thorn stake")
        })
    });
    let (first, last) = (stakes[k - 1], stakes[k]);
    let from = COURSE[k - 1].3 * HZ;
    let u = ((t - from) as f32 / (COURSE[k].3 * HZ - from) as f32).min(1.);
    let cursor = first as f32 + u * (last - first) as f32;
    let n = (cursor as usize).min(last - 1);
    let (a, b) = (route[n], route[n + 1]);
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    let f = cursor - n as f32;
    let yaw = dx.atan2(dz);
    let center = street(a.x + dx * f, a.z + dz * f);
    (support(center, yaw, 1.65, 0.), yaw)
}

pub(super) fn draw(g: &Game, i: usize, out: &mut Vec<Block>) {
    let p = &g.players[i];
    let Some(k) = index(&p.job) else { return };
    let age = if k == 0 {
        0
    } else {
        g.tick.saturating_sub(p.job_start)
    };
    let (a, yaw) = ghost(age);
    let (pitch, roll) = grade(a, yaw);
    let mut part = |x, y, z, w, h, d, color| {
        out.push(Block::part(
            a,
            Pos::new(x, y, z),
            Pos::new(w, h, d),
            color,
            yaw,
            pitch,
            roll,
        ))
    };
    part(0., 0.6, 0., 1.85, 0.53, 4.1, 0x00eaff);
    part(0., 1.09, -0.16, 1.55, 0.48, 2., 0x3256ae);
    part(0., 1.37, -0.16, 1.56, 0.09, 1.85, 0xadffff);
    part(0., 1.02, -1.9, 2., 0.1, 0.35, 0xff52ed);
    for side in [-1., 1.] {
        for axle in [-1.3, 1.3] {
            part(side * 0.92, 0.36, axle, 0.22, 0.7, 0.7, 0x183058);
        }
        part(side * 0.62, 0.7, 2.06, 0.48, 0.18, 0.08, 0xffffff);
        if age > 0 && age < COURSE[LAST].3 * HZ {
            let length = 1.6 + (age % 10) as f32 * 0.1;
            part(
                side * 0.7,
                0.52,
                -2. - length / 2.,
                0.14,
                0.12,
                length,
                0x74ffff,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Input;

    fn grid() -> Game {
        let pos = gate_pos(0);
        let mut g = Game {
            tick: 90,
            players: vec![Player {
                pos,
                hp: 100,
                job: "Lantern Drive".into(),
                goal: Some(lantern(0)),
                ..Default::default()
            }],
            cars: vec![Car {
                pos,
                yaw: std::f32::consts::PI,
                ..Default::default()
            }],
            ..Default::default()
        };
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].goal, Some(pos));
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, COURSE[0].0);
        act(&mut g, 0, 'e');
        assert_eq!(g.players[0].car, Some(0));
        g
    }

    #[test]
    fn launch_moves_driver_and_nonphysical_rival_on_one_clock() {
        let mut g = grid();
        let mut before = Vec::new();
        draw(&g, 0, &mut before);
        crate::advance(
            &mut g,
            &[Input {
                action: 'f',
                ..Default::default()
            }],
        );
        let start_tick = g.tick;
        assert_eq!(g.players[0].goal, Some(gate_pos(1)));
        for _ in 0..HZ {
            crate::advance(
                &mut g,
                &[Input {
                    forward: 1.,
                    ..Default::default()
                }],
            );
        }
        assert!(g.cars[0].pos.z < gate_pos(0).z);
        let mut after = Vec::new();
        draw(&g, 0, &mut after);
        assert!(before[0].pos.dist(after[0].pos) > 3.);
        assert_eq!(g.cars.len(), 1);
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job_start, start_tick);
        act(&mut g, 0, 'x');
        let mut cancelled = Vec::new();
        draw(&g, 0, &mut cancelled);
        assert!(cancelled.is_empty());
    }

    #[test]
    fn drive_garden_crescent_with_host_inputs_to_beat_cyan() {
        let mut g = grid();
        crate::advance(
            &mut g,
            &[Input {
                action: 'f',
                ..Default::default()
            }],
        );
        let mut cursor = 0;
        let route = road();
        for _ in 0..LIMIT {
            if g.players[0].job.is_empty() {
                break;
            }
            let car = &g.cars[0];
            let p = car.pos;
            while cursor + 1 < route.len() && p.dist(route[cursor + 1]) < p.dist(route[cursor]) {
                cursor += 1;
            }
            let angle = |look| {
                let next = route[cursor..]
                    .iter()
                    .find(|&&a| p.dist(a) >= look)
                    .unwrap_or(route.last().unwrap());
                let err = (next.x - p.x).atan2(next.z - p.z) - car.yaw;
                err.sin().atan2(err.cos())
            };
            let target = if angle(28.).abs() > 0.22 { 10. } else { 16. };
            let input = Input {
                turn: 2.4 * angle(10.),
                forward: target - car.speed,
                ..Default::default()
            };
            crate::advance(&mut g, &[input]);
        }
        assert_eq!(
            g.players[0].cash,
            550,
            "{:?} {} {:?}",
            g.players[0].pos,
            g.players[0].msg,
            g.changes.get(&split(0, LAST))
        );
        for k in 1..=LAST {
            assert!(g.changes.contains_key(&split(0, k)));
        }
    }

    fn visit(g: &mut Game, k: usize) {
        let a = gate_pos(k);
        g.players[0].pos = a;
        g.cars[0].pos = a;
        act(g, 0, '\0');
    }

    #[test]
    fn no_skips_or_finish_on_foot_or_at_buzzer() {
        let mut g = grid();
        visit(&mut g, 1);
        act(&mut g, 0, 'f');
        assert_eq!(g.players[0].job, COURSE[0].0);
        visit(&mut g, 0);
        act(&mut g, 0, 'f');
        g.tick += HZ;
        visit(&mut g, LAST);
        assert_eq!(g.players[0].goal, Some(gate_pos(1)));
        for k in 1..LAST {
            g.tick += 15 * HZ;
            visit(&mut g, k);
        }
        assert_eq!(g.players[0].goal, Some(gate_pos(LAST)));
        let mut walking = g.clone();
        walking.players[0].car = None;
        g.tick = g.players[0].job_start + LIMIT;
        for game in [&mut walking, &mut g] {
            visit(game, LAST);
            assert_eq!(game.players[0].goal, Some(gate_pos(0)));
            assert_eq!(game.players[0].cash, 0);
            assert!(!game.changes.contains_key(&split(0, LAST)));
        }
    }

    #[test]
    fn saved_splits_keep_fastest_per_gate_and_reward_beating_cyan() {
        let mut g = grid();
        for (pace, best, total) in [(18, 18, 400), (15, 15, 950), (17, 15, 1350)] {
            act(&mut g, 0, 'f');
            for (k, &(_, _, _, rival)) in COURSE.iter().enumerate().skip(1) {
                assert_eq!(g.players[0].goal, Some(gate_pos(k)));
                assert!(near(ghost(rival * HZ).0, gate_pos(k), 2.));
                g.tick += pace * HZ;
                visit(&mut g, k);
                if k == 4 {
                    g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
                }
                assert_eq!(g.changes[&split(0, k)], (best * HZ * k as u64) as i32);
                assert!(!g.changes.contains_key(&split(1, k)));
            }
            assert_eq!(g.players[0].cash, total);
            assert!(g.players[0].job.is_empty());
            start(&mut g, 0);
            assert!(prompt(&g, 0).contains("PB"));
            visit(&mut g, 0);
        }
        assert_eq!(g.players[0].score, 3);
    }
}
