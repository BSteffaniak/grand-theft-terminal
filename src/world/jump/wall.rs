//! A grip is the previously unused intersection of airborne and perched.
//! Reconstruct the wall from the feet each tick: no address or transient
//! collision handle to migrate, replicate, or invalidate on respawn.
use super::*;
use std::f32::consts::FRAC_PI_2;

const OFFSET: f32 = 0.50;

// A storey is measured from slab to slab (House::floor rounds to nearest).
// Keep the lower face up to the lip, even at a change in floor plate.
fn section(h: House, y: f32) -> i32 {
    let f = h.floor(y);
    if f > 0 && y < h.y(f) { f - 1 } else { f }
}

#[derive(Clone, Copy)]
struct Face {
    h: House,
    f: i32,
    side: i32,
}

impl Face {
    fn yaw(self) -> f32 {
        self.h.yaw + self.side as f32 * FRAC_PI_2
    }
    fn span(self) -> (f32, f32) {
        let Rect(_, _, w, d) = self.h.plate(self.f);
        if self.side % 2 == 0 {
            (w / 2., d / 2.)
        } else {
            (d / 2., w / 2.)
        }
    }
    fn point(self, u: f32, gap: f32, y: f32) -> Pos {
        let (s, c) = self.yaw().sin_cos();
        let d = self.span().1 + gap;
        Pos::new(self.h.c.x + c * u - s * d, y, self.h.c.z - s * u - c * d)
    }
    fn coords(self, p: Pos) -> (f32, f32) {
        let (s, c) = self.yaw().sin_cos();
        let (x, z) = (p.x - self.h.c.x, p.z - self.h.c.z);
        (x * c - z * s, -x * s - z * c - self.span().1)
    }
    fn ledge(self) -> bool {
        self.f + 1 == self.h.floors || self.h.plate(self.f) != self.h.plate(self.f + 1)
    }
    fn find(p: &Player, attached: bool, dx: f32, dz: f32) -> Option<Self> {
        let mut best = None;
        let mut score = f32::NEG_INFINITY;
        for &h in settlement::close(p.pos.x, p.pos.z) {
            if p.pos.y < h.c.y - 0.3 || p.pos.y > h.y(h.floors) + 1.01 {
                continue;
            }
            let floor = section(h, p.pos.y);
            for f in [(floor - 1).max(0), floor] {
                if f != floor && (h.plate(f) == h.plate(floor) || p.pos.y > h.y(floor) + 0.01) {
                    continue;
                }
                for side in 0..4 {
                    let face = Self { h, f, side };
                    let (u, gap) = face.coords(p.pos);
                    if !(R - 0.02..=0.78).contains(&gap) || u.abs() > face.span().0 + OFFSET + 0.01
                    {
                        continue;
                    }
                    let alignment = if attached {
                        if (gap - OFFSET).abs() > 0.025 {
                            continue;
                        }
                        (p.yaw - face.yaw()).cos()
                    } else {
                        let (s, c) = face.yaw().sin_cos();
                        let into = dx * s + dz * c;
                        if into < 0.025 || p.pos.y >= h.y(h.floors) {
                            continue;
                        }
                        into
                    };
                    if alignment > score {
                        best = Some(face);
                        score = alignment;
                    }
                }
            }
        }
        best
    }
}

// The cliff itself is expected here, but never bypass the street solver
// for a neighbouring solid or pier, even at a rotated lot corner.
fn clear(h: House, q: Pos, changes: &Changes) -> bool {
    terrain::outdoor_support(q, true).is_some_and(|y| y <= q.y + 0.02)
        && terrain::ceiling(q).is_none_or(|limit| q.y <= limit)
        && fixture_top(q, changes).is_none_or(|top| top <= q.y + 0.02)
        && settlement::close(q.x, q.z).iter().all(|other| {
            if other.c == h.c || q.y >= other.y(other.floors) {
                return true;
            }
            let (x, z) = other.metric(q);
            !other.plate(section(*other, q.y)).encloses(x, z, -R)
        })
}

pub(super) fn step(
    p: &mut Player,
    dx: f32,
    dz: f32,
    pressed: bool,
    launch: bool,
    changes: &Changes,
) -> bool {
    let attached = p.perched && p.gait.airborne;
    if attached && !pressed {
        p.perched = false;
        p.vertical_speed = 0.;
        p.drift = [0.; 2];
        return false;
    }
    if !pressed
        || p.jump_floor.is_some()
        || !p.gait.airborne
        || (!attached && p.vertical_speed < -8.)
    {
        return false;
    }
    let Some(mut face) = Face::find(p, attached, dx, dz) else {
        if attached {
            p.perched = false;
            p.vertical_speed = 0.;
        }
        return false;
    };
    let h = face.h;
    let (mut u, gap) = face.coords(p.pos);
    let (s, c) = face.yaw().sin_cos();
    let into = dx * s + dz * c;
    let right = dx * c - dz * s;
    // A second tap against the face pushes off. Bias the impulse along
    // the chosen tangent so a diagonal kick can reach an offset roof.
    if launch && !attached && gap < 0.68 && p.vertical_speed > -2. {
        let lateral = (right * 4.).clamp(-0.75, 0.75);
        let outward = (1. - lateral * lateral).sqrt();
        p.drift = [
            0.34 * (c * lateral - s * outward),
            0.34 * (-s * lateral - c * outward),
        ];
        p.vertical_speed = 6.8;
        p.perched = false;
        return false;
    }
    // Don't catch the departure wall on a kick or an outward roof jump.
    if !attached && (p.drift[0] * s + p.drift[1] * c < -0.02 || gap > OFFSET + 0.16) {
        return false;
    }
    let up = if steel::ladder(h, p.pos) { 5.8 } else { 4.2 };
    let speed = if into.abs() < 0.018 {
        0.
    } else if into < 0. {
        -3.5
    } else {
        up
    };
    let mut y = p.pos.y + speed * DT;
    let lip = h.y(face.f + 1);
    let roof = face.f + 1 == h.floors;
    let limit = lip + if roof { 1. } else { 0. };
    if face.ledge() {
        y = y.min(limit);
    }
    let mut span = face.span().0 + OFFSET;
    u += right.clamp(-0.085, 0.085);
    if u.abs() > span {
        let sign = u.signum();
        let excess = u.abs() - span;
        face.side -= sign as i32;
        span = face.span().0 + OFFSET;
        u = sign * (excess - span);
    }
    // Never descend through a wider podium.
    let base = if face.f > 0 && h.plate(face.f) != h.plate(face.f - 1) {
        h.y(face.f)
    } else {
        h.c.y
    };
    let q = face.point(u, OFFSET, y.max(base));
    if !clear(h, q, changes) {
        return attached;
    }
    p.yaw = face.yaw().rem_euclid(std::f32::consts::TAU);
    p.stride = p
        .stride
        .wrapping_add((((q.y - p.pos.y) / 1.5) * 65536.).round() as i32 as u16);
    p.pos = q;
    p.vertical_speed = speed;
    p.drift = [0.; 2];
    p.perched = true;
    if speed < 0. && y <= base {
        p.perched = base != h.c.y;
        p.gait.airborne = false;
        p.vertical_speed = 0.;
    } else if speed > 0. && face.ledge() && y >= limit {
        // Step onto the actual parapet or terrace. The ordinary airborne
        // solver owns the rest of the vault and checks roof obstructions.
        let q = face.point(u.clamp(-span + OFFSET, span - OFFSET), 0.23, limit);
        if p.pos.dist(q) < 0.31 && clear(h, q, changes) {
            p.pos = q;
            p.gait.airborne = false;
            p.vertical_speed = 0.;
        }
    }
    true
}

// Across a setback, walk the exposed slab rather than snapping to the
// next shaft or falling into the storey under the open sky.
pub(super) fn terrace(p: &mut Player, dx: f32, dz: f32, pressed: bool, changes: &Changes) -> bool {
    if !p.perched || p.gait.airborne || !pressed {
        return false;
    }
    let Some(h) = nearby(p.pos) else {
        return false;
    };
    let f = section(h, p.pos.y);
    if f == 0 || h.plate(f) == h.plate(f - 1) || (p.pos.y - h.y(f)).abs() > 0.01 {
        return false;
    }
    let (x, z) = h.metric(p.pos);
    if h.plate(f).encloses(x, z, 0.) {
        return false;
    }
    let (s, c) = p.yaw.sin_cos();
    if dx * s + dz * c <= 0.025 {
        return false;
    }
    let (w, d) = (h.plate(f).2 * 0.5, h.plate(f).3 * 0.5);
    let target = h.point(
        x.clamp(-w + 0.6, w - 0.6),
        p.pos.y,
        z.clamp(-d + 0.6, d - 0.6),
    );
    let step = dx.hypot(dz) / target.dist(p.pos).max(0.1);
    let (a, b) = ((target.x - p.pos.x) * step, (target.z - p.pos.z) * step);
    p.gait.airborne = true;
    p.perched = false;
    if self::step(p, a, b, true, false, changes) {
        return true;
    }
    p.gait.airborne = false;
    p.perched = true;
    let q = Pos::new(p.pos.x + a, p.pos.y, p.pos.z + b);
    let (u, v) = h.metric(q);
    if !h.plate(f).encloses(u, v, -R) && clear(h, q, changes) {
        p.pos = q;
    }
    true
}
