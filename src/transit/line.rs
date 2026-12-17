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
    // One C2 sextic per leg, clamped to the surveyed straight platform
    // tangents. Keep the Switchback throat and Mill Creek footbridge in
    // their narrow reservations. Values are signed mid-leg offsets in m.
    fn bend(self, x: f32) -> (f32, f32, f32) {
        // Separate the viaduct from Ridge Street within the first block.
        // The two quintic easements meet a tangent between the frontages.
        if self == Self::Ridge && (0.0..SPACING).contains(&x) {
            let run = 72.;
            let width = 10.25;
            let t = ((x.min(SPACING - x) - 18.) / run).clamp(0., 1.);
            let sign = if x < SPACING / 2. { 1. } else { -1. };
            let u = t * (1. - t);
            return (
                width * t * t * t * (10. + t * (6. * t - 15.)),
                sign * width * 30. * u * u / run,
                width * 60. * u * (1. - 2. * t) / (run * run),
            );
        }
        const TANGENT: f32 = 40.;
        const LENGTH: f32 = SPACING - 2. * TANGENT;
        if x <= self.start() || x >= self.end() {
            return (0., 0., 0.);
        }
        let leg = ((x - self.start()) / SPACING).floor() as usize;
        if leg >= self.legs() {
            return (0., 0., 0.);
        }
        let t = (x - (self.start() + leg as f32 * SPACING) - TANGENT) / LENGTH;
        if !(0.0..1.).contains(&t) {
            return (0., 0., 0.);
        }
        let width = match self {
            Self::Ridge => [
                -16., 12., 22., -19., -12., 8., -21., 18., 11., -3., 17., -5., -14., 21., -18.,
                -3., 15., -22., 18., 12.,
            ][leg],
            Self::North => [16., -20., -14., 18., -22.][leg],
            Self::Coast => [-22., 14., -17., 18., 12., -19., 22., -15.][leg],
        };
        let u = 4. * t * (1. - t);
        let du = (4. - 8. * t) / LENGTH;
        (
            width * u * u * u,
            3. * width * u * u * du,
            3. * width * u * (2. * du * du - 8. * u / (LENGTH * LENGTH)),
        )
    }
    fn baseline(self, p: Pos) -> (f32, f32) {
        match self {
            Self::Ridge => (p.x, p.z),
            Self::North => (p.z, -480. - p.x),
            Self::Coast => (p.x, p.z + 960.),
        }
    }
    pub fn local(self, p: Pos) -> (f32, f32) {
        let (a, b) = self.baseline(p);
        // Orthogonal projection: solve (C(x)-p) dot C'(x) = 0.
        // Distant observers only use this estimate for culling. Bound
        // Newton steps outside the unique normal neighbourhood.
        if b.abs() > 300. {
            return (a, b);
        }
        let mut x = a;
        for _ in 0..5 {
            let (z, m, k) = self.bend(x);
            let dx = ((x - a) + (z - b) * m) / (1. + m * m + (z - b) * k).max(0.35);
            if dx.abs() < 0.0001 {
                break;
            }
            x -= dx.clamp(-48., 48.);
        }
        let (z, m, _) = self.bend(x);
        (x, (b - z - (a - x) * m) / (1. + m * m).sqrt())
    }
    pub fn world(self, x: f32, y: f32, side: f32) -> Pos {
        let (z, m, _) = self.bend(x);
        let d = side / (1. + m * m).sqrt();
        self.straight(x - m * d, y, z + d)
    }
    pub(super) fn straight(self, x: f32, y: f32, z: f32) -> Pos {
        match self {
            Self::Ridge => Pos::new(x, y, z),
            Self::North => Pos::new(-480. - z, y, x),
            Self::Coast => Pos::new(x, y, z - 960.),
        }
    }
    pub(super) fn corridor(self, p: Pos) -> Option<(f32, f32)> {
        let (a, b) = self.baseline(p);
        if b.abs() > 28. || a < self.start() - 16. || a > self.end() + 16. {
            return None;
        }
        Some(self.local(p))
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
    pub fn block(self, p: Pos, w: f32, h: f32, d: f32, color: u32) -> Block {
        let pos = self.world(p.x, p.y, p.z);
        let mut block = if self == Self::North {
            Block::new(pos, d, h, w, color)
        } else {
            Block::new(pos, w, h, d, color)
        };
        block.yaw = -self.bend(p.x).1.atan();
        block
    }
}
