//! Routes refer to stakes on the shared survey. Only curb targets live here;
//! never connect two stops by a chord through the intervening lots.
use super::*;
use std::f32::consts::PI;

type Point = (f32, f32);
type Segment = (&'static str, Point, Point);

pub(super) struct Stop {
    pub name: &'static str,
    pub p: Pos,
    pub yaw: f32,
    d: f32,
    dir: f32,
}

pub(super) struct Route {
    pub name: &'static str,
    pub color: u32,
    pub stops: Vec<Stop>,
    pub fleet: usize,
    pub first: usize,
    pub calls: Vec<Vec<Call>>,
    pub boards: Vec<Vec<u64>>,
    path: Vec<(f32, Pos)>,
    pub circular: bool,
}

pub(super) static ROUTES: LazyLock<Vec<Route>> = LazyLock::new(|| {
    let mut routes = vec![
        Route::new(
            "Jade 1",
            0x118576,
            2,
            &[("Jade Street", (160., 80.), (-560., 160.))],
            &[
                ("Salt Exchange North", 25., 80.),
                ("Lantern Court", -135., 81.),
                ("Chinatown Gate", -295., 72.),
                ("Switchback North", -449., 75.),
            ],
            false,
        ),
        Route::new(
            "Works 5",
            0xc87d32,
            4,
            &[
                ("Jade Street", (160., 80.), (-480., 80.)),
                ("North Station Approach", (-480., 80.), (-480., 0.)),
                ("Lock Approach", (-480., 0.), (-560., -160.)),
                ("Railcut Road", (-560., -160.), (-833., -68.)),
            ],
            &[
                ("Salt Exchange North", 99., 80.),
                ("Lantern Court", -161., 81.),
                ("Switchback North", -462., 77.),
                ("Lock Approach", -538., -140.),
                ("Northlight Works", -784., -144.),
            ],
            false,
        ),
        Route::new(
            "Campus 2",
            0xaa5246,
            4,
            &[
                ("Observatory Boulevard", (802., 357.), (160., 80.)),
                ("Jade Street", (160., 80.), (0., 80.)),
                ("Meridian Street", (0., 80.), (0., -80.)),
                ("Old Town High Street", (0., -80.), (503., -99.)),
            ],
            &[
                ("University", 797., 310.),
                ("Observatory", 621., 81.),
                ("East Market", 360., 74.),
                ("Exchange", 51., 80.),
                ("Guild Hall", 105., -80.),
                ("Old Town", 365., -108.),
            ],
            false,
        ),
        Route::new(
            "Garden 3X",
            0x618541,
            2,
            &[
                ("North Station Approach", (-480., 0.), (-480., 80.)),
                ("Jade Street", (-480., 80.), (-560., 160.)),
                ("Saltmarsh Road", (-560., 160.), (-861., 686.)),
            ],
            &[
                ("Switchback Rail", -491., 30.),
                ("Saltmarsh", -710., 200.),
                ("Foundry Lane", -1005., 315.),
                ("Garden Belt", -957., 559.),
            ],
            false,
        ),
        Route::new(
            "Night 4",
            0x665798,
            1,
            &[
                ("Meridian Street", (0., 0.), (0., 80.)),
                ("Jade Street", (0., 80.), (-480., 80.)),
                ("North Station Approach", (-480., 80.), (-480., 0.)),
                ("Station Row", (-480., 0.), (0., 0.)),
            ],
            &[
                ("Salt Exchange", 0., 20.),
                ("Lantern Court", -194., 80.),
                ("Switchback North", -475., 79.),
                ("Station Row", -284., -9.),
            ],
            true,
        ),
        Route::new(
            "Quay 6",
            0x2478a8,
            1,
            &[("Quay service", (4680., 210.), (4680., 56.))],
            &[("Crane Quay", 4680., 196.), ("Freight Yard", 4680., 70.)],
            false,
        ),
    ];
    // Append, never renumber the saved vehicle ids. The local follows the
    // same survey as 3X, serving both intermediate bends of its 740 m gap.
    // Common stops have separate flags so E never selects the wrong service.
    routes.push(Route::new(
        "Garden 3",
        0x347750,
        3,
        &[
            ("North Station Approach", (-480., 0.), (-480., 80.)),
            ("Jade Street", (-480., 80.), (-560., 160.)),
            ("Saltmarsh Road", (-560., 160.), (-861., 686.)),
        ],
        &[
            ("Switchback Rail", -480., 54.),
            ("Saltmarsh", -735., 214.),
            ("Foundry Lane", -982., 319.),
            ("West Allotments", -1252., 294.),
            ("Orchard Bend", -1163., 496.),
            ("Garden Belt", -917., 594.),
        ],
        false,
    ));
    let mut first = 0;
    for route in &mut routes {
        route.first = first;
        route.schedule();
        first += route.fleet;
    }
    routes
});

fn nearest(points: &[Pos], (x, z): Point) -> usize {
    let p = Pos::new(x, 0., z);
    points
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.dist(p).total_cmp(&b.1.dist(p)))
        .unwrap()
        .0
}

pub(super) fn offset(p: Pos, yaw: f32, right: f32, forward: f32) -> Pos {
    let (s, c) = yaw.sin_cos();
    Pos::new(
        p.x + right * c + forward * s,
        p.y,
        p.z - right * s + forward * c,
    )
}

// Leave a clear 1.8 m approach from the rear of the shelter, including
// the two outside wheel tracks. Check actual support, not just foundations.
pub(super) fn landing(p: Pos, yaw: f32) -> bool {
    [-0.6, 0., 0.6].into_iter().all(|x| {
        let mut prev = offset(p, yaw, x, 0.);
        prev.y = world::height(prev.x, prev.z);
        (0..=12).all(|i| {
            let mut q = offset(p, yaw, x, -0.25 * i as f32);
            q.y = world::height(q.x, q.z);
            let reached = world::walk(prev, q.x - prev.x, q.z - prev.z, 0);
            let ok = clear(q)
                && reached.dist(q) < 0.002
                && (reached.y - q.y).abs() < 0.002
                && (q.y - prev.y).abs() <= 0.25 / 12. + 0.001;
            prev = q;
            ok
        })
    })
}

fn clear(p: Pos) -> bool {
    !world::inside(p) && !world::solid(Pos::new(p.x, p.y + 0.6, p.z))
}

impl Route {
    fn new(
        name: &'static str,
        color: u32,
        fleet: usize,
        segments: &[Segment],
        targets: &[(&'static str, f32, f32)],
        circular: bool,
    ) -> Self {
        let mut path: Vec<(f32, Pos)> = Vec::new();
        for &(street, from, to) in segments {
            let (_, points) = world::road_routes()
                .chain(world::port_routes())
                .find(|r| r.0 == street)
                .expect(street);
            let (a, b) = (nearest(points, from), nearest(points, to));
            for n in 0..=a.abs_diff(b) {
                let p = points[if a < b { a + n } else { a - n }];
                let mut d = 0.;
                if let Some(&(last, q)) = path.last() {
                    if q.dist(p) < 0.01 {
                        continue;
                    }
                    assert!(q.dist(p) < 6., "disconnected bus street: {street}");
                    d = last + q.dist(p);
                }
                path.push((d, p));
            }
        }
        let mut line = Self {
            name,
            color,
            fleet,
            path,
            circular,
            first: 0,
            stops: vec![],
            calls: vec![],
            boards: vec![],
        };
        let end = targets.len() - 1;
        for k in 0..if circular { targets.len() } else { 2 * end } {
            let reverse = !circular && k >= end;
            let dir = if reverse { -1. } else { 1. };
            let (name, x, z) = targets[if reverse { 2 * end - k } else { k }];
            let p = Pos::new(x, 0., z);
            let target = line
                .path
                .iter()
                .min_by(|a, b| a.1.dist(p).total_cmp(&b.1.dist(p)))
                .unwrap()
                .0;
            // Centre the landing at the front door. Search along this curb, not
            // across the road, if a foundation or an open rail cut intervenes.
            let stop = (0..33)
                .find_map(|n| {
                    let d = target - 3.75 * dir
                        + ((n + 1) / 2) as f32 * if n % 2 == 0 { 1. } else { -1. };
                    let (body, yaw) = line.at(d, dir, 4.3);
                    let mut p = offset(body, yaw, 3.3, 3.75);
                    p.y = world::height(p.x, p.z);
                    ([0., -0.8, 0.8]
                        .into_iter()
                        .all(|z| clear(offset(p, yaw, 0., z)))
                        && landing(p, yaw))
                    .then_some(Stop {
                        name,
                        p,
                        yaw,
                        d,
                        dir,
                    })
                })
                .expect(name);
            line.stops.push(stop);
        }
        line
    }

    fn sample(&self, d: f32) -> Pos {
        let length = self.path.last().unwrap().0;
        let d = if self.circular {
            d.rem_euclid(length)
        } else {
            d.clamp(0., length)
        };
        let i = self
            .path
            .partition_point(|a| a.0 < d)
            .max(1)
            .min(self.path.len() - 1);
        let (l, a) = self.path[i - 1];
        let (r, b) = self.path[i];
        let u = (d - l) / (r - l);
        Pos::new(a.x + (b.x - a.x) * u, 0., a.z + (b.z - a.z) * u)
    }

    fn at(&self, d: f32, dir: f32, lane: f32) -> (Pos, f32) {
        // Average the swept centre over the wheelbase, rounding joined streets.
        let a = self.sample(d - 8. * dir);
        let b = self.sample(d + 8. * dir);
        let p = self.sample(d);
        let yaw = (b.x - a.x).atan2(b.z - a.z);
        let centre = Pos::new((a.x + 2. * p.x + b.x) / 4., 0., (a.z + 2. * p.z + b.z) / 4.);
        (offset(centre, yaw, lane, 0.), yaw)
    }

    // Continue on the sidewalk past the alighting point. Use the same
    // chainage and lane normals as the stop, not a chord across the block.
    pub fn curb(&self, k: usize, metres: f32) -> (Pos, f32) {
        let s = &self.stops[k];
        let (body, yaw) = self.at(s.d + s.dir * metres, s.dir, 4.3);
        (offset(body, yaw, 3.3, 3.75), yaw)
    }

    pub fn next(&self, k: usize) -> usize {
        (k + 1) % self.stops.len()
    }
    pub fn turning(&self, k: usize) -> bool {
        self.stops[k].dir != self.stops[self.next(k)].dir
    }
    pub fn destination(&self, k: usize) -> &'static str {
        if self.circular {
            self.stops[self.next(k)].name
        } else if self.stops[k].dir > 0. {
            self.stops[self.stops.len() / 2].name
        } else {
            self.stops[0].name
        }
    }
    pub fn distance(&self, k: usize) -> f32 {
        let delta = self.stops[self.next(k)].d - self.stops[k].d;
        if self.circular && delta < 0. {
            delta + self.path.last().unwrap().0
        } else {
            delta.abs()
        }
    }

    pub fn horizontal(&self, call: Call, tick: u64) -> (Pos, f32) {
        let k = call.k;
        let stop = &self.stops[k];
        let signal = self.signal(call);
        // A late green can leave too little time to reach the turning circle.
        // Reserve three ticks per metre after release (smoothstep peaks at
        // 0.5 m/tick), borrowing from the turn but keeping at least 110 ticks.
        let turn = if !self.turning(k) {
            0
        } else if let Some((line, _, go)) = signal {
            let approach = ((self.distance(k) - line) * 3.).ceil() as u64;
            (call.end - go).saturating_sub(approach).clamp(110, 180)
        } else {
            180
        };
        let run = if call.last {
            1
        } else {
            call.end - call.close - turn
        };
        let elapsed = tick.saturating_sub(call.close);
        let u = (elapsed as f32 / run as f32).min(1.);
        let distance = self.distance(k);
        let travel = if tick <= call.close {
            0.
        } else if let Some((line, arrive, go)) = signal {
            if tick < arrive {
                line * smooth(elapsed as f32 / (arrive - call.close) as f32)
            } else {
                let after = tick.saturating_sub(go) as f32 / (call.close + run - go) as f32;
                line + (distance - line) * smooth(after.min(1.))
            }
        } else {
            distance * smooth(u)
        };
        let merge = smooth((travel.min(distance - travel) / 32.).clamp(0., 1.));
        let (mut p, mut yaw) = self.at(stop.d + travel * stop.dir, stop.dir, 4.3 - 2.1 * merge);
        if call.bypass != 0 && yaw.cos() > 0.94 && p.x.abs() < 6. {
            // The street authority opens the east shoulder around a crash.
            // Retain the selected path until the tail has cleared, even if
            // the cones disappear or the player reloads during the merge.
            let dz = p.z - call.bypass as f32;
            let u = ((23. - dz.abs()) / 16.).clamp(0., 1.);
            let shift = 4.65 - p.x;
            p.x += shift * smooth(u);
            yaw -= (shift * dz.signum() * 6. * u * (1. - u) / 16.).atan();
        }
        if elapsed > run {
            let angle = PI * smooth(((elapsed - run) as f32 / turn as f32).min(1.));
            p = offset(p, yaw, 4.3 * (angle.cos() - 1.), 4.3 * angle.sin());
            yaw -= angle;
        }
        (p, yaw)
    }

    pub fn pose(&self, call: Call, tick: u64) -> Pose {
        let (mut p, yaw) = self.horizontal(call, tick);
        let elapsed = tick.saturating_sub(call.close);
        let wheels = [(-1., -3.4), (1., -3.4), (-1., 3.4), (1., 3.4)].map(|(x, z)| {
            let w = offset(p, yaw, x, z);
            world::height(w.x, w.z)
        });
        let [a, b, c, d] = wheels;
        let pitch = ((c + d - a - b) / 13.6).atan();
        let roll = ((b + d - a - c) / 4.).atan();
        let knee = (1. - elapsed as f32 / 20.).max(0.)
            * (call.end.saturating_sub(tick) as f32 / 20.).min(1.);
        let approach = (1. - call.end.saturating_sub(tick) as f32 / 20.).max(0.);
        p.y = (a + b + c + d) / 4. - 0.17 * knee.max(approach);
        Pose {
            p,
            yaw,
            pitch,
            roll,
            wheels,
        }
    }
}

fn smooth(u: f32) -> f32 {
    u * u * (3. - 2. * u)
}

pub(super) struct Pose {
    pub p: Pos,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub wheels: [f32; 4],
}
impl Pose {
    pub fn local(&self, x: f32, y: f32, z: f32) -> Pos {
        let v = Pos::new(x, y, z).rotated(self.yaw, self.pitch, self.roll);
        Pos::new(self.p.x + v.x, self.p.y + v.y, self.p.z + v.z)
    }
}
