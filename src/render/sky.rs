//! Low-frequency cloud decks sampled in world directions. The projection
//! compresses toward the horizon; soften it before cells undersample the field.
use super::{Vec3, Weather, mix, smooth};

fn noise(x: f32, y: f32) -> f32 {
    let corner = |i: i32, j: i32| {
        let n = (i as u32).wrapping_mul(0x9e3779b9) ^ (j as u32).wrapping_mul(0x85ebca6b);
        let h = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
        (h >> 16) as f32 / 65535.
    };
    let i = x.floor() as i32;
    let j = y.floor() as i32;
    let u = smooth(x - i as f32);
    let v = smooth(y - j as f32);
    let row = |k| corner(i, k) * (1. - u) + corner(i + 1, k) * u;
    row(j) * (1. - v) + row(j + 1) * v
}

impl Weather {
    pub(super) fn sky(&self, ray: Vec3) -> u32 {
        let ray = ray.scale(1. / ray.length());
        let h = ray.y as f32;
        let horizon = self.skyline(ray);
        if h <= 0. {
            return horizon;
        }
        let facing = ray.dot(self.sun).clamp(0., 1.) as f32;
        let direct = (1. - self.overcast) * smooth((self.sun.y as f32 + 0.12) * 8.);
        let glow = facing.powi(10) * direct;
        let elevation = smooth((h * 1.33).sqrt());
        let mut sky = mix(horizon, self.zenith, elevation);
        sky = mix(sky, 0xffbd75, glow * (0.16 + 0.59 * self.twilight));
        sky = mix(sky, 0xffebad, facing.powi(110) * direct * 0.8);
        sky = mix(sky, 0xfffef0, smooth((facing - 0.9986) * 1200.) * direct);

        let scale = 2.5 / (h + 0.20);
        let x = ray.x as f32 * scale - self.drift.0;
        let z = ray.z as f32 * scale + self.drift.1;
        let bank = noise(x, z);
        let detail = noise(2.1 * x - 1.3 * z, 1.3 * x + 2.1 * z);
        let field = 0.67 * bank + 0.23 * detail + 0.10 * noise(5.1 * x, 6.2 * z);
        let density = field + 0.48 * self.front.cloud - 0.63;
        let cover = smooth((density + 0.08) * 5.5) * smooth(h * 11.);
        // Backlit outer edges, a cooler underside and a dark rain shelf.
        let core = smooth((density + 0.02) * 3.3);
        let body = mix(self.cloud, self.cloud_base, core * (0.95 - 0.40 * detail));
        let rim = mix(body, 0xfff4cb, glow * (1. - core) * 0.94);
        let deck = mix(sky, rim, cover * (0.89 - 0.28 * self.overcast));
        mix(deck, horizon, self.front.fog * 0.75)
    }
}
