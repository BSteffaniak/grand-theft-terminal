//! cargo test -j2 --release --locked --offline postcards::geography::tour -- --ignored --exact --test-threads=1
//! Compare matching TSV rows: survey targets stay fixed, but the active road
//! or the best unobstructed overlook can move when the terrain changes.
use super::*;
use std::fmt::Write;

// Twenty survey stakes per city, in world metres. The first ten double as
// approach targets. These are search origins, never presumed to be pavement.
// Sunhaven: Clockmarket, main channel landings, hills, bluffs and quays.
const SUN: [(i32, i32); 20] = [
    (3200, -6500),
    (2864, -6668),
    (3440, -6584),
    (2192, -6692),
    (2864, -7376),
    (3440, -7256),
    (1748, -5840),
    (3200, -5090),
    (4544, -6728),
    (2600, -7772),
    (3056, -7040),
    (3344, -7040),
    (2192, -7028),
    (2180, -6128),
    (2792, -6368),
    (3680, -6500),
    (3980, -4988),
    (3620, -8120),
    (2408, -7472),
    (4328, -6668),
];
// Redstone: claim, assay, both banks of the three crossings, freight and quarry.
const RED: [(i32, i32); 20] = [
    (-7980, 1676),
    (-7200, 800),
    (-6636, 944),
    (-6144, 1016),
    (-6828, 212),
    (-6348, 68),
    (-6684, -1060),
    (-6108, -1180),
    (-8280, 380),
    (-5904, -64),
    (-8424, 1508),
    (-7680, 1256),
    (-7416, 1796),
    (-7860, 788),
    (-7200, 152),
    (-8076, 116),
    (-7200, -656),
    (-5880, 920),
    (-5544, 224),
    (-5772, -640),
];

fn ground(x: f32, z: f32) -> Pos {
    Pos::new(x, world::height(x, z), z)
}

// On a surveyed span the top is the street, not the channel bed below.
fn pavement(p: Pos) -> Pos {
    Pos {
        y: world::drive_height(p.x, p.z, f32::MAX),
        ..p
    }
}

struct View {
    feet: Pos,
    aim: Pos,
    street: &'static str,
    pitch: f32,
}

impl View {
    fn yaw(&self) -> f32 {
        (self.aim.x - self.feet.x).atan2(self.aim.z - self.feet.z)
    }

    fn approach(aim: Pos, i: usize) -> Self {
        let (s, c) = (i as f32 * std::f32::consts::TAU / 10.).sin_cos();
        // Keep the longer run-in over the Assay towers; bring the more
        // distant approaches in from the haze to reveal the street pattern.
        let range = if i.is_multiple_of(2) { 245. } else { 320. };
        let mut feet = ground(aim.x + s * range, aim.z + c * range);
        feet.y = feet.y.max(aim.y) + range * 0.62;
        Self {
            feet,
            aim,
            street: "",
            pitch: (aim.y - feet.y).atan2(range),
        }
    }

    // Collision includes trees, street furniture and walls. Check a fan at
    // eye level too: an open foot position can face straight into a trunk.
    fn clear(&self, g: &Game) -> bool {
        let p = self.feet;
        if world::inside(p) || world::ocean(p.x, p.z) || world::solid(Pos { y: p.y + 0.6, ..p }) {
            return false;
        }
        for angle in [-0.32, 0., 0.32] {
            let (s, c) = (self.yaw() + angle).sin_cos();
            for d in 0..=16 {
                let d = d as f32;
                let q = Pos::new(p.x + d * s, p.y + 1.63 + d * self.pitch.tan(), p.z + d * c);
                if world::height(q.x, q.z) >= q.y
                    || world::solid(q)
                    || g.cars.iter().any(|car| car.pos.dist(q) < 3.)
                {
                    return false;
                }
            }
        }
        true
    }
}

// Follow a real chord sequence, not a compass heading through a block.
// At a transition the opposite end must actually have a different zoning.
fn streets(g: &Game, targets: &[Pos], previous: &[View]) -> Vec<View> {
    let transition = !previous.is_empty();
    let mut views = Vec::new();
    for &target in targets {
        let mut candidates = Vec::new();
        for (street, path) in world::road_routes() {
            for span in path.windows(15).step_by(3) {
                let a = span[0];
                let b = span[14];
                if a.dist(target) > 1000. || a.dist(b) < 25. {
                    continue;
                }
                for (p, q) in [(a, b), (b, a)] {
                    if views.iter().any(|v: &View| v.feet.dist(p) < 90.)
                        || previous.iter().any(|v| v.feet.dist(p) < 30.)
                    {
                        continue;
                    }
                    candidates.push((p.dist(target) + q.dist(target) * 0.25, street, p, q));
                }
            }
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        let view = candidates
            .into_iter()
            .find_map(|(_, street, p, q)| {
                let feet = pavement(p);
                let aim = pavement(q);
                if transition && world::neighborhood(feet) == world::neighborhood(aim) {
                    return None;
                }
                if world::road_distance(p.x, p.z) > 0.5 || world::surface(p.x, p.z).0 != 1. {
                    return None;
                }
                let v = View {
                    feet,
                    aim,
                    street,
                    pitch: 0.08 + (aim.y - feet.y).atan2(feet.dist(aim)),
                };
                // A highway on the edge of town can be closer to a future
                // landing than today's last occupied block. Prefer frontage.
                let mut frontage = false;
                world::buildings(q.x - 75., q.z - 75., q.x + 75., q.z + 75., |lot, _, _| {
                    let local = Pos::new(lot.x - p.x, 0., lot.z - p.z).unrotated(v.yaw(), 0., 0.);
                    frontage |= local.z > local.x.abs() && local.z < 110.;
                });
                (frontage && v.clear(g)).then_some(v)
            })
            .unwrap_or_else(|| panic!("no clear street near {target:?}"));
        views.push(view);
    }
    views
}

// Find real high ground rather than lifting the player above a flat pad.
// Prefer steep sight lines to nearby streets, rejecting intervening ridges.
fn hills(g: &Game, center: Pos, streets: &[View]) -> Vec<View> {
    let mut candidates = Vec::new();
    for i in -64..=64 {
        for j in -64..=64 {
            let x = center.x + 40. * i as f32;
            let z = center.z + 40. * j as f32;
            if x.abs() > 9900. || z.abs() > 8900. {
                continue;
            }
            let p = ground(x, z);
            if p.dist(center) > 2600. {
                continue;
            }
            let aim = streets
                .iter()
                .map(|v| v.feet)
                .min_by(|a, b| p.dist(*a).total_cmp(&p.dist(*b)))
                .unwrap();
            if p.y - aim.y > 12. {
                candidates.push(((p.y - aim.y).atan2(p.dist(aim)), p, aim));
            }
        }
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut views = Vec::new();
    for (slope, feet, aim) in candidates {
        if views.iter().any(|v: &View| v.feet.dist(feet) < 450.) {
            continue;
        }
        let view = View {
            feet,
            aim,
            street: "",
            // Keep the near slope below the subject, not across the centre
            // of the frame. The old downhill bias put the lens into the lip.
            pitch: -slope + 0.07,
        };
        if view.clear(g)
            && (1..40).all(|n| {
                let t = n as f32 / 40.;
                let at = |a, b| a + t * (b - a);
                let x = at(feet.x, aim.x);
                let z = at(feet.z, aim.z);
                let y = at(feet.y, aim.y) + 1.63;
                let distance = feet.dist(aim) * t;
                world::height(x, z) < y && (distance > 120. || !world::solid(Pos::new(x, y, z)))
            })
        {
            views.push(view);
            if views.len() == 5 {
                break;
            }
        }
    }
    assert_eq!(views.len(), 5, "hills near {center:?}");
    views
}

fn capture(key: &mut String, place: &str, kind: &str, views: &[View]) {
    assert!(views.len().is_multiple_of(5));
    for (light, tick) in [("day", DAY), ("sunset", 328500), ("night", NIGHT)] {
        let name = format!("{place}-{kind}-{light}");
        let mut g = crate::fresh(1);
        g.tick = tick;
        sheet(
            &format!("geo-tour/{name}"),
            PLAY,
            5,
            views.len() / 5,
            |i, cx| {
                let v = &views[i];
                let p = v.feet;
                let q = v.aim;
                g.players[0].pos = p;
                g.players[0].yaw = v.yaw();
                draw(cx, &g, true, v.pitch);
                let town = if place == "towns" {
                    world::ATLAS_SETTLEMENTS[i + 2].0
                } else {
                    place
                };
                let row = i / 5 + 1;
                let col = i % 5 + 1;
                writeln!(
                    key,
                    "{name}\t{row}\t{col}\t{town}\t{kind}\t{light}\t{tick}\t{}\t{}\t{}\t{}\t\
                     {}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    v.street,
                    world::district(p),
                    world::neighborhood(p),
                    world::neighborhood(q),
                    p.x,
                    p.y,
                    p.z,
                    v.yaw(),
                    v.pitch,
                    q.x,
                    q.y,
                    q.z
                )
                .unwrap();
            },
        );
    }
}

#[test]
#[ignore = "writes unfiltered BMUX cells and camera key under target/geo-tour"]
fn tour() {
    std::fs::create_dir_all("target/geo-tour").unwrap();
    let mut key = String::from(
        "sheet\trow\tcolumn\tplace\tkind\tlight\ttick\tstreet\tdistrict\tneighborhood\ttoward\tx\tfeet_y\tz\tyaw\tpitch\taim_x\taim_y\taim_z\n",
    );
    let g = crate::fresh(1);
    for ((city, x, z), stakes) in world::ATLAS_SETTLEMENTS.into_iter().zip([SUN, RED]) {
        let targets = stakes.map(|(x, z)| ground(x as f32, z as f32));
        let air: Vec<_> = targets[..10]
            .iter()
            .enumerate()
            .map(|(i, &p)| View::approach(p, i))
            .collect();
        let roads = streets(&g, &targets, &[]);
        let overlooks = hills(&g, ground(x, z), &roads);
        let edges = streets(&g, &targets[..5], &roads);
        capture(&mut key, city, "aerial", &air);
        capture(&mut key, city, "street", &roads);
        capture(&mut key, city, "hillside", &overlooks);
        capture(&mut key, city, "transition", &edges);
    }
    let towns: Vec<_> = world::ATLAS_SETTLEMENTS[2..]
        .iter()
        .map(|&(_, x, z)| ground(x, z))
        .collect();
    let air: Vec<_> = towns
        .iter()
        .enumerate()
        .map(|(i, &p)| View::approach(p, i))
        .collect();
    capture(&mut key, "towns", "aerial", &air);
    capture(&mut key, "towns", "street", &streets(&g, &towns, &[]));
    std::fs::write("target/geo-tour/viewpoints.tsv", key).unwrap();
}
