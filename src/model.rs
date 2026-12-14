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
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Player {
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
