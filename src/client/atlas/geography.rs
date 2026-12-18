//! Regional sheet detail. Coordinates below are label pins, not zoning
//! circles: both names and tint boundaries come from the postal survey.
use super::*;
use std::sync::LazyLock;

// Interior points in the two twelve-metre survey diagrams. South Valley
// has two lobes separated by the river; the label pass suppresses duplicates.
static QUARTERS: LazyLock<Vec<(&str, Pos)>> = LazyLock::new(|| {
    let sun = [
        (74, 120),
        (161, 95),
        (257, 73),
        (136, 163),
        (195, 166),
        (295, 159),
        (98, 264),
        (192, 229),
        (216, 290),
    ];
    let red = [
        (95, 73),
        (136, 151),
        (94, 236),
        (52, 166),
        (264, 146),
        (254, 219),
        (160, 261),
        (267, 294),
        (187, 66),
        (317, 101),
    ];
    sun.into_iter()
        .map(|(u, v)| (800 + 12 * u, -4340 - 12 * v))
        .chain(
            red.into_iter()
                .map(|(u, v)| (-9000 + 12 * u, 2600 - 12 * v)),
        )
        .map(|(x, z)| {
            let p = Pos::new(x as f32, 0., z as f32);
            (world::district(p), p)
        })
        .collect()
});

pub(super) fn local_label(text: &str) -> bool {
    QUARTERS.iter().any(|q| q.0 == text) || world::ATLAS_CITIES.iter().any(|c| c.0 == text)
}

// Cull the two survey sheets before probing sub-cell water or district
// membership. The bounds themselves say nothing about land or water.
fn regional(x: f32, z: f32) -> bool {
    ((800. ..=5600.).contains(&x) && z <= -4340.)
        || ((-9000. ..=-4200.).contains(&x) && (-1900. ..=2700.).contains(&z))
}

pub(super) fn tint(x: f32, z: f32, ink: &mut Ink) {
    if !regional(x, z) {
        return;
    }
    let name = world::district(Pos::new(x, 0., z));
    if let Some(i) = QUARTERS.iter().position(|q| q.0 == name)
        && let Rgb(r, g, b) = ink.bg
    {
        let (dr, dg, db) = [
            (23, 6, 0),
            (0, 16, 14),
            (12, 14, 0),
            (21, 0, 16),
            (0, 8, 26),
        ][i % 5];
        ink.bg = Rgb(
            r.saturating_add(dr),
            g.saturating_add(dg),
            b.saturating_add(db),
        );
    }
}

pub(super) const WATER: Ink = Ink {
    ch: '≈',
    fg: RIDGE,
    bg: Rgb(18, 54, 81),
};

// A terminal row spans twice the width of a column. At 160 m/col even
// the full width of the Redstone river can fall between two samples.
// Probe at most 40 m apart, only on regional overview cells.
pub(super) fn wet_cell(x: f32, z: f32, s: f32) -> bool {
    if s < 40. || !regional(x, z) {
        return false;
    }
    // Cull dry uplands before the finer probes (river bends between
    // u=180 and u=250; the tidal inlets are south of v=140).
    if (x < 0. && !(-7000. ..=-5800.).contains(&x)) || ((0. ..3500.).contains(&x) && z > -5800.) {
        return false;
    }
    let n = (s / 40.) as i32;
    (0..2 * n).any(|j| {
        (0..n).any(|i| {
            let u = x - s / 2. + (i as f32 + 0.5) * 40.;
            let v = z - s + (j as f32 + 0.5) * 40.;
            world::on_sheet(u, v) && world::water_level(u, v).is_some()
        })
    })
}

// The regional stakes have no Y. Only named spans follow the upper tyre
// support: a lower road passing beneath a flyover must stay on the ground.
pub(super) fn road_point(mut p: Pos, name: &str) -> Pos {
    p.y = if name.ends_with(" Bridge") {
        world::drive_height(p.x, p.z, f32::MAX)
    } else {
        world::height(p.x, p.z)
    };
    p
}

static SPANS: LazyLock<Vec<(Pos, bool)>> = LazyLock::new(|| {
    let mut out = Vec::new();
    for (name, points) in world::road_routes().filter(|(name, _)| name.ends_with(" Bridge")) {
        for &p in points {
            let deck = road_point(p, name);
            if deck.y > world::height(p.x, p.z) + 0.2 {
                out.push((deck, world::water_level(p.x, p.z).is_some()));
            }
        }
    }
    out
});

impl Plate {
    pub(super) fn spans(&mut self) {
        let layer = self.layer;
        for &(p, wet) in SPANS.iter() {
            let at = self.xy(p);
            let Some(t) = self.at(at) else {
                continue;
            };
            match layer {
                Layer::Ground if wet => t.ink = WATER,
                Layer::Deck => t.ink = levels::DECK,
                Layer::Survey if t.ink.ch != 'X' => {
                    // Keep the water blue even if a dry stake later rounds
                    // to this same cell. Road link bits remain intact.
                    t.ink.ch = '╬';
                    t.ink.fg = ROAD;
                    if wet {
                        t.ink.bg = WATER.bg;
                    }
                }
                _ => continue,
            }
            t.fixed = true;
        }
    }

    pub(super) fn quarters(&mut self) {
        if self.scale > 80 {
            return;
        }
        for &(text, p) in QUARTERS.iter() {
            let at = self.xy(p);
            if self.at(at).is_some() {
                self.labels.push(Label {
                    at,
                    text,
                    color: PAPER,
                    rank: 0,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarter_pins_follow_the_two_postal_surveys() {
        let expected = [
            "Western Ridge",
            "Gilders",
            "Wren Orchard",
            "Old Town",
            "Clockmarket",
            "Sunwake Quays",
            "Western Bluffs",
            "Petrel Gardens",
            "South Beach",
            "Old Redstone",
            "Assay",
            "Copper Heights",
            "Mill Flats",
            "Eastbank",
            "Freight Yards",
            "South Valley",
            "South Valley",
            "Redstone Quarry",
            "Chalk Mesa",
        ];
        for ((name, p), wanted) in QUARTERS.iter().zip(expected) {
            assert_eq!(*name, wanted, "{p:?}");
            assert!(world::water_level(p.x, p.z).is_none(), "{name}");
            let (x, y) = project(*p, 40);
            let plate = Plate::new(x, y, 1, 1, 40);
            assert!(
                plate
                    .labels
                    .iter()
                    .any(|l| l.text == wanted && l.at == plate.xy(*p))
            );
        }
    }

    #[test]
    fn bridge_ink_and_guidance_follow_the_deck_not_the_water() {
        for (name, stop, level) in [("Bullion Bridge", 1, 40.), ("Golden Span Bridge", 2, 0.)] {
            let (_, route) = world::road_routes().find(|r| r.0 == name).unwrap();
            let p = road_point(route[route.len() / 2], name);
            assert_eq!(world::water_level(p.x, p.z), Some(level));
            let water = Pos { y: level, ..p };
            assert!(Layer::Deck.shows(p) && !Layer::Ground.shows(p));
            assert!(Layer::Ground.shows(water) && !Layer::Deck.shows(water));
            assert!(layer_readout(p, 2).starts_with("On deck"));
            assert!(layer_readout(water, 2).contains("≈ water"));
            for s in SCALES.map(i32::from) {
                let (x, y) = project(p, s);
                for (layer, ch) in [
                    (Layer::Survey, '╬'),
                    (Layer::Ground, '≈'),
                    (Layer::Deck, '╬'),
                ] {
                    let mut plate = Plate::for_layer(x, y, 1, 1, s, layer);
                    let at = plate.xy(p);
                    let ink = plate.at(at).unwrap().ink;
                    assert_eq!(ink.ch, ch, "{name} {s} {layer:?}");
                    if layer == Layer::Survey {
                        assert_eq!(ink.bg, WATER.bg);
                    }
                }
            }
            let trip = highways::trip(p, 0, stop, &[], true);
            assert!(trip.hint.contains(name), "{}", trip.hint);
            assert_eq!(trip.path.first(), Some(&p));
            assert!(highways::trip(water, 0, stop, &[], true).path.is_empty());
        }
    }

    #[test]
    fn overview_keeps_subcell_river_bends() {
        // At v=105 the river axis is x=-6153. The nearest 160 m
        // cell centre (-6080,1280) misses the water by more than 100 m.
        let p = Pos::new(-6153., 40., 1340.);
        assert_eq!(world::water_level(p.x, p.z), Some(40.));
        for s in [40, 80, 160] {
            let (x, y) = project(p, s);
            let (u, v) = ((x * s) as f32, (-2 * y * s) as f32);
            if s == 160 {
                assert_eq!(world::water_level(u, v), None);
            }
            assert!(wet_cell(u, v, s as f32));
            let plate = Plate::new(x, y, 1, 1, s);
            assert_eq!(plate.sample(x, y).unwrap().1.ch, '≈');
        }
    }
}
