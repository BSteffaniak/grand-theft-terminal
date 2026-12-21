//! A span is a second support, never a replacement for bare terrain.
//! Local u follows the centreline, v runs across it. All dimensions in metres.
use super::{Pos, garage, height, port};
use crate::transit::{rail_clearance, rail_solid, rail_support, trench};
use crate::world::R;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Legacy,
    Freight,
    Ridge,
    Arch,
    Harbor,
    Rail,
}

#[derive(Clone, Copy)]
pub(super) struct Span {
    pub kind: Kind,
    pub x: f32,
    pub z: f32,
    pub opening: f32,
    pub ramp: f32,
    pub half_width: f32,
    pub rise: f32,
}

// Keep the legacy vertical curve and its approach ends exactly where old
// saves expect them. New ramps have four-metre parabolic transitions.
pub(super) const LEGACY: Span = Span {
    kind: Kind::Legacy,
    x: 0.,
    z: 120.,
    opening: 10.,
    ramp: 20.,
    half_width: 2.5,
    rise: 5.,
};
pub(super) const SPANS: [Span; 4] = [
    Span {
        kind: Kind::Freight,
        x: 4680.,
        z: 100.,
        opening: 28.,
        ramp: 112.,
        half_width: 6.,
        rise: 5.8,
    },
    Span {
        kind: Kind::Arch,
        x: 4544.,
        z: 240.,
        opening: 20.,
        ramp: 64.,
        half_width: 4.,
        rise: 3.6,
    },
    Span {
        kind: Kind::Harbor,
        x: 4880.,
        z: 240.,
        opening: 64.,
        ramp: 120.,
        half_width: 9.,
        rise: 6.,
    },
    // Ridge open cut, 168 m after the station, before the cover at 176.
    Span {
        kind: Kind::Rail,
        x: 2568.,
        z: 0.,
        opening: 6.,
        ramp: 10.,
        half_width: 2.5,
        rise: 0.8,
    },
];

impl Span {
    pub fn along_x(self) -> bool {
        matches!(self.kind, Kind::Legacy | Kind::Freight | Kind::Ridge)
    }
    pub fn point(self, u: f32, y: f32, v: f32) -> Pos {
        if self.along_x() {
            Pos::new(self.x + u, y, self.z + v)
        } else {
            Pos::new(self.x + v, y, self.z + u)
        }
    }
    pub fn end(self) -> f32 {
        self.opening + self.ramp
    }
    pub fn top(self, u: f32) -> f32 {
        let d = (self.end() - u.abs()).clamp(0., self.ramp);
        let ease = match self.kind {
            Kind::Legacy => 2.,
            Kind::Rail => 0.,
            _ => 4.,
        };
        let run = if d < ease {
            d * d / (2. * ease)
        } else if d > self.ramp - ease {
            self.ramp - ease - (self.ramp - d).powi(2) / (2. * ease)
        } else {
            d - ease * 0.5
        };
        let base = if self.kind == Kind::Legacy {
            height(self.x, self.z)
        } else {
            0.
        };
        base + self.rise * run / (self.ramp - ease)
    }
    pub fn thickness(self, u: f32) -> f32 {
        match self.kind {
            Kind::Arch => 0.5 + 1.4 * (u / self.opening).powi(2),
            Kind::Rail => 0.24,
            Kind::Legacy => 0.5,
            _ => 0.8,
        }
    }
    // Longitudinal box girders on two-metre centres. Keep a centre beam
    // over the service street and a pair beneath the recessed path lights.
    pub fn girders(self) -> &'static [f32] {
        match self.kind {
            Kind::Freight => &[-4., -2., 0., 2., 4.],
            Kind::Harbor => &[-8., -6., -4., -2., 0., 2., 4., 6., 8.],
            _ => &[],
        }
    }
    pub const FLANGE: f32 = 0.9;
    pub const SKIN: f32 = 0.32;

    pub fn guard(self) -> f32 {
        if self.kind == Kind::Legacy { 1. } else { 1.5 }
    }
    // A three-metre side exit at either end of the clear span. Keep the
    // treads entirely over dry land, outside the cut and both towpaths.
    pub fn stairs(self) -> usize {
        match self.kind {
            Kind::Arch => 18,
            Kind::Rail => 4,
            _ => 0,
        }
    }
    pub fn stair_height(self, n: usize) -> f32 {
        self.top(self.opening + 1.5) * (self.stairs() - n) as f32 / self.stairs() as f32
    }
    pub fn stair_exit(self, u: f32, v: f32, pad: f32) -> bool {
        self.stairs() != 0 && v > 0. && (u.abs() - self.opening - 1.5).abs() < 1.4 - pad
    }
    pub(super) fn section(self, x: f32, z: f32, pad: f32) -> Option<Section> {
        let (a, b) = (x - self.x, z - self.z);
        let (u, v) = if self.along_x() { (a, b) } else { (b, a) };
        let run = v - self.half_width;
        if run > 0.
            && run < self.stairs() as f32 * 0.5
            && (u.abs() - self.opening - 1.5).abs() <= 1.5 + pad
        {
            return Some(Section {
                top: self.stair_height((run * 2.) as usize),
                soffit: 0.,
                fill: true,
                rail: if self.stair_exit(u, v, pad) {
                    0.
                } else {
                    self.guard()
                },
                foot_only: true,
            });
        }
        if u.abs() > self.end() || v.abs() > self.half_width + 0.1 + pad {
            return None;
        }
        let top = self.top(u);
        let pier = self.kind == Kind::Freight && (u.abs() - 18.).abs() <= 0.8 + pad;
        let fill =
            u.abs() + pad >= self.opening || pier || matches!(self.kind, Kind::Rail | Kind::Ridge);
        let side = v.abs() >= self.half_width - 0.1 - pad && !self.stair_exit(u, v, pad);
        let divider = self.kind == Kind::Harbor && (v - 5.).abs() <= 0.15 + pad;
        // The masonry soffit is built in two-metre voussoirs. Clearance
        // follows the actual underside of the outermost overlapping block.
        let soffit_at = if self.kind == Kind::Arch {
            ((u.abs() + pad) / 2.).floor() * 2. + 1.
        } else {
            u
        };
        let girders = self.girders();
        let thickness = if !fill
            && !girders.is_empty()
            && girders
                .iter()
                .all(|&axis| (v - axis).abs() > Self::FLANGE * 0.5 + pad)
        {
            Self::SKIN
        } else {
            self.thickness(soffit_at)
        };
        Some(Section {
            top,
            soffit: top - thickness,
            fill,
            rail: if side {
                self.guard()
            } else if divider {
                1.5
            } else {
                0.
            },
            foot_only: self.kind == Kind::Rail,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Section {
    pub top: f32,
    pub soffit: f32,
    pub fill: bool,
    pub rail: f32,
    pub foot_only: bool,
}
fn section(x: f32, z: f32, pad: f32) -> Option<Section> {
    if let Some(s) = super::structures::civil_section(x, z, pad) {
        return Some(s);
    }
    // Both city approaches lie outside the old quay/rail search bounds.
    if let Some(s) = super::structures::flyover_section(x, z, pad) {
        return Some(s);
    }
    if x.abs() <= 30. {
        return LEGACY.section(x, z, pad);
    }
    if x < 2565. || (2573.0..4400.).contains(&x) {
        return None;
    }
    if x >= 4560.
        && z >= 350.
        && let Some(s) = super::hillside::section(x, z, pad)
    {
        return Some(s);
    }
    SPANS.iter().find_map(|s| s.section(x, z, pad))
}

/// Upper support is reachable only from its own elevation. A blocked lower
/// approach keeps its ground reference for the vehicle's body probes; a
/// wheel touching a retaining wall must not hoist the car above that wall.
/// Return support and whether a drivable span covers this column. Its pavement
/// applies even when the wheel is too low to reach the upper support.
pub(super) fn tyre(x: f32, z: f32, y: f32) -> (Option<f32>, bool) {
    if let Some(court) = garage::section(x, z) {
        // The garage apron supplies pavement independently of spans.
        return (Some(court.floor(y, 0.65)), false);
    }
    let deck = section(x, z, 0.).filter(|s| !s.foot_only);
    let support = deck
        .filter(|s| y >= s.top - 0.65)
        .map(|s| s.top)
        .or_else(|| {
            // Embedded freight rails cross the paved yard slips at grade.
            // A tyre rides the crossing infill, not the raised steel head.
            let rail = rail_support(Pos::new(x, y, z))?;
            if port::paved(x, z) && (rail - height(x, z)).abs() <= 0.13 {
                return None;
            }
            Some(rail)
        });
    (support, deck.is_some())
}

#[test]
fn tyre_contact_matches_separate_probes() {
    use super::{drive_height, tyre_contact, wet_surface};

    let check = |p: Pos| {
        // Independent pre-combination support selection, including the rail
        // exception. The height-only API now shares code with tyre_contact.
        let Pos { x, y, z } = p;
        let expected = if let Some(court) = garage::section(x, z) {
            court.floor(y, 0.65)
        } else if let Some(s) = section(x, z, 0.).filter(|s| !s.foot_only && y >= s.top - 0.65) {
            s.top
        } else if let Some(rail) = rail_support(p)
            && !(port::paved(x, z) && (rail - height(x, z)).abs() <= 0.13)
        {
            rail
        } else {
            height(x, z)
        };
        let (support, material) = tyre_contact(p);
        assert_eq!(support.to_bits(), expected.to_bits(), "contact {p:?}");
        assert_eq!(
            drive_height(x, z, y).to_bits(),
            expected.to_bits(),
            "height {p:?}"
        );
        for wet in [0., 0.375, 1.] {
            let (mu, drag) = material.contact(wet);
            let (old_mu, old_drag) = wet_surface(x, z, wet);
            assert_eq!(
                [mu.to_bits(), drag.to_bits()],
                [old_mu.to_bits(), old_drag.to_bits()],
                "{p:?} wet={wet}"
            );
        }
    };
    for (_, route) in super::road_routes().chain(super::port_routes()) {
        for &p in route.iter().step_by(17) {
            check(p);
        }
    }
    for span in [LEGACY].into_iter().chain(SPANS) {
        let threshold = span.top(0.) - 0.65;
        for y in [0., threshold.next_down(), threshold, threshold.next_up()] {
            check(Pos::new(span.x, y, span.z));
        }
    }
    // Garage floors, ramp and apron, rail bed, pedestrian stairs and grass.
    for (x, z) in [
        (-84., -32.),
        (-76., -56.),
        (-84., -72.),
        (0., 0.),
        (4548.5, 261.),
        (40., 40.),
    ] {
        for y in [-4., 0., 4.] {
            check(Pos::new(x, y, z));
        }
    }
}

pub(super) fn blocked(p: Pos) -> bool {
    if let Some(court) = garage::section(p.x, p.z) {
        return court.blocked(p.y, 0.08);
    }
    // Body probes run 62 cm above the wheels. Only the train level can
    // enter the excavation; an adjacent street cannot drive over the void.
    if rail_clearance(p).is_some_and(|gap| gap < 1.88) {
        return true;
    }
    let on_track = || rail_support(Pos { y: p.y - 0.62, ..p }).is_some();
    // The driving solver samples at most every 24 cm at ordinary speeds;
    // expand the thin parapet for body probes so a corner cannot skip it.
    if let Some(s) = section(p.x, p.z, 0.06) {
        if s.foot_only {
            // Mill Creek's pedestrian span crosses the excavation. Its
            // foot-only restriction is not a wall through the rail bed.
            return !on_track() || p.y + 1.88 > s.soffit;
        }
        if p.y >= s.top {
            return s.rail > 0. && p.y <= s.top + s.rail;
        }
        if s.fill || p.y >= s.soffit || s.soffit - height(p.x, p.z) < 2.5 {
            return true;
        }
    }
    port::vehicle_blocked(p.x, p.z) || (trench(p.x, p.z) && !on_track())
}

pub(in crate::world) const BODY: f32 = 1.85;
/// Upper limit for ascending feet. Use the same conservative flange envelope
/// on entry from the side and when jumping vertically inside the opening.
pub(in crate::world) fn ceiling(p: Pos) -> Option<f32> {
    if let Some(court) = garage::section(p.x, p.z) {
        return court.ceiling(p.y);
    }
    section(p.x, p.z, R)
        .filter(|s| !s.fill && p.y < s.soffit)
        .map(|s| s.soffit - BODY)
        .into_iter()
        .chain(rail_clearance(p).map(|gap| p.y + gap - BODY))
        .min_by(f32::total_cmp)
}

/// None means no legal contact. A jump may land on a parapet, never pass
/// through it. Walking cannot step sideways through the same parapet.
pub(in crate::world) fn support(p: Pos, airborne: bool) -> Option<f32> {
    if let Some(court) = garage::section(p.x, p.z) {
        return court.support(p.y, airborne);
    }
    let rail = rail_support(p);
    if let Some(s) = section(p.x, p.z, R) {
        let step = if airborne { 0.01 } else { 0.3 };
        if p.y >= s.top - step {
            if s.rail > 0. && !airborne {
                return None;
            }
            return Some(s.top + s.rail);
        }
        if (s.fill && !(s.foot_only && rail.is_some())) || p.y + BODY > s.soffit + 0.0001 {
            return None;
        }
    }
    if let Some(y) = port::landing(p.x, p.z) {
        return Some(y);
    }
    // Keep flush station aprons and curb landings at pavement height.
    // On separated levels retain a pedestrian's deck when leaving a car.
    if let Some(y) = rail
        && (y - height(p.x, p.z)).abs() > 0.3
    {
        return Some(y);
    }
    if rail_solid(Pos { y: p.y + 0.6, ..p }) {
        return None;
    }
    if trench(p.x, p.z) || (!airborne && port::deep(p.x, p.z)) {
        return None;
    }
    if let Some(h) = port::fixture(p.x, p.z, R) {
        return airborne.then_some(h);
    }
    Some(height(p.x, p.z))
}

pub(super) fn paved(x: f32, z: f32) -> bool {
    paved_with_deck(x, z, || section(x, z, 0.).is_some_and(|s| !s.foot_only))
}

pub(super) fn paved_with_deck(x: f32, z: f32, deck: impl FnOnce() -> bool) -> bool {
    garage::apron(x, z) || deck() || port::paved(x, z)
}
