use super::*;
use crate::client::{Game, Size, Snapshot, View};
use std::time::Duration;
const LIMIT: Duration = Duration::from_secs(30);
fn delivery(tick: u64) -> Delivery {
    Delivery {
        tick,
        slot: None,
        lag_quarters: 0,
        ready: Some(Instant::now()),
        sampled: None,
        frame: Snapshot {
            game: Game {
                tick,
                ..Default::default()
            },
            size: Size::new(20, 3),
            views: vec![View::default()],
            focused: true,
            resize_epoch: u64::from(tick >= 2),
        },
    }
}
#[test]
fn resize_notices_are_not_chase_motion() {
    let mut frame = delivery(0).frame;
    frame.game.players.push(crate::model::Player {
        car: Some(0),
        ..Default::default()
    });
    frame.game.cars.push(Default::default());
    frame.views.push(View::default());
    for (size, seats, visible) in [
        (Size::new(23, 8), &[0][..], false),
        (Size::new(24, 7), &[0], false),
        (Size::new(24, 8), &[0], true),
        (Size::new(47, 15), &[0, 1], false),
        (Size::new(48, 8), &[0, 1], true),
        (Size::new(24, 16), &[0, 1], true),
    ] {
        frame.size = size;
        assert_eq!(motion(&frame, seats).is_some_and(|m| m.chase), visible);
    }
}

#[test]
fn zero_size_is_discarded_by_both_presenters() {
    for size in [Size::new(0, 8), Size::new(24, 0)] {
        let mut d = delivery(7);
        d.frame.size = size;
        let mut sink = Vec::new();
        let mut perf = Perf::default();
        let timing = Cell::default();
        let mut tail = perf::Tail::new(4);
        let mut once = Some(d.clone());
        crate::client::present(
            &mut sink,
            &[0],
            |_| once.take(),
            &mut perf,
            Some((&mut tail, &timing)),
        )
        .unwrap();
        assert!(tail.was_discarded(7));
        let mut tail = perf::Tail::new(4);
        let (mut tx, rx) = mailbox::latest();
        tx.publish(d).unwrap();
        let (send, frames) = mpsc::sync_channel(0);
        let (permit, recv) = mpsc::sync_channel(0);
        let gate = Mutex::new(());
        let writer = Writer {
            watch: rx.watch(),
            gate: &gate,
            frames,
            permit,
        };
        thread::scope(|scope| {
            scope.spawn(move || {
                produce(rx, 2, &[0], send, recv, true, |_| panic!("zero-size paint"))
            });
            let request = writer.frames.recv_timeout(LIMIT).unwrap();
            assert!(matches!(request, Request::Discard(7)));
            drop(tx);
            let (forward, frames) = mpsc::sync_channel(1);
            forward.send(request).unwrap();
            drop(forward);
            Writer { frames, ..writer }
                .output(&mut sink, &mut perf, Some((&mut tail, &timing)))
                .unwrap();
        });
        assert!(tail.was_discarded(7));
        assert_eq!(perf.skipped, 2);
        assert!(sink.is_empty());
    }
}

struct Block {
    entered: mpsc::Sender<()>,
    resume: Option<mpsc::Receiver<()>>,
    flushed: mpsc::Sender<Vec<u8>>,
    bytes: Vec<u8>,
}
impl Write for Block {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if let Some(r) = self.resume.take() {
            self.entered.send(()).unwrap();
            r.recv_timeout(LIMIT).unwrap();
        }
        self.bytes.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.flushed.send(std::mem::take(&mut self.bytes)).unwrap();
        Ok(())
    }
}
#[test]
fn paints_during_block_and_drops_superseded_preview_before_epoch_repaint() {
    let (tx, rx) = mailbox::latest();
    let (send, frames) = mpsc::sync_channel(0);
    let (permit, recv) = mpsc::sync_channel(0);
    let (entered, blocked) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let (flushed, bytes) = mpsc::channel();
    let (ready, prepared) = mpsc::channel();
    let gate = Mutex::new(());
    let output = Writer {
        watch: rx.watch(),
        gate: &gate,
        frames,
        permit,
    };
    thread::scope(|scope| {
        let (mut tx, release) = (tx, release);
        scope.spawn(move || {
            produce(rx, 2, &[0], send, recv, true, |g| {
                assert!(g.paint.is_some());
                assert!(g.slot.unwrap().wake <= g.render);
                ready.send((g.tick, g.lag)).unwrap()
            })
        });
        let writer = scope.spawn(move || {
            let mut sink = Block {
                entered,
                resume: Some(resume),
                flushed,
                bytes: vec![],
            };
            let mut perf = Perf::default();
            let mut tail = perf::Tail::new(1);
            let timing = Cell::default();
            output
                .output(&mut sink, &mut perf, Some((&mut tail, &timing)))
                .unwrap();
            assert!(tail.was_discarded(1));
            assert_eq!(tail.attempted.grids, 2);
            perf.skipped
        });
        let mut first_frame = delivery(0);
        // Anchor the two test publications together independently of scheduling.
        let mut second = delivery(1);
        let ready = Instant::now() + STEP;
        first_frame.ready = Some(ready - STEP);
        second.ready = Some(ready);
        tx.publish(first_frame).unwrap();
        blocked.recv_timeout(LIMIT).unwrap();
        assert_eq!(prepared.recv_timeout(LIMIT).unwrap(), (0, 0));
        tx.publish(second).unwrap();
        assert_eq!(prepared.recv_timeout(LIMIT).unwrap(), (1, 2));
        for tick in 2..=8 {
            tx.publish(delivery(tick)).unwrap();
        }
        release.send(()).unwrap();
        assert_eq!(prepared.recv_timeout(LIMIT).unwrap(), (8, 0));
        let first = bytes.recv_timeout(LIMIT).unwrap();
        // Pointer-capable hosts can append a one-time OSC 22 lease on entry.
        let second = bytes.recv_timeout(LIMIT).unwrap();
        assert!(second.windows(6).any(|w| w == b"\x1b[3;1H"));
        let end = |wire: &[u8]| wire.windows(4).rposition(|w| w == b"\x1b[0m").unwrap();
        assert_eq!(&first[..end(&first)], &second[..end(&second)]);
        drop(tx);
        assert_eq!(writer.join().unwrap(), 1);
        assert!(bytes.try_recv().is_err());
    });
}
#[test]
fn flush_failure_wakes_producer_waiting_for_input() {
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }
    let (mut tx, rx) = mailbox::latest();
    tx.publish(delivery(0)).unwrap();
    let mut tail = perf::Tail::new(1);
    let e = run(
        &mut Broken,
        &[0],
        rx,
        4,
        &Mutex::new(()),
        &mut Perf::default(),
        Some(&mut tail),
    )
    .unwrap_err();
    assert_eq!(tail.produced.unwrap().grids, 1);
    assert_eq!(tail.attempted.grids, 1);
    assert_eq!(e.kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(tx.publish(delivery(1)), None);
}
