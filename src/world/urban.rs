//! Developed ground follows the nearest facade, not a rectangular city mask.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Finish {
    Walk,
    Brick,
    Stone,
    Yard,
    Square,
}
impl Finish {
    pub fn grip(self) -> (f32, f32) {
        match self {
            Self::Walk | Self::Square => (0.86, 0.25),
            Self::Stone => (0.80, 0.34),
            Self::Brick => (0.82, 0.32),
            Self::Yard => (0.76, 0.42),
        }
    }
    #[cfg(feature = "client")]
    pub fn color(self, x: f32, z: f32) -> u32 {
        let (scale, a, b) = match self {
            Self::Walk => (4., 0xb9b1a0, 0xb4ab9a),
            Self::Brick => (6., 0xa86c55, 0xb77e64),
            Self::Stone => (5., 0x968d80, 0xa29889),
            Self::Yard => (12., 0x71757a, 0x777b80),
            Self::Square => (8., 0xc7b99e, 0xb7aa94),
        };
        let u = ((x * 0.8 + z * 0.6) / scale).floor() as i32;
        let v = ((z * 0.8 - x * 0.6) / scale).floor() as i32;
        if (u + v) & 1 == 0 { a } else { b }
    }
}

pub fn finish(x: f32, z: f32, d: f32) -> Option<Finish> {
    use Finish::*;
    if terrain::park(x, z) || x.abs() > 1700. || z.abs() > 1150. {
        return None;
    }
    let town = terrain::downtown(x, z);
    if d < 9. && town {
        return Some(Walk);
    }
    // Planted pocket in the middle of the four station-row back courts.
    if (x - 40.).abs() < 3.5 && (z - 40.).abs() < 23. {
        return None;
    }
    let p = Pos::new(x, 0., z);
    let area = neighborhood(p);
    let mut best = f32::INFINITY;
    let mut use_at = None;
    for &h in settlement::close(x, z) {
        let (u, v) = h.metric(p);
        let side = u.abs() - h.w() / 2.;
        let end = v.abs() - h.d() / 2.;
        let edge = side.max(0.).hypot(end.max(0.));
        if edge > 32. || edge >= best {
            continue;
        }
        let front = v < -h.d() / 2. && side < 1.;
        let entry = if h.modern() { h.layout().entry } else { 0. };
        let path = front && (u - entry).abs() < 1.8;
        let context = neighborhood(h.c);
        if !town
            && !path
            && edge
                > match context {
                    "Docklands" => 26.,
                    "University" => {
                        if front {
                            14.
                        } else {
                            3.
                        }
                    }
                    "Exchange" | "Old Town" | "Chinatown" => 16.,
                    _ => 1.5,
                }
        {
            continue;
        }
        best = edge;
        use_at = Some(if path {
            Walk
        } else if !front && end > 0. && town {
            Yard
        } else {
            match context {
                "Chinatown" => Brick,
                "Old Town" => Stone,
                "Docklands" => Yard,
                "University" | "Exchange" => Square,
                _ => Walk,
            }
        });
    }
    use_at.or({
        if town && d < 30. {
            Some(match area {
                "Chinatown" => Brick,
                "Old Town" => Stone,
                "Docklands" => Yard,
                _ => Walk,
            })
        } else {
            None
        }
    })
}

#[test]
fn station_block_and_countryside() {
    for (x, z) in [(24., 16.), (-260., 100.), (200., -130.), (410., 95.)] {
        let d = road_distance(x, z);
        let f = finish(x, z, d).unwrap();
        if d > 9. {
            assert_eq!(surface(x, z), f.grip());
        }
    }
    assert_eq!(finish(-80., 400., 40.), None);
    assert_eq!(finish(3500., 2600., 25.), None);
}
