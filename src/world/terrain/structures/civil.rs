//! Independent of the road index and the parcel compiler: take horizontal
//! control points straight from the towns' stake lists. In particular, never
//! use road_routes(), height() or a port lane while initialising BRIDGES.
use super::{Block, IRON, Pos, STONE};
use crate::world::{
    settlement::local_streets,
    terrain::{height, layers::Section},
};
use std::sync::LazyLock;

mod needle;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
struct Axis {
    x: f32,
    z: f32,
    dx: f32,
    dz: f32,
    len: f32,
}

impl Axis {
    fn new((x, z): (f32, f32), (a, b): (f32, f32)) -> Self {
        let len = (a - x).hypot(b - z);
        Self {
            x,
            z,
            dx: (a - x) / len,
            dz: (b - z) / len,
            len,
        }
    }
    fn local(self, x: f32, z: f32) -> (f32, f32) {
        let (a, b) = (x - self.x, z - self.z);
        (a * self.dx + b * self.dz, a * self.dz - b * self.dx)
    }
    fn point(self, u: f32, y: f32, v: f32) -> Pos {
        Pos::new(
            self.x + u * self.dx + v * self.dz,
            y,
            self.z + u * self.dz - v * self.dx,
        )
    }
    // Longitudinal chord with a specified top edge, including on skew spans.
    fn beam(
        self,
        out: &mut Vec<Block>,
        (a, y): (f32, f32),
        (b, h): (f32, f32),
        v: f32,
        (width, depth): (f32, f32),
        color: u32,
    ) {
        out.push(Block::part(
            self.point((a + b) * 0.5, (y + h) * 0.5, v),
            Pos::new(0., -depth * 0.5, 0.),
            Pos::new(width, depth, (b - a).hypot(h - y)),
            color,
            self.dx.atan2(self.dz),
            (h - y).atan2(b - a),
            0.,
        ));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Suspension,
    Viaduct,
    Arch,
}
struct Bridge {
    axis: Axis,
    form: Form,
    datum: f32,
}

static BRIDGES: LazyLock<Vec<Bridge>> = LazyLock::new(|| {
    local_streets()
        .iter()
        .filter_map(|(name, stakes)| {
            let form = match *name {
                "Golden Span Bridge" => Form::Suspension,
                "Bellfounders Bridge"
                | "Wren Bridge"
                | "Houseboat Bridge"
                | "Petrel Bridge"
                | "Lock Bridge" => Form::Viaduct,
                "Bullion Bridge" | "Foundry Bridge" | "Switchback Bridge" => Form::Arch,
                _ => return None,
            };
            let axis = Axis::new(stakes[0], *stakes.last().unwrap());
            Some(Bridge {
                axis,
                form,
                datum: if form == Form::Arch { 110. } else { 12. },
            })
        })
        .collect()
});

// Skew island streets need room to turn before the first parapet.
const TOE: f32 = 20.;
const HALF: f32 = 8.;
const GUARD: f32 = 1.35;
const PIER: f32 = 1.6;
const GOLD: u32 = 0xe79932;
const MASONRY: u32 = 0xae6146;

fn crossing(x: f32, z: f32, pad: f32) -> Option<(&'static Bridge, f32, f32)> {
    if !((x < -5900. && z.abs() < 1500.) || (x > 1900. && z < -6300.)) {
        return None;
    }
    BRIDGES.iter().find_map(|bridge| {
        let (u, v) = bridge.axis.local(x, z);
        // Leave the shared junctions open for transverse traffic.
        (u >= TOE && u <= bridge.axis.len - TOE && v.abs() <= HALF + 1. + pad)
            .then_some((bridge, u, v))
    })
}

/// Survey carriageway, not ground. Use this only for routing/road checks;
/// a vehicle already below the structure must still follow the bed.
pub(in crate::world::terrain) fn bridge_height(x: f32, z: f32) -> Option<f32> {
    crossing(x, z, 0.)
        .filter(|(_, _, v)| v.abs() <= HALF)
        .map(|(b, u, _)| b.top(u))
}

pub(in crate::world::terrain) fn civil_section(x: f32, z: f32, pad: f32) -> Option<Section> {
    if let Some((bridge, u, v)) = crossing(x, z, pad) {
        let top = bridge.top(u);
        let tower = bridge.form == Form::Suspension && bridge.at_pier(u, pad);
        let edge = if tower { 1. } else { 0.15 };
        if v.abs() > HALF + edge + pad {
            return None;
        }
        return Some(Section {
            top,
            soffit: bridge.soffit(u, pad),
            fill: bridge.at_pier(u, pad),
            rail: if v.abs() >= HALF - pad - edge {
                if tower { 42. } else { GUARD }
            } else {
                0.
            },
            foot_only: false,
        });
    }
    needle::section(x, z, pad)
}

impl Bridge {
    fn top(&self, u: f32) -> f32 {
        // Keep the full cross street flat at each end. A shallow cosine
        // vertical curve lifts the main span without steps at the toes.
        let t = ((u - TOE) / (self.axis.len - 2. * TOE)).clamp(0., 1.);
        let rise = match self.form {
            Form::Arch => 0.,
            Form::Suspension => 6.,
            Form::Viaduct => 3.,
        };
        self.datum + rise * (std::f32::consts::PI * t).sin().powi(2)
    }
    fn piers(&self) -> &'static [f32] {
        match self.form {
            Form::Suspension => &[0.24, 0.76],
            Form::Viaduct => &[0.18, 0.38, 0.62, 0.82],
            Form::Arch => &[0.30, 0.70],
        }
    }
    fn at_pier(&self, u: f32, pad: f32) -> bool {
        self.piers()
            .iter()
            .any(|t| (u - self.axis.len * t).abs() <= PIER + pad)
    }
    fn soffit(&self, u: f32, pad: f32) -> f32 {
        if self.form != Form::Arch {
            return self.top(u) - 1.2;
        }
        // The underside follows the lower face of each masonry course.
        let half = 0.20 * self.axis.len;
        let run = (u - 0.5 * self.axis.len).abs();
        if run > half + pad {
            return self.datum - 1.2;
        }
        let run = (run + pad).min(half);
        let step = half / 32.;
        self.datum - 2.5 - 48. * ((run / step).floor().min(31.) / 31.).powi(2)
    }
    fn draw(&self, out: &mut Vec<Block>, detail: bool) {
        let axis = self.axis;
        let end = axis.len - TOE;
        let mut a = TOE;
        while a < end {
            let b = (a + if detail { 8. } else { 24. }).min(end);
            let (ya, yb) = (self.top(a), self.top(b));
            axis.beam(out, (a, ya), (b, yb), 0., (HALF * 2., 1.2), 0x515960);
            for s in [-1., 1.] {
                axis.beam(
                    out,
                    (a, ya + GUARD),
                    (b, yb + GUARD),
                    s * HALF,
                    (0.3, GUARD),
                    if self.form == Form::Arch { STONE } else { IRON },
                );
                if detail {
                    axis.beam(
                        out,
                        (a, ya + 0.025),
                        (b, yb + 0.025),
                        s * 6.8,
                        (2., 0.05),
                        0xb4ac98,
                    );
                }
            }
            if detail {
                axis.beam(
                    out,
                    (a, ya + 0.035),
                    ((a + b) * 0.5, (ya + yb) * 0.5 + 0.035),
                    0.,
                    (0.18, 0.04),
                    0xffdf91,
                );
            }
            a = b;
        }
        for t in self.piers() {
            let u = axis.len * t;
            let y = self.top(u) - 1.;
            let bottom = [-HALF, 0., HALF]
                .map(|v| {
                    let p = axis.point(u, 0., v);
                    height(p.x, p.z)
                })
                .into_iter()
                .fold(y, f32::min)
                - 3.;
            axis.beam(
                out,
                (u - PIER, y),
                (u + PIER, y),
                0.,
                (HALF * 2., y - bottom),
                STONE,
            );
        }
        match self.form {
            Form::Suspension => self.cables(out),
            Form::Arch => {
                let step = 0.20 * axis.len / 32.;
                for i in -32..32 {
                    let a = axis.len * 0.5 + i as f32 * step;
                    let y = self.datum - 1.1;
                    axis.beam(
                        out,
                        (a, y),
                        (a + step, y),
                        0.,
                        (HALF * 2. - 0.5, y - self.soffit(a + step * 0.5, 0.)),
                        MASONRY,
                    );
                }
            }
            Form::Viaduct => {}
        }
    }
    fn cables(&self, out: &mut Vec<Block>) {
        let axis = self.axis;
        let [a, b] = [0.24 * axis.len, 0.76 * axis.len];
        let high = self.top(a) + 42.;
        for u in [a, b] {
            for v in [-HALF, HALF] {
                axis.beam(out, (u - PIER, high), (u + PIER, high), v, (2., 44.), GOLD);
            }
            for y in [high - 1., high - 23.] {
                axis.beam(out, (u - 1., y), (u + 1., y), 0., (HALF * 2., 2.), GOLD);
            }
        }
        for v in [-HALF, HALF] {
            for (l, r, yl, yr, sag, n) in [
                (TOE, a, self.datum + GUARD, high, 6., 8),
                (a, b, high, high, 31., 24),
                (b, axis.len - TOE, high, self.datum + GUARD, 6., 8),
            ] {
                let cable = |i: i32| {
                    let t = i as f32 / n as f32;
                    (
                        l + (r - l) * t,
                        yl + (yr - yl) * t - sag * 4. * t * (1. - t),
                    )
                };
                for i in 0..n {
                    let (u, y) = cable(i);
                    axis.beam(out, (u, y), cable(i + 1), v, (0.55, 0.55), GOLD);
                    if i > 0 {
                        axis.beam(
                            out,
                            (u - 0.08, y),
                            (u + 0.08, y),
                            v,
                            (0.16, y - self.top(u)),
                            GOLD,
                        );
                    }
                }
            }
        }
    }
}

pub(super) fn emit(eye: Pos, out: &mut Vec<Block>) {
    for bridge in BRIDGES.iter() {
        let axis = bridge.axis;
        let (u, v) = axis.local(eye.x, eye.z);
        let range = (u - u.clamp(0., axis.len)).hypot(v);
        if range < 1500. {
            bridge.draw(out, range < 350.);
        }
    }
    needle::emit(eye, out);
}
