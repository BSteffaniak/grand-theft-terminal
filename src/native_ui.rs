//! Reuse the terminal's controls and paint path, but never write terminal modes
//! from a native window. The window owns the actual OS grab.
use super::*;
use std::sync::mpsc;

type Spare = (Snapshot, Vec<usize>);

pub(crate) struct NativeUi {
    desk: Desk,
    recycle: mpsc::SyncSender<Spare>,
    spare: mpsc::Receiver<Spare>,
}
impl NativeUi {
    pub(crate) fn validate(count: usize) -> io::Result<()> {
        bindings::validate()?;
        if count == 2 {
            bindings::validate_config(true)?;
        }
        Ok(())
    }
    pub(crate) fn assign(&mut self, paired: bool) {
        // Flush presses, taps, queued actions and confirmation at the boundary,
        // but retain each seat's panels, appearance and camera.
        self.desk.uncapture();
        self.desk.mouse.output.clear();
        for (i, seat) in self.desk.seats.iter_mut().enumerate() {
            *seat = Controls {
                view: View {
                    second_keyboard: paired && i == 1,
                    confirm: None,
                    ..seat.view
                },
                ..Default::default()
            };
        }
    }
    pub(crate) fn assigned_key(
        &mut self,
        local: usize,
        stroke: KeyStroke,
        phase: Phase,
        tick: u64,
    ) -> bool {
        if !self.desk.focused {
            return false;
        }
        let seat = &mut self.desk.seats[local];
        let KeyStroke { key, modifiers: m } = stroke.binding();
        if m.ctrl && key == Key::Char('c') && phase == Phase::Press {
            return true;
        }
        let key = bindings::mapped(key, local == 1);
        if key == Key::Escape && phase == Phase::Press {
            if seat.view.cinematic() {
                seat.set_camera(CameraMode::Chase);
            } else {
                seat.panel(Panel::Street);
            }
        } else if phase == Phase::Release || !(m.ctrl || m.alt || m.super_key) {
            seat.key(key, m.shift, phase, tick, true);
            self.desk.check_panel();
            self.desk.mouse.output.clear();
        }
        false
    }

    pub(crate) fn new(ids: &[usize], remote: bool) -> Self {
        let mut seats: Vec<_> = ids.iter().map(|_| Controls::default()).collect();
        for seat in &mut seats {
            seat.view.native = true;
        }
        seats[0].view.wait = solo_wait(remote, ids);
        let (recycle, spare) = mpsc::sync_channel(1);
        Self {
            recycle,
            spare,
            desk: Desk {
                resize_epoch: 0,
                mouse: Default::default(),
                size: Size {
                    width: 0,
                    height: 0,
                },
                seats,
                exact: true,
                focused: true,
            },
        }
    }
    pub(crate) fn event(&mut self, event: Event, phase: Phase, tick: u64) -> bool {
        // Resume, unocclude and a window focus event can all announce the
        // same gain. Don't reset held keys or silently drop a live OS grab.
        if matches!(event, Event::Focus(FocusEvent::Gained)) && self.desk.focused {
            return false;
        }
        if let Event::Key(key) = &event
            && matches!(key.binding().key, Key::Char('5' | '0'))
        {
            return false;
        }
        let quit = self.desk.event(event, phase, tick);
        self.desk.mouse.output.clear();
        quit
    }
    pub(crate) fn can_capture(&self) -> bool {
        self.desk.focused
            && self.desk.seats[0].view.panel == Panel::Street
            && !self.desk.seats[0].view.calm
    }
    pub(crate) fn motion(&mut self, dx: f64, dy: f64) {
        if self.can_capture() && dx.is_finite() && dy.is_finite() {
            self.desk.native_motion(dx as f32, dy as f32);
        }
    }
    pub(crate) fn zoom(&mut self, steps: f32) {
        if self.desk.seats[0].view.mouse == mouse::Mode::Relative && steps.is_finite() {
            let look = &mut self.desk.seats[0].view.look;
            look.zoom = (look.zoom / 1.12f32.powf(steps)).clamp(0.6, 2.5);
        }
    }
    pub(crate) fn capture(&mut self, enabled: bool) {
        self.desk.uncapture();
        if enabled && self.can_capture() {
            self.desk.capture(0);
            self.desk.seats[0].view.mouse = mouse::Mode::Relative;
        }
        self.desk.mouse.output.clear();
    }
    pub(crate) fn take_wait(&self, inputs: &mut [Input]) -> u64 {
        if let (Some(wait), [input]) = (self.desk.seats[0].view.wait, inputs)
            && input.action == 'c'
        {
            // Like client::apply_wait, consume C before Session::step's hour fallback.
            input.action = '\0';
            return wait.ticks();
        }
        0
    }
    pub(crate) fn sample(&mut self, tick: u64, game: &Game, seats: &[usize]) -> Vec<Input> {
        self.desk.camera_inputs(tick, game, seats)
    }
    // No mutable controls or session state escape to the paint thread.
    pub(crate) fn paint_job(
        &self,
        area: Rect,
        game: &Game,
        seats: &[usize],
    ) -> impl FnOnce(&mut PaintCx<'_, '_>) + Send + 'static + use<> {
        let count = seats.len();
        // A resize hint needs no world state. Leave any spare for recovery.
        let job = (!needs_resize(area, count)).then(|| {
            let (spare, mut ids) = match self.spare.try_recv() {
                Ok((frame, ids)) => (Some(frame), ids),
                Err(_) => (None, Vec::new()),
            };
            ids.clear();
            ids.extend_from_slice(seats);
            (
                Snapshot::capture(spare, game, &self.desk),
                ids,
                self.recycle.clone(),
            )
        });
        move |cx| {
            let Some((mut frame, seats, recycle)) = job else {
                resize_hint(cx, area, count);
                return;
            };
            for (local, &id) in seats.iter().enumerate() {
                let r = viewport(area, seats.len(), local);
                cx.with_child(
                    r.x.into(),
                    r.y.into(),
                    LocalRect::new(0, 0, r.width, r.height),
                    |cx| {
                        draw(
                            cx,
                            Rect::new(0, 0, r.width, r.height),
                            &frame.game,
                            id,
                            local,
                            frame.views[local],
                            frame.focused,
                        )
                    },
                );
            }
            // Release nested allocations here, not during the next event-loop
            // capture. Retain the outer buffers only; never wait for a reader.
            frame.game.players.clear();
            frame.game.cars.clear();
            frame.game.changes.clear();
            let _ = recycle.try_send((frame, seats));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resize_hint_preserves_spare_and_recovery_refreshes_focus() {
        let seats = [0];
        let mut ui = NativeUi::new(&seats, false);
        let mut game = crate::fresh(1);
        let area = Rect::new(0, 0, 24, 8);
        let paint = |ui: &NativeUi, game: &Game, area| {
            let state = bmux_tui::presentation::PresentationState::new(area);
            assert!(
                state
                    .prepare(
                        bmux_tui::damage::Damage::Full,
                        ui.paint_job(area, game, &seats)
                    )
                    .is_some()
            );
        };
        paint(&ui, &game, area);
        let spare = ui.spare.try_recv().unwrap();
        let players = spare.0.game.players.as_ptr();
        assert!(spare.0.game.players.capacity() >= game.players.len());
        assert!(ui.recycle.try_send(spare).is_ok());

        ui.event(Event::Focus(FocusEvent::Lost), Phase::Press, 1);
        game.tick += 1;
        paint(&ui, &game, Rect::new(0, 0, 23, 8));
        let spare = ui.spare.try_recv().unwrap();
        assert!(spare.0.focused);
        assert!(ui.recycle.try_send(spare).is_ok());
        paint(&ui, &game, area);
        let (frame, ids) = ui.spare.try_recv().unwrap();
        assert_eq!(frame.game.players.as_ptr(), players);
        assert!(frame.game.players.is_empty());
        assert_eq!(frame.game.tick, game.tick);
        assert!(!frame.focused);

        // A cancelled job need not return a spare for the next draw to work.
        ui.event(Event::Focus(FocusEvent::Gained), Phase::Press, 2);
        assert!(ui.recycle.try_send((frame, ids)).is_ok());
        drop(ui.paint_job(area, &game, &seats));
        assert!(ui.spare.try_recv().is_err());
        paint(&ui, &game, area);
        assert!(ui.spare.try_recv().unwrap().0.focused);
    }

    #[test]
    fn outstanding_paint_does_not_consume_or_delay_exact_inputs() {
        let seats = [1, 0];
        let mut ui = NativeUi::new(&seats, false);
        let mut reference = NativeUi::new(&seats, false);
        let mut game = crate::fresh(2);
        let area = Rect::new(0, 0, 48, 8);
        let paint = ui.paint_job(area, &game, &seats);
        let gate = std::sync::Arc::new(std::sync::Barrier::new(2));
        let worker_gate = gate.clone();
        let worker = thread::spawn(move || {
            let state = bmux_tui::presentation::PresentationState::new(area);
            assert!(
                state
                    .prepare(bmux_tui::damage::Damage::Full, move |cx| {
                        worker_gate.wait();
                        worker_gate.wait();
                        paint(cx);
                    })
                    .is_some()
            );
        });
        gate.wait();
        for tick in 0..4 {
            for controls in [&mut ui, &mut reference] {
                if tick == 0 {
                    controls.capture(true);
                    for key in [Key::Char('w'), Key::Up, Key::Char('e')] {
                        for phase in [Phase::Press, Phase::Release] {
                            controls.event(Event::Key(KeyStroke::simple(key)), phase, tick);
                        }
                    }
                    controls.motion(42., -3.);
                }
            }
            assert_eq!(
                serde_json::to_vec(&ui.sample(tick, &game, &seats)).unwrap(),
                serde_json::to_vec(&reference.sample(tick, &game, &seats)).unwrap()
            );
            game.tick += 1;
        }
        // The job owns its game and views even after the host changes both.
        drop(ui);
        drop(game);
        gate.wait();
        worker.join().unwrap();
    }

    #[test]
    fn paired_camera_key_and_cancel_are_local() {
        let mut ui = NativeUi::new(&[1, 0], false);
        ui.assign(true);
        let key = KeyStroke::simple(Key::Char('v'));
        for (tick, expected) in [
            (1, CameraMode::First),
            (2, CameraMode::Photo),
            (3, CameraMode::Replay),
        ] {
            ui.assigned_key(1, key, Phase::Press, tick);
            ui.assigned_key(1, key, Phase::Release, tick);
            assert_eq!(ui.desk.seats[1].view.camera, expected);
            assert_eq!(ui.desk.seats[0].view.camera, CameraMode::Chase);
        }
        ui.assigned_key(1, KeyStroke::simple(Key::Escape), Phase::Press, 4);
        assert_eq!(ui.desk.seats[1].view.camera, CameraMode::Chase);
    }
    #[test]
    fn same_keys_are_independent_and_unpair_flushes_input() {
        let mut ui = NativeUi::new(&[1, 0], false);
        ui.assign(true);
        let w = KeyStroke::simple(Key::Char('w'));
        for i in 0..2 {
            ui.assigned_key(i, w, Phase::Press, 1);
        }
        let g = crate::fresh(2);
        assert!(ui.sample(1, &g, &[1, 0]).iter().all(|i| i.forward == 1.));
        ui.assigned_key(1, w, Phase::Release, 2);
        let inputs = ui.sample(2, &g, &[1, 0]);
        assert_eq!((inputs[0].forward, inputs[1].forward), (1., 0.));
        ui.assigned_key(1, KeyStroke::simple(Key::Tab), Phase::Press, 3);
        assert!(
            ui.desk.seats[0].view.panel == Panel::Street
                && ui.desk.seats[1].view.panel == Panel::Phone
        );
        assert_eq!(seat_text("Tab", ui.desk.seats[1].view.legend(1)), "Tab");
        ui.assigned_key(1, KeyStroke::simple(Key::Escape), Phase::Press, 4);
        ui.assigned_key(1, KeyStroke::simple(Key::Char('e')), Phase::Press, 5);
        ui.assign(false);
        assert_eq!(seat_text("Tab", ui.desk.seats[1].view.legend(1)), "BS");
        ui.event(Event::Key(KeyStroke::simple(Key::Up)), Phase::Press, 6);
        let inputs = ui.sample(6, &g, &[1, 0]);
        assert_eq!(
            (inputs[0].forward, inputs[1].forward, inputs[1].action),
            (0., 1., '\0')
        );
    }
    #[test]
    fn phone_wait_is_local_and_consumed_once() {
        for (seats, remote, ticks) in [
            (&[0][..], false, 450),
            (&[0][..], true, 0),
            (&[0, 1][..], false, 0),
        ] {
            let game = crate::fresh(seats.len());
            let mut ui = NativeUi::new(seats, remote);
            for key in [Key::Tab, Key::Char('d'), Key::Char('c')] {
                ui.event(Event::Key(KeyStroke::simple(key)), Phase::Press, 0);
            }
            let mut inputs = ui.sample(0, &game, seats);
            assert_eq!(ui.take_wait(&mut inputs), ticks);
            assert_eq!(ui.take_wait(&mut inputs), 0);
        }
    }
    #[test]
    fn duplicate_focus_gain_preserves_capture_and_input() {
        let mut ui = NativeUi::new(&[0], false);
        let game = crate::fresh(1);
        ui.capture(true);
        ui.event(
            Event::Key(KeyStroke::simple(Key::Char('w'))),
            Phase::Press,
            0,
        );
        ui.event(Event::Focus(FocusEvent::Gained), Phase::Press, 0);
        ui.motion(100., 0.);
        let input = ui.sample(0, &game, &[0]);
        assert!(input[0].look_yaw > 0.);
        assert_eq!(input[0].forward, 1.);
        ui.event(Event::Focus(FocusEvent::Lost), Phase::Press, 1);
        assert_eq!(ui.sample(1, &game, &[0])[0].forward, 0.);
    }

    #[test]
    fn relative_input_requires_grant_and_resets() {
        let mut ui = NativeUi::new(&[0, 1], false);
        let mut game = Game::default();
        game.players.resize_with(2, Default::default);
        ui.motion(100., 10.);
        assert_eq!(ui.sample(0, &game, &[0, 1])[0].look_yaw, 0.);
        ui.capture(true);
        ui.motion(100., 10.);
        let input = ui.sample(1, &game, &[0, 1]);
        assert!(input[0].look_yaw > 0.);
        assert_eq!(input[1].look_yaw, 0.);
        assert_eq!(ui.sample(2, &game, &[0, 1])[0].look_yaw, 0.);
        game.players[0].car = Some(0);
        ui.motion(120., 0.);
        assert_eq!(ui.sample(3, &game, &[0, 1])[0].look_yaw, 0.);
        assert!(ui.desk.seats[0].view.look.yaw > 0.);
        ui.event(Event::Key(KeyStroke::simple(Key::Tab)), Phase::Press, 4);
        assert!(!ui.can_capture());
        assert_eq!(ui.desk.seats[0].view.mouse, mouse::Mode::Off);
        ui.capture(false);
        ui.motion(50., 50.);
        assert_eq!(ui.sample(3, &game, &[0, 1])[0].look_yaw, 0.);
    }
}
