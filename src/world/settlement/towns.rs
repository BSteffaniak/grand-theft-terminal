//! Local surveys in metres from the registry clocks. Repeated stakes are junctions.

mod relief;

pub(super) const NAMES: [&str; 10] = [
    "Rookshale",
    "Pennant Wick",
    "Thimblecombe",
    "Asterholt",
    "Bellows End",
    "Quince Lees",
    "Larkspindle",
    "Fallowglass",
    "Plover Ness",
    "Briar Post",
];

// Keep the atlas order even when the oldest street is no longer the through route.
#[rustfmt::skip]
const ROADS: [[&str; 18]; 10] = [
    [
        "Crowberry Lane", "Black Crag Road", "Slate Rise", "Splitstone Row", "Chisel Street",
        "Carters Yard", "Quarry Exchange", "Rook Hill", "Grey Mantle Road", "Cairn Terrace",
        "Lichen Way", "Hewn Steps", "Scree Gardens",
        "Jackdaw Drive", "Cutters Road", "Shale Market", "Barrow Track", "Cragfoot Lane",
    ],
    [
        "Gannet Bank", "Windward Close", "Blue Pennon Way", "Bunting Row", "Reef Knot Lane",
        "Riggers Street", "Signal Parade", "Canvas Row", "Splice Street", "Capstan Bank",
        "Gull Ladder", "Luff Gardens", "White Squall Road",
        "Topmast Drive", "Yardarm Lane", "Flag Hall Avenue", "Lookout Road", "Swallowtail Rise",
    ],
    [
        "Teasel Downs", "Fine Lawn Lane", "Hemlock Fold", "Bias Cut", "Silver Needle Street",
        "Buttons Row", "Drapery Hill", "Velvet Street", "Sample Lane", "Silk Lining Road",
        "Pleat Terrace", "Ribbon Fields", "Calico Close",
        "Chambray Road", "Shears Lane", "Thimble Fair", "Pattern Street", "Satin Gardens",
    ],
    [
        "Moonseed Drive", "Fern Brake", "Hollyhock Lane", "Seedling Hill", "Violet Steps",
        "Gardeners Row", "Aster Arcade", "Crocus Street", "Potting Lane", "Peony Bank",
        "Mulch Road", "Foxglove Dell", "Evening Stock Close",
        "Thyme Walk", "Nursery Gate", "Flower Exchange", "Hothouse Road", "Sundew Rise",
    ],
    [
        "Cinder Vale", "Rust Orchard", "Tongs Lane", "Horseshoe Bank", "Rivet Row",
        "Bellows Street", "Anvil Square Road", "Hammer Lane", "Quench Street", "Firebrick Way",
        "Soot Finch Rise", "Coal Sack Road", "Ember Close",
        "Spark Hill", "Nailers Lane", "Forge Cross", "Farrier Street", "Ironwood Drive",
    ],
    [
        "Bramley Croft", "Russet Heath", "Plum Tree Hill", "Windfall Lane", "Perry Row",
        "Press Street", "Quince Parade", "Stone Jar Alley", "Graft Street", "Damson Terrace",
        "Pearmain Way", "Medlar Grove", "Crabapple Close",
        "Blossom Bank", "Pickers Lane", "Bushel Market", "Orchard Bell Road", "Sweetbriar Drive",
    ],
    [
        "Skylark Chase", "Flaxen Down", "Swift Hill", "Bobbin Lane", "Spool Terrace",
        "Loom Street", "Shuttle Hall Road", "Reedmakers Row", "Twill Street", "Warp Lane",
        "Linen Green", "Bleachfield Rise", "Dyers Brook",
        "Hemp Gardens", "Weft Road", "Spindle Gate", "Fullers Bank", "Larkspur Lane",
    ],
    [
        "Fawn Ridge", "Bracken Glade", "Opal Way", "Sand Cart Hill", "Crucible Row",
        "Glassblowers Lane", "Crystal Parade", "Goblet Lane", "Annealing Row", "Bottle Green",
        "Prism Terrace", "Amber Pane Road", "Doe Close",
        "Stag Hollow", "Furnace Lane", "Glasshouse Exchange", "Mirror Street", "Frosted Fern Drive",
    ],
    [
        "Shingle End", "Eggshell Rise", "Lapwing Drive", "Mudlark Lane", "Cockle Row",
        "Net Loft Street", "Plover Parade", "Shrimpers Yard", "Eel Basket Road", "Samphire Bank",
        "Curlew Fields", "Silt Gardens", "Wagtail Close",
        "Sedge Point", "Oarlock Road", "Tide Clock Street", "Saltern Way", "Bittern Lane",
    ],
    [
        "Bramble Fold", "Redthorn Rise", "Hoofprint Lane", "Saddle Hill", "Coach Lamp Row",
        "Stamp Street", "Posthorn Parade", "Relay Lane", "Letterpress Road", "Gallop Green",
        "Parcel Way", "Paddock Terrace", "Dog Rose Close",
        "Hedge Gate", "Mailbag Street", "Couriers Cross", "Milestone Road", "Bridle Downs",
    ],
];

type Survey = [&'static [(i16, i16)]; 18];
const SURVEYS: [Survey; 10] = [
    include!("../../../data/geography/towns-0.in"),
    include!("../../../data/geography/towns-1.in"),
    include!("../../../data/geography/towns-2.in"),
    include!("../../../data/geography/towns-3.in"),
    include!("../../../data/geography/towns-4.in"),
    include!("../../../data/geography/towns-5.in"),
    include!("../../../data/geography/towns-6.in"),
    include!("../../../data/geography/towns-7.in"),
    include!("../../../data/geography/towns-8.in"),
    include!("../../../data/geography/towns-9.in"),
];

pub(super) fn streets(out: &mut Vec<super::Street>, id: usize, x: f32, z: f32) {
    for (name, stakes) in ROADS[id].into_iter().zip(SURVEYS[id]) {
        let road = stakes
            .iter()
            .map(|&(u, v)| (x + f32::from(u), z + f32::from(v)))
            .collect();
        out.push((name, road));
    }
}

// The parish line follows property backs, not a buffer around every road.
// Long approach arms can thus carry houses without filling the intervening land.
const BOUNDS: [&[(i16, i16)]; 10] = include!("../../../data/geography/towns-bounds.in");

pub(crate) fn contains(id: usize, dx: f32, dz: f32) -> bool {
    if dx.abs() > 900. || dz.abs() > 900. {
        return false;
    }
    let boundary = BOUNDS[id];
    let &(x, z) = boundary.last().unwrap();
    let (mut a, mut b) = (x as f32, z as f32);
    let mut inside = false;
    for &(x, z) in boundary {
        let (c, d) = (x as f32, z as f32);
        if (b > dz) != (d > dz) && dx < a + (dz - b) * (c - a) / (d - b) {
            inside = !inside;
        }
        (a, b) = (c, d);
    }
    inside
}

// A cubic bank between two contours. Reversing the contours reverses the slope.
fn bank(start: f32, end: f32, v: f32) -> f32 {
    let t = ((v - start) / (end - start)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Relative to the regional survey, including its existing pass gradient.
/// Independent of the road and parcel indices: both may be under construction.
pub(crate) fn elevation(id: usize, dx: f32, dz: f32) -> f32 {
    let (x, z) = (dx, dz);
    let r = x.hypot(z);
    if r >= 900. {
        return 0.;
    }
    let rise = match id {
        // The cut divides around a wooded spur between the two skid trails.
        0 => {
            let fork = (z.abs() + 0.62 * x).abs();
            (9. * bank(60., 395., fork) + 3. * bank(-90., -455., x)) * bank(-720., -290., z)
        }
        // A low western inlet between projecting points, then the lookout bank.
        1 => {
            let shore = x + 160. * bank(0., 390., z.abs());
            10. * bank(-510., 0., shore) - 10. + 9. * bank(30., 450., x)
        }
        // The valley bends with the cloth road. The eastern wall is gentler.
        2 => {
            let cross = x - 68. * (z / 245.).sin();
            12. * bank(36., 510., cross) + 10. * bank(-60., -405., cross)
        }
        // Two garden terraces above the nursery hollow.
        3 => {
            let up = 0.65 * x + 0.76 * z;
            6. * bank(-300., -30., up) - 6. + 8. * bank(50., 355., up)
        }
        // Open cut and spoil bank on opposite sides of the works.
        4 => {
            10. * bank(0., 355., (x + 340.).hypot(z + 300.)) - 10.
                + 8. * bank(0., 320., x - 0.23 * z) * bank(510., 120., z)
        }
        // Orchard ground rolls across the old strips, falling to the press.
        5 => 4. * ((x - 0.35 * z) / 203.).sin() + 3. * (z / 148.).sin(),
        // Incised mill race. Leave the northern 6.1% pass its entire grade budget.
        6 => {
            let channel = relief::race_offset(x, z);
            -4.5 * bank(139., 0., channel) + 6. * bank(-265., -510., z)
        }
        // A level freight shelf cut against a rising sand ridge. Do not lift
        // the east edge where Glassmakers Highway meets the original survey.
        7 => 12. * bank(-95., -490., x + 0.14 * z) - 4. * bank(80., 265., x) * bank(490., 275., x),
        // The landing fingers descend to separate coves below a dune ridge.
        8 => -10. * bank(-45., -470., z + 44. * (x / 104.).sin()) + 6. * bank(100., 390., z),
        // Coach road on a low diagonal saddle, drier paddocks either side.
        9 => {
            let across = z + 0.43 * x;
            8. * bank(45., 410., across) - 9. * bank(-50., -425., across)
        }
        _ => unreachable!(),
    };
    (rise + relief::earthworks(id, x, z)) * bank(900., 425., r)
}

#[cfg(test)]
mod tests;
