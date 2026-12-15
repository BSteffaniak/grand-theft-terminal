//! The cross-section is shared by the point sampler and the triangle cutter.
//! Distances are measured from the survey, not a grid or a tile origin.
use super::*;

pub(crate) const LANE_EDGE: f32 = 5.62;
pub(super) const REACH: f32 = 12.;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Street {
    Market,
    Avenue,
    Freight,
    Local,
    Country,
    Hill,
}

#[derive(Clone, Copy)]
struct Chord {
    a: Pos,
    dx: f32,
    dz: f32,
    length: f32,
    chain: f32,
    street: Street,
}
impl Chord {
    fn project(self, x: f32, z: f32) -> (f32, f32, f32) {
        let (u, v) = (x - self.a.x, z - self.a.z);
        let along = (u * self.dx + v * self.dz).clamp(0., self.length);
        (
            (u - along * self.dx).powi(2) + (v - along * self.dz).powi(2),
            self.chain + along,
            u * self.dz - v * self.dx,
        )
    }
}
#[derive(Default)]
struct Survey {
    blocks: faces::Blocks,
    chords: Vec<Chord>,
    index: BTreeMap<Bin, Vec<usize>>,
    junctions: BTreeMap<Bin, Vec<Pos>>,
}

// The source network is the ground stratum. Neither the train lines nor
// the elevated span over Meridian are inserted as candidate turn edges.
static ROADS: LazyLock<Survey> = LazyLock::new(|| {
    let mut roads = Survey::default();
    let mut graph = faces::Graph::default();
    let apron = road_routes()
        .filter(|(name, _)| matches!(*name, "Copper Quay" | "Railcut Road"))
        .flat_map(|(_, route)| route.iter().flat_map(|p| bins(p.x, p.z, 64., 64.)))
        .collect::<std::collections::BTreeSet<_>>();
    for (name, route) in road_routes() {
        let street = match name {
            "Silk Exchange" | "Tea House Lane" | "Chinatown Gate" | "East Market" => Street::Market,
            "Meridian Street" | "Ridge Street" | "Jade Street" | "Observatory Boulevard" => {
                Street::Avenue
            }
            "Copper Quay" | "Railcut Road" => Street::Freight,
            "Cloud Road" | "High Divide" | "South Divide" | "Lighthouse Pass" => Street::Hill,
            _ => Street::Local,
        };
        let mut chain = 0.;
        for (i, &p) in route.iter().enumerate() {
            let town = terrain::downtown(p.x, p.z);
            let Some(&q) = route.get(i + 1) else { continue };
            let length = p.dist(q);
            if length < 0.001 {
                continue;
            }
            if (town || street == Street::Freight)
                && !crate::transit::trench(p.x, p.z)
                && !crate::transit::trench(q.x, q.z)
            {
                graph.link(p, q);
            }
            // Keep local competitors near town and the outlying freight
            // apron; a paved road can meet gravel outside the city graph.
            if street != Street::Local
                || terrain::street_limits(q.x, q.z).0 > -80.
                || apron.contains(&bin(p.x, p.z))
            {
                let (dx, dz) = (q.x - p.x, q.z - p.z);
                // At most 32 m of class-distance difference influences
                // a taper. Hills have no extra width to shed.
                let reach = if street == Street::Hill {
                    14.
                } else {
                    14. + 32.
                };
                for b in bins(
                    p.x + dx * 0.5,
                    p.z + dz * 0.5,
                    reach + dx.abs() * 0.5,
                    reach + dz.abs() * 0.5,
                ) {
                    roads.index.entry(b).or_default().push(roads.chords.len());
                }
                roads.chords.push(Chord {
                    a: p,
                    dx: dx / length,
                    dz: dz / length,
                    length,
                    chain,
                    street,
                });
            }
            chain += length;
        }
    }
    roads.blocks = graph.trace();
    for &p in &roads.blocks.nodes {
        for b in bins(p.x, p.z, 32., 32.) {
            roads.junctions.entry(b).or_default().push(p);
        }
    }
    roads
});

pub(super) fn enclosed(x: f32, z: f32) -> bool {
    ROADS.blocks.contains(x, z)
}

#[derive(Clone, Copy)]
pub struct Section {
    #[cfg(test)]
    street: Street,
    pub lanes: Ground,
    pub strips: [(f32, Ground); 5],
    #[cfg(feature = "client")]
    pub stop: bool,
    #[cfg(feature = "client")]
    pub center: bool,
}
impl Section {
    pub(super) fn at(self, d: f32) -> Option<Ground> {
        if d <= LANE_EDGE {
            return Some(self.lanes);
        }
        self.strips
            .into_iter()
            .find(|&(edge, _)| d <= edge)
            .map(|(_, g)| g)
    }
}

pub(super) fn section(x: f32, z: f32, d: f32) -> Section {
    use Finish::*;
    use Street::*;
    use Use::*;
    let key = bin(x, z);
    let (town_distance, park_distance) = terrain::street_limits(x, z);
    let town = town_distance >= 0.;
    let mut street = if town { Local } else { Country };
    let mut best = (d + 0.002).powi(2);
    let mut station = 0.;
    let mut side = 0.;
    let mut classes = [f32::INFINITY; 6];
    if let Some(ids) = ROADS.index.get(&key) {
        for &i in ids {
            let c = ROADS.chords[i];
            let (dist, chain, offset) = c.project(x, z);
            let nearest = &mut classes[c.street as usize];
            *nearest = nearest.min(dist);
            if dist < best {
                best = dist;
                station = chain;
                side = offset;
                street = if town || matches!(c.street, Freight | Hill) {
                    c.street
                } else {
                    Country
                };
            }
        }
    }
    // Freight aprons are paved even outside town. All other ordinary
    // streets meet the same 8.5 m edge on both sides of the boundary.
    let boundary = if street == Freight {
        park_distance
    } else {
        town_distance.min(park_distance)
    };
    if park_distance < 0. {
        street = Country;
    }
    let urban = !matches!(street, Country | Hill);
    let radial = ROADS
        .junctions
        .get(&key)
        .into_iter()
        .flatten()
        .map(|p| (x - p.x).powi(2) + (z - p.z).powi(2))
        .fold(f32::INFINITY, f32::min);
    let along = (radial - d * d).max(0.).sqrt();
    let footway = d <= 7. && footways::contains(x, z);
    let cross = footway || urban && (8.0..10.5).contains(&along);
    let cut = footway || urban && ((7.0..11.5).contains(&along) || street == Market);
    let g = Ground::new;
    let lanes = if cross {
        g(Crossing, if street == Local { Patch } else { Asphalt })
    } else if street == Market {
        g(Road, Setts)
    } else if urban && station.rem_euclid(77.) > 73. && along > 16. {
        g(Road, Patch)
    } else {
        g(Road, Asphalt)
    };
    let strips = if urban {
        // Preserve the continuous 7.7 m walking line. Utility pits and cycle
        // facilities occupy the *outer* strip and end before the sight triangle.
        let target = match street {
            Market => 11.5,
            Avenue => 10.,
            Freight => 9.,
            _ => 8.5,
        };
        // Taper the wider footways into the common junction landing. Keep
        // at least 2.05 m clear between the rolled edge and outer strip.
        // Projection onto a curve can change faster than feet move. Use
        // the radial run outside the landing at the 7.7 m walking line.
        // Half the difference of alignment distances bounds the run to
        // a class bisector. Both runs change at most 1 m per metre.
        let landing = radial.sqrt() - 11_f32.hypot(7.7);
        let approach = landing.min(boundary).max(0.);
        let length = if street == Market { 16. } else { 14. };
        let mut width = 8.5 + (target - 8.5) * (approach / length).min(1.);
        if street != Local {
            classes[street as usize] = f32::INFINITY;
            let other = classes.into_iter().fold(f32::INFINITY, f32::min).sqrt();
            width = width.min(8.5 + (other - d).max(0.) * (3. / 32.));
        }
        let walk = g(
            Sidewalk,
            match street {
                Market => Brick,
                Freight => Stone,
                _ => Walk,
            },
        );
        let entry_path = door_run(x, z);
        let clear = along > 16. && !entry_path;
        let (outer, edge) = if clear && street == Avenue {
            (width + 2., g(Cycle, Brick))
        } else if clear && street == Local && station.rem_euclid(16.) < 2. {
            (10.5, g(TreePit, Soil))
        } else if street == Freight && !entry_path {
            (12., g(Service, Yard))
        } else {
            (width + 0.5, walk)
        };
        [
            (6., if cross { lanes } else { g(Gutter, Patch) }),
            (6.45, if cut { g(Drop, Walk) } else { g(Curb, Square) }),
            (7., if cross { g(Drop, Tactile) } else { walk }),
            (width, walk),
            (outer, edge),
        ]
    } else {
        let apron = (classes[Freight as usize].sqrt() - d).max(0.) * 0.5;
        let flare = if boundary < 0. {
            let run = if park_distance < 0. {
                -boundary
            } else {
                (-boundary).min(apron)
            };
            0.5 * (1. - run / 8.).max(0.)
        } else {
            0.
        };
        let shoulder = g(Shoulder, Gravel);
        let edge = if street == Hill && side > 0. {
            g(Sidewalk, Stone)
        } else if door_run(x, z) {
            g(Approach, Gravel)
        } else {
            g(Ditch, Soil)
        };
        [
            (6., lanes),
            (6.45, shoulder),
            (7., shoulder),
            (8. + flare, shoulder),
            (10. + flare, edge),
        ]
    };
    Section {
        #[cfg(test)]
        street,
        lanes,
        strips,
        #[cfg(feature = "client")]
        stop: !footway && urban && (11.0..12.5).contains(&along),
        #[cfg(feature = "client")]
        center: !footway && along >= 12.5 && street != Market,
    }
}

fn door_run(x: f32, z: f32) -> bool {
    LAND.index.get(&bin(x, z)).is_some_and(|ids| {
        ids.iter().any(|&i| {
            let p = &LAND.plots[i];
            let dx = x - p.house.c.x;
            let dz = z - p.house.c.z;
            let (u, v) = (dx * p.cos - dz * p.sin, dx * p.sin + dz * p.cos);
            (u - p.entry).abs() < 2. && v <= -p.house.d() * 0.5 && -v <= p.house.d() * 0.5 + p.run
        })
    })
}

#[cfg(test)]
mod profiles {
    use super::*;
    use Street::*;

    // The lane envelope is centred on the 2.2 m through movement, not
    // the whole paved half-width (which also has room for a turn pocket).
    fn fits(s: Section) -> bool {
        use Use::*;
        let [(g, _), (k, curb), (_, lip), (w, walk), (m, margin)] = s.strips;
        let mut last = LANE_EDGE;
        for (edge, _) in s.strips {
            if !(last < edge && edge <= REACH) {
                return false;
            }
            last = edge;
        }
        for offset in [2.2 - 1.7, 2.2 + 1.7] {
            if s.at(offset) != Some(s.lanes) {
                return false;
            }
        }
        if matches!(s.street, Country | Hill) {
            let gravel = Ground::new(Shoulder, Finish::Gravel);
            return curb == gravel
                && lip == gravel
                && walk == gravel
                && w - g >= 1.8
                && m - w >= 1.8
                && (matches!(margin.usage, Ditch | Approach | Passage)
                    || (s.street == Hill && margin == Ground::new(Sidewalk, Finish::Stone)));
        }
        matches!(curb.usage, Curb | Drop)
            && matches!(lip.usage, Drop | Sidewalk)
            && walk.usage == Sidewalk
            && (1.8..=6.).contains(&(w - k))
            && (s.street != Market || curb.usage == Drop)
    }

    // Maximum expansion is the market's 3 m over a 16 m approach. Check
    // both opening and closing, not merely the widths at the two ends.
    fn tapered(a: Section, b: Section, run: f32) -> bool {
        (a.strips[3].0 - b.strips[3].0).abs() <= run * (3. / 16.) + 0.002
    }

    #[test]
    fn meridian_landing_rejects_a_step_and_a_pinched_walk() {
        for x in [-7.7, 7.7] {
            let at = |z| section(x, z, road_distance(x, z));
            let landing = at(69.);
            let wide = at(53.);
            assert_eq!(landing.street, Avenue);
            assert_eq!(wide.street, Avenue);
            assert!((landing.strips[3].0 - 8.5).abs() < 0.002);
            assert!((wide.strips[3].0 - 10.).abs() < 0.002);
            for direction in [-1., 1.] {
                let start = if direction > 0. { 53. } else { 69. };
                let mut prev = at(start);
                for i in 1..=32 {
                    let next = at(start + direction * 0.5 * i as f32);
                    assert!(fits(next) && tapered(prev, next, 0.5));
                    prev = next;
                }
            }
            assert!(!tapered(landing, wide, 0.5));
            assert!(!tapered(wide, landing, 0.5));
            let mut pinched = landing;
            pinched.strips[3].0 = pinched.strips[1].0 + 1.79;
            assert!(!fits(pinched));
        }
    }

    #[test]
    fn lantern_verge_keeps_its_width_across_the_town_limit() {
        // Two adjacent positions from the bidirectional B03 survey.
        let at = |x, z| section(x, z, road_distance(x, z));
        let a = at(546.54156, 241.20651);
        let b = at(545.85065, 240.70868);
        assert_eq!((a.street, b.street), (Country, Local));
        assert!(fits(a) && fits(b));
        assert!(tapered(a, b, 0.85159) && tapered(b, a, 0.85159));
    }

    #[test]
    fn meridian_tapers_into_switchback_common() {
        // Meridian crosses the south edge of the common at z=200,
        // thirty metres beyond the Silk Exchange junction.
        for x in [-7.7, 7.7] {
            let at = |z| survey(x, z, road_distance(x, z)).1.unwrap();
            assert_eq!(at(200.).street, Avenue);
            assert_eq!(at(200.).strips[3].0, 8.5);
            assert_eq!(at(208.).strips[3].0, 8.);
            for i in 0..96 {
                let z = 184. + i as f32 * 0.25;
                let (a, b) = (at(z), at(z + 0.25));
                assert!(fits(a) && fits(b));
                assert!(tapered(a, b, 0.25) && tapered(b, a, 0.25), "{x},{z}");
                if z >= 200. {
                    assert_eq!(b.street, Country);
                    assert_eq!(b.at(6.2).unwrap().usage, Use::Shoulder);
                }
            }
        }
    }

    #[test]
    fn basalt_rejects_a_city_curb_across_the_ditch() {
        let (_, road) = road_routes().find(|r| r.0 == "Basalt Pass").unwrap();
        for side in [-1., 1.] {
            let mut checked = 0;
            for pair in road.windows(2).take_while(|p| p[0].z < 2850.) {
                let (a, b) = (pair[0], pair[1]);
                let scale = 9. * side / a.dist(b);
                let x = a.x + scale * (b.z - a.z);
                let z = a.z - scale * (b.x - a.x);
                let (actual, Some(mut s)) = survey(x, z, road_distance(x, z)) else {
                    continue;
                };
                if actual.usage != Use::Ditch || s.street != Country {
                    continue;
                }
                assert!(fits(s));
                s.strips[1].1 = ground(6.2, 40.);
                assert_eq!(s.at(6.2).unwrap().usage, Use::Curb);
                assert!(!fits(s));
                checked += 1;
            }
            assert!(checked > 0);
        }
    }

    #[test]
    fn cloud_road_keeps_the_stone_path_on_one_side() {
        let (_, road) = road_routes().find(|r| r.0 == "Cloud Road").unwrap();
        let mut checked = 0;
        for pair in road.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let (u, v) = ((b.x - a.x) / a.dist(b), (b.z - a.z) / a.dist(b));
            let point = |d: f32| ((a.x + b.x) * 0.5 + d * v, (a.z + b.z) * 0.5 - d * u);
            // Skip junctions owned by another alignment or a passage.
            let samples = [9., -9.].map(|d| {
                let (x, z) = point(d);
                let offset = road_distance(x, z);
                let (g, s) = survey(x, z, offset);
                ((offset - d.abs()).abs() < 0.002
                    && s.is_some_and(|p| p.street == Hill)
                    && g.usage != Use::Passage)
                    .then_some(g)
            });
            if let [Some(right), Some(left)] = samples {
                assert_eq!(right, Ground::new(Use::Sidewalk, Finish::Stone), "{a:?}");
                assert!(matches!(left.usage, Use::Ditch | Use::Approach), "{a:?}");
                checked += 1;
            }
        }
        assert!(checked > 0);
    }

    #[derive(Clone, Copy)]
    struct Sample {
        p: Pos,
        profile: Section,
        surface: Use,
    }

    impl Sample {
        fn changed(self, next: Self) -> bool {
            let (a, b) = (self.profile, next.profile);
            a.street != b.street
                || self.surface != next.surface
                || a.lanes != b.lanes
                || a.strips != b.strips
        }
    }

    #[derive(Default)]
    struct Counts {
        samples: usize,
        cuts: usize,
        changes: usize,
        abrupt: usize,
        steep: usize,
        constrained: usize,
        curb_probes: usize,
        rolled: usize,
        lane_probes: usize,
        lane_grades: usize,
        max_lane_grade: f32,
        max_grade: f32,
    }

    // Keep the physical side fixed when reversing. Use the actual distance
    // query and final sampler: a crossing street can own the offset point,
    // and a passage or driveway can legitimately bridge the drainage strip.
    #[test]
    #[ignore = "regional B03 profile census; serial release with --nocapture"]
    fn regional_profile_changes_both_directions() {
        let mut coverage = BTreeMap::new();
        let mut routes = 0;
        let mut total = Counts::default();

        for (name, road) in road_routes() {
            routes += 1;
            for side in [-1., 1.] {
                let mut samples = Vec::new();
                for pair in road.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    let length = a.dist(b);
                    assert!(length >= 0.1, "{name} {a:?}");
                    let (u, v) = ((b.x - a.x) / length, (b.z - a.z) / length);
                    // Same longitudinal metre and limits as verify_drive,
                    // on the traffic offset and both edges of a 3.4 m lane.
                    for offset in [0.5, 2.2, 3.9] {
                        let x = a.x + side * v * offset;
                        let z = a.z - side * u * offset;
                        let grade = (height(x + u * 0.5, z + v * 0.5)
                            - height(x - u * 0.5, z - v * 0.5))
                        .abs();
                        assert!(grade.is_finite());
                        total.max_lane_grade = total.max_lane_grade.max(grade);
                        let limit = if name == "Lantern Drive" { 0.06 } else { 0.08 };
                        total.lane_probes += 1;
                        total.lane_grades += usize::from(grade > limit);
                    }
                    let steps = length.ceil() as usize;
                    for i in 0..=steps {
                        let t = length * i as f32 / steps as f32;
                        let x = a.x + u * t + side * v * 7.7;
                        let z = a.z + v * t - side * u * 7.7;
                        let d = road_distance(x, z);
                        let (surface, section) = survey(x, z, d);
                        total.samples += 1;
                        let Some(profile) = section else {
                            assert_eq!(surface.usage, Use::RailCut);
                            total.cuts += 1;
                            samples.push(None);
                            continue;
                        };
                        assert!(fits(profile), "{name} {x},{z} {:?}", profile.strips);
                        let p = Pos::new(x, height(x, z), z);
                        assert!(p.y.is_finite());
                        // A painted band is not a raised curb. Measure the
                        // actual ground delta; it includes natural crossfall.
                        if profile.strips[1].1.usage == Use::Curb && (d - 7.7).abs() < 0.002 {
                            let at = |r: f32| {
                                let shift = side * (r - 7.7);
                                height(x + v * shift, z - u * shift)
                            };
                            let rise = at(profile.strips[1].0) - at(profile.strips[0].0);
                            total.curb_probes += 1;
                            total.rolled += usize::from((0.10..=0.15).contains(&rise));
                        }
                        let width = profile.strips[3].0 - profile.strips[1].0;
                        if matches!(profile.street, Market | Avenue) && width < 3. {
                            total.constrained += 1;
                        }
                        let row = coverage
                            .entry((profile.street as u8, side as i8))
                            .or_insert((profile.street, 0usize, f32::INFINITY, 0f32));
                        row.1 += 1;
                        let clear = match profile.street {
                            Country | Hill => profile.strips[3].0 - profile.strips[0].0,
                            _ => width,
                        };
                        row.2 = row.2.min(clear);
                        row.3 = row.3.max(clear);
                        samples.push(Some(Sample {
                            p,
                            profile,
                            surface: surface.usage,
                        }));
                    }
                }
                for reverse in [false, true] {
                    if reverse {
                        samples.reverse();
                    }
                    for pair in samples.windows(2) {
                        let [Some(a), Some(b)] = pair else { continue };
                        if !a.changed(*b) {
                            continue;
                        }
                        total.changes += 1;
                        let run = a.p.dist(b.p);
                        let rise = b.p.y - a.p.y;
                        let steep = rise.abs() > run / 12. + 0.001;
                        if run > 0. {
                            total.max_grade = total.max_grade.max((rise / run).abs());
                        }
                        let abrupt = !tapered(a.profile, b.profile, run);
                        if (steep && total.steep < 6) || (abrupt && total.abrupt < 6) {
                            println!(
                                "{name} side={side} reverse={reverse} {:?} {:?} -> {:?} {:?} run={run} rise={rise} abrupt={abrupt}",
                                a.p, a.profile.street, b.p, b.profile.street
                            );
                        }
                        total.abrupt += usize::from(abrupt);
                        total.steep += usize::from(steep);
                    }
                }
            }
        }
        println!(
            "B03 routes={routes} side stations={} rail cuts={} constrained busy walks={} \
             directed changes={} abrupt={} over 1:12={} max grade={} \
             coverage (class,side): count/min/max clear or shoulder {coverage:?}",
            total.samples,
            total.cuts,
            total.constrained,
            total.changes,
            total.abrupt,
            total.steep,
            total.max_grade
        );
        println!(
            "B03 10–15 cm ground rises={}/{} lane grade exceptions={}/{} max={}",
            total.rolled,
            total.curb_probes,
            total.lane_grades,
            total.lane_probes,
            total.max_lane_grade
        );
        // At 5b3758b: 266 market-to-market jumps and 72 changes of
        // owner. No curb, rail or sight-line exclusion from this rate test
        // except the separately counted voids, which have no section.
        assert_eq!((routes, total.samples, total.cuts), (112, 473504, 273));
        assert_eq!((total.abrupt, total.steep, total.lane_grades), (0, 0, 0));
        assert_eq!(coverage.len(), 12);
        assert!(total.curb_probes > 0 && total.constrained > 0);
        assert!(total.changes > 0);
    }
}
