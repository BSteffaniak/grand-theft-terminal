//! Replay the 200 m crossing without racing the process-wide terrain workers.
use super::{Job, MAX_WORKERS, SyncSender, sync_channel};
use crate::render::*;
use bmux_tui::{buffer::Buffer, frame::Frame};
use std::collections::BTreeMap;

thread_local! {
    pub(super) static QUEUE: RefCell<Option<SyncSender<Job>>> = const { RefCell::new(None) };
}

// target/speed/combined05/60/04-B/01-A/stderr, presentations 1147..=1206.
// (16,666 us preview, endpoint) in mm; x_mm=1999 throughout.
const Z: [(i32, i32); 30] = [
    (196507, 196559),
    (196612, 196666),
    (196722, 196778),
    (196836, 196894),
    (196955, 197015),
    (197078, 197140),
    (197205, 197270),
    (197337, 197404),
    (197474, 197543),
    (197613, 197682),
    (197751, 197819),
    (197887, 197954),
    (198020, 198087),
    (198152, 198217),
    (198281, 198345),
    (198409, 198472),
    (198534, 198596),
    (198657, 198718),
    (198778, 198838),
    (198896, 198955),
    (199013, 199071),
    (199128, 199185),
    (199241, 199297),
    (199351, 199406),
    (199460, 199514),
    (199567, 199620),
    (199672, 199724),
    (199775, 199826),
    (199877, 199927),
    (199976, 200025),
];

fn pose(z_mm: i32) -> Pos {
    let z = z_mm as f32 / 1000.;
    Pos::new(1.999, world::height(1.999, z), z)
}

fn paint(game: &mut Game, z_mm: i32, preview: bool) {
    game.players[0].pos = pose(z_mm);
    game.cars[2].pos = game.players[0].pos;
    // Keep the entire entering row in the chase lens, including both corners.
    let area = Rect::new(0, 0, 80, 16);
    let mut buffer = Buffer::empty(area);
    let mut frame = Frame::new(&mut buffer);
    let draw = if preview { draw_subframe } else { draw_mode };
    let misses = trace_terrain(|| {
        draw(
            &mut PaintCx::new(&mut frame),
            area,
            game,
            0,
            true,
            CameraMode::Chase,
            Look::default(),
        )
    });
    assert_eq!(
        (misses.near.total(), misses.far.total()),
        (0, 0),
        "tick {} preview={preview}",
        game.tick
    );
}

#[test]
fn sustained_200m_crossing_retries_and_promotes_exact_predictions() {
    let (tx, rx) = sync_channel(MAX_WORKERS);
    QUEUE.set(Some(tx));
    let mut game = crate::fresh(1);
    game.players[0].car = Some(2);
    game.players[0].yaw = 0.;
    game.cars[2].yaw = 0.;

    // Start warm at endpoint 582. Isolate edge requests from the current
    // window's fringe; only the entering row needs real near geometry.
    let mut pass = Pass {
        last_pose: Some((582, pose(196456))),
        ..Default::default()
    };
    pass.horizon.select((0, 4), std::iter::empty());
    for side in 0..4 {
        pass.horizon.current.as_ref().unwrap().side(side);
    }
    for x in -4..=4 {
        for z in 0..=8 {
            pass.tiles.entry(x, z).mesh = Some(Rc::new(Ground::new(Mesh::new())));
        }
    }
    let mut last = pass.last_pose;
    PASSES.set(vec![pass]);
    take_near_counts();
    horizon::take_stream_counts();
    let mut survey = None;
    let mut tickets = BTreeMap::new();
    let mut published: BTreeMap<_, Arc<Mesh>> = BTreeMap::new();
    let mut sides: Vec<Arc<super::Built>> = Vec::new();
    let mut jobs = Vec::new();
    for (i, (preview, endpoint)) in Z.into_iter().enumerate() {
        let tick = 583 + i as u64;
        game.tick = tick;
        // On the retry tick a split view has already spent one request.
        if tick == 586 {
            NEAR_BUDGET.set((tick, 1));
        }
        let budget = NEAR_BUDGET.get();
        paint(&mut game, preview, true);
        assert_eq!(NEAR_BUDGET.get(), budget);
        assert!(rx.try_recv().is_err());
        PASSES.with_borrow(|passes| {
            let p = &passes[0];
            assert_eq!(p.last_pose, last);
            if let Some(expected) = &survey {
                assert!(Rc::ptr_eq(p.horizon.ahead[0].as_ref().unwrap(), expected));
            }
        });

        paint(&mut game, endpoint, false);
        last = Some((tick, pose(endpoint)));
        let counts = take_near_counts();
        // First prediction at 585 fills all four queue slots with sides.
        // Drain without running: unfinished tickets must survive every paint.
        assert_eq!(counts.rejected, u64::from(tick == 585));
        let accepted = match tick {
            586 => 1,
            587..=590 => 2,
            _ => 0,
        };
        assert_eq!(counts.queued, accepted, "tick {tick}");
        assert_eq!(counts.ready, if tick == 612 { 9 } else { 0 });
        for job in rx.try_iter() {
            match &job {
                Job::Near { key, output } => {
                    if tick == 586 {
                        assert_eq!(*key, (0, 9));
                    }
                    assert!(tickets.insert(*key, output.clone()).is_none());
                }
                Job::Side { center, .. } => assert_eq!((tick, *center), (585, (0, 5))),
            }
            jobs.push(job);
        }
        PASSES.with_borrow(|passes| {
            let p = &passes[0];
            assert_eq!(p.last_pose, last);
            if tick < 585 {
                assert!(p.horizon.ahead[0].is_none());
                return;
            }
            let promoted = tick == 612;
            let selected = if promoted {
                &p.horizon.current
            } else {
                &p.horizon.ahead[0]
            }
            .as_ref()
            .unwrap();
            assert_eq!(selected.center, (0, 5));
            assert!(Rc::ptr_eq(
                selected,
                survey.get_or_insert_with(|| selected.clone())
            ));
            if promoted {
                for (side, built) in selected.sides.iter().zip(&sides) {
                    assert!(Arc::ptr_eq(side.resolved.get().unwrap(), built));
                }
            }
            for (&(x, z), weak) in &tickets {
                let entry = p.tiles.0[NearTiles::index(x, z)].as_ref().unwrap();
                assert_eq!(entry.key, (x, z));
                if promoted {
                    assert!(entry.pending.is_none());
                    assert!(std::ptr::eq(
                        entry.mesh.as_ref().unwrap().source(),
                        published[&(x, z)].as_ref()
                    ));
                } else {
                    assert!(weak.ptr_eq(&Arc::downgrade(entry.pending.as_ref().unwrap())));
                }
            }
        });
        if tick == 611 {
            assert_eq!(
                tickets.keys().copied().collect::<Vec<_>>(),
                (-4..=4).map(|x| (x, 9)).collect::<Vec<_>>()
            );
            assert_eq!(jobs.len(), 13);
            for job in jobs.drain(..) {
                job.run();
            }
            // Keep the published allocations, not their tickets, for exact
            // identity checks after the last preview and promotion.
            for (&key, weak) in &tickets {
                published.insert(key, weak.upgrade().unwrap().get().unwrap().clone());
            }
            for side in &survey.as_ref().unwrap().sides {
                let ticket = side.pending.borrow();
                sides.push(ticket.as_ref().unwrap().get().unwrap().clone());
            }
        }
    }
    assert_eq!(horizon::take_stream_counts(), [4, 4, 0, 0]);
    drop(PASSES.take());
    drop(QUEUE.take());
}
