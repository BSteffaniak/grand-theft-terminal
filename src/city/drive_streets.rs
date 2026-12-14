//! Survey-derived street furniture and local foot trips. No independent
//! street coordinates: every crossing and footpath comes from a road chord.
use super::*;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug)]
pub(super) struct Crossing {
    pub center: Pos,
    pub headings: [f32; 2],
    pub phase: u64,
}
impl Crossing {
    pub(super) fn light(self, t: u64, axis: usize) -> Light {
        match (t % 600 + self.phase + 300 * axis as u64) % 600 {
            0..=233 => Light::Green,
            234..=269 => Light::Amber,
            _ => Light::Red,
        }
    }
    pub fn limit(self, c: &Car, t: u64) -> Option<f32> {
        let dx = self.center.x - c.pos.x;
        let dz = self.center.z - c.pos.z;
        if dx.abs() > 36. || dz.abs() > 36. {
            return None;
        }
        for (axis, yaw) in self.headings.into_iter().enumerate() {
            let alignment = (yaw - c.yaw).cos();
            if alignment.abs() < 0.87 {
                continue;
            }
            let (s, k) = yaw.sin_cos();
            let ahead = (s * dx + k * dz) * alignment.signum();
            if (8.0..36.).contains(&ahead)
                && (k * dx - s * dz).abs() < 5.5
                && self.light(t, axis) != Light::Green
            {
                return Some(((ahead - 10.).max(0.) * 5.).sqrt());
            }
        }
        None
    }
    fn render(self, out: &mut Vec<Block>, g: &Game) {
        for (axis, yaw) in self.headings.into_iter().enumerate() {
            let color = match life::override_light(g, self.center, self.light(g.tick, axis)) {
                Light::Green => 0x42ff87,
                Light::Amber => 0xffbd27,
                Light::Red => 0xff2924,
            };
            for facing in [yaw, yaw + PI] {
                let (s, k) = facing.sin_cos();
                let p = ground(
                    self.center.x + k * 6.6 - s * 8.,
                    self.center.z - s * 6.6 - k * 8.,
                );
                for (y, z, w, h, d, paint) in [
                    (1.6, 0., 0.12, 3.2, 0.12, 0x39404b),
                    (3.35, 0., 0.5, 0.84, 0.5, 0x252937),
                    (3.35, -0.27, 0.33, 0.37, 0.1, color),
                ] {
                    out.push(Block::part(
                        p,
                        Pos::new(0., y, z),
                        Pos::new(w, h, d),
                        paint,
                        facing,
                        0.,
                        0.,
                    ));
                }
            }
        }
    }
}

struct Walk {
    path: Vec<(f32, f32)>,
    length: f32,
    seed: u32,
}
impl Walk {
    fn sample(&self, t: u64, slot: u32) -> Option<Walker> {
        let hash = self.seed.wrapping_add(slot.wrapping_mul(0x9e3779b9));
        let now = env::minutes(t) as f32 + (t % 450) as f32 / 450.;
        let courier = slot < 6;
        let start = if courier {
            let offset = (hash % 24) as f32;
            let start = ((now + offset) / 24.).floor() * 24. - offset;
            if !(330.0..1320.).contains(&start) {
                return None;
            }
            let (x, z) = self.path[0];
            let depart = t.saturating_sub((now as u64 - start as u64) * 450 + t % 450);
            if slot.is_multiple_of(2) && env::rain_at(depart, x, z) {
                return None;
            }
            start
        } else {
            match slot % 4 {
                0 => 340. + (hash % 45) as f32,
                1 => 390. + (hash % 175) as f32,
                2 => 640. + (hash % 200) as f32,
                _ => 925. + (hash % 190) as f32,
            }
        };
        let back = start
            + if courier {
                12.
            } else {
                240. + (hash % 65) as f32
            };
        let speed = 18. + (hash % 7) as f32;
        let distance = if now >= back {
            self.length - (now - back) * speed
        } else {
            (now - start) * speed
        };
        if !(0.0..self.length).contains(&distance) {
            return None;
        }
        let mut w = trip(&self.path, distance)?;
        if now >= back {
            w.yaw += PI;
        }
        Some(w)
    }
}
#[derive(Default)]
pub(super) struct Streets {
    pub crossings: Vec<Crossing>,
    walks: Vec<Walk>,
}
fn crossing(a: Pos, b: Pos, c: Pos, d: Pos) -> Option<Pos> {
    let (x, z) = (b.x - a.x, b.z - a.z);
    let (u, v) = (d.x - c.x, d.z - c.z);
    let det = x * v - z * u;
    if det.abs() <= 0.72 * a.dist(b) * c.dist(d) {
        return None;
    }
    let (dx, dz) = (c.x - a.x, c.z - a.z);
    let t = (dx * v - dz * u) / det;
    let q = (dx * z - dz * x) / det;
    if !(0.0..=1.).contains(&t) || !(0.0..=1.).contains(&q) {
        return None;
    }
    let y = a.y + t * (b.y - a.y);
    if (y - (c.y + q * (d.y - c.y))).abs() > 0.65 {
        return None;
    }
    Some(Pos::new(a.x + t * x, y, a.z + t * z))
}
impl Streets {
    fn compile() -> Self {
        let mut city = Self::default();
        let mut previous = Vec::<(Pos, Pos)>::new();
        for (_, road) in world::road_routes() {
            let limit = previous.len();
            let mut walk = Vec::new();
            let mut length = 0.;
            for pair in road.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if !world::downtown(a.x, a.z) {
                    walk.clear();
                    length = 0.;
                    continue;
                }
                if a.dist(b) < 0.01 {
                    continue;
                }
                for &(c, d) in &previous[..limit] {
                    if (a.x - c.x).abs() > 12. || (a.z - c.z).abs() > 12. {
                        continue;
                    }
                    let Some(center) = crossing(a, b, c, d) else {
                        continue;
                    };
                    if center.z.abs() < 24.
                        || (center.x + 480.).abs() < 24.
                        || city.crossings.iter().any(|j| j.center.dist(center) < 36.)
                    {
                        continue;
                    }
                    city.crossings.push(Crossing {
                        center,
                        headings: [(b.x - a.x).atan2(b.z - a.z), (d.x - c.x).atan2(d.z - c.z)],
                        phase: city.crossings.len() as u64 * 137 % 600,
                    });
                }
                previous.push((a, b));
                let side = if city.walks.len().is_multiple_of(2) {
                    7.7
                } else {
                    -7.7
                };
                let p = drive::offset(a, a, b, side, 0.);
                if p.z.abs() < 5.
                    || world::road_distance(p.x, p.z) < 6.4
                    || world::solid(ground(p.x, p.z))
                {
                    walk.clear();
                    length = 0.;
                    continue;
                }
                if let Some(&(x, z)) = walk.last() {
                    length += p.dist(Pos::new(x, 0., z));
                }
                walk.push((p.x, p.z));
                if length >= 48. {
                    city.walks.push(Walk {
                        path: std::mem::take(&mut walk),
                        length,
                        seed: (city.walks.len() as u32 + 1).wrapping_mul(0x85ebca6b),
                    });
                    length = 0.;
                }
            }
        }
        city
    }
    pub fn render(&self, eye: Pos, g: &Game, out: &mut Vec<Block>) {
        let t = g.tick;
        for j in &self.crossings {
            if eye.dist(j.center) < 100. {
                j.render(out, g);
            }
        }
        for (index, walk) in self.walks.iter().enumerate() {
            let (x, z) = walk.path[0];
            if (eye.x - x).hypot(eye.z - z) > 90. + walk.length {
                continue;
            }
            for slot in 0..18 {
                if let Some(w) = walk.sample(t, slot) {
                    let p = ground(w.x, w.z);
                    let d = eye.dist(p);
                    if d < 90. {
                        draw_person(out, p, w, 32 + index as u32 * 18 + slot, t, true, d < 38.);
                    }
                }
            }
        }
    }
}
pub(super) fn streets() -> &'static Streets {
    static STREETS: OnceLock<Streets> = OnceLock::new();
    STREETS.get_or_init(Streets::compile)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_junction_for_disconnected_or_stacked_chords() {
        let a = Pos::new(-3., 0., 0.);
        let b = Pos::new(3., 0., 0.);
        let cross = |x, y| crossing(a, b, Pos::new(x, y, -3.), Pos::new(x, y, 3.));
        assert!(cross(0., 0.).is_some());
        assert!(cross(0., 5.).is_none());
        assert!(cross(4., 0.).is_none());
    }
    #[test]
    fn local_trips_and_lights_follow_survey() {
        let city = streets();
        assert!(city.crossings.len() > 8 && city.walks.len() > 20);
        let mut active = 0;
        for j in &city.crossings {
            assert!(world::road_distance(j.center.x, j.center.z) < 0.01);
            for t in 0..600 {
                assert!(j.light(t, 0) != Light::Green || j.light(t, 1) != Light::Green);
            }
        }
        for walk in &city.walks {
            for slot in 0..18 {
                if let Some(w) = walk.sample(0, slot) {
                    active += 1;
                    assert!((5.5..9.).contains(&world::road_distance(w.x, w.z)), "{w:?}");
                    assert_eq!(walk.sample(0, slot), Some(w));
                }
            }
        }
        eprintln!("{} walks, {active} morning trips", city.walks.len());
        assert!(active > 10);
    }
}
