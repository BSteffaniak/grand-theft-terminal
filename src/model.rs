use serde::{Deserialize, Serialize};
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Input {
    pub forward: f32,
    pub turn: f32,
    pub strafe: f32,
    pub run: bool,
    pub action: char,
    #[serde(default)]
    pub look_yaw: f32,
    #[serde(default)]
    pub handbrake: bool,
}
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pos {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
impl Pos {
    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    /// Body-local right/up/forward to world. Roll raises the right side, pitch raises the nose.
    pub fn rotated(self, yaw: f32, pitch: f32, roll: f32) -> Self {
        let (s, c) = roll.sin_cos();
        let x = c * self.x - s * self.y;
        let y = s * self.x + c * self.y;
        let (s, c) = pitch.sin_cos();
        let z = c * self.z - s * y;
        let y = s * self.z + c * y;
        let (s, c) = yaw.sin_cos();
        Self::new(c * x + s * z, y, c * z - s * x)
    }
    pub fn unrotated(self, yaw: f32, pitch: f32, roll: f32) -> Self {
        let (s, c) = yaw.sin_cos();
        let x = c * self.x - s * self.z;
        let z = s * self.x + c * self.z;
        let (s, c) = pitch.sin_cos();
        let y = c * self.y - s * z;
        let z = s * self.y + c * z;
        let (s, c) = roll.sin_cos();
        Self::new(c * x + s * y, c * y - s * x, z)
    }
    pub fn dist(self, b: Self) -> f32 {
        (self.x - b.x).hypot(self.z - b.z)
    }
}
/// Authoritative animation state, stepped at 30 Hz, never at render time.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gait {
    #[serde(default)]
    pub airborne: bool,
    pub weight: u8,
    pub run: u8,
    pub heading: i8, // degrees relative to look yaw, backpedalling handled by phase
}
impl Gait {
    pub const STEPS: u8 = 5;
    pub fn blend(self) -> (f32, f32) {
        let ease = |n: u8| {
            let t = f32::from(n.min(Self::STEPS)) / f32::from(Self::STEPS);
            t * t * (3. - 2. * t)
        };
        (ease(self.weight), ease(self.run))
    }
    pub fn cycle(self) -> f32 {
        1.55 + 1.7 * self.blend().1
    }
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Player {
    #[serde(default)]
    pub vertical_speed: f32,
    #[serde(default)]
    pub jump_held: bool,
    #[serde(default)]
    pub jump_floor: Option<f32>,
    #[serde(default)]
    pub perched: bool,
    #[serde(default)]
    pub drift: [f32; 2],
    #[serde(default)]
    pub gait: Gait,
    // One turn per stride; quantised for stable network/replay poses.
    #[serde(default)]
    pub stride: u16,
    #[serde(default)]
    pub moving: bool,
    pub pos: Pos,
    pub yaw: f32,
    pub cash: i32,
    pub hp: i32,
    pub heat: u32,
    pub car: Option<usize>,
    pub train: Option<usize>,
    pub msg: String,
    pub until: u64,
    pub owned: Vec<usize>,
    pub job: String,
    pub goal: Option<Pos>,
    pub score: u32,
    pub home: Option<Pos>,
    pub cooldown: u64,
    pub job_start: u64,
    pub visited: Vec<String>,
}
impl Player {
    pub fn step_gait(&mut self, origin: Pos, run: bool) {
        let travel = self.pos.dist(origin);
        self.moving = travel > 0.0001;
        let gait = &mut self.gait;
        let ramp = |n: u8, active| {
            if active {
                n.saturating_add(1).min(Gait::STEPS)
            } else {
                n.saturating_sub(1)
            }
        };
        gait.weight = ramp(gait.weight, self.moving);
        gait.run = ramp(gait.run, self.moving && run);
        let steer = |target: i8| {
            target.clamp(
                gait.heading.saturating_sub(18),
                gait.heading.saturating_add(18),
            )
        };
        if !self.moving {
            gait.heading = steer(0);
            return;
        }
        let local =
            Pos::new(self.pos.x - origin.x, 0., self.pos.z - origin.z).unrotated(self.yaw, 0., 0.);
        // A pure strafe may pick up a tiny longitudinal component from world rounding.
        let reverse = local.z < -0.01 * travel;
        let sign = if reverse { -1. } else { 1. };
        let angle = (local.x * sign).atan2(local.z.abs()).to_degrees().round() as i8;
        gait.heading = steer(angle);
        let delta = (travel * 65536. / gait.cycle()).round() as u16;
        self.stride = if reverse {
            self.stride.wrapping_sub(delta)
        } else {
            self.stride.wrapping_add(delta)
        };
    }
    pub fn say(&mut self, t: u64, s: impl Into<String>) {
        self.msg = s.into();
        self.until = t + 120;
    }
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Car {
    pub pitch: f32,
    pub roll: f32,
    pub lateral: f32,
    pub yaw_rate: f32,
    pub steer: f32,
    pub vertical: f32,
    pub spin: f32,
    pub suspension: [f32; 4],
    pub pos: Pos,
    pub yaw: f32,
    pub speed: f32,
    pub traffic: bool,
    pub color: u32,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Game {
    pub tick: u64,
    pub players: Vec<Player>,
    pub cars: Vec<Car>,
    pub pvp: bool,
    pub changes: std::collections::BTreeMap<String, i32>,
}
#[cfg(feature = "client")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}
#[cfg(feature = "client")]
impl Default for Look {
    fn default() -> Self {
        Self {
            yaw: 0.,
            pitch: 0.,
            zoom: 1.,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Box,
    Bevel,
    Drum,
    Spire,
    Dome,
    Hip,
    Vault,
    Crown,
    Palm,
    Column,
    Chassis,
    Glass,
    Roof,
    Jacket,
    Coat,
    Trousers,
    Thigh,
    Shin,
    Sleeve,
    Forearm,
    Knuckle,
    Hand,
    Sneaker,
    Sole,
    Face,
    Hair,
    Satchel,
    DistantLimb,
}
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub shape: Shape,
    pub pitch: f32,
    pub roll: f32,
    pub wheel: bool,
    pub pos: Pos,
    pub size: Pos,
    pub color: u32,
    pub yaw: f32,
}
impl Block {
    pub fn shaped(mut self, shape: Shape) -> Self {
        self.shape = shape;
        self
    }
    pub fn part(
        origin: Pos,
        local: Pos,
        size: Pos,
        color: u32,
        yaw: f32,
        pitch: f32,
        roll: f32,
    ) -> Self {
        let d = local.rotated(yaw, pitch, roll);
        Self {
            pos: Pos::new(origin.x + d.x, origin.y + d.y, origin.z + d.z),
            size,
            color,
            yaw,
            pitch,
            roll,
            shape: Shape::Box,
            wheel: false,
        }
    }
    pub fn new(pos: Pos, x: f32, y: f32, z: f32, color: u32) -> Self {
        Self {
            pos,
            size: Pos::new(x, y, z),
            color,
            yaw: 0.,
            pitch: 0.,
            roll: 0.,
            shape: Shape::Box,
            wheel: false,
        }
    }
}
