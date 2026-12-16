//! Survey the connected component of the entrance, not just empty patches
//! beside furniture. Cardinal steps are shorter than a player's diameter.
use super::*;

#[test]
fn fixture_approaches() {
    let mut checked = 0;
    let mut failed = std::collections::BTreeMap::new();
    for h in (-62..62).flat_map(|i| (-50..50).flat_map(move |j| settlement::lots(i, j))) {
        if !h.modern() || h.landmark().is_some() {
            continue;
        }
        let l = h.layout();
        for f in 0..h.floors {
            let step = 0.1;
            let cols = (h.w() / step).ceil() as usize + 2;
            let rows = (h.d() / step).ceil() as usize + 2;
            let mut map = vec![0u8; cols * rows];
            let x0 = -h.w() / 2.;
            let z0 = -h.d() / 2.;
            let index = |x: f32, z: f32| {
                ((z - z0) / step).round() as usize * cols + ((x - x0) / step).round() as usize
            };
            let point = |i: usize| (x0 + (i % cols) as f32 * step, z0 + (i / cols) as f32 * step);
            let mut fixtures = Vec::new();
            let mut mark = |Rect(x, z, w, d): Rect, r: f32| {
                let a = index(x - w / 2. - r, z - d / 2. - r);
                let b = index(x + w / 2. + r, z + d / 2. + r);
                for j in a / cols..=b / cols {
                    for i in a % cols..=b % cols {
                        let k = j * cols + i;
                        let (u, v) = point(k);
                        if (x - u).abs() < w * 0.5 + r && (z - v).abs() < d * 0.5 + r {
                            map[k] = 1;
                        }
                    }
                }
            };
            for core in [l.stair, l.lift, l.second].into_iter().flatten() {
                mark(core, R + 0.1);
            }
            visit(*h, f, |p| {
                if p.solid {
                    mark(p.rect, R);
                }
                if let Some(kind) = p.usage {
                    fixtures.push((kind, p.rect));
                }
            });
            let mut stack = vec![index(l.service.0, l.service.1)];
            let plate = h.plate(f);
            while let Some(i) = stack.pop() {
                let (x, z) = point(i);
                if map[i] != 0 || !plate.encloses(x, z, R + 0.1) {
                    continue;
                }
                map[i] = 2;
                stack.extend([i - 1, i + 1, i - cols, i + cols]);
            }
            for (usage, rect @ Rect(x, z, w, d)) in fixtures {
                checked += 1;
                let a = index(x - w * 0.5 - 0.6, z - d * 0.5 - 0.6);
                let b = index(x + w * 0.5 + 0.6, z + d * 0.5 + 0.6);
                let reachable = (a / cols..=b / cols).any(|j| {
                    (a % cols..=b % cols).any(|i| {
                        let k = j * cols + i;
                        if map[k] != 2 {
                            return false;
                        }
                        let (u, v) = point(k);
                        let front = (u - x).abs() <= w / 2. && (v - z).abs() <= d / 2. + 0.63;
                        let side = (v - z).abs() <= d / 2. && (u - x).abs() <= w / 2. + 0.63;
                        match usage {
                            Usage::Counter | Usage::Stove | Usage::Fridge => front,
                            Usage::Shelf | Usage::Exam => side,
                            _ => side || front,
                        }
                    })
                });
                if !reachable {
                    let n = failed
                        .entry(format!("{} {usage:?}", h.purpose(f)))
                        .or_insert(0);
                    if *n == 0 {
                        eprintln!("{} {usage:?} {h:?} {f} {rect:?}", h.purpose(f));
                    }
                    *n += 1;
                }
            }
        }
    }
    eprintln!("{checked} approaches");
    assert!(checked > 0);
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
fn serve_at_the_till_beyond_the_foyer() {
    let h = House {
        c: Pos::new(-260., 0., 100.),
        sx: 1.1,
        sz: 1.,
        floors: 2,
        yaw: 0.7,
        seed: 132,
    };
    let mut tills = 0;
    visit(h, 0, |item| {
        if item.usage != Some(Usage::Counter) {
            return;
        }
        tills += 1;
        let Rect(x, z, _, d) = item.rect;
        let stand = z - d * 0.5 - 0.55;
        let p = h.point(x, h.c.y, stand);
        assert!(support(h, p, 0).is_some());
        assert!((x - h.layout().entry).abs() > 1.45);
        assert!(matches!(
            circulation::action_at(h, p, 0),
            Some(Action::Counter("Fresh fruit", ..))
        ));
        assert!(!at_counter(h, x, stand - 0.9));
    });
    assert_eq!(tills, 1);
}
