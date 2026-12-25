//! 05c4eb5 survey oracle: unbounded terrain probes, linear centre scan,
//! ordered bin map and unconditional hypot. Share only authored corrections
//! and the road scheduler with the optimized builders.
use super::*;

fn original_tables() -> Vec<[Point; 2]> {
    // Site-specific crossings at the narrow ends of the common, the
    // Station Row cutting and the junction with Chinatown Gate.
    let mut out = vec![
        [(-90., -5.45), (-88., -20.3)],
        [(-135., 223.), (-133., 208.)],
        [(-81., 212.), (-85., 231.)],
        [(-48., 221.), (-52., 235.)],
        [(-204., 209.), (-200., 194.)],
    ];
    let mut centres: Vec<_> = footways::FORKS
        .iter()
        .chain(footways::OUTER.iter())
        .map(|&[(x, z), (u, v)]| Pos::new((x + u) * 0.5, 0., (z + v) * 0.5))
        .collect();
    for (name, road) in road_routes() {
        let mut previous = None;
        for pair in road.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let len = a.dist(b);
            if len < 0.01 {
                continue;
            }
            let (dx, dz) = ((b.x - a.x) / len, (b.z - a.z) / len);
            let p = Pos::new((a.x + b.x) * 0.5, 0., (a.z + b.z) * 0.5);
            let ends = [-1., 1.].map(|side| offset(p, dx, dz, side));
            let free = ends.iter().all(|&(x, z)| {
                road_distance(x, z) >= if terrain::downtown(x, z) { 7.39 } else { 6.96 }
            }) && (-8..=8)
                .all(|i| !crate::transit::trench(p.x + dz * i as f32, p.z - dx * i as f32));
            let here = free.then_some((p, ends));
            // Avoid the Station Row platform throat and Basalt saddle.
            if let Some(old) = previous
                && let (None, Some((q, line))) | (Some((q, line)), None) = (old, here)
                && q.dist(Pos::new(-16., 0., -10.)) > 4.
                && q.dist(Pos::new(-1185., 0., 1515.)) > 42.
                && centres.iter().all(|&c| c.dist(q) > 7.)
            {
                out.push(adjusted(name, road, q, line));
                centres.push(q);
            }
            previous = Some(here);
        }
    }
    out
}

#[derive(Default)]
struct Original {
    nodes: Vec<Pos>,
    index: BTreeMap<Bin, Vec<usize>>,
}
impl Original {
    fn insert(&mut self, (x, z): Point) {
        let ids = self.index.entry(bin(x, z)).or_default();
        let p = Pos::new(x, 0., z);
        if !ids.iter().any(|&i| self.nodes[i].dist(p) < 0.45) {
            ids.push(self.nodes.len());
            self.nodes.push(p);
        }
    }
}

fn original_verges(workers: usize, tables: &[[Point; 2]]) -> Original {
    let mut net = Original::default();
    proposals(workers, tables, road_distance, |point| net.insert(point));
    net
}

fn check_tables(a: &[[Point; 2]], b: &[[Point; 2]]) {
    assert_eq!(a.len(), b.len());
    let bits = |(x, z): Point| [x.to_bits(), z.to_bits()];
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        assert_eq!(a.map(bits), b.map(bits), "crossing {i}");
    }
}

fn check_graph(a: &Original, b: &Network) {
    assert_eq!(a.nodes.len(), b.nodes.len());
    let bits = |p: &Pos| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
    for (i, (a, b)) in a.nodes.iter().zip(&b.nodes).enumerate() {
        assert_eq!(bits(a), bits(b), "node {i}");
    }
    assert_eq!(a.index.len(), b.index.len());
    for (key, ids) in &a.index {
        assert_eq!(ids, &b.index[key], "bin {key:?}");
    }
}

#[test]
fn whole_map_matches_original() {
    let roads = Survey::new();
    let checked = |x, z| {
        let d = roads.distance(x, z);
        assert_eq!(d.to_bits(), road_distance(x, z).to_bits(), "probe {x} {z}");
        d
    };
    let expected = original_tables();
    let actual = tables(checked);
    check_tables(&expected, &actual);
    let serial = original_verges(1, &expected);
    let parallel = verges(3, &actual, checked);
    check_graph(&serial, &parallel);
    eprintln!(
        "{} crossings, {} nodes, {} bins",
        actual.len(),
        serial.nodes.len(),
        serial.index.len()
    );
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "matched cold builders; run alone in release with --nocapture"]
fn detour_cpu() {
    fn cpu() -> u64 {
        unsafe extern "C" {
            fn clock_gettime_nsec_np(id: std::ffi::c_uint) -> u64;
        }
        // SAFETY: Darwin CLOCK_PROCESS_CPUTIME_ID includes the scoped workers.
        unsafe { clock_gettime_nsec_np(12) }
    }
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(6);
    // Exclude shared prerequisites, include scratch construction and drop.
    LazyLock::force(&footways::FORKS);
    LazyLock::force(&footways::OUTER);
    for (round, first) in [false, true, true, false].into_iter().enumerate() {
        let mut old = None;
        let mut new = None;
        for optimized in [first, !first] {
            let wall = std::time::Instant::now();
            let start = cpu();
            let crossings = if optimized {
                let roads = Survey::new();
                tables(|x, z| roads.distance(x, z))
            } else {
                original_tables()
            };
            let middle = cpu();
            let table_wall = wall.elapsed();
            if optimized {
                let roads = Survey::new();
                new = Some((
                    verges(workers, &crossings, |x, z| roads.distance(x, z)),
                    crossings,
                ));
            } else {
                old = Some((original_verges(workers, &crossings), crossings));
            }
            let end = cpu();
            let verge_wall = wall.elapsed() - table_wall;
            eprintln!(
                "round={round} optimized={optimized} workers={workers} tables_ns={} verges_ns={} table_wall_ns={} verge_wall_ns={}",
                middle - start,
                end - middle,
                table_wall.as_nanos(),
                verge_wall.as_nanos()
            );
        }
        let (a, x) = old.unwrap();
        let (b, y) = new.unwrap();
        check_tables(&x, &y);
        check_graph(&a, &b);
        eprintln!(
            "round={round} parity=ok tables={} nodes={} bins={}",
            x.len(),
            a.nodes.len(),
            a.index.len()
        );
    }
}
