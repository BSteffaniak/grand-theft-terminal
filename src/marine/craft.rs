use super::*;

// One shared pair per station. Under way, the seat pose is authoritative;
// only unattended craft need an anchor recorded in the save.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Boat(usize);
impl Boat {
    pub fn all() -> impl Iterator<Item = Self> {
        (0..2 * BAYS.len()).map(Self)
    }
    pub fn bay(self) -> Bay {
        BAYS[self.0 / 2]
    }
    pub fn sail(self) -> bool {
        self.0 % 2 == 1
    }
    pub fn name(self) -> &'static str {
        if self.sail() { "sailboat" } else { "jet ski" }
    }
    fn side(self) -> f32 {
        if self.sail() { 12. } else { 0. }
    }
    pub fn dock(self) -> Pos {
        self.bay().point(self.side(), 0.)
    }
    fn start(self) -> Pos {
        self.bay().point(self.side(), 16.)
    }
    fn key(self, f: &str) -> String {
        format!("service/marine/{}/{f}", self.0)
    }
    fn get(self, g: &Game, f: &str) -> i32 {
        g.changes.get(&self.key(f)).copied().unwrap_or_default()
    }
    fn seat(self, g: &Game) -> i32 {
        const SEATS: [&str; BAYS.len() * 2] = [
            "service/marine/0/seat",
            "service/marine/1/seat",
            "service/marine/2/seat",
            "service/marine/3/seat",
            "service/marine/4/seat",
            "service/marine/5/seat",
        ];
        g.changes.get(SEATS[self.0]).copied().unwrap_or_default()
    }
    pub fn owner(self, g: &Game) -> Option<usize> {
        let seat = usize::try_from(self.seat(g)).ok()?.checked_sub(1)?;
        Self::valid_rider(g, seat)
    }
    fn valid_rider(g: &Game, seat: usize) -> Option<usize> {
        let p = g.players.get(seat)?;
        // A respawn on a bridge is not a rider. Allow the jet ski's wake jump.
        (p.car.is_none()
            && p.train.is_none()
            && level(p.pos)
                .is_some_and(|y| (p.pos.y - y).abs() < 2.5 && y > world::height(p.pos.x, p.pos.z)))
        .then_some(seat)
    }
    fn assigned(g: &Game, i: usize) -> Option<Self> {
        Self::all().find(|b| b.seat(g) == i as i32 + 1)
    }
    pub fn rider(g: &Game, i: usize) -> Option<Self> {
        let boat = Self::assigned(g, i)?;
        Self::valid_rider(g, i).map(|_| boat)
    }
    // Validity depends on the player alone. Keep the first valid assignment,
    // but clear every stale one after a respawn, in fleet order.
    pub fn rider_or_release(g: &mut Game, i: usize) -> Option<Self> {
        let first = Self::assigned(g, i)?;
        if Self::valid_rider(g, i).is_some() {
            return Some(first);
        }
        first.clear(g);
        for boat in Self::all().skip(first.0 + 1) {
            if boat.seat(g) == i as i32 + 1 {
                boat.clear(g);
            }
        }
        None
    }
    pub fn stored(self, g: &Game) -> bool {
        self.seat(g) == -1
    }
    fn speed_key(self) -> &'static str {
        static KEYS: std::sync::LazyLock<[String; BAYS.len() * 2]> =
            std::sync::LazyLock::new(|| std::array::from_fn(|i| Boat(i).key("speed")));
        &KEYS[self.0]
    }
    pub fn speed(self, g: &Game) -> f32 {
        g.changes.get(self.speed_key()).copied().unwrap_or_default() as f32 / 1000.
    }
    pub fn pose(self, g: &Game) -> (Pos, f32) {
        if let Some(i) = self.owner(g) {
            return (g.players[i].pos, g.players[i].yaw);
        }
        if g.changes.contains_key(&self.key("x")) {
            let mut p = Pos::new(
                self.get(g, "x") as f32 / 100.,
                0.,
                self.get(g, "z") as f32 / 100.,
            );
            p.y = level(p).unwrap_or_default();
            (p, self.get(g, "yaw") as f32 / 1000.)
        } else {
            (self.start(), self.bay().yaw)
        }
    }
    fn clear(self, g: &mut Game) {
        for f in ["seat", "x", "z", "yaw", "speed"] {
            g.changes.remove(&self.key(f));
        }
    }
    pub fn store(self, g: &mut Game, i: usize) {
        let retrieve = self.stored(g);
        self.clear(g);
        if !retrieve {
            g.changes.insert(self.key("seat"), -1);
        }
        let action = if retrieve { "retrieved" } else { "stored" };
        g.players[i].say(g.tick, format!("{} {action}", self.name()));
    }
    pub fn board(self, g: &mut Game, i: usize, launch: bool) {
        let (pos, yaw) = if launch {
            (self.start(), self.bay().yaw)
        } else {
            self.pose(g)
        };
        if depth(pos) < 0.5 {
            return;
        }
        self.clear(g);
        g.changes.insert(self.key("seat"), i as i32 + 1);
        let p = &mut g.players[i];
        reset(p);
        p.pos = pos;
        p.yaw = yaw;
        p.say(
            g.tick,
            if self.sail() {
                "Sail · W sheet in · steer across wind for speed"
            } else {
                "Jet ski · W throttle · Space at the white wake"
            },
        );
    }
    fn leave(self, g: &mut Game, i: usize) {
        self.clear(g);
        let p = &mut g.players[i];
        reset(p);
        if p.pos.dist(self.dock()) < 20. {
            p.pos = self.dock();
            p.pos.y = world::height(p.pos.x, p.pos.z);
        } else {
            for (f, v) in [
                ("x", p.pos.x * 100.),
                ("z", p.pos.z * 100.),
                ("yaw", p.yaw * 1000.),
            ] {
                g.changes.insert(self.key(f), v.round() as i32);
            }
            let step = Pos::new(1.9, 0., 0.).rotated(p.yaw, 0., 0.);
            let side = Pos::new(p.pos.x + step.x, 0., p.pos.z + step.z);
            if depth(side) > 0. && side.x.abs() <= 10000. && side.z.abs() <= 9000. {
                p.pos = side;
            }
            p.pos.y = afloat(p.pos);
            p.say(g.tick, "Anchored · hold Space to dive · E reboard");
        }
    }
    pub fn prompt(self, g: &Game, i: usize) -> String {
        let action = if g.players[i].pos.dist(self.dock()) < 20. {
            "E dock"
        } else {
            "E anchor"
        };
        let tip = if !self.sail() && over_wake(g, i) {
            "Space jump".into()
        } else {
            chart::course(g, i)
        };
        format!(
            "{} {:.0} km/h · {action} · {tip}",
            self.name(),
            self.speed(g) * 3.6
        )
    }
    pub fn drive(self, g: &mut Game, i: usize, cmd: Input) {
        let p = &g.players[i];
        let surface = level(p.pos).expect("rider in navigable water");
        if cmd.action == 'e' && p.pos.y < surface + 0.2 {
            return self.leave(g, i);
        }
        let old = p.yaw - cmd.turn * 0.076 - cmd.look_yaw;
        let steer = (cmd.turn + cmd.strafe + cmd.look_yaw / 0.076).clamp(-1., 1.);
        let yaw = (old + steer * DT * if self.sail() { 0.8 } else { 2.1 }).rem_euclid(TAU);
        // A slowly veering easterly current of air. Keep a little headway
        // into the wind for manoeuvring, with best speed on a beam reach.
        let wind = FRAC_PI_2 + 0.65 * (TAU * (g.tick % 18000) as f32 / 18000.).sin();
        let top = if self.sail() {
            4. + 8. * (yaw - wind).sin().abs() + 2. * (yaw - wind).cos()
        } else {
            26.
        };
        let mut speed = self.speed(g);
        let wake = !self.sail() && over_wake(g, i);
        let jump = wake && cmd.handbrake && !p.jump_held && speed > 8. && p.pos.y <= surface;
        let brake = cmd.handbrake && !wake && p.pos.y <= surface;
        let target = if brake {
            0.
        } else {
            cmd.forward * if cmd.forward < 0. { 4. } else { top }
        };
        let accel = if brake {
            16.
        } else if self.sail() {
            2.4
        } else if cmd.forward == 0. {
            4.
        } else {
            10.
        };
        speed += (target - speed).clamp(-accel * DT, accel * DT);
        let p = &mut g.players[i];
        p.yaw = yaw;
        let d = Pos::new(0., 0., speed * DT).rotated(yaw, 0., 0.);
        let next = Pos::new(p.pos.x + d.x, 0., p.pos.z + d.z);
        let draft = if self.sail() { 1.2 } else { 0.55 };
        if next.x.abs() <= 10000. && next.z.abs() <= 9000. && depth(next) >= draft {
            p.pos.x = next.x;
            p.pos.z = next.z;
        } else {
            speed = 0.;
        }
        if jump {
            p.vertical_speed = 6.8;
            p.say(g.tick, "Wake jump!");
        }
        p.jump_held = cmd.handbrake;
        p.vertical_speed -= 12. * DT;
        let water = level(p.pos).unwrap_or(surface);
        p.pos.y = water + (p.pos.y - surface + p.vertical_speed * DT).max(0.);
        if p.pos.y == water {
            p.vertical_speed = 0.;
        }
        crate::jobs::keys::store(g, self.speed_key(), (speed * 1000.).round() as i32);
    }
}

fn over_wake(g: &Game, i: usize) -> bool {
    let p = g.players[i].pos;
    BAYS.iter().any(|b| p.dist(b.crest()) < 10.)
        || Boat::all().any(|b| {
            let Some(j) = b.owner(g) else {
                return false;
            };
            if i == j || b.speed(g) < 5. {
                return false;
            }
            let q = &g.players[j];
            let rel = Pos::new(p.x - q.pos.x, 0., p.z - q.pos.z).unrotated(q.yaw, 0., 0.);
            (-10. ..-2.).contains(&rel.z) && (rel.x.abs() + rel.z * 0.4).abs() < 1.5
        })
}
