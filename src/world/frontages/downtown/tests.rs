use super::*;

fn lot(w: f32, d: f32) -> House {
    House {
        sx: w / 24.,
        sz: d / 18.,
        c: Pos::new(-260., 11., 100.),
        yaw: 0.77,
        seed: 2,
        floors: 18,
    }
}

fn pieces(h: House, order: u32, range: f32) -> Vec<Block> {
    let mut out = Vec::new();
    let eye = h.point(h.w() * 0.5, h.y(0) + 1.7, -h.d() * 0.5 - range);
    Street {
        h,
        family: Family::Shop,
        style: h.style(),
        key: order << 12,
        range,
        out: &mut out,
    }
    .street_wall(eye, -0.12 * h.w());
    out
}

#[test]
fn infill_clearance_includes_the_alley_and_whole_rotated_approach() {
    for h in [lot(19., 17.), lot(36., 28.)] {
        for order in 0..4 {
            let parts = pieces(h, order, 2.);
            assert!(parts.iter().any(|b| b.shape == Shape::Drum));
            assert!(parts.iter().any(|b| b.color == 0xffedba));
            assert!(parts.len() <= 96, "{}", parts.len());
            for b in parts {
                let (x, z) = h.metric(b.pos);
                let (s, c) = b.roll.sin_cos();
                let (p, q) = b.pitch.sin_cos();
                let width = c.abs() * b.size.x + s.abs() * b.size.y;
                let height = s.abs() * b.size.x + c.abs() * b.size.y;
                let low = b.pos.y - 0.5 * (height * q.abs() + b.size.z * p.abs());
                let depth = b.size.z * q.abs() + height * p.abs();
                assert!(b.size.x > 0. && b.size.y > 0. && b.size.z > 0.);
                assert!(z + depth * 0.5 < h.d() * 0.5, "rear: {b:?}");
                assert!(z - depth * 0.5 > -h.d() * 0.5 - 2.1);
                assert!(x.abs() + width * 0.5 < h.w() * 0.5 + 0.5);
                assert!(
                    low >= h.y(0) + 2.55 || (x + 0.12 * h.w()).abs() - width * 0.5 >= 1.199,
                    "door: {b:?}"
                );
            }
        }
    }
}

#[test]
fn crowns_survive_both_handoffs_with_bounded_proxy_cost() {
    let h = lot(36., 28.);
    let mut profiles = std::collections::HashSet::new();
    for order in 0..4 {
        let sky = pieces(h, order, 240.);
        assert!(sky.len() <= 8);
        assert_eq!(sky[0].size, Pos::new(h.w(), h.y(h.floors) - h.y(0), h.d()));
        assert!(
            sky.iter()
                .any(|b| b.shape != Shape::Box && b.pos.y > h.y(h.floors))
        );
        assert!(
            profiles.insert(
                sky[1..]
                    .iter()
                    .map(|b| (b.shape as u8, b.size.x.to_bits(), b.size.y.to_bits()))
                    .collect::<Vec<_>>()
            )
        );
        for (range, limit) in [
            (2., 96),
            (37.99, 96),
            (38., 32),
            (75., 32),
            (109., 16),
            (111., 16),
            (185., 16),
        ] {
            let parts = pieces(h, order, range);
            assert!(parts.len() <= limit, "{order} {range}: {}", parts.len());
            let start = usize::from(range >= crate::world::infill::SHELL);
            for (a, b) in parts[start..start + sky.len() - 1].iter().zip(&sky[1..]) {
                assert_eq!(
                    (a.pos, a.size, a.shape, a.yaw),
                    (b.pos, b.size, b.shape, b.yaw)
                );
            }
        }
    }
}

#[test]
fn enamel_words_fit_the_marquee() {
    let h = lot(19., 17.);
    for word in ["SHOP", "TEA", "CAFE", "BAKE", "FOOD"] {
        let mut out = Vec::new();
        Street {
            h,
            family: Family::Shop,
            style: h.style(),
            key: 0,
            range: 2.,
            out: &mut out,
        }
        .lettering(word, 0., 3., -10.);
        assert!((9..=18).contains(&out.len()));
        for b in out {
            let (x, _) = h.metric(b.pos);
            let (s, c) = b.roll.sin_cos();
            assert!(x.abs() + 0.5 * (c * b.size.x + s.abs() * b.size.y) < 2.25);
            assert!((b.pos.y - 3.).abs() + 0.5 * (c * b.size.y + s.abs() * b.size.x) < 0.57);
        }
    }
}
