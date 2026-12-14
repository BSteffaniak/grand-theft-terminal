use serde::{Deserialize, Serialize};
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Input {
    pub forward: f32,
    pub turn: f32,
    pub strafe: f32,
    pub run: bool,
    pub action: char,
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
    pub fn dist(self, b: Self) -> f32 {
        (self.x - b.x).hypot(self.z - b.z)
    }
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Player {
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
pub struct Car {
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
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub pos: Pos,
    pub size: Pos,
    pub color: u32,
    pub yaw: f32,
}
impl Block {
    pub fn new(pos: Pos, x: f32, y: f32, z: f32, color: u32) -> Self {
        Self {
            pos,
            size: Pos::new(x, y, z),
            color,
            yaw: 0.,
        }
    }
}
