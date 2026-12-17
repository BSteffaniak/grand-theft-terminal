//! Feet and clearance queries for measured building sections.
use super::*;

#[cfg(test)]
mod skin_tests;
mod skins;

pub(super) fn enclosures(h: House, eye: Pos, out: &mut Vec<Block>) {
    if h.modern() && h.landmark().is_none() && h.floors > 1 {
        skins::emit(h, eye, out);
    }
}
impl Rect {
    pub(super) fn encloses(self, x: f32, z: f32, margin: f32) -> bool {
        (x - self.0).abs() < self.2 * 0.5 - margin && (z - self.1).abs() < self.3 * 0.5 - margin
    }
}
impl House {
    pub(super) fn sheltered(self, p: Pos) -> bool {
        if !self.modern() {
            return true;
        }
        let (x, z) = self.metric(p);
        self.plate(self.floor(p.y)).encloses(x, z, 0.)
            && !self.layout().court.is_some_and(|r| r.encloses(x, z, 0.))
    }
    pub(super) fn vertical(self, p: Pos) -> Option<(f32, f32, Rect)> {
        if self.on_roof(p) {
            return None;
        }
        if !self.modern() {
            let (x, z) = self.local(p);
            return Some((x, z, Rect(9., -1., 4., 4.)));
        }
        let (x, z) = self.metric(p);
        Some((x, z, self.layout().nearest(x)?.1))
    }
    pub(super) fn carry(self, mut p: Pos, tick: u64, changes: &Changes) -> Pos {
        let Some((x, z, r)) = self.vertical(p) else {
            return p;
        };
        if !r.encloses(x, z, -0.5) {
            return p;
        }
        let (y, docked) = lifts::current(self, p).pose(self, tick, changes);
        let edge = r.1 - r.3 / 2.;
        if (!docked || (y - p.y).abs() > 0.15)
            && (z - edge).abs() < R + 0.1
            && (x - r.0).abs() < r.2 / 2. - 0.39
        {
            let safe = if z < edge { edge - 0.5 } else { edge + 0.5 };
            p = if self.modern() {
                self.point(x, p.y, safe)
            } else {
                self.at(x, p.y, safe)
            };
        }
        if r.encloses(x, z, 0.) || z == edge && (x - r.0).abs() < r.2 / 2. {
            p.y = y;
        }
        p
    }
}

pub(super) fn floor_contact(h: House, p: Pos, t: u64, changes: &Changes) -> Option<f32> {
    let l = h.layout();
    let (x, z) = h.metric(p);
    let f = h.floor(p.y);
    let y = h.y(f);
    let roof = p.y > h.y(h.floors) - 0.30;
    let clearance = R + 0.10;
    let plate = h.plate(f);
    if !plate.encloses(x, z, -clearance) {
        return (f == 0).then(|| height(p.x, p.z));
    }
    if !plate.encloses(x, z, clearance) {
        let opening = if z < 0. {
            Some((l.entry, 2.4))
        } else {
            h.rear_gate()
        };
        return (f == 0 && !roof && opening.is_some_and(|(u, w)| (x - u).abs() < w / 2. - R))
            .then_some(h.c.y);
    }
    if !roof && h.overlook(f).is_some_and(|r| r.encloses(x, z, -clearance)) {
        return None;
    }
    if let Some(r) = l.court
        && r.encloses(x, z, -clearance)
    {
        let entrance =
            (x - r.0).abs() < 1.2 - R && (z < r.1 || h.landmark() == Some(Landmark::Court));
        if f != 0 || !(r.encloses(x, z, clearance) || entrance) {
            return None;
        }
    }
    if let Some(well @ Rect(cx, cz, w, d)) = l.stair {
        let u = (x - cx).abs();
        let v = z - cz + d / 2.;
        if u < w / 2. + clearance && (0.0..d).contains(&v) {
            if u > w / 2. - clearance {
                return None;
            }
            // Only one sloping support per storey. A rise may change between
            // the lobby and the first typical floor; no modulo-storey snapping.
            let section = stairs::Stair::new(h, l.family, well);
            let mut best = None;
            let mut delta = f32::MAX;
            for k in (f - 1).max(0)..=(f + 1).min(h.floors - 1) {
                let yy = section.height(h.y(k), h.rise(k), z);
                if (p.y - yy).abs() < delta {
                    best = Some(yy);
                    delta = (p.y - yy).abs();
                }
            }
            return best;
        }
    }
    if roof {
        return Some(h.y(h.floors));
    }
    if let Some((id, r)) = l.nearest(x)
        && r.encloses(x, z, -clearance)
    {
        let (car, open) = id.pose(h, t, changes);
        if !r.encloses(x, z, clearance)
            && (!open || (car - y).abs() > 0.1 || (x - r.0).abs() > 1. - R || z > r.1)
        {
            return None;
        }
        return Some(car);
    }
    if h.landmark() == Some(Landmark::Works) {
        let rise = dispatch::support(x, z, p.y - y)?;
        if rise > 0. {
            return Some(y + rise);
        }
    }
    let mut clear = true;
    fitout::visit(h, f, |part| {
        if part.solid && part.base < 1.85 && part.base + part.height > 0.06 && part.rect.hits(x, z)
        {
            clear = false;
        }
    });
    clear.then_some(y)
}

#[cfg(test)]
pub(super) fn action_at(h: House, p: Pos, t: u64) -> Option<Action> {
    live_action(h, p, t, &Changes::new())
}
pub(super) fn live_action(h: House, p: Pos, t: u64, changes: &Changes) -> Option<Action> {
    let (x, z) = h.metric(p);
    let f = h.floor(p.y);
    let layout = h.layout();
    if let Some((id, r)) = layout.nearest(x) {
        let edge = r.1 - r.3 * 0.5;
        let aboard = r.encloses(x, z, 0.);
        if aboard || id.serves(h, f) && (x - r.0).abs() < 1.15 && (edge - 1.8..=edge).contains(&z) {
            let (y, open) = id.pose(h, t, changes);
            return Some(if open && (y - p.y).abs() < 0.15 {
                Action::Lift(
                    h.point(r.0, y, if aboard { edge - 0.95 } else { r.1 }),
                    aboard,
                )
            } else {
                Action::Wait(aboard)
            });
        }
    }
    // Keep the advertised foyer stop; also serve customers at the physical
    // till. Reach a broad face, never diagonally around a return or over a wall.
    if f == 0
        && ((x - layout.service.0).hypot(z - layout.service.1) < 1.45
            || (h.landmark().is_none()
                && matches!(layout.family, Family::Clinic | Family::Shop | Family::Hotel)
                && fitout::at_counter(h, x, z)))
    {
        return Some(match h.landmark() {
            Some(Landmark::Court) => Action::Counter("Jasmine tea", 4, 18),
            Some(Landmark::Hotel) => Action::Counter("Valley supper", 8, 40),
            Some(Landmark::Glass) => Action::Forecast,
            Some(site) => Action::Directory(site.name()),
            None => match layout.family {
                Family::Clinic => Action::Counter("Treatment", 18, 80),
                Family::Shop | Family::Hotel => match h.purpose(0) {
                    "Greengrocer" | "Farm shop" | "Corner grocer" => {
                        Action::Counter("Fresh fruit", 3, 12)
                    }
                    "Tea room" | "Summit cafe" | "Coffee house" | "Bakery" => {
                        Action::Counter("Coffee and pastry", 4, 18)
                    }
                    "Canteen" | "Roadhouse" | "Farm kitchen" | "Supper club" => {
                        Action::Counter("Hot meal", 8, 40)
                    }
                    _ => Action::Directory(h.purpose(0)),
                },
                _ => Action::Directory(h.purpose(0)),
            },
        });
    }
    (inside(p) && (p.y - h.y(f)).abs() < 0.12)
        .then(|| Action::Light(h.light(f, if z < 0. { -1 } else { 1 })))
}
