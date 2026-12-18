//! Northern divide. The snow line is applied by the terrain material shader.
use super::smooth;
use crate::model::{Block, Pos};

// Summit, half spans, shear along the spine and rise above the rolling survey.
const PEAKS: &[(f32, f32, f32, f32, f32, f32)] = &[
    (-4100., 6800., 1460., 1790., 0.34, 740.),
    (-3240., 7720., 2040., 1550., -0.46, 1030.),
    (-2180., 7400., 1610., 1980., 0.35, 790.),
    (-1250., 6340., 1180., 1720., -0.29, 640.),
    (-610., 7890., 1790., 1470., 0.61, 1180.),
    (420., 7540., 1550., 1820., -0.42, 930.),
    (1550., 7030., 1240., 2210., 0.27, 810.),
    (2590., 7860., 1950., 1610., -0.52, 990.),
    (3460., 6780., 1120., 1860., 0.36, 690.),
];

struct Tarn {
    x: f32,
    z: f32,
    rx: f32,
    rz: f32,
    level: f32,
    drop: f32,
}

const LAKES: &[Tarn] = &[
    Tarn {
        x: -3500.,
        z: 6030.,
        rx: 290.,
        rz: 210.,
        level: 174.,
        drop: 76.,
    },
    Tarn {
        x: 480.,
        z: 5650.,
        rx: 270.,
        rz: 195.,
        level: 248.,
        drop: 118.,
    },
    Tarn {
        x: 2950.,
        z: 5710.,
        rx: 330.,
        rz: 260.,
        level: 142.,
        drop: 54.,
    },
];

pub(super) const LAKE_COLOR: u32 = 0x277e94;

impl Tarn {
    fn radius(&self, x: f32, z: f32) -> f32 {
        let u = (x - self.x) / self.rx;
        let v = (z - self.z) / self.rz;
        (u * u + v * v).sqrt()
    }

    fn basin(&self, x: f32, z: f32, ground: f32) -> f32 {
        let r = self.radius(x, z);
        if r >= 2. {
            return ground;
        }
        // Keep the water surface as the contact plane. Raise the north bank
        // behind the curtain, with a level shelf for its feeder stream.
        let bank = 42. * (r - 1.).max(0.);
        let ledge = self.drop
            * smooth((z - self.z - self.rz) / 10.)
            * smooth((160. - (x - self.x).abs()) / 120.);
        let shore = self.level + bank.max(ledge);
        shore + (ground - shore) * smooth((r - 1.5) / 0.5)
    }
}

// Restore the basin after local cuts so the lake plane and the feeder
// stream always meet the same bank, including near an approach road.
pub(super) fn basins(x: f32, z: f32, mut y: f32) -> f32 {
    for t in LAKES {
        y = t.basin(x, z, y);
    }
    y
}

pub(super) fn lake(x: f32, z: f32) -> Option<f32> {
    LAKES.iter().find(|t| t.radius(x, z) <= 1.).map(|t| t.level)
}

pub(super) fn height(x: f32, z: f32, base: f32) -> f32 {
    let edge = (x + 5200.).min(4400. - x).min(z - 4500.).min(9000. - z);
    if edge <= 0. {
        return base;
    }
    // Intersect faceted spurs at saddles instead of summing their elevations.
    let mut rise = 0_f32;
    for &(cx, cz, rx, rz, shear, summit) in PEAKS {
        let dz = z - cz;
        // Both normalized components bound the radius from below.
        if dz.abs() >= rz {
            continue;
        }
        let dx = x - cx - shear * dz;
        if dx.abs() >= rx {
            continue;
        }
        let u = (dx / rx).abs();
        let v = (dz / rz).abs();
        let radius = u.max(v) + 0.52 * u.min(v);
        rise = rise.max(summit * (1. - radius));
    }
    base + rise * smooth(edge / 650.)
}

pub(super) fn emit(eye: Pos, out: &mut Vec<Block>) {
    for t in LAKES {
        if (eye.x - t.x).hypot(eye.z - t.z) > 2000. + t.rx {
            continue;
        }
        let lip = t.z + t.rz;
        let mut water = |dx, y, z, w, h, d, color| {
            out.push(Block::new(
                Pos::new(t.x + dx, t.level + y, z),
                w,
                h,
                d,
                color,
            ));
        };
        // The corners (r = sqrt(2)) are buried inside the raised bank.
        water(0., -0.42, t.z, 2. * t.rx, 1., 2. * t.rz, LAKE_COLOR);
        water(0., t.drop - 0.35, lip + 34., 24., 1., 76., 0x55b8c6);
        water(0., t.drop * 0.5, lip, 24., t.drop, 8., 0x81cddb);
        for (dx, width, fraction) in [(-9., 3., 0.84), (-3., 5., 1.), (6., 2., 0.69)] {
            let h = fraction * t.drop;
            water(dx, t.drop - h * 0.5, lip - 4., width, h, 1.5, 0xd7f5fa);
        }
        water(0., 0.55, lip - 6., 34., 1.3, 11., 0xe4fcff);
        water(-4., 0.15, lip - 18., 43., 0.26, 3., 0x98dce4);
        water(7., 0.12, lip - 28., 24., 0.2, 2., 0x78c5d2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divide_returns_to_the_supplied_survey() {
        for (x, z, dx, dz) in [
            (-5200., 6800., 1., 0.),
            (4400., 6780., -1., 0.),
            (1550., 4500., 0., 1.),
            (-610., 9000., 0., -1.),
        ] {
            assert_eq!(height(x - dx, z - dz, 37.), 37.);
            assert_eq!(height(x, z, 37.), 37.);
            assert!((height(x + dx, z + dz, 37.) - 37.).abs() < 0.01);
        }
        for &(x, z, ..) in PEAKS {
            assert!(height(x, z, 50.) > 650.);
        }
    }

    #[test]
    fn water_meets_the_survey_at_both_ends_of_each_fall() {
        let mut blocks = Vec::new();
        emit(Pos::default(), &mut blocks);
        assert!(blocks.is_empty());
        for t in LAKES {
            let lip = t.z + t.rz;
            for z in [t.z, lip] {
                assert_eq!(lake(t.x, z), Some(t.level));
                assert_eq!(basins(t.x, z, 60.), t.level);
            }
            assert_eq!(lake(t.x, lip + 10.), None);
            assert_eq!(basins(t.x, lip + 10., 40.), t.level + t.drop);
            assert!(basins(t.x + t.rx, lip, 50.) > t.level + 1.);
            blocks.clear();
            emit(Pos::new(t.x, t.level, t.z), &mut blocks);
            assert!(
                blocks
                    .iter()
                    .any(|b| b.pos.x == t.x && b.color == LAKE_COLOR)
            );
            assert!(blocks.iter().any(|b| b.pos.z == lip
                && b.size.y == t.drop
                && b.pos.y - b.size.y * 0.5 == t.level));
        }
    }
}
