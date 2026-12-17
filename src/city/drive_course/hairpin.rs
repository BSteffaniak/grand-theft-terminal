use super::*;

#[test]
fn wet_downhill_east_hairpin() {
    let roads: std::collections::BTreeMap<_, _> = world::port_routes().collect();
    // Descend the last 48 m of the summit ramp, double back toward the bore.
    let path: Vec<_> = roads["Stonecut summit"][120..144]
        .iter()
        .chain(roads["East hairpin"].iter().rev())
        .chain(roads["Stonecut tunnel"][134..144].iter().rev())
        .copied()
        .collect();
    let mut g = course(path[0], PI / 2., 10., 12000);
    let mut apex = false;
    for _ in 0..750 {
        let c = &g.cars[0];
        let p = c.pos;
        let i = (0..path.len())
            .min_by(|&a, &b| p.dist(path[a]).total_cmp(&p.dist(path[b])))
            .unwrap();
        assert!(p.dist(path[i]) < 3., "off line at stake {i}: {p:?}");
        if p.dist(roads["East hairpin"][10]) < 3. {
            assert!(env::wet(g.tick, p.x, p.z) > 0.9 && !env::covered(p));
            assert!(p.y < path[0].y - 3.);
            apex = true;
        }
        if p.dist(*path.last().unwrap()) < 3. {
            assert!(apex && c.yaw.sin() < -0.95 && c.speed > 4.);
            return;
        }
        let aim = path[(i + 3).min(path.len() - 1)];
        let error = (aim.x - p.x).atan2(aim.z - p.z) - c.yaw;
        let target = if !(12..=44).contains(&i) { 9. } else { 5.5 };
        let cmd = Input {
            turn: (error.sin() * 2.5).clamp(-1., 1.),
            forward: (target - c.speed).clamp(-1., 1.),
            ..Default::default()
        };
        drive(&mut g, cmd);
    }
    panic!("missed hairpin exit: {:?}", g.cars[0].pos);
}
