//! Survey platform exits as well as the public footway. Platform surfaces
//! aren't ordinary sidewalk tiles, so follow the actual walk controller on
//! both wheel tracks rather than snapping the origin to the nearest pavement.
use super::*;

fn ground(x: f32, z: f32) -> Pos {
    Pos::new(x, world::height(x, z), z)
}

fn clear(a: Pos, b: Pos) -> bool {
    let length = a.dist(b);
    if length < 0.001 {
        return true;
    }
    let n = (length / 0.5).ceil() as usize;
    let dx = b.x - a.x;
    let dz = b.z - a.z;
    for side in [0., -0.6, 0.6] {
        let start = ground(a.x + side * dz / length, a.z - side * dx / length);
        let mut p = start;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let q = ground(start.x + dx * t, start.z + dz * t);
            if (q.y - p.y).abs() > p.dist(q) / 12. + 0.001 || world::inside(q) {
                return false;
            }
            for (from, to) in [(p, q), (q, p)] {
                let reached = world::walk(from, to.x - from.x, to.z - from.z, 0);
                if reached.dist(to) > 0.002 || (reached.y - to.y).abs() > 0.002 {
                    return false;
                }
            }
            p = q;
        }
    }
    true
}

#[test]
fn every_advertised_ridge_exit_supports_both_wheel_tracks() {
    let mut count = 0;
    for r in ROUTES.iter() {
        for s in &r.stops {
            assert!(routes::landing(s.p, s.yaw));
            let Some((x, walk)) = interchange(s.p) else {
                continue;
            };
            let exit = x + (s.p.x - x).signum() * 7.6;
            for z in [-6., 6.] {
                let p = ground(x, z);
                let a = ground(exit, z);
                let turn = if x == 480. { 72.4 } else { s.p.z };
                let b = ground(exit, turn);
                let c = ground(s.p.x, turn);
                assert!(
                    clear(p, a) && clear(a, b) && clear(b, c) && clear(c, s.p),
                    "{} {} {z}",
                    r.name,
                    s.name
                );
                let actual =
                    ((p.dist(a) + a.dist(b) + b.dist(c) + c.dist(s.p)) * 10.).ceil() as u64;
                let expected = if s.p.z * z > 0. { walk - 120 } else { walk };
                assert!(expected.abs_diff(actual) <= 1);
                count += 1;
            }
        }
    }
    assert_eq!(count, 30);
}
