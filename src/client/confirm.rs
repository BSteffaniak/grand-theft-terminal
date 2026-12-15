use super::{Controls, Game, Input};

const WINDOW: u64 = 60; // Two seconds on the client's 30 Hz clock.

// Probe only on E or while armed. Let the simulation resolve boarding, movement,
// higher-priority interactions and the exact reachable car, not the HUD prompt.
// Other seats' pending commands aren't known at sampling time.
fn theft_target(game: &Game, id: usize, input: Input) -> Option<usize> {
    let player = game.players.get(id)?;
    // Cheap broad phase: the interaction radius is 5.5m, with a short step
    // before entry. Don't simulate a second city tick for ordinary door use.
    if player.car.is_some()
        || player.train.is_some()
        || !game
            .cars
            .iter()
            .any(|c| c.traffic && player.pos.dist(c.pos) < 8.)
    {
        return None;
    }
    let mut preview = game.clone();
    let mut commands = vec![Input::default(); id + 1];
    commands[id] = Input {
        action: 'e',
        ..input
    };
    crate::advance(&mut preview, &commands);
    let car = preview.players[id].car?;
    // Entry parks the car, so inspect its traffic flag before the step.
    (game.cars[car].traffic && !player.owned.contains(&car)).then_some(car)
}

impl Controls {
    pub(super) fn confirm_action(&mut self, tick: u64, game: &Game, id: usize, input: &mut Input) {
        let armed = self
            .view
            .confirm
            .take()
            .filter(|&(_, start)| tick.checked_sub(start).is_some_and(|age| age <= WINDOW));
        if input.action != 'e' && (input.action != '\0' || armed.is_none()) {
            return;
        }
        let Some(car) = theft_target(game, id, *input) else {
            return;
        };
        if let Some((_, start)) = armed.filter(|&(target, _)| target == car) {
            if input.action == 'e' && tick > start {
                return;
            }
            self.view.confirm = armed;
        } else if input.action == 'e' {
            self.view.confirm = Some((car, tick));
        }
        input.action = '\0';
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Car, Player, Pos};

    fn street(x: f32) -> Pos {
        Pos::new(x, crate::world::height(x, 0.), 0.)
    }

    fn scene() -> Game {
        Game {
            players: vec![Player {
                pos: street(160.),
                hp: 100,
                ..Default::default()
            }],
            cars: vec![Car {
                pos: street(160.),
                traffic: true,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn sample(c: &mut Controls, g: &Game, tick: u64, action: char) -> char {
        let mut input = Input {
            action,
            ..Default::default()
        };
        c.confirm_action(tick, g, 0, &mut input);
        input.action
    }

    #[test]
    fn second_press_consumes_arm_without_refreshing_on_idle() {
        let g = scene();
        let mut c = Controls::default();
        assert_eq!(sample(&mut c, &g, 10, 'e'), '\0');
        assert_eq!(sample(&mut c, &g, 10, 'e'), '\0');
        sample(&mut c, &g, 40, '\0');
        assert_eq!(c.view.confirm, Some((0, 10)));
        assert_eq!(sample(&mut c, &g, 70, 'e'), 'e');
        assert_eq!(c.view.confirm, None);
        assert_eq!(sample(&mut c, &g, 71, 'e'), '\0');
        assert_eq!(sample(&mut c, &g, 132, 'e'), '\0');
        assert_eq!(c.view.confirm, Some((0, 132)));
    }

    #[test]
    fn changed_or_unreachable_target_invalidates_consent() {
        let mut g = scene();
        let mut c = Controls::default();
        sample(&mut c, &g, 1, 'e');
        g.cars.push(g.cars[0].clone());
        g.cars[0].pos = street(180.);
        assert_eq!(sample(&mut c, &g, 2, 'e'), '\0');
        assert_eq!(c.view.confirm, Some((1, 2)));
        g.cars[1].pos.y += 3.;
        sample(&mut c, &g, 3, '\0');
        assert_eq!(c.view.confirm, None);
        assert_eq!(sample(&mut c, &g, 4, 'e'), 'e');
    }

    #[test]
    fn owned_and_parked_entry_are_immediate() {
        let mut g = scene();
        let mut c = Controls::default();
        g.players[0].owned.push(0);
        assert_eq!(sample(&mut c, &g, 1, 'e'), 'e');
        g.players[0].owned.clear();
        g.cars[0].traffic = false;
        assert_eq!(sample(&mut c, &g, 2, 'e'), 'e');
        assert_eq!(c.view.confirm, None);
    }

    #[test]
    fn running_into_reach_suppresses_only_the_action() {
        let mut g = scene();
        g.cars[0].pos = street(165.6);
        let mut c = Controls::default();
        assert_eq!(sample(&mut c, &g, 1, 'e'), 'e');
        let mut input = Input {
            action: 'e',
            strafe: 1.,
            run: true,
            ..Default::default()
        };
        c.confirm_action(2, &g, 0, &mut input);
        assert_eq!(input.action, '\0');
        assert!(input.run && input.strafe == 1.);
        assert_eq!(c.view.confirm, Some((0, 2)));
    }
}
