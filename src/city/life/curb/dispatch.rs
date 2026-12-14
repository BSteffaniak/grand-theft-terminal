//! District jobs use the same surveyed kerbs as player recall and parking.
//! One active reservation per round, independent of the nearest camera.
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Round {
    Court,
    Parcel,
    Sweep,
}
use Round::*;
const ROUNDS: [Round; 3] = [Court, Parcel, Sweep];
const IN: i32 = 144;
const OUT: i32 = 384;
const FINISH: i32 = OUT + IN;

impl Round {
    fn keys(self) -> [&'static str; 4] {
        match self {
            Court => [
                "service/street/court",
                "service/street/court-site",
                "service/street/court-wait",
                "service/street/court-done",
            ],
            Parcel => [
                "service/street/parcel",
                "service/street/parcel-site",
                "service/street/parcel-wait",
                "service/street/parcel-done",
            ],
            Sweep => [
                "service/street/sweep",
                "service/street/sweep-site",
                "service/street/sweep-wait",
                "service/street/sweep-done",
            ],
        }
    }
    fn due(self, tick: u64) -> bool {
        let m = env::minutes(tick);
        match self {
            Court => tick.is_multiple_of(if matches!(m, 420..=539 | 960..=1110) {
                900
            } else {
                3600
            }),
            Parcel => (300..539).contains(&m) && tick.is_multiple_of(1800),
            Sweep => (210..300).contains(&m) && tick.is_multiple_of(900),
        }
    }
    fn accepts(self, s: Site, m: u32) -> bool {
        match self {
            Court => s.garage(),
            Parcel => s.role(m) == Use::Loading,
            Sweep => !s.garage() && s.role(m) == Use::Parking,
        }
    }
    fn site(self, g: &Game) -> Option<Site> {
        let id = get(g, self.keys()[1]);
        if id <= 0 {
            return None;
        }
        STOPS.get(id as usize - 1).copied()
    }
    fn body(self, s: Site, n: i32) -> Car {
        // Enter from the signed approach. Back out of the covered stall
        // before merging forward; never turn across opposing lanes.
        let reverse = self == Court && n > OUT;
        let t = if reverse { FINISH - n } else { n };
        let (r, d, angle) = match self {
            Sweep => (4.4, -12. + n as f32 * 24. / FINISH as f32, 0.),
            Court if t > 72 => {
                let a = (t - 72).min(50) as f32 / 50. * PI * 0.5;
                (
                    2.2 + 6. * (1. - a.cos()) + (t - 122).clamp(0, 22) as f32 * 5.3 / 22.,
                    -7.55 + 6. * a.sin(),
                    a,
                )
            }
            Court if reverse => (2.2, -7.55 + (72 - t) as f32 * 0.22, 0.),
            Court => (2.2, -15. + t as f32 * 7.45 / 72., 0.),
            Parcel => {
                let u = (n.min(IN) + (n - OUT).max(0)) as f32 / IN as f32 - 1.;
                let a = u * PI;
                (
                    2.2 + 1.225 * (1. + a.cos()),
                    u * 13.,
                    (-1.225 * PI * a.sin()).atan2(13.),
                )
            }
        };
        Car {
            pos: s.point(r, d),
            yaw: s.yaw + angle,
            color: match self {
                Court => 0x6596aa,
                Parcel => 0xb44531,
                Sweep => 0xf19724,
            },
            ..Default::default()
        }
    }
    fn advance(self, g: &mut Game) {
        let [progress, id, wait, done] = self.keys();
        let n = get(g, progress);
        let m = env::minutes(g.tick);
        if n == 0 {
            if !self.due(g.tick) {
                return;
            }
            let start = (g.tick / 900) as usize;
            let Some(k) = (0..STOPS.len())
                .map(|i| (i + start) % STOPS.len())
                .find(|&k| {
                    let s = STOPS[k];
                    self.accepts(s, m)
                        && !blocked(g, s.bay)
                        && !blocked(g, self.body(s, 1).pos)
                        && !ROUNDS
                            .iter()
                            .any(|r| r.site(g).is_some_and(|a| a.bay.dist(s.bay) < 36.))
                })
            else {
                return;
            };
            set(g, id, k as i32 + 1);
            set(g, progress, 1);
            return;
        }
        let Some(s) = self.site(g) else {
            for key in [progress, id, wait] {
                set(g, key, 0);
            }
            return;
        };
        let delay = get(g, wait);
        if n >= FINISH || delay >= 600 || (n <= OUT && !self.accepts(s, m)) {
            if n == FINISH {
                let total = get(g, done).saturating_add(1);
                set(g, done, total);
            }
            for key in [progress, id, wait] {
                set(g, key, 0);
            }
        } else if blocked(g, self.body(s, n + 1).pos)
            || (n <= IN && blocked(g, s.bay))
            || (self == Court && n == OUT && blocked(g, s.point(2.2, -8.)))
        {
            set(g, wait, delay + 1);
        } else {
            set(g, wait, 0);
            set(g, progress, n + 1);
        }
    }
}
impl Site {
    fn point(self, r: f32, d: f32) -> Pos {
        let (sin, cos) = self.yaw.sin_cos();
        ground(
            self.kiosk.x + cos * (r - 9.65) + sin * d,
            self.kiosk.z - sin * (r - 9.65) + cos * d,
        )
    }
}
static STOPS: LazyLock<Vec<Site>> = LazyLock::new(|| {
    SITES
        .values()
        .flatten()
        .copied()
        .filter(|s| {
            !streets()
                .crossings
                .iter()
                .any(|j| s.kiosk.dist(j.center) < 25.)
                && (-15..=13).all(|d| {
                    [2.2, 4.4].into_iter().all(|r| {
                        let p = s.point(r, d as f32);
                        !world::solid(p)
                            && world::road_distance(p.x, p.z) < 5.8
                            && (p.y - s.bay.y).abs() < 1.
                    })
                })
        })
        .collect()
});
pub(super) fn reserved(g: &Game, p: Pos) -> bool {
    ROUNDS
        .into_iter()
        .filter_map(|round| round.site(g))
        .any(|s| s.bay.dist(p) < 5.5 && (s.bay.y - p.y).abs() < 2.)
}
fn blocked(g: &Game, p: Pos) -> bool {
    occupied(g, p, 4.8)
        || g.players
            .iter()
            .any(|q| q.pos.dist(p) < 2.6 && (q.pos.y - p.y).abs() < 2.)
}
pub(in crate::city) fn step(g: &mut Game) {
    for r in ROUNDS {
        r.advance(g);
    }
}
pub(in crate::city) fn vehicles(g: &Game) -> [Option<(Car, usize)>; 3] {
    ROUNDS.map(|r| {
        r.site(g)
            .map(|s| (r.body(s, get(g, r.keys()[0])), usize::from(r != Court)))
    })
}
pub(super) fn draw(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    for (r, body) in ROUNDS.into_iter().zip(vehicles(g)) {
        let Some((c, class)) = body else {
            continue;
        };
        if eye.dist(c.pos) > 105. {
            continue;
        }
        drive::vehicle(out, &c, class, eye.dist(c.pos) < 55.);
        if r == Sweep {
            for x in [-0.94, 0.94] {
                out.push(Block::part(
                    c.pos,
                    Pos::new(x, 0.15, 1.75),
                    Pos::new(0.86, 0.23, 0.86),
                    0x344851,
                    c.yaw + (g.tick % 32) as f32 * PI / 16.,
                    0.,
                    0.,
                ));
            }
        }
        let n = get(g, r.keys()[0]);
        if r == Parcel && (IN..OUT).contains(&n) {
            let s = r.site(g).unwrap();
            let u = (120 - (n - IN - 120).abs()) as f32 / 120.;
            let p = s.point(6.3 + 3. * u, -1.5);
            let w = Walker {
                x: p.x,
                z: p.z,
                yaw: s.yaw + if n < IN + 120 { PI / 2. } else { -PI / 2. },
                walking: true,
            };
            draw_person(out, p, w, 98, g.tick, true, true);
            if n < IN + 120 {
                out.push(Block::part(
                    p,
                    Pos::new(0., 1., 0.4),
                    Pos::new(0.54, 0.42, 0.42),
                    0xd4ad72,
                    w.yaw,
                    0.,
                    0.,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_courts_retry_without_counting_failed_searches() {
        let mut g = Game {
            cars: STOPS
                .iter()
                .filter(|s| s.garage())
                .map(|s| Car {
                    pos: s.bay,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        assert!(!g.cars.is_empty(), "no connected court approach");
        Court.advance(&mut g);
        assert!(Court.site(&g).is_none());
        assert_eq!(get(&g, Court.keys()[3]), 0);
        g.cars.clear();
        g.tick = 3600;
        Court.advance(&mut g);
        let s = Court.site(&g).unwrap();
        assert!(Court.body(s, IN).pos.dist(s.bay) < 1.6);
        assert!(Court.body(s, FINISH).pos.dist(s.point(2.2, 8.29)) < 0.1);
        for _ in 0..FINISH {
            g.tick += 1;
            Court.advance(&mut g);
        }
        assert_eq!(get(&g, Court.keys()[3]), 1);
        assert!(Court.site(&g).is_none());
    }

    #[test]
    fn rounds_hold_for_wheels_then_resume_on_the_same_deck() {
        for (round, tick) in [(Parcel, 1800), (Sweep, 1300 * 450)] {
            let mut g = Game {
                tick,
                ..Default::default()
            };
            round.advance(&mut g);
            let s = round.site(&g).expect("scheduled district round");
            let [progress, _, wait, done] = round.keys();
            g.cars.push(Car {
                pos: s.bay,
                ..Default::default()
            });
            round.advance(&mut g);
            assert_eq!(get(&g, progress), 1);
            assert_eq!(get(&g, wait), 1);
            g.cars[0].pos.y += 8.;
            for _ in 0..FINISH {
                g.tick += 1;
                round.advance(&mut g);
            }
            assert_eq!(get(&g, wait), 0);
            assert_eq!(get(&g, done), 1);
            assert!(round.site(&g).is_none());
        }
    }
}
