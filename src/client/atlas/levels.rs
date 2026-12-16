//! Level maps are independent of the all-level transit survey. In particular,
//! absence of a surface must not reveal a cached train line, label or roof.
use super::*;

pub(super) struct Column {
    pub(super) ground: f32,
    pub(super) upper: Option<f32>,
    pub(super) lower: Option<f32>,
    pub(super) garage: bool,
}

impl Column {
    pub(super) fn at(x: f32, z: f32) -> Self {
        let ground = world::height(x, z);
        let mut upper = world::drive_height(x, z, f32::MAX);
        // Tyres cannot discover a pedestrian-only crossing. Over an open
        // rail cut a downward contact that actually moved the probe is
        // evidence of a footbridge; unchanged feet mean no legal contact.
        if upper == ground && transit::trench(x, z) {
            let probe = Pos::new(x, ground + 10., z);
            let feet = world::walk(probe, 0., 0., 0);
            if feet.dist(probe) < 0.01 && feet.y < probe.y {
                upper = feet.y;
            }
        }
        let garage = world::mesh_height(x, z) < ground - 0.2;
        let lower = garage.then(|| world::drive_height(x, z, f32::MIN));
        // The mesh cut is the excavation, NOT the basement floor. Query the
        // tyre solver from both sides; on a ramp both probes return one slab.
        Self {
            ground,
            upper: (upper > ground + 0.2).then_some(upper),
            lower: lower.filter(|y| *y < ground - 0.2),
            garage,
        }
    }
}

impl Layer {
    pub(super) fn shows(self, p: Pos) -> bool {
        if self == Self::Survey {
            return true;
        }
        let c = Column::at(p.x, p.z);
        // Don't assign arbitrary heights (upper storeys, airborne points) to
        // the nearest street. Keep the two sides disjoint even on low ramps.
        let near = |y: f32| (p.y - y).abs() <= 0.3;
        let level = if c
            .upper
            .is_some_and(|y| near(y) && (p.y - y).abs() < (p.y - c.ground).abs())
        {
            Self::Deck
        } else if c
            .lower
            .is_some_and(|y| near(y) && (p.y - y).abs() < (p.y - c.ground).abs())
        {
            Self::Below
        } else if (near(c.ground) && (!c.garage || near(world::drive_height(p.x, p.z, c.ground))))
            || (near(0.) && urban::ground(p.x, p.z).usage == Use::ChannelBed)
        {
            // Ferry and pier positions use the quay datum, not the dredged bed.
            Self::Ground
        } else if self == Self::Below
            && !c.garage
            && p.y < c.ground - 0.3
            && SUBSURFACE_RAIL
                .iter()
                .any(|q| (q.y - p.y).abs() < 0.5 && q.dist(p) < 2.)
        {
            Self::Below
        } else {
            return false;
        };
        level == self
    }
}

// The open-cut mask ends at a portal. Sample the actual fleet through a
// full dispatch interval (both directions together cover the network),
// rather than continuing every cut in a straight line through the city.
// Three ticks at line speed is less than one cell at the finest zoom.
static SUBSURFACE_RAIL: std::sync::LazyLock<Vec<Pos>> = std::sync::LazyLock::new(|| {
    let mut points = Vec::new();
    for id in 0..transit::TRAIN_COUNT {
        for tick in (0..transit::LEG).step_by(3) {
            let p = transit::train_pos(tick, id);
            if p.y < world::height(p.x, p.z) - 0.3
                && points.last().is_none_or(|q: &Pos| q.dist(p) > 0.4)
            {
                points.push(p);
            }
        }
    }
    points
});

const EMPTY: Ink = Ink {
    ch: ' ',
    fg: INK,
    bg: INK,
};
impl Plate {
    pub(super) fn for_layer(left: i32, top: i32, w: i32, h: i32, scale: i32, layer: Layer) -> Self {
        if layer == Layer::Survey {
            return Self::new(left, top, w, h, scale);
        }
        let (left, top, w, h) = (left - 8, top - 4, w + 16, h + 8);
        let mut tiles = Vec::with_capacity((w * h) as usize);
        for j in top..top + h {
            for i in left..left + w {
                let ink =
                    surface((i * scale) as f32, (-j * 2 * scale) as f32, layer).unwrap_or(EMPTY);
                tiles.push(Tile {
                    ink,
                    links: 0,
                    fixed: false,
                });
            }
        }
        let mut plate = Self {
            left,
            top,
            w,
            h,
            scale,
            layer,
            tiles,
            labels: Vec::new(),
        };
        if layer == Layer::Below {
            for &p in SUBSURFACE_RAIL.iter() {
                let at = plate.xy(p);
                if let Some(tile) = plate.at(at) {
                    tile.fixed = true;
                    tile.ink = Ink {
                        ch: '◇',
                        fg: RIDGE,
                        bg: INK,
                    };
                }
            }
            return plate;
        }
        // Port routes carry surveyed Y (unlike regional road centre lines).
        // Project individual stakes so even a sub-cell span survives zooming;
        // never join the service road to the bypass at their shared X/Z.
        for (_, points) in world::port_routes() {
            for &p in points {
                let at = plate.xy(p);
                if let Some(tile) = plate.at(at)
                    && layer.shows(p)
                {
                    tile.fixed = true;
                    tile.ink = Ink {
                        ch: if layer == Layer::Deck {
                            '╬'
                        } else if world::drive_height(p.x, p.z, f32::MAX) > p.y + 0.2 {
                            '∩'
                        } else {
                            '▪'
                        },
                        fg: ROAD,
                        bg: if layer == Layer::Deck {
                            SLATE_DECK
                        } else {
                            INK
                        },
                    };
                }
            }
        }
        plate
    }
}

pub(super) fn surface(x: f32, z: f32, layer: Layer) -> Option<Ink> {
    if x.abs() > 5000. || z.abs() > 4000. {
        return None;
    }
    let column = Column::at(x, z);
    let (ch, fg, bg) = if layer == Layer::Deck {
        column.upper?;
        ('╬', ROAD, SLATE_DECK)
    } else if layer == Layer::Below {
        if column.lower.is_some() {
            ('p', RIDGE, INK)
        } else if transit::trench(x, z) {
            ('░', RIDGE, INK)
        } else {
            return None;
        }
    } else if column.garage {
        if (world::drive_height(x, z, column.ground) - column.ground).abs() > 0.2 {
            return None;
        }
        ('p', ROAD, INK)
    } else {
        use Use::*;
        let site = urban::ground(x, z);
        let rgb = site.material.color(x, z);
        let material = Rgb((rgb >> 16) as u8 / 2, (rgb >> 8) as u8 / 2, rgb as u8 / 2);
        match site.usage {
            ChannelBed => {
                // Contact on a pier stays at sea level; the dredged bed has
                // no walking support and a stranded player moves to shore.
                let p = Pos::new(x, 0., z);
                let q = world::walk(p, 0., 0., 0);
                if q.dist(p) < 0.01
                    && q.y.abs() < 0.01
                    && column.ground < -0.01
                    && world::walk(Pos { y: 0.1, ..p }, 0., 0., 0).y.abs() < 0.01
                {
                    ('#', ROAD, INK)
                } else {
                    ('≈', RIDGE, Rgb(18, 54, 81))
                }
            }
            RailCut => {
                // The cut ends where the street covers the track again. Probe
                // along the line, not across its banks.
                let vertical = transit::trench(x, z - 6.) || transit::trench(x, z + 6.);
                let (dx, dz) = if vertical { (0., 4.) } else { (2., 0.) };
                let mouth = !transit::trench(x - dx, z - dz) || !transit::trench(x + dx, z + dz);
                (
                    if mouth {
                        '∩'
                    } else if vertical {
                        '║'
                    } else {
                        '═'
                    },
                    RIDGE,
                    INK,
                )
            }
            Quay => ('#', ROAD, INK),
            Park => ('♣', MINT, Rgb(23, 65, 48)),
            BackCourt | Garden => ('×', ROOF, Rgb(62, 43, 47)),
            Works => ('!', GOLD, INK),
            Sidewalk | Forecourt | Passage | Approach | Threshold | Campus => {
                ('·', PAPER, material)
            }
            Crossing => ('░', PAPER, INK),
            Cycle => ('=', MINT, INK),
            Curb => ('▴', ROAD, INK),
            Drop => ('▽', MINT, INK),
            TreePit => ('♠', MINT, INK),
            Service => ('s', ROAD, INK),
            Parking => ('p', ROAD, INK),
            Ditch => ('~', RIDGE, INK),
            Gutter => ('g', ROAD, INK),
            Shoulder => ('·', ROAD, INK),
            Road if column.upper.is_some() => ('∩', ROAD, INK),
            Road => ('▪', ROAD, material),
            Building => ('■', ROOF, material),
            Field => (' ', MINT, material),
            Vacant => ('▫', ROAD, material),
        }
    };
    Some(Ink { ch, fg, bg })
}
const SLATE_DECK: Color = Rgb(77, 55, 33);
