use super::*;

#[test]
fn regional_address_census() {
    let r = region();
    let mut seen = BTreeSet::new();
    let mut legacy = Vec::new();
    let mut counts = [0; CENTERS.len()];
    let mut homes = counts;
    let mut districts = BTreeMap::new();
    let mut rows = BTreeMap::new();
    for &h in r.0.iter().flat_map(|s| &s.lots) {
        let Some(&address) = r.1.get(&h.seed) else {
            if !h.downtown() {
                legacy.push(h.seed);
            }
            continue;
        };
        let (id, _) = registry::catchment(h.c).unwrap();
        assert!(seen.insert(address), "duplicate {address:?}");
        assert!(h.modern() && h.landmark().is_none() && !h.downtown());
        let district = district_at(h.c).unwrap();
        let tally = districts.entry(district).or_insert((0usize, 0, 0));
        tally.0 += 1;
        tally.1 += h.floors;
        tally.2 = tally.2.max(h.floors);
        rows.insert((address.0, address.1 % 2, address.1), h);
        assert!(!reserved(h), "reservation at {address:?}");
        assert!(!address.0.ends_with(" Bridge"));
        if matches!(district, "Freight Yards" | "Sunwake Quays") {
            assert!((2..=3).contains(&h.floors) && h.d() >= 22.);
        }
        for other in close(h.c.x, h.c.z) {
            assert!(other.seed == h.seed || !overlaps(h, *other), "{address:?}");
        }
        let door = h.point(h.layout().entry, h.c.y, -h.d() / 2.);
        assert_eq!(address_at(door), Some(address));
        let landing = h.point(h.layout().entry, 0., -h.d() / 2. - 2.6 * h.sz);
        assert_eq!(h.c.y, terrain::grade(landing.x, landing.z));
        for x in [-0.65, 0., 0.65] {
            let step = h.point(h.layout().entry + x, 0., -h.d() / 2. - 1.);
            assert!(
                (terrain::height(step.x, step.z) - h.c.y).abs() < 0.002,
                "{address:?}"
            );
        }
        assert_eq!(support_live(h, door, 0, &Changes::new()), Some(h.c.y));
        assert!(h.c.x < 5400. && h.c.z > -8500.);
        counts[id] += 1;
        homes[id] += usize::from(h.floors == 1);
    }
    eprintln!(
        "{} numbered addresses: {counts:?}, detached {homes:?}",
        seen.len()
    );
    eprintln!("District: (occupied, storeys, tallest) {districts:?}");
    let mut spacing = BTreeSet::new();
    let mut steps = 0;
    for (&(name, side, n), &h) in &rows {
        let Some(&next) = rows.get(&(name, side, n + 2)) else {
            continue;
        };
        let distance = h.c.dist(next.c);
        if distance < 45. {
            spacing.insert(distance.round() as i32);
            if (h.c.y - next.c.y).abs() > 0.3 {
                steps += 1;
            }
        }
    }
    eprintln!("Adjacent stepped pads: {steps}; spacing (m): {spacing:?}");
    assert!(spacing.len() >= 12);
    assert!(steps >= 100);
    assert!(districts["Gilders"].2 >= 16);
    assert!(districts["Wren Orchard"].2 <= 3);
    legacy.sort_unstable();
    assert_eq!(legacy.as_slice(), TITLES.as_slice());
    // Sorted address keys from the original 112-route survey before
    // moving any frontage. A count alone misses replacement lots.
    let fingerprint = legacy
        .iter()
        .fold(0u64, |h, &n| h.wrapping_mul(16777619) ^ n as u64);
    assert_eq!((legacy.len(), fingerprint), (1601, 0xca9b_6bed_1696_32fe));
    assert_eq!(seen.len(), r.1.len());
    assert!(seen.len() >= 12_000);
    assert!(counts[..2].iter().all(|&n| n >= 3000));
    assert!(counts[2..].iter().all(|&n| n >= 250));
    assert!(homes.iter().all(|&n| n >= 50));
    assert_eq!(nearby(spawn()).unwrap().seed, house(0, 0, 0).unwrap().seed);
}
