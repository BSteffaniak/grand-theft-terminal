//! Short trips within an existing reservation. Sample from civil time, so
//! a late join or a second camera sees the same stop and the same parcel.
use super::*;

impl Program {
    pub(super) fn bread_round(&self, since: u32, until: u32) -> Visit {
        // The clear cross aisle is at room z=-4.75. The oven shelf is on
        // the west side of the aisle and the bread rack faces it on the east.
        // Only start complete rounds; leave the rack via the original route.
        let t = (since - 100) % 450;
        let t = if until >= 100 + (450 - t) { t } else { 0 };
        let step = t.saturating_sub(60).min(270u32.saturating_sub(t)).min(60);
        let moving = (1..60).contains(&step);
        let yaw = if step == 0 {
            PI
        } else if t < 210 {
            -FRAC_PI_2
        } else {
            FRAC_PI_2
        };
        Visit {
            id: BAKER,
            p: self.site.point(1.8 - step as f32 * 0.042, -4.25),
            yaw,
            moving,
            goods: (210..270).contains(&t),
            performs: false,
            sweeping: false,
            sheltered: true,
            seated: false,
        }
    }

    pub(super) fn bench_round(&self) -> (f32, f32, bool) {
        // Keep the receiving end staffed most of each minute. Walk along
        // the west face of the wheelset to fit parts, then bring back the tray.
        let t = (self.time.now - self.window.start) % 450;
        let step = t.saturating_sub(210).min(420u32.saturating_sub(t)).min(50);
        let yaw = match step {
            0 => -FRAC_PI_2,
            50 => FRAC_PI_2,
            _ if t < 260 => PI,
            _ => 0.,
        };
        (-4.25 + step as f32 * 0.05, yaw, (1..50).contains(&step))
    }

    pub(super) fn paper_break(&self, elapsed: u32) -> Visit {
        // Stop at the news rack on the way out and return the paper before
        // retracing the lunch walk. The reading spot is off the through lane.
        let left = 30 * 450 - LUNCH - elapsed;
        let t = elapsed.min(left);
        let travel = t.min(35) + t.saturating_sub(125);
        let (x, d, yaw, moving) = path(
            &[(-5., 3.), (-5., 1.25), (-5., 4.6)],
            travel as f32 / 20.,
            left < elapsed,
        );
        let at_rack = (35..=125).contains(&t);
        Visit {
            id: BAKER,
            p: self.site.point(x, d),
            yaw: if at_rack {
                0.
            } else if moving {
                yaw
            } else {
                PI
            },
            moving: moving && !at_rack,
            goods: t >= 80,
            performs: false,
            sweeping: false,
            sheltered: d <= 2.5,
            seated: false,
        }
    }

    // One ball for the whole party. Hold it until both files have arrived
    // and park it again before the return walk. Each end gets a trapping beat.
    pub(in crate::districts) fn pass_x(&self) -> f32 {
        let (start, end) = self.batch();
        let t = (self.time.now - start)
            .min(end - self.time.now)
            .saturating_sub(600)
            % 420;
        let flight = t.min(420 - t).saturating_sub(25).min(160);
        -6.35 + 12.7 * flight as f32 / 160.
    }

    pub(super) fn frontage_round(
        &self,
        slot: u32,
        id: u32,
        elapsed: u32,
        remaining: u32,
        wet: f32,
    ) -> Visit {
        let side = if slot.is_multiple_of(2) { 1. } else { -1. };
        let x = side * (6.8 - (slot / 2) as f32 * 1.05);
        let origin = if self.site.kind == Garden { 5.8 } else { -2.5 };
        let age = elapsed.min(remaining);
        let back = remaining < elapsed;
        let games = self.activity() == Games;
        let (depth, facing, active, goods) = if games {
            // Step into the passing lane as the ball reaches this file, then
            // recover to the goal line. Teammates keep their own x throughout.
            let ball = self.pass_x();
            let reach = (1. - (ball - x).abs() / 3.).max(0.);
            let stride = reach.min(age.saturating_sub(400) as f32 / 50.);
            let d = 4.05 + stride;
            let yaw = (ball - x).atan2(d - 5.48);
            (d, yaw, stride > 0. && ball.abs() < 6.34, false)
        } else {
            // Browse, step up to the counter, wait for service and carry the
            // purchase back to the apron. Never replay the sale on departure.
            let t = elapsed.saturating_sub(450);
            let step = t
                .min(300u32.saturating_sub(t))
                .min(60)
                .min(age.saturating_sub(300));
            let yaw = if step == 0 {
                -side * FRAC_PI_2
            } else if t <= 240 {
                0.
            } else {
                PI
            };
            (
                4.6 - step as f32 * 0.044,
                yaw,
                (1..60).contains(&step),
                t >= 180,
            )
        };
        let target = depth + (1.95 - depth) * wet;
        let (u, d, yaw, walking) = path(
            &[(0., origin), (0., 3.), (x, 3.), (x, target)],
            age as f32 / 20.,
            back,
        );
        let facing = if wet == 1. {
            if games { -side * FRAC_PI_2 } else { 0. }
        } else {
            facing
        };
        Visit {
            id,
            p: self.site.point(u, d),
            yaw: self.site.yaw + if walking { yaw } else { facing },
            moving: walking || (wet < 1. && (active || wet > 0.)),
            goods,
            performs: false,
            sweeping: false,
            sheltered: d <= 2.5 && u.abs() > 2.,
            seated: false,
        }
    }
}
