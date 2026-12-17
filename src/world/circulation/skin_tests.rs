use super::*;
use crate::world::interiors::Collection;

fn sample(seed: u32) -> House {
    House {
        sx: 1.,
        sz: 1.,
        yaw: 0.71,
        c: Pos::new(83., 7., 173.),
        floors: 6,
        seed,
    }
}

#[test]
fn relief_fits_wall_allowance_even_at_rotated_corners() {
    let mut seen = Vec::new();
    for seed in 0..32 {
        let h = sample(seed);
        let plan = h.layout();
        let Rect(sx, sz, sw, sd) = plan.stair.unwrap();
        let Rect(lx, lz, lw, ld) = plan.lift.unwrap();
        for f in [0, h.floors - 1] {
            let mut blocks = Vec::new();
            let y = h.y(f);
            enclosures(h, h.point(0., y, 0.), &mut blocks);
            assert!(!blocks.is_empty() && blocks.len() <= 60);
            let mut stair = Vec::new();
            let mut lift = Vec::new();
            for b in blocks {
                assert_eq!(b.yaw, h.yaw);
                let (x, z) = h.metric(b.pos);
                let size = b.size;
                let (sp, cp) = b.pitch.sin_cos();
                let (sr, cr) = b.roll.sin_cos();
                let dx = (cr * size.x + sr.abs() * size.y) / 2.;
                let dz = (cp * size.z + sp.abs() * size.y) / 2.;
                let dy = (cp * cr * size.y + sp.abs() * size.z + sr.abs() * size.x) / 2.;
                let up = b.pos.y - y;
                assert!(up - dy > 0. && up + dy < h.rise(f) - 0.18);
                let geometry = (size, b.pitch, b.roll);
                if (x - sx).abs() < sw {
                    assert!(((x - sx).abs() - sw / 2.).abs() + dx < 0.10);
                    assert!((z - sz).abs() + dz < sd / 2.);
                    stair.push(geometry);
                } else {
                    let side = ((x - lx).abs() - lw / 2.).abs() + dx < 0.10
                        && (z - lz).abs() + dz < ld / 2.;
                    let back =
                        (z - lz - ld / 2.).abs() + dz < 0.10 && (x - lx).abs() + dx < lw / 2.;
                    if !side && !back {
                        assert!((z - lz + ld / 2.).abs() + dz < 0.10);
                        assert!((x - lx).abs() - dx > 1.28 && (x - lx).abs() + dx < lw / 2.);
                        assert!(up + dy < 2.03);
                        assert!(x < lx || up + dy < 1. || up - dy > 1.41);
                    }
                    lift.push(geometry);
                }
            }
            assert!(!stair.is_empty() && !lift.is_empty());
            let c = Collection::at(h);
            if !seen.iter().any(|(other, _, _)| *other == c) {
                for (_, a, b) in &seen {
                    assert_ne!(a, &stair);
                    assert_ne!(b, &lift);
                }
                seen.push((c, stair, lift));
            }
        }
    }
    assert_eq!(seen.len(), 4);
}

#[test]
fn no_remote_historic_landmark_or_roof_skins() {
    let h = sample(13);
    let mut out = Vec::new();
    for excluded in [House { yaw: 0., ..h }, House { floors: 1, ..h }, sites()[0]] {
        enclosures(excluded, excluded.c, &mut out);
    }
    enclosures(h, h.point(0., h.y(h.floors), 0.), &mut out);
    enclosures(h, h.point(0., h.y(0), 40.), &mut out);
    assert!(out.is_empty());
}
