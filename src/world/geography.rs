//! Offline authoring survey. See scripts/geography.md for the layer contract.
use super::*;
use crate::{buses, ferry, model::Player, transit};
use serde::Serialize;
use std::{collections::BTreeMap, fs, io::Write};

type Site = (&'static str, f32, f32);
type Line = (String, Vec<[f32; 3]>);
type Marker = (String, f32, f32, f32);
type Building = (f32, f32, f32, f32, f32, f32, f32, &'static str, f32);

#[derive(Default, Serialize)]
struct Atlas {
    #[serde(skip)]
    water: Vec<Block>,
    towns: Vec<Site>,
    grids: Vec<Grid>,
    districts: Vec<&'static str>,
    zones: Vec<&'static str>,
    buildings: Vec<Building>,
    lines: BTreeMap<&'static str, Vec<Line>>,
    points: BTreeMap<&'static str, Vec<Marker>>,
}

#[derive(Serialize)]
struct Grid {
    name: &'static str,
    x: f32,
    z: f32,
    span: f32,
    n: usize,
    data: String,
}

fn label(labels: &mut Vec<&'static str>, name: &'static str) -> u8 {
    let i = labels.iter().position(|s| *s == name).unwrap_or_else(|| {
        labels.push(name);
        labels.len() - 1
    });
    i.try_into().unwrap()
}

// Use the platform encoder rather than adding a game dependency for a test tool.
fn encode(bytes: &[u8]) -> String {
    use std::process::{Command, Stdio};
    let mut child = Command::new("base64")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let output = std::thread::scope(|s| {
        s.spawn(move || input.write_all(bytes).unwrap());
        child.wait_with_output().unwrap()
    });
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .replace(['\r', '\n'], "")
}

impl Atlas {
    fn point(&mut self, layer: &'static str, name: impl Into<String>, p: Pos) {
        self.points
            .entry(layer)
            .or_default()
            .push((name.into(), p.x, p.y, p.z));
    }

    fn line(
        &mut self,
        layer: &'static str,
        name: impl Into<String>,
        path: impl IntoIterator<Item = Pos>,
    ) {
        let vertices = path.into_iter().map(|p| [p.x, p.y, p.z]).collect();
        self.lines
            .entry(layer)
            .or_default()
            .push((name.into(), vertices));
    }

    // Survey actual emitted water geometry, not every negative elevation.
    // The lake blocks extend into their banks, so clip by terrain height.
    fn water_tiles(&mut self) {
        let mut blocks = vec![];
        terrain::emit(Pos::new(4730., 2., 240.), 0, &mut blocks);
        for x in (-9000..=9000).step_by(2000) {
            for z in (5000..=9000).step_by(2000) {
                terrain::emit(Pos::new(x as f32, 0., z as f32), 0, &mut blocks);
            }
        }
        for b in blocks {
            if (matches!(b.color, 0x194450 | 0x287784) && b.size.y == 0.1
                || matches!(b.color, 0x277e94 | 0x55b8c6) && b.size.y == 1.)
                && !self.water.iter().any(|w| w.pos == b.pos)
            {
                self.water.push(b);
            }
        }
    }

    fn wet(&self, p: Pos) -> bool {
        water_level(p.x, p.z).is_some()
            || ((p.z > 4000. || (p.x > 4400. && p.x <= 5000. && (180.0..300.).contains(&p.z)))
                && self.water.iter().any(|b| {
                    (p.x - b.pos.x).abs() <= b.size.x * 0.5
                        && (p.z - b.pos.z).abs() <= b.size.z * 0.5
                        && p.y < b.pos.y + b.size.y * 0.5
                }))
    }

    fn grid(&mut self, (name, x, z): Site, span: f32, n: usize) {
        eprintln!("{name}: {n} × {n}");
        let mut bytes = Vec::with_capacity(n * n * 5);
        let offset = |i| ((i as f32 + 0.5) / n as f32 - 0.5) * span;
        for j in 0..n {
            for i in 0..n {
                let (u, v) = (x + offset(i), z + offset(j));
                if !on_sheet(u, v) {
                    bytes.extend([0, 0, 128, 0, 0]);
                    continue;
                }
                let y = height(u, v);
                let p = Pos::new(u, y, v);
                let dm = (10. * y).round();
                assert!((i16::MIN as f32..=i16::MAX as f32).contains(&dm));
                bytes.extend((dm as i16).to_le_bytes());
                // The ground network excludes elevated carriageways. Probe upper and
                // lower supports independently, never infer a bridge from slope.
                let upper = drive_height(u, v, y + 100.);
                let lower = drive_height(u, v, y - 100.);
                let rail = transit::rail_deck(p);
                let mut flags = 0;
                if road_distance(u, v) <= urban::streets::LANE_EDGE {
                    flags |= 1;
                }
                if self.wet(p) {
                    flags |= 2;
                }
                if upper > y + 0.1 || rail.is_some_and(|h| h > y + 0.1) {
                    flags |= 4;
                }
                if lower < y - 0.1 || rail.is_some_and(|h| h < y - 0.1) {
                    flags |= 8;
                }
                bytes.extend([
                    flags,
                    label(&mut self.districts, district(p)),
                    label(&mut self.zones, neighborhood(p)),
                ]);
            }
        }
        self.towns.push((name, x, z));
        self.grids.push(Grid {
            name,
            x,
            z,
            span,
            n,
            data: encode(&bytes),
        });
    }

    fn roads(&mut self) {
        for layer in ["Road issues", "Grade issues", "Foundation issues"] {
            self.points.entry(layer).or_default();
        }
        for (name, path) in road_routes() {
            // Match the regional atlas: bridge stakes belong to the upper
            // roadway, while streets crossing under a flyover stay below.
            let road_y = |x, z| {
                if name.ends_with(" Bridge") {
                    drive_height(x, z, f32::MAX)
                } else {
                    height(x, z)
                }
            };
            let ground = path.iter().map(|p| Pos::new(p.x, road_y(p.x, p.z), p.z));
            self.line("Roads", name, ground);
            // Same chord/tyre probes as terrain::verify_drive, but keep all
            // failing locations rather than stopping at the first one.
            for pair in path.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let len = a.dist(b);
                if !(0.1..=5.).contains(&len) {
                    self.point(
                        "Road issues",
                        format!("{name}: chord {len:.3} m"),
                        Pos::new(a.x, road_y(a.x, a.z), a.z),
                    );
                    continue;
                }
                let (dx, dz) = ((b.x - a.x) / len, (b.z - a.z) / len);
                for d in [-5., -2., 0., 2., 5.] {
                    let (x, z) = (a.x - d * dz, a.z + d * dx);
                    let p = Pos::new(x, road_y(x, z), z);
                    let slope = (road_y(x + dx * 0.5, z + dz * 0.5)
                        - road_y(x - dx * 0.5, z - dz * 0.5))
                    .abs();
                    let limit = if name == "Lantern Drive" { 0.06 } else { 0.08 };
                    if !slope.is_finite() || slope > limit {
                        self.point("Grade issues", format!("{name}: {:.2}%", slope * 100.), p);
                    }
                    if solid(Pos::new(x, p.y + 0.6, z))
                        || road_distance(x, z) > 5.01
                        || surface(x, z).0 != 1.
                    {
                        self.point("Road issues", format!("{name}: clearance or surface"), p);
                    }
                }
            }
        }
        for (name, path) in port_routes() {
            self.line("Layered roads", name, path.iter().copied());
            for pair in path.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if (a.y - b.y).abs() > 0.08 * a.dist(b) {
                    self.point("Grade issues", format!("{name}: over 8%"), a);
                }
            }
            for reverse in [false, true] {
                let at = |i: usize| path[if reverse { path.len() - 1 - i } else { i }];
                let mut axle = at(0).y;
                for i in 0..path.len() {
                    let p = at(i);
                    axle = drive_height(p.x, p.z, axle);
                    if (axle - p.y).abs() >= 0.01
                        || solid(Pos {
                            y: axle + 0.62,
                            ..p
                        })
                        || surface(p.x, p.z).0 != 1.
                    {
                        self.point(
                            "Road issues",
                            format!("{name}: support or clearance (reverse={reverse})"),
                            p,
                        );
                    }
                }
            }
        }
    }

    fn building(&mut self, h: House) {
        let (w, d) = (h.w() / 2., h.d() / 2.);
        let mut delta = 0f32;
        for u in [-w, 0., w] {
            for v in [-d, 0., d] {
                let p = h.point(u, h.c.y, v);
                delta = delta.max((height(p.x, p.z) - p.y).abs());
            }
        }
        let purpose = h.purpose(0);
        if delta > 0.1 {
            self.point("Foundation issues", format!("{purpose}: {delta:.2} m"), h.c);
        }
        self.rooftop(h);
        self.buildings.push((
            h.c.x,
            h.c.z,
            h.c.y,
            h.y(h.floors) - h.c.y,
            h.yaw,
            w,
            d,
            purpose,
            delta,
        ));
    }

    fn mobility(&mut self) {
        for (name, p) in transit::planner::stops()
            .into_iter()
            .chain(ferry::planner::stops())
        {
            self.point("Platforms and ferries", name, p);
            if let Some(path) = platform_walk::street_exit(p) {
                self.line("Stop walks", name, path);
            }
        }
        for (name, p) in buses::planner::stops() {
            self.point("Bus stops", name, p);
            if let Some(path) = buses::atlas::street(p) {
                self.line("Stop walks", name, path);
            }
        }
        // Trace one timed leg per train. Never connect neighbouring station
        // names or interpolate across a service boundary.
        for id in 0..transit::TRAIN_COUNT {
            self.line(
                "Rail",
                format!("Train {id}"),
                (0..transit::LEG)
                    .step_by(15)
                    .map(|t| transit::train_pos(t, id)),
            );
        }
        for id in 0..ferry::fleet(0).count() {
            self.line(
                "Ferries",
                format!("Ferry {id}"),
                (0..=3 * ferry::LEG)
                    .step_by(15)
                    .map(|t| ferry::fleet(t).nth(id).unwrap()),
            );
        }
        let game = crate::fresh(1);
        for (id, c) in game.cars.iter().enumerate().filter(|(_, c)| c.traffic) {
            self.point("Traffic at tick 0", format!("Car {id}"), c.pos);
        }
        for (id, p) in buses::atlas::vehicles(&game).enumerate() {
            self.point("Buses at tick 0", format!("Bus {id}"), p);
        }
        let paths: &[&[(f32, f32)]] = include!("../../data/footways.in");
        for (id, path) in paths.iter().chain(urban::footways::APRONS).enumerate() {
            self.line(
                "Footways",
                format!("Path {id}"),
                path.iter().map(|&(x, z)| Pos::new(x, height(x, z), z)),
            );
        }
        for (seed, p) in urban::door_inventory() {
            if let Some(path) = urban::street_exit(p) {
                self.line("Door walks", format!("Door {seed}"), path);
            } else {
                self.point("No surveyed exit", format!("Door {seed}"), p);
            }
        }
    }

    // Sample outward sprints from the upper plate. Only settled landings on
    // another roof earn directed edges. Absence is not proof of isolation.
    fn rooftop(&mut self, a: House) {
        let Rect(_, _, w, d) = a.plate(a.floors - 1);
        let y = a.y(a.floors);
        for (u, v, half, side) in [
            (1., 0., w, d),
            (-1., 0., w, d),
            (0., 1., d, w),
            (0., -1., d, w),
        ] {
            for offset in [-side / 3., 0., side / 3.] {
                let at = |r| a.point(u * r - v * offset, y, v * r + u * offset);
                let start = at(half / 2. - 1.);
                let next = at(half / 2. - 0.8);
                if !(4..=16)
                    .step_by(4)
                    .any(|r| nearby(at(half / 2. + r as f32)).is_some_and(|b| b.seed != a.seed))
                    || !contact(start, 0).is_some_and(|h| (h - y).abs() < 0.01)
                {
                    continue;
                }
                if self.jump(a, start, next.x - start.x, next.z - start.z) {
                    break;
                }
            }
        }
    }

    fn jump(&mut self, a: House, start: Pos, dx: f32, dz: f32) -> bool {
        let mut player = Player {
            pos: start,
            hp: 100,
            ..Default::default()
        };
        let mut path = vec![player.pos];
        for t in 0..150 {
            let old = player.pos;
            motion(&mut player, dx, dz, true, t);
            if player.hp == 0 || player.pos.dist(old) > 0.5 {
                return false;
            }
            path.push(player.pos);
            if !player.gait.airborne
                && !player.perched
                && let Some(b) = nearby(player.pos)
                && a.seed != b.seed
                && b.contains(player.pos, -0.4)
                && (player.pos.y - b.y(b.floors)).abs() < 0.01
            {
                self.line("Roof jumps", format!("{} → {}", a.seed, b.seed), path);
                return true;
            }
            if !player.gait.airborne && !player.perched {
                break;
            }
        }
        false
    }
}

#[test]
#[ignore = "offline authoring survey"]
fn export() {
    let root = std::path::PathBuf::from(
        std::env::var_os("GEOGRAPHY_DIR").unwrap_or_else(|| "target/geography".into()),
    );
    fs::create_dir_all(&root).unwrap();
    let mut atlas = Atlas::default();
    for i in settlement::CELLS {
        for j in settlement::CELLS {
            houses(i, j, |h| atlas.building(h));
        }
    }
    eprintln!("{} buildings", atlas.buildings.len());
    atlas.roads();
    eprintln!("Road survey complete");
    atlas.mobility();
    atlas.water_tiles();
    for (i, site) in ATLAS_SETTLEMENTS.into_iter().enumerate() {
        atlas.grid(site, 5000., if i < 2 { 1250 } else { 750 });
    }
    atlas.grid(("Region", 0., 0.), 20000., 1250);
    atlas.grid(("Port Meridian", 0., 0.), 5000., 1250);
    atlas.grid(
        ("Mill Creek", ATLAS_STARTS[1].1, ATLAS_STARTS[1].2),
        1600.,
        800,
    );
    let mut file = std::io::BufWriter::new(fs::File::create(root.join("atlas.json")).unwrap());
    serde_json::to_writer(&mut file, &atlas).unwrap();
    file.flush().unwrap();
}
