//! Local surveys. Regional roads can meet either through street at the town clock.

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

// Thirteen frontages west to east, then five crossings north to south, before rotation.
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

// How many blocks each crossing runs on either side of the high street.
// Short arms leave quiet residential ends beyond the last through junction.
const ARMS: [[(i32, i32); 5]; 10] = [
    [(4, 4), (6, 6), (6, 6), (6, 6), (4, 4)],
    [(2, 4), (4, 6), (6, 6), (6, 4), (4, 2)],
    [(3, 3), (5, 5), (6, 6), (5, 5), (3, 3)],
    [(4, 2), (6, 5), (6, 6), (6, 5), (4, 2)],
    [(4, 4), (5, 5), (6, 6), (4, 4), (2, 2)],
    [(2, 3), (6, 6), (6, 6), (6, 6), (3, 2)],
    [(4, 3), (4, 6), (6, 6), (5, 4), (2, 4)],
    [(3, 4), (6, 4), (6, 6), (6, 4), (3, 4)],
    [(2, 2), (4, 5), (6, 6), (6, 6), (4, 3)],
    [(4, 2), (5, 6), (6, 6), (4, 6), (3, 4)],
];

pub(super) fn streets(out: &mut Vec<super::Street>, id: usize, x: f32, z: f32) {
    // Bend the survey by changing bearing, not distance from the clock. Each
    // town has its own grain: straight cuts, bows, fans and counter-curves.
    let stake = |u: f32, v: f32| {
        let (a, b) = (u / 600., v / 600.);
        let bearing: f32 = match id {
            0 => 0.,
            1 => 0.52 + 0.20 * b,
            2 => -0.33 + 0.16 * (a * a + b * b),
            3 => 1.20 - 0.24 * a * b,
            4 => -0.78 + 0.17 * a,
            5 => 0.16 - 0.19 * b * b,
            6 => 1.55 + 0.14 * (a - b),
            7 => 0.88 + 0.13 * (a * a - b * b),
            8 => -1.13 - 0.19 * b.max(0.),
            9 => -0.12 + 0.22 * a * b,
            _ => unreachable!(),
        };
        let (s, c) = bearing.sin_cos();
        (x + (u * c - v * s), z + (u * s + v * c))
    };

    let mut crossings = [const { Vec::new() }; 5];
    for (i, &name) in ROADS[id][..13].iter().enumerate() {
        let block = i as i32 - 6;
        let u = block as f32 * 88.;
        // Ends follow the rim, stopping at the junction instead of leaving a short stub.
        let end = [585., 575., 555., 515., 460., 380., 230.][block.unsigned_abs() as usize];
        let mut road = Vec::new();
        for (j, crossing) in crossings.iter_mut().enumerate() {
            let v = (j as f32 - 2.) * 230.;
            if v.abs() > end {
                continue;
            }
            if road.is_empty() && v > -end {
                road.push(stake(u, -end));
            }
            let junction = stake(u, v);
            road.push(junction);
            let (west, east) = ARMS[id][j];
            if (-west..=east).contains(&block) {
                crossing.push(junction);
            }
            if v < end && v + 230. > end {
                road.push(stake(u, end));
            }
        }
        out.push((name, road));
    }
    out.extend(ROADS[id][13..].iter().copied().zip(crossings));
}
