//! Local x runs along the tracks, local z points to the left of outbound trains.
use super::*;

const NORTH_STOPS: [&str; 6] = [
    "Lock Junction",
    "Lower Steps",
    "Switchback North",
    "Fern Hill",
    "Quarry",
    "North Heights",
];
const COAST_STOPS: [&str; 9] = [
    "Breakwater Quay",
    "Gull Point",
    "Ship Canal",
    "Lock Junction",
    "Harbor Mouth",
    "Marina",
    "Prism Link",
    "Racecourse",
    "Lap Bell",
];

pub(super) const NORTH_FIRST: usize = TRAINS;
const COAST_FIRST: usize = NORTH_FIRST + NORTH_STOPS.len() - 1;
pub(super) const COUNT: usize = COAST_FIRST + COAST_STOPS.len() - 1;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Line {
    Ridge,
    North,
    Coast,
}
impl Line {
    pub fn for_id(id: usize) -> Self {
        let id = id % COUNT;
        if id < NORTH_FIRST {
            Self::Ridge
        } else if id < COAST_FIRST {
            Self::North
        } else {
            Self::Coast
        }
    }
    pub fn first(self) -> usize {
        match self {
            Self::Ridge => 0,
            Self::North => NORTH_FIRST,
            Self::Coast => COAST_FIRST,
        }
    }
    pub fn stops(self) -> &'static [&'static str] {
        match self {
            Self::Ridge => &STOPS,
            Self::North => &NORTH_STOPS,
            Self::Coast => &COAST_STOPS,
        }
    }
    pub fn legs(self) -> usize {
        self.stops().len() - 1
    }
    pub fn start(self) -> f32 {
        match self {
            Self::Ridge => -END,
            Self::North => -928.,
            Self::Coast => -1920.,
        }
    }
    pub fn end(self) -> f32 {
        self.start() + self.legs() as f32 * SPACING
    }
    pub fn index(self, x: f32) -> usize {
        (((x - self.start()) / SPACING).round() as usize).min(self.legs())
    }
    pub fn name(self, x: f32) -> &'static str {
        self.stops()[self.index(x)]
    }
    pub fn terminal(self, x: f32) -> bool {
        x == self.start() || x == self.end()
    }
    pub fn transfer(self, x: f32) -> Option<(Self, f32, &'static str)> {
        match (self, self.index(x)) {
            (Self::Ridge, 9) => Some((Self::North, 32., "N")),
            (Self::North, 2) => Some((Self::Ridge, -480., "S")),
            (Self::North, 0) => Some((Self::Coast, -480., "S")),
            (Self::Coast, 3) => Some((Self::North, -928., "N")),
            _ => None,
        }
    }
    pub fn local(self, p: Pos) -> (f32, f32) {
        match self {
            Self::Ridge => (p.x, p.z),
            Self::North => (p.z, -480. - p.x),
            Self::Coast => (p.x, p.z + 960.),
        }
    }
    pub fn world(self, x: f32, y: f32, z: f32) -> Pos {
        match self {
            Self::Ridge => Pos::new(x, y, z),
            Self::North => Pos::new(-480. - z, y, x),
            Self::Coast => Pos::new(x, y, z - 960.),
        }
    }
    pub fn ground(self, x: f32, z: f32) -> f32 {
        let p = self.world(x, 0., z);
        crate::world::height(p.x, p.z)
    }
    pub fn ids(self) -> impl Iterator<Item = usize> {
        let base = self.first()..self.first() + self.legs();
        base.clone().chain(base.map(|id| id + COUNT))
    }
    pub fn track(self, x: f32) -> f32 {
        let distance = (x - self.start()).min(self.end() - x);
        TRACK * smooth(((distance - 18.) / 144.).clamp(0., 1.))
    }
    pub fn color(self) -> u32 {
        match self {
            Self::Ridge => IRON,
            Self::North => 0x9061ce,
            Self::Coast => 0x238aba,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Ridge => "Ridge",
            Self::North => "North line",
            Self::Coast => "Coast",
        }
    }
    // The North line is a quarter turn; swapping box extents is exact.
    pub fn block(self, p: Pos, w: f32, h: f32, d: f32, color: u32) -> Block {
        let pos = self.world(p.x, p.y, p.z);
        if self == Self::North {
            Block::new(pos, d, h, w, color)
        } else {
            Block::new(pos, w, h, d, color)
        }
    }
}
