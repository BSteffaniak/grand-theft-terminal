use super::*;

impl Rig {
    pub(super) fn active(self, g: &Game) -> bool {
        self.get(g, "load") > 0
    }
    pub(super) fn task(self, g: &Game) -> String {
        let loaded = self.active(g);
        match self {
            Bus => {
                let (x, z) = STOPS[self.stop(g)];
                format!(
                    "doors at {x:.0},{z:.0} · {} aboard · {:.0}m",
                    self.get(g, "load"),
                    self.pose(g).p.dist(ground(x, z))
                )
            }
            Hook | Bed if loaded => "unload car".into(),
            Hook | Bed => "back up to parked car & winch".into(),
            Launch if self.ski(g) => "launch ski in shallows".into(),
            Launch => "recover Sunhaven ski".into(),
            Blade if loaded => "raise blade".into(),
            Blade => "lower blade to push rubble".into(),
            Fork if loaded => "set pallet down".into(),
            Fork => "lift pallet".into(),
            Tractor if loaded => "unpin hay wagon".into(),
            Tractor => "hitch hay wagon".into(),
        }
    }
    pub(super) fn stop(self, g: &Game) -> usize {
        self.get(g, "stop") as usize % STOPS.len()
    }
    pub(super) fn cargo(self, g: &Game) -> Pose {
        if self.get(g, "placed") == 0 {
            let t = self.start();
            let z = match self {
                Fork => 2.,
                Blade => 3.1,
                Tractor => -4.8,
                Launch => -5.,
                _ => 0.,
            };
            return Pose {
                p: t.floor(0., z),
                ..t
            };
        }
        let read = |s| self.get(g, s) as f32 / 1000.;
        Pose {
            p: Pos::new(read("cx"), read("cy"), read("cz")),
            yaw: read("angle"),
        }
    }
    fn put(self, g: &mut Game, q: Pose) {
        self.set(g, "placed", 1);
        for (k, v) in [
            ("cx", q.p.x),
            ("cy", q.p.y),
            ("cz", q.p.z),
            ("angle", q.yaw),
        ] {
            self.set(g, k, (v * 1000.).round() as i32)
        }
    }
    pub(super) fn operate(self, g: &mut Game, t: Pose, i: usize) -> &'static str {
        match self {
            Bus => {
                let n = self.stop(g);
                let (x, z) = STOPS[n];
                if t.p.dist(ground(x, z)) > 8. {
                    return "Pull alongside the next orange post";
                }
                let fares = self.get(g, "load") * 3;
                g.players[i].cash = g.players[i].cash.saturating_add(fares);
                self.set(g, "load", [4, 6, 3][n]);
                self.set(g, "stop", ((n + 1) % STOPS.len()) as i32);
                "Doors open · fares collected · next stop marked"
            }
            Hook | Bed => self.winch(g, t),
            Launch => self.slip(g, t),
            _ => {
                if self.active(g) {
                    if self == Fork {
                        self.put(
                            g,
                            Pose {
                                p: t.floor(0., 2.),
                                ..t
                            },
                        );
                    }
                    self.set(g, "load", 0);
                    return "Equipment released";
                }
                let aim = match self {
                    Fork => 2.,
                    Tractor => -4.8,
                    _ => 3.1,
                };
                if self != Blade && self.cargo(g).p.dist(t.at(0., aim)) > 1.6 {
                    return "Line up with the load";
                }
                self.set(g, "load", 1);
                if !self.follow(g, t) {
                    self.set(g, "load", 0);
                    return "Clear the attachment";
                }
                "Equipment engaged"
            }
        }
    }
    fn winch(self, g: &mut Game, t: Pose) -> &'static str {
        let rear = t.floor(0., -self.length() - 2.6);
        if self.active(g) {
            let id = (self.get(g, "load") - 1) as usize;
            if self == Bed
                && g.cars.get(id).is_some_and(|c| c.pos.dist(t.p) < 3.)
                && !occupied(g, id)
            {
                let q = Pose { p: rear, ..t };
                if !q.clear(2., 1.)
                    || g.cars
                        .iter()
                        .enumerate()
                        .any(|(n, c)| n != id && rear.dist(c.pos) < 3.)
                {
                    return "Clear the ramp";
                }
                place(g, id, q)
            }
            self.set(g, "load", 0);
            return "Straps off";
        }
        let Some(id) = g
            .cars
            .iter()
            .enumerate()
            .filter(|(id, c)| {
                !c.traffic
                    && c.speed.abs() < 0.3
                    && !occupied(g, *id)
                    && c.pos.dist(rear) < 3.
                    && (c.pos.y - rear.y).abs() < 1.5
                    && [Hook, Bed]
                        .iter()
                        .all(|r| r.get(g, "load") != *id as i32 + 1)
            })
            .min_by_key(|(_, c)| (c.pos.dist(rear) * 100.) as i32)
            .map(|(id, _)| id)
        else {
            return "Reverse to an empty parked car";
        };
        self.set(g, "latched", 0);
        self.set(g, "load", id as i32 + 1);
        if !self.follow(g, t) {
            self.set(g, "load", 0);
            return "Winch obstructed";
        }
        "Car secured"
    }
}
fn occupied(g: &Game, id: usize) -> bool {
    g.players.iter().any(|p| p.car == Some(id))
}
fn place(g: &mut Game, id: usize, q: Pose) {
    let c = &mut g.cars[id];
    c.pos = q.p;
    c.yaw = q.yaw;
    c.speed = 0.;
    c.lateral = 0.;
    c.vertical = 0.;
    c.yaw_rate = 0.;
    c.pitch = 0.;
    c.roll = 0.;
}
// Drawbar pivots around the hitch; projecting the old axle onto its new
// radius gives tracking on turns and allows backing into a jackknife stop.
fn trailer(t: Pose, old: Pos) -> Option<Pose> {
    let h = t.at(0., -2.2);
    let yaw = (h.x - old.x).atan2(h.z - old.z);
    if (yaw - t.yaw).cos() < 0.24 {
        return None;
    }
    let axle = Pose { p: h, yaw };
    Some(Pose {
        p: axle.floor(0., -2.8),
        yaw,
    })
}
impl Rig {
    pub(super) fn follow(self, g: &mut Game, t: Pose) -> bool {
        if self == Bus || (self != Launch && !self.active(g)) {
            return true;
        }
        if matches!(self, Hook | Bed) {
            let id = (self.get(g, "load") - 1) as usize;
            let Some(c) = g.cars.get(id) else {
                self.set(g, "load", 0);
                return true;
            };
            if occupied(g, id)
                || c.traffic
                || c.pos.dist(t.p) > 9.
                || (self == Bed && c.pos.dist(t.p) > 3. && self.get(g, "latched") != 0)
            {
                self.set(g, "load", 0);
                return true;
            }
            let q = if self == Hook {
                let Some(q) = trailer(t, c.pos) else {
                    return false;
                };
                q
            } else {
                let mut p = t.floor(0., -1.);
                p.y += 0.65;
                Pose { p, ..t }
            };
            if !q.clear(2., 1.)
                || g.cars
                    .iter()
                    .enumerate()
                    .any(|(n, c)| n != id && q.p.dist(c.pos) < 2.4 && (q.p.y - c.pos.y).abs() < 2.)
            {
                return false;
            }
            place(g, id, q);
            if self == Bed {
                self.set(g, "latched", 1);
            }
            return true;
        }
        let old = self.cargo(g);
        let q = match self {
            Fork => {
                let mut p = t.floor(0., 2.);
                p.y += 0.85;
                Pose { p, ..t }
            }
            Blade => {
                let target = t.floor(0., 3.1);
                if target.dist(old.p) > 1.25 || t.p.dist(old.p) >= 3.1 {
                    return true;
                }
                Pose { p: target, ..t }
            }
            _ => {
                let Some(q) = trailer(t, old.p) else {
                    return false;
                };
                q
            }
        };
        if !q.clear(
            if matches!(self, Tractor | Launch) {
                1.8
            } else {
                0.6
            },
            0.8,
        ) {
            return false;
        }
        self.put(g, q);
        true
    }
    // Marine's stored flag hides the ski at its berth. A dock retrieval
    // supersedes the trailer reservation; never duplicate or steal a rider.
    pub(super) fn ski(self, g: &Game) -> bool {
        self.active(g) && g.changes.get("service/marine/0/seat") == Some(&-1)
    }
    fn slip(self, g: &mut Game, t: Pose) -> &'static str {
        let a = self.cargo(g);
        let stern = a.at(0., -2.5);
        let key = "service/marine/0/seat";
        if self.ski(g) {
            if world::height(stern.x, stern.z) > -0.5 || t.p.y < 0. {
                return "Back trailer into water · keep cab dry";
            }
            g.changes.remove(key);
            for (k, v) in [
                ("x", stern.x * 100.),
                ("z", stern.z * 100.),
                ("yaw", a.yaw * 1000.),
            ] {
                g.changes
                    .insert(format!("service/marine/0/{k}"), v.round() as i32);
            }
            self.set(g, "load", 0);
            return "Ski afloat · swim out and board";
        }
        self.set(g, "load", 0);
        if g.changes.get(key).is_some_and(|&v| v > 0) {
            return "Ski in use";
        }
        let dock = ground(5241., -6500.);
        let ski = match (
            g.changes.get("service/marine/0/x"),
            g.changes.get("service/marine/0/z"),
        ) {
            (Some(&x), Some(&z)) => Pos::new(x as f32 / 100., 0., z as f32 / 100.),
            _ => dock,
        };
        if stern.dist(ski) > 10. {
            return "Reverse to Sunhaven East ski";
        }
        for f in ["x", "z", "yaw", "speed"] {
            g.changes.remove(&format!("service/marine/0/{f}"));
        }
        g.changes.insert(key.into(), -1);
        self.set(g, "load", 1);
        "Ski secured to trailer"
    }
}
