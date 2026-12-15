//! Reuse the terminal's controls and paint path, but never write terminal modes
//! from a native window. The window owns the actual OS grab.
use super::*;

pub(crate) struct NativeUi {
    desk: Desk,
}
impl NativeUi {
    pub(crate) fn new(ids: &[usize], remote: bool) -> Self {
        let mut seats: Vec<_> = ids.iter().map(|_| Controls::default()).collect();
        seats[0].view.wait = solo_wait(remote, ids);
        Self {
            desk: Desk {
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
    pub(crate) fn apply_wait(&self, game: &mut Game, inputs: &mut [Input]) {
        apply_wait(game, inputs, self.desk.seats[0].view.wait);
    }
    pub(crate) fn sample(&mut self, tick: u64, game: &Game, seats: &[usize]) -> Vec<Input> {
        self.desk.inputs(tick, game, seats)
    }
    pub(crate) fn draw(&self, cx: &mut PaintCx<'_, '_>, area: Rect, game: &Game, seats: &[usize]) {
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
                        game,
                        id,
                        local,
                        self.desk.seats[local].view,
                        self.desk.focused,
                    )
                },
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phone_wait_is_local_and_consumed_once() {
        for (seats, remote, ticks) in [
            (&[0][..], false, 450),
            (&[0][..], true, 0),
            (&[0, 1][..], false, 0),
        ] {
            let mut game = crate::fresh(seats.len());
            let mut ui = NativeUi::new(seats, remote);
            let before = game.tick;
            for key in [Key::Tab, Key::Char('d'), Key::Char('c')] {
                ui.event(Event::Key(KeyStroke::simple(key)), Phase::Press, 0);
            }
            let mut inputs = ui.sample(0, &game, seats);
            ui.apply_wait(&mut game, &mut inputs);
            ui.apply_wait(&mut game, &mut inputs);
            assert_eq!(game.tick - before, ticks);
        }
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
