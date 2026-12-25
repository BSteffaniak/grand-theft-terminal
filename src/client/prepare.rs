//! Opt-in solo terminal pipeline. Only a disposable preview may paint ahead.
//! The writer has no backlog: a rendezvous transfers one complete cell grid,
//! never encoded bytes. Endpoint work needs an exclusive output reservation.
use super::{
    Delivery, Panel, Perf, Rect, STEP, Terminal, damage, interpolate, mailbox, motion,
    paint_snapshot, perf,
};
use bmux_tui::{
    damage::Damage,
    presentation::{PreparedPresentation, PresentationState},
};
use std::{
    cell::Cell,
    io::{self, Write},
    sync::{Mutex, mpsc},
    thread,
    time::Instant,
};

struct Grid {
    cells: PreparedPresentation,
    resize: u64,
    sparse: bool,
    tick: u64,
    lag: u8,
    sampled: Option<Instant>,
    ready: Instant,
    slot: Option<perf::Slot>,
    render: Instant,
    prepared: Instant,
    paint: Option<perf::Paint>,
    motion: Option<perf::Motion>,
}

enum Request {
    Discard(u64),
    Reserve(u64),
    Frame(Box<Grid>),
}

fn produce(
    rx: mailbox::Receiver<Delivery>,
    slots: u32,
    seats: &[usize],
    send: mpsc::SyncSender<Request>,
    permit: mpsc::Receiver<bool>,
    tracing: bool,
    mut prepared: impl FnMut(&Grid),
) {
    #[cfg(target_os = "macos")]
    crate::render::scheduling::interactive();
    let mut next = interpolate::source(rx, Some(slots), tracing);
    let mut finished = None;
    while let Some(mut d) = next(finished.take()) {
        let size = d.frame.size;
        if size.width == 0 || size.height == 0 {
            if send.send(Request::Discard(d.tick)).is_err() {
                break;
            }
            finished = Some(d);
            continue;
        }
        if d.lag_quarters == 0 {
            // No camera/director mutation until the preceding flush succeeded
            // and this endpoint, rather than a newer publication, owns output.
            if send.send(Request::Reserve(d.tick)).is_err() {
                break;
            }
            match permit.recv() {
                Err(_) => break,
                Ok(false) => {
                    // This endpoint was never observed. Cut the next pair.
                    d.frame.focused = false;
                    finished = Some(d);
                    continue;
                }
                Ok(true) => (),
            }
        }
        let area = Rect::new(0, 0, size.width, size.height);
        let render = Instant::now();
        let mut paint = None;
        let cells = PresentationState::new(area)
            .prepare(Damage::Full, |cx| {
                paint = perf::paint(tracing, || paint_snapshot(cx, area, seats, &d.frame));
            })
            .expect("nonempty full frame");
        let grid = Grid {
            cells,
            paint,
            prepared: Instant::now(),
            render,
            ready: d.ready.expect("paced publication"),
            slot: d.slot,
            sampled: d.sampled,
            tick: d.tick,
            lag: d.lag_quarters,
            resize: d.frame.resize_epoch,
            motion: motion(&d.frame, seats),
            sparse: matches!(&d.frame.views[..],[v] if v.driving && v.panel==Panel::Street && !v.calm),
        };
        prepared(&grid);
        if send.send(Request::Frame(Box::new(grid))).is_err() {
            break;
        }
        // Keep the source parked until the writer has checked pending work.
        // Otherwise taking a newer snapshot could hide it from admission.
        if d.lag_quarters != 0 && permit.recv().is_err() {
            break;
        }
        finished = Some(d);
    }
}

#[cfg(test)]
mod tests;

struct Writer<'a> {
    watch: mailbox::Watch<Delivery>,
    gate: &'a Mutex<()>,
    frames: mpsc::Receiver<Request>,
    permit: mpsc::SyncSender<bool>,
}

impl Writer<'_> {
    fn output(
        self,
        writer: &mut impl Write,
        perf: &mut Perf,
        mut trace: Option<(&mut perf::Tail<perf::Display>, &Cell<perf::OutputTrace>)>,
    ) -> io::Result<()> {
        let mut terminal = Terminal::new(writer, Rect::new(0, 0, 0, 0));
        let mut damage = damage::Runs::default();
        let mut epoch = 0;
        let mut presentation = 0;
        while let Ok(request) = self.frames.recv() {
            let _lock = self
                .gate
                .lock()
                .map_err(|_| io::Error::other("mouse output panicked"))?;
            let g = match request {
                Request::Discard(tick) => {
                    if let Some((tail, _)) = &mut trace {
                        tail.discarded(tick);
                    }
                    perf.skipped += 1;
                    continue;
                }
                Request::Reserve(tick) => {
                    let accept = self.watch.current(tick);
                    if self.permit.send(accept).is_err() {
                        break;
                    }
                    if !accept {
                        if let Some((tail, _)) = &mut trace {
                            tail.discarded(tick);
                        }
                        perf.skipped += 1;
                        continue;
                    }
                    let Ok(Request::Frame(g)) = self.frames.recv() else {
                        break;
                    };
                    debug_assert_eq!((g.tick, g.lag), (tick, 0));
                    g
                }
                Request::Frame(g) => {
                    debug_assert_ne!(g.lag, 0);
                    // Discard an obsolete preview after a stall. Allow its own
                    // paint cost; never wait another slot after preparation.
                    let accept = self.watch.current(g.tick)
                        && g.ready.elapsed() < STEP
                        && g.prepared.elapsed() < STEP / 4;
                    if self.permit.send(accept).is_err() {
                        break;
                    }
                    if !accept {
                        if let Some((tail, _)) = &mut trace {
                            tail.discarded(g.tick);
                        }
                        perf.skipped += 1;
                        continue;
                    }
                    g
                }
            };
            if epoch != g.resize {
                terminal.reset();
                epoch = g.resize;
            }
            let area = g.cells.buffer().area();
            if terminal.area() != area {
                terminal.resize(area);
            }
            let start = perf.enabled.then_some(g.render);
            perf.queue.begin(Some(g.ready), start);
            let result = if g.sparse {
                damage.commit(&mut terminal, Some(g.cells))
            } else {
                terminal.draw_prepared_with_output_hooks(
                    Some(g.cells),
                    |_| Ok(false),
                    |_, _, _| Ok(()),
                )
            };
            if let Some((tail, timing)) = &mut trace {
                let done = Instant::now();
                if let Some(paint) = &g.paint {
                    tail.attempted.add(g.prepared - g.render, paint);
                }
                tail.push(perf::Display {
                    slot: g.slot,
                    paint: g.paint,
                    motion: g.motion,
                    presentation,
                    lag_quarters: g.lag,
                    tick: g.tick,
                    render: g.render,
                    prepared: Some(g.prepared),
                    done,
                    output: timing.take(),
                    success: result.is_ok(),
                });
                presentation += 1;
            }
            result?;
            perf.delivered(start, g.sampled);
        }
        Ok(())
    }
}

pub(super) fn run(
    writer: &mut impl Write,
    seats: &[usize],
    rx: mailbox::Receiver<Delivery>,
    slots: u32,
    gate: &Mutex<()>,
    perf: &mut Perf,
    mut trace: Option<&mut perf::Tail<perf::Display>>,
) -> io::Result<()> {
    thread::scope(|scope| {
        let (send, frames) = mpsc::sync_channel(0);
        let (permit, recv) = mpsc::sync_channel(0);
        let output = Writer {
            watch: rx.watch(),
            gate,
            frames,
            permit,
        };
        let tracing = trace.is_some();
        let service = trace.as_ref().and_then(|t| t.service.clone());
        // Count before rendezvous, including a preview stranded by an I/O
        // error. No shared counter, additional clock or change to admission.
        let producer = scope.spawn(move || {
            if tracing {
                let mut work = perf::Work::default();
                let draw = || {
                    produce(rx, slots, seats, send, recv, true, |g| {
                        work.add(g.prepared - g.render, g.paint.as_ref().unwrap());
                    })
                };
                match service {
                    Some(service) => service.collect(draw),
                    None => draw(),
                }
                Some(work)
            } else {
                produce(rx, slots, seats, send, recv, false, |_| {});
                None
            }
        });
        let result = if perf.enabled || trace.is_some() {
            let timing = Cell::default();
            let mut stats = perf::Output::default();
            let r = output.output(
                &mut perf::Meter(writer, &mut stats, trace.as_ref().map(|_| &timing)),
                perf,
                trace.as_deref_mut().map(|t| (t, &timing)),
            );
            perf.output = stats;
            r
        } else {
            output.output(writer, perf, None)
        };
        // Writer drops its watch and both channels before joining: either
        // mailbox sleep or a rendezvous must unblock on every error path.
        let produced = producer
            .join()
            .map_err(|_| io::Error::other("frame producer panicked"))?;
        if let Some(tail) = trace {
            tail.produced = produced;
        }
        result
    })
}
