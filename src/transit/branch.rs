//! Copperhead: industrial tramway under the Quay bypass. The shunter is
//! world equipment, not a scheduled service: no reserved train or seat IDs.
use super::alignment::{FLOOR, Frame, GAUGE, HEAD, RADIUS};
use super::{Block, GOLD, Game, IRON, Input, LIGHT, Pos};
use std::f32::consts::{FRAC_PI_2, TAU};

const DRIVER: &str = "service/copperhead/driver";
const DISTANCE: &str = "service/copperhead/mm";
const SPEED: &str = "service/copperhead/mm-per-tick";
const LIMIT: i32 = 300; // 9 m/s at 30 Hz
const BRAKE: i32 = 5;
const BEND: f32 = 40.;
const ENTRY: f32 = 100.;
const MID: f32 = ENTRY + BEND * FRAC_PI_2;
const EXIT: f32 = MID + BEND * FRAC_PI_2;
const END: f32 = EXIT + 58.;
const STOP: i32 = (END * 1000.) as i32;
const APRON: f32 = 12.;
const WIDTH: f32 = 1.8;
const COPPER: u32 = 0xd55229;
const TEAL: u32 = 0x167875;

// Equal and opposite quarter circles. Reflect about (4670,100) so the
// expanding road embankments stay clear of both the cab and trailing wagon.
fn track(s: f32) -> Frame {
    let (x, z, yaw) = if s < ENTRY {
        (4810. - s, 60., -FRAC_PI_2)
    } else if s > EXIT {
        (4630. - (s - EXIT), 140., -FRAC_PI_2)
    } else {
        let a = (s - MID).abs() / BEND;
        let (sin, cos) = a.sin_cos();
        let side = if s < MID { 1. } else { -1. };
        (
            4670. + side * BEND * (1. - cos),
            100. - side * BEND * sin,
            -a,
        )
    };
    Frame {
        origin: Pos::new(x, HEAD, z),
        yaw,
        pitch: 0.,
    }
}

/// Absolute rail head on the ballast footprint only. Layer choice belongs
/// to the caller: the road above the reverse curve has the same X/Z.
pub fn deck(p: Pos) -> Option<f32> {
    if !(60. - WIDTH..=140. + WIDTH).contains(&p.z)
        || !(4572. - APRON..=4810. + APRON).contains(&p.x)
    {
        return None;
    }
    let offset = if p.x >= 4710. {
        p.z - 60.
    } else if p.x <= 4630. {
        p.z - 140.
    } else {
        let cx = if p.z < 100. { 4710. } else { 4630. };
        (p.x - cx).hypot(p.z - 100.) - BEND
    };
    (offset.abs() <= WIDTH).then_some(HEAD)
}

fn distance(g: &Game) -> i32 {
    g.changes.get(DISTANCE).copied().unwrap_or(0).clamp(0, STOP)
}
fn speed(g: &Game) -> i32 {
    g.changes
        .get(SPEED)
        .copied()
        .unwrap_or(0)
        .clamp(-LIMIT, LIMIT)
}
fn cab(s: f32) -> Pos {
    track(s).world(Pos::new(0., FLOOR, 0.))
}

// Respawn or transfer out of the cab releases the lock, even if the old
// driver no longer gets a ride callback. Never pull them back from elsewhere.
fn driver(g: &Game) -> Option<usize> {
    let i = usize::try_from(*g.changes.get(DRIVER)?).ok()?;
    let p = g.players.get(i)?;
    let seat = cab(distance(g) as f32 / 1000.);
    (p.train.is_none()
        && p.car.is_none()
        && p.pos.dist(seat) < 0.3
        && (p.pos.y - seat.y).abs() < 0.3)
        .then_some(i)
}
fn nearby(g: &Game, i: usize) -> bool {
    let Some(p) = g.players.get(i) else {
        return false;
    };
    p.car.is_none()
        && p.train.is_none()
        && !p.perched
        && !p.gait.airborne
        && p.pos.y.abs() < 0.4
        && deck_near_cab(g, p.pos)
}
fn deck_near_cab(g: &Game, p: Pos) -> bool {
    let local = track(distance(g) as f32 / 1000.).local(p);
    local.x.abs() <= 3. && local.z.abs() <= 1.8
}

pub fn prompt(g: &Game, i: usize) -> Option<String> {
    if driver(g) == Some(i) {
        let v = speed(g);
        let action = if v == 0 { "E leave" } else { "Space brake" };
        let d = distance(g);
        return Some(format!(
            "Copperhead · {:.1} km/h · Depot {} m / Mill {} m · W/S drive · {action}",
            v as f32 * 0.108,
            d / 1000,
            (STOP - d) / 1000
        ));
    }
    nearby(g, i).then(|| {
        if driver(g).is_some() {
            "Copperhead · cab occupied".into()
        } else {
            "E drive Copperhead · freight tram".into()
        }
    })
}

pub fn ride(g: &mut Game, i: usize, input: Input) -> bool {
    let owner = driver(g);
    let d = distance(g);
    let s = d as f32 / 1000.;
    if owner != Some(i) {
        if input.action != 'e' || !nearby(g, i) {
            return false;
        }
        if owner.is_none() {
            g.changes.insert(DRIVER.into(), i as i32);
            g.changes.remove(SPEED);
            let p = &mut g.players[i];
            p.pos = cab(s);
            p.yaw = track(s).yaw.rem_euclid(TAU);
            p.drift = [0.; 2];
        }
        return true;
    }
    let v = speed(g);
    if input.action == 'e' && v == 0 {
        g.changes.remove(DRIVER);
        g.changes.remove(SPEED);
        g.players[i].pos = track(s).world(Pos::new(-2.4, -HEAD, 0.));
        return true;
    }
    // Signed fixed-point motion persists across snapshots. Neutral rolls
    // down gradually; braking or reversing cuts power before changing sign.
    let demand = (input.forward.clamp(-1., 1.) * LIMIT as f32).round() as i32;
    let braking = input.handbrake || input.action == 'e' || demand * v < 0;
    let (target, rate) = if braking {
        (0, BRAKE)
    } else if demand == 0 {
        (0, 1)
    } else {
        (demand, 2)
    };
    let mut next_v = v + (target - v).clamp(-rate, rate);
    // Terminal protection applies the service brake before the buffer stop.
    let remaining = if next_v > 0 { STOP - d } else { d };
    if next_v * next_v > 2 * BRAKE * remaining {
        next_v = next_v.signum() * ((2 * BRAKE * remaining) as f32).sqrt() as i32;
    }
    let next = (d + next_v).clamp(0, STOP);
    if next == 0 || next == STOP {
        next_v = 0;
    }
    *g.changes.entry(DISTANCE.into()).or_default() = next;
    *g.changes.entry(SPEED.into()).or_default() = next_v;
    let at = next as f32 / 1000.;
    let p = &mut g.players[i];
    p.pos = cab(at);
    p.yaw = (p.yaw + track(at).yaw - track(s).yaw).rem_euclid(TAU);
    true
}

fn rails(eye: Pos, out: &mut Vec<Block>) {
    let mut s = -APRON;
    while s < END + APRON {
        let a = track(s);
        let near = eye.dist(a.origin) < 72.;
        let step = if (ENTRY..EXIT).contains(&s) { 2. } else { 8. };
        let end = (s + step).min(if s < ENTRY {
            ENTRY
        } else if s < EXIT {
            EXIT
        } else {
            END + APRON
        });
        let b = track(end);
        if eye.dist(a.origin) < 250. {
            for side in [-1., 0., 1.] {
                let (w, h, y, color) = if side == 0. {
                    (2. * WIDTH, 0.18, -0.17, 0x685958)
                } else {
                    (0.11, 0.1, -0.05, 0xb5c6cc)
                };
                let offset = Pos::new(side * GAUGE / 2., y, 0.);
                let (p, q) = (a.world(offset), b.world(offset));
                out.push(Frame::between(p, q).part(
                    Pos::default(),
                    Pos::new(w, h, p.dist(q) + w * 0.06),
                    color,
                ));
            }
            if near {
                for k in s.ceil() as i32..end.ceil() as i32 {
                    out.push(track(k as f32).part(
                        Pos::new(0., -0.086, 0.),
                        Pos::new(2.5, 0.06, 0.24),
                        0x473732,
                    ));
                }
            }
        }
        s = end;
    }
}

fn depot(out: &mut Vec<Block>) {
    // Orange portal crane with a suspended spreader over the loading lane.
    let frame = track(0.);
    let mut add =
        |x, y, z, w, h, d, c| out.push(frame.part(Pos::new(x, y, z), Pos::new(w, h, d), c));
    for z in [-9., 6.] {
        for x in [-4., 8.] {
            add(x, 3., z, 0.55, 6.2, 0.55, COPPER);
            add(x, 0.48, z, 1., 1., 1., IRON);
        }
        add(2., 6., z, 13., 0.65, 0.7, COPPER);
        add(2., 6.4, z, 13., 0.15, 0.8, GOLD);
    }
    for x in [4., 6.] {
        add(x, 6.65, -1.5, 0.32, 0.45, 16., IRON);
        add(x, 5., 0., 0.07, 3., 0.07, IRON);
    }
    add(5., 3.5, 0., 2.6, 0.28, 5., GOLD);
    for (z, c) in [(-5., TEAL), (1., 0x934034), (8., TEAL)] {
        add(5., 1.15, z, 2.5, 2.5, 5.8, c);
        for x in [3.73, 6.27] {
            for k in -3..=3 {
                add(x, 1.15, z + k as f32 * 0.85, 0.07, 2.5, 0.09, IRON);
            }
        }
    }
    add(-2.7, -0.07, -1.5, 1.6, 0.14, 13., 0x978c79);
    add(-1.96, 0., -1.5, 0.14, 0.02, 13., GOLD);
}

fn consist(s: f32, out: &mut Vec<Block>) {
    for (center, load) in [(s, false), (s - 6.6, true)] {
        let body = track(center);
        let mut add =
            |x, y, z, w, h, d, c| out.push(body.part(Pos::new(x, y, z), Pos::new(w, h, d), c));
        add(0., FLOOR - 0.15, 0., 2.55, 0.3, 6., IRON);
        add(0., FLOOR - 0.04, 0., 2.6, 0.08, 6., GOLD);
        if load {
            add(0., 1.95, 0., 2.35, 2., 5.6, TEAL);
            for x in [-1.18, 1.18] {
                for k in -4..=4 {
                    add(x, 1.95, k as f32 * 0.65, 0.06, 2., 0.1, 0x21545d);
                }
            }
        } else {
            add(0., 1.36, 1.96, 1.82, 0.88, 1.9, COPPER);
            add(0., 1.36, 2.92, 1.1, 0.59, 0.06, IRON);
            add(0., 1.22, -2., 2., 0.6, 1.74, COPPER);
            add(0., 3.28, 0., 2.6, 0.16, 2.2, COPPER);
            add(0., 3.46, 0., 0.28, 0.22, 0.28, GOLD);
            add(0., 0.61, -3.28, 0.35, 0.22, 0.8, IRON);
            for x in [-1.1, 1.1] {
                for z in [-0.96, 0.96] {
                    add(x, 2.06, z, 0.11, 2.3, 0.11, IRON);
                }
                add(x, 1.32, 2.91, 0.23, 0.24, 0.14, LIGHT);
            }
        }
        for axle in [center - 1.9, center + 1.9] {
            let f = track(axle);
            for x in [-GAUGE / 2., GAUGE / 2.] {
                let mut wheel = f.part(
                    Pos::new(x, RADIUS, 0.),
                    Pos::new(0.19, 2. * RADIUS, 2. * RADIUS),
                    IRON,
                );
                wheel.wheel = true;
                out.push(wheel);
            }
        }
    }
}

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let Some(p) = g.players.get(seat) else { return };
    let eye = p.pos;
    if !(4300.0..=5090.).contains(&eye.x) || !(-210.0..=410.).contains(&eye.z) {
        return;
    }
    rails(eye, out);
    if eye.dist(track(0.).origin) < 260. {
        depot(out);
    }
    for s in [-11., END + 5.] {
        let f = track(s);
        if eye.dist(f.origin) < 260. {
            out.push(f.part(Pos::new(0., 0.56, 0.), Pos::new(2.8, 0.42, 0.4), COPPER));
            for x in [-1., 1.] {
                out.push(f.part(Pos::new(x, 0.42, 0.), Pos::new(0.25, 0.94, 0.45), GOLD));
            }
        }
    }
    let s = distance(g) as f32 / 1000.;
    if eye.dist(track(s).origin) < 260. {
        consist(s, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn yard() -> Game {
        let mut g = Game::default();
        g.players.resize(2, Default::default());
        for p in &mut g.players {
            p.pos = Pos::new(4810., 0., 57.6);
        }
        g
    }
    fn enter() -> Input {
        Input {
            action: 'e',
            ..Default::default()
        }
    }

    #[test]
    fn rail_contact_follows_both_curves_not_the_overpass() {
        for n in -12..=295 {
            let f = track(n as f32);
            for x in [-1.7, 0., 1.7] {
                assert_eq!(deck(f.world(Pos::new(x, 12., 0.))), Some(HEAD));
            }
            for x in [-1.9, 1.9] {
                assert_eq!(deck(f.world(Pos::new(x, 0., 0.))), None);
            }
        }
        assert_eq!(deck(track(-13.).origin), None);
        assert_eq!(deck(track(END + 13.).origin), None);
        assert_eq!(deck(Pos::new(4680., 0., 100.)), None);
    }

    #[test]
    fn sole_operator_can_brake_park_and_hand_over() {
        let mut g = yard();
        assert!(prompt(&g, 0).unwrap().contains("E drive"));
        assert!(ride(&mut g, 0, enter()));
        assert!(ride(&mut g, 1, enter()));
        assert_eq!(driver(&g), Some(0));
        assert_eq!(g.players[0].train, None);
        for _ in 0..100 {
            ride(
                &mut g,
                0,
                Input {
                    forward: 1.,
                    ..Default::default()
                },
            );
        }
        assert!(distance(&g) > 0);
        ride(&mut g, 0, enter());
        assert_eq!(driver(&g), Some(0));
        for _ in 0..60 {
            ride(
                &mut g,
                0,
                Input {
                    handbrake: true,
                    ..Default::default()
                },
            );
        }
        let parked = distance(&g);
        assert_eq!(speed(&g), 0);
        ride(&mut g, 0, enter());
        assert_eq!(driver(&g), None);
        g.players[1].pos = g.players[0].pos;
        assert!(ride(&mut g, 1, enter()));
        assert_eq!(driver(&g), Some(1));
        assert_eq!(distance(&g), parked);
    }

    #[test]
    fn both_buffers_stop_power_and_the_wagon_follows_the_bend() {
        let mut g = yard();
        ride(&mut g, 0, enter());
        for (forward, end) in [(1., STOP), (-1., 0)] {
            let mut curved = false;
            for _ in 0..1200 {
                let last = g.players[0].pos;
                assert!(ride(
                    &mut g,
                    0,
                    Input {
                        forward,
                        ..Default::default()
                    }
                ));
                assert!(last.dist(g.players[0].pos) < 0.302);
                if (distance(&g) as f32 / 1000. - MID).abs() < 0.16 {
                    curved = true;
                    assert!(g.players[0].yaw.cos() > 0.99);
                    let mut out = Vec::new();
                    blocks(&g, 0, &mut out);
                    let wheels: Vec<_> = out.iter().filter(|b| b.wheel).collect();
                    assert_eq!(wheels.len(), 8);
                    assert!(wheels.iter().all(|b| deck(b.pos) == Some(HEAD)));
                }
            }
            assert!(curved);
            assert_eq!(distance(&g), end);
            assert_eq!(speed(&g), 0);
        }
    }
}
