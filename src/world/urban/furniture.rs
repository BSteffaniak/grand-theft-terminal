//! Furnishing strip outside the carriageway. The street survey supplies the
//! normal and chainage; no view-dependent generator or second collision map.
use super::*;

struct Fixture {
    foot: Pos,
    kind: usize,
    paint: u32,
}
impl Fixture {
    fn height(&self) -> f32 {
        [3.6, 0.86, 1.52, 0.62][self.kind]
    }
}

static STRIP: LazyLock<BTreeMap<Bin, Vec<Fixture>>> = LazyLock::new(|| {
    let mut strip: BTreeMap<Bin, Vec<Fixture>> = BTreeMap::new();
    // Frame the wide bakery walk, leaving the loading aisle and its
    // diagonal porter route to the north unobstructed.
    for (x, z, kind) in [(14., 11., 0), (19., 11., 3), (22., 11., 3), (12., 20., 2)] {
        let foot = Pos::new(x, height(x, z), z);
        strip.entry(bin(x, z)).or_default().push(Fixture {
            foot,
            kind,
            paint: 0xb83825,
        });
    }
    for (name, road) in road_routes() {
        let mut chain = 0.;
        let mut next = 11.;
        for pair in road.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let (dx, dz) = (b.x - a.x, b.z - a.z);
            let length = dx.hypot(dz);
            chain += length;
            if chain < next || length < 0.01 {
                continue;
            }
            next += 13.;
            let (s, c) = (dx / length, dz / length);
            for side in [-1., 1.] {
                let x = a.x + side * c * 10.65;
                let z = a.z - side * s * 10.65;
                if !terrain::downtown(x, z)
                    || road_distance(x, z) < 10.2
                    || terrain::reserved(x, z)
                    // Both ramp toes and the outside parapet walk are access routes.
                    || (x.abs()<34. && (z-120.).abs()<7.)
                    || z.abs() < 9.
                    || (z + 960.).abs() < 12.
                    || (x + 480.).abs() < 12.
                    || (x.abs() < 14. && (21.0..75.).contains(&z))
                {
                    continue;
                }
                let p = Pos::new(x, height(x, z), z);
                if settlement::close(x, z).iter().any(|h| h.contains(p, 2.)) {
                    continue;
                }
                // Keep full-width door runs clear, including secondary streets
                // crossing the approach and rotated addresses. Don't call
                // contact() or sample() here: they depend on this same index.
                if LAND.index.get(&bin(x, z)).is_some_and(|ids| {
                    ids.iter().any(|&i| {
                        let plot = &LAND.plots[i];
                        let (u, v) = plot.house.metric(p);
                        v < 0. && (u - plot.entry).abs() < 3.
                    })
                }) {
                    continue;
                }
                if bins(x, z, 5., 5.).any(|k| {
                    strip
                        .get(&k)
                        .is_some_and(|items| items.iter().any(|f| f.foot.dist(p) < 5.))
                }) {
                    continue;
                }
                let kind = (chain as usize / 13 + usize::from(side > 0.)) % 4;
                let paint = match name {
                    "Silk Exchange" | "Tea House Lane" | "Chinatown Gate" | "East Market" => {
                        0xc63724
                    }
                    "Railcut Road" | "Copper Quay" => 0xe1a636,
                    "Meridian Street" | "Jade Street" => 0x198677,
                    _ => 0x467194,
                };
                strip.entry(bin(x, z)).or_default().push(Fixture {
                    foot: p,
                    kind,
                    paint,
                });
            }
        }
    }
    strip
});

fn local(p: Pos, r: f32) -> impl Iterator<Item = &'static Fixture> {
    bins(p.x, p.z, r, r)
        .filter_map(|k| STRIP.get(&k))
        .flatten()
        .filter(move |f| f.foot.dist(p) < r)
}
pub(in crate::world) fn top(p: Pos) -> Option<f32> {
    local(p, 1.)
        .find(|f| {
            let half = if f.kind == 0 { 0.16 } else { 0.37 };
            (p.x - f.foot.x).abs() < R + half && (p.z - f.foot.z).abs() < R + half
        })
        .map(|f| f.foot.y + f.height())
}

pub(in crate::world) fn emit(eye: Pos, out: &mut Vec<Block>) {
    for f in local(eye, 110.) {
        let p = f.foot;
        let near = p.dist(eye) < 50.;
        let mut add =
            |y, w, h, color| out.push(Block::new(Pos::new(p.x, p.y + y, p.z), w, h, w, color));
        match f.kind {
            0 => {
                add(1.8, 0.29, 3.6, 0x77533b);
                add(3.55, 3.1, 1.9, 0x346347);
                if near {
                    add(4.65, 2.35, 1.05, 0x609149);
                    add(0.12, 0.92, 0.24, 0x805c44);
                }
            }
            1 => {
                add(0.36, 0.69, 0.72, f.paint);
                add(0.79, 0.74, 0.14, 0x34444a);
                if near {
                    add(0.62, 0.7, 0.07, 0xe7d5aa);
                }
            }
            2 => {
                add(0.76, 0.58, 1.52, 0x34444a);
                add(1.05, 0.61, 0.72, f.paint);
                if near {
                    add(1.24, 0.63, 0.09, 0xffda91);
                    add(0.89, 0.63, 0.15, 0x182432);
                }
            }
            _ => {
                add(0.23, 0.74, 0.46, 0xb37451);
                add(0.55, 0.68, 0.18, 0x608733);
                if near {
                    add(0.71, 0.47, 0.16, 0xffab42);
                }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn strip_has_solid_feet_and_leaves_country_open() {
    let mut count = 0;
    for f in STRIP.values().flatten() {
        count += 1;
        assert!(contact(f.foot, 0).is_none());
        assert_eq!(top(f.foot), Some(f.foot.y + f.height()));
    }
    println!("{count} surveyed street fixtures");
    assert!(count > 100);
    assert!(local(Pos::new(-1800., 120., -3450.), 100.).next().is_none());
}
