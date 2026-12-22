//! Differential v9 tests, plus opt-in same-process CPU comparison.
use super::*;

#[test]
fn shared_views_match_single_mask_bytes() -> io::Result<()> {
    let mut game = Game {
        players: vec![Default::default(); 16],
        cars: vec![Car::default(); 16],
        ..Default::default()
    };
    for i in 0..16 {
        let x = i * 500;
        game.players[i].pos.x = x as f32;
        game.players[i].perched = i % 2 == 0;
        game.cars[i].pos.x = x as f32;
        game.cars[i].speed = i as f32;
        for key in [
            format!("light/{x}/0/1/0"),
            format!("service/wheels/{i}"),
            format!("service/stripe/{i}"),
            format!("service/rec/{i}/1"),
            format!("flight:{i}:speed"),
            format!("jobs:{i}:private"),
        ] {
            game.changes.insert(key, -(i as i32));
        }
    }
    for key in ["service/a\"\n", "service/b\\", "service/終"] {
        game.changes.insert(key.into(), i32::MIN);
    }
    let p = Publication::new(&game)?;
    let mut frames = shared::Frames::new(&p);
    for seats in (0..16)
        .map(|i| vec![i])
        .chain([vec![], vec![15, 0], vec![1, 8], vec![0]])
    {
        let expected = p.encode(Some(&p.mask(&seats)))?;
        assert_eq!(frames.get(&seats)?, expected);
    }
    Ok(())
}

#[test]
fn oversized_union_does_not_reject_a_small_view() -> io::Result<()> {
    let mut game = Game::default();
    // Distinct accepted site keys with very long leading zeros.
    for x in [0, 500] {
        game.changes
            .insert(format!("light/{}{x}/0/1/0", "0".repeat(SNAPSHOT / 2)), 1);
    }
    let p = Publication::new(&game)?;
    assert_eq!(p.world.len(), 2);
    assert!(shared::Shared::new(&p).is_none());
    assert!(p.encode(None).is_err());
    p.encode(Some(&p.mask(&[])))?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn cpu() -> u64 {
    unsafe extern "C" {
        fn clock_gettime_nsec_np(id: std::ffi::c_uint) -> u64;
    }
    // SAFETY: Darwin's scalar-only CLOCK_THREAD_CPUTIME_ID, as in tour_cpu.
    unsafe { clock_gettime_nsec_np(16) }
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "release CPU benchmark; run serially"]
fn publication_cpu() -> io::Result<()> {
    use std::hint::black_box;
    for (n, dispersed) in [(4, true), (100, false), (100, true)] {
        let mut game = population::population(n, dispersed);
        let mut inputs = vec![
            Input {
                turn: 0.5,
                ..Default::default()
            };
            n
        ];
        if dispersed {
            inputs[1].forward = 1.;
        }
        for _ in 0..60 {
            crate::advance(&mut game, &inputs);
        }
        let p = Publication::new(&game)?;
        let mut frames = shared::Frames::new(&p);
        let mut masks = std::collections::BTreeSet::new();
        let mut bytes = 0;
        for i in 0..n {
            let mask = p.mask(&[i]);
            let expected = p.encode(Some(&mask))?;
            assert_eq!(frames.get(&[i])?, expected);
            if masks.insert(mask) {
                bytes += expected.len();
            }
        }
        eprintln!(
            "n={n} dispersed={dispersed} masks={} world={} bytes={bytes}",
            masks.len(),
            p.world.len()
        );
        drop(frames);
        for private in [false, true] {
            let run = |optimized: bool| -> io::Result<()> {
                let p = Publication::new(black_box(&game))?;
                let mut frames = shared::Frames::new(&p);
                let mut old = BTreeMap::new();
                for i in 0..n {
                    let public = if optimized {
                        frames.get(&[i])?
                    } else {
                        match old.entry(p.mask(&[i])) {
                            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                            std::collections::btree_map::Entry::Vacant(entry) => {
                                let public = p.encode(Some(entry.key()))?;
                                entry.insert(public)
                            }
                        }
                        .clone()
                    };
                    if private {
                        black_box(observation(&game, &[i], public)?);
                    } else {
                        black_box(public);
                    }
                }
                Ok(())
            };
            let mut results = [Vec::new(), Vec::new()];
            for round in 0..110 {
                for index in [round % 2, 1 - round % 2] {
                    let start = cpu();
                    run(index == 1)?;
                    let elapsed = cpu() - start;
                    if round >= 10 {
                        results[index].push(elapsed);
                    }
                }
            }
            for (name, mut ns) in ["reference", "shared"].into_iter().zip(results) {
                ns.sort_unstable();
                eprintln!(
                    "{name} private={private} CPU p50/p95 ns={}/{}",
                    ns[49], ns[94]
                );
            }
        }
    }
    Ok(())
}
