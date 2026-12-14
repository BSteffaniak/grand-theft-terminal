//! Exterior compiler. Street coordinates are relative to the house centre;
//! y=0 is the terrace. Keep projections above the street and outside rooms.
use super::*;
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize, Debug, Copy, Clone, PartialEq, Eq)]
enum Design {
    Alley,
    FirstRise,
    Gallery,
    Gardens,
    Hall,
    Ice,
    Silo,
    Customs,
    Market,
    Hotel,
    School,
    Spiral,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hero {
    id: Design,
    x: i32,
    z: i32,
    rise: f32,
    span: f32,
    #[serde(rename = "use")]
    purpose: String,
}
static HEROES: LazyLock<[Hero; 12]> = LazyLock::new(|| {
    let entries: [Hero; 12] =
        serde_json::from_str(include_str!("../../data/buildings/heroes.json"))
            .expect("invalid building source");
    for e in &entries {
        assert!(
            !e.purpose.is_empty() && (3.0..=10.).contains(&e.rise) && (4.0..=10.).contains(&e.span)
        );
    }
    entries
});
// Row-major cells; each of the four slots has a profile and one hex digit.
const MAP: &[u8; 124 * 100 * 9] = include_bytes!("../../data/buildings/infill.txt");
fn infill(h: House) -> (u8, u8) {
    let i = cell(h.c.x);
    let j = cell(h.c.z);
    let k =
        usize::from(h.c.x - i as f32 * 80. > 40.) + 2 * usize::from(h.c.z - j as f32 * 80. > 40.);
    let at = ((j + 50) * 124 + i + 62) as usize * 9 + k * 2;
    (
        MAP[at],
        (MAP[at + 1] as char)
            .to_digit(16)
            .expect("building variant") as u8,
    )
}

struct Shell<'a> {
    origin: Pos,
    height: f32,
    paint: u32,
    detail: bool,
    out: &'a mut Vec<Block>,
}
impl Shell<'_> {
    fn part(
        &mut self,
        [x, y, z]: [f32; 3],
        [w, h, d]: [f32; 3],
        color: u32,
        [yaw, pitch, roll]: [f32; 3],
    ) {
        let c = Pos::new(self.origin.x + x, self.origin.y + y, self.origin.z + z);
        self.out.push(Block::part(
            c,
            Pos::default(),
            Pos::new(w, h, d),
            color,
            yaw,
            pitch,
            roll,
        ));
    }
    fn slab(&mut self, p: [f32; 3], s: [f32; 3], c: u32) {
        self.part(p, s, c, [0.; 3]);
    }
    // A fascia between two points in elevation, extruded along the street depth.
    fn slope(&mut self, a: [f32; 2], b: [f32; 2], z: f32, depth: f32, thickness: f32, c: u32) {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        self.part(
            [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2., z],
            [dx.hypot(dy), thickness, depth],
            c,
            [0., 0., dy.atan2(dx)],
        );
    }
    // Bay runs from a clear soffit to the given parapet level.
    fn bay(&mut self, x: f32, w: f32, depth: f32, top: f32, c: u32) {
        let low = 4.6 - self.height;
        self.slab(
            [x, (low + top) / 2., -9. - depth / 2.],
            [w, top - low, depth],
            c,
        );
        if self.detail {
            self.slab(
                [x, (low + top) / 2., -9.05 - depth],
                [w * 0.58, (top - low) * 0.87, 0.12],
                GLASS,
            );
        }
    }
    fn gable(&mut self, x: f32, w: f32, rise: f32, z: f32, depth: f32) {
        for s in [-1., 1.] {
            self.slope(
                [x + s * w / 2., 3.5],
                [x, 3.5 + rise],
                z,
                depth,
                0.45,
                STEEL,
            );
        }
    }
    fn infill(&mut self, profile: u8, v: u8) {
        let side = if v & 1 == 0 { 1. } else { -1. };
        let rise = 2. + f32::from(v >> 1) * 0.52;
        let w = 4. + f32::from(v % 4) * 1.3;
        let x = side * (12. - w / 2.);
        let p = self.paint;
        match profile {
            b'A' => {
                self.bay(x, w, 1.4, 3.6, p);
                self.gable(x, w, rise, -3., 14.);
            }
            b'B' => {
                self.bay(x, w, 2., rise, p);
                self.bay(-x, w, 1., rise * 0.4, STEEL);
                self.slab([x, rise - 0.4, -10.], [w + 1., 0.8, 2.], STEEL);
            }
            b'C' => {
                self.bay(x, w, 1.3, 3.6, STEEL);
                self.slope([side * 12., 3.5], [0., 3.5 + rise], -3., 15., 0.6, p);
                self.slope([0., 3.5 + rise], [-side * 4., 3.5], -3., 15., 0.5, STEEL);
            }
            b'D' => {
                self.bay(x, w, 1.5, 1., p);
                self.slab(
                    [side * 12.6, rise * 0.5 - self.height * 0.25, 0.],
                    [1.2, self.height * 0.5 + rise, w],
                    STEEL,
                );
                self.slab([side * 13., rise, 0.], [2., 0.6, w + 1.], p);
            }
            b'E' => {
                self.bay(x, w, 1., 3.6, p);
                self.part(
                    [x, 3.6 + rise / 2., -3.],
                    [w, 0.5, 15f32.hypot(rise)],
                    STEEL,
                    [0., rise.atan2(15.), 0.],
                );
            }
            b'F' => {
                self.bay(x, w, 1.7, 3.7, p);
                self.bay(-x, w, 1.7, 3.7, p);
                for s in [-1., 1.] {
                    self.slope([s * 12., 3.5], [0., 3.5 + rise], -8., 6., 0.5, STEEL);
                }
            }
            b'G' => {
                for j in 0..3 {
                    let t = j as f32;
                    self.bay(
                        side * (10. - t * 4.),
                        4.,
                        1. + t * 0.45,
                        rise * (1. - t / 3.),
                        if j == 1 { STEEL } else { p },
                    );
                }
            }
            b'H' => {
                self.bay(x, w, 1., 3.8, STEEL);
                self.slab([x, 3.6, -2.], [w, 0.6, 17.], p);
                self.slab([x, 3.9 + rise / 2., -2.], [w * 0.65, rise, 9.], STEEL);
            }
            _ => panic!("unknown infill profile"),
        }
    }
    fn hero(&mut self, e: &Hero) {
        use Design::*;
        let (r, w, p) = (e.rise, e.span, self.paint);
        match e.id {
            Alley => {
                // Stair-step the two street wings by half-storeys.
                for (x, y) in [(-6., r), (6., r - 1.8)] {
                    self.bay(x, w, 1.8, y, p);
                    self.slope([x - 5., y], [x + 5., y + 1.8], -6., 11., 0.5, STEEL);
                }
                for j in 0..5 {
                    self.slab(
                        [
                            -9. + 4.5 * j as f32,
                            -self.height + 3.5 + 0.7 * j as f32,
                            -11.,
                        ],
                        [4.5, 0.45, 1.6],
                        BRASS,
                    );
                }
            }
            FirstRise => {
                // Bakery arcade leaves the apartment entrance clear between its returns.
                self.bay(-8., w, 2.1, r, 0xa04a33);
                self.bay(9., 4., 1., 0.5, p);
                self.gable(-8., w, r * 0.65, -6., 10.);
                self.slab([4., 3.6, -8.], [16., 0.65, 6.], STEEL);
                for j in 0..3 {
                    self.slab(
                        [-8., -self.height + 3.45 + j as f32 * 0.7, -10.7],
                        [w - j as f32 * 1.4, 0.7, 2.],
                        0xd58241,
                    );
                }
                for j in 1..=4 {
                    self.slab(
                        [5., -self.height + STOREY * j as f32, -10.],
                        [13., 0.32, 2.],
                        BRASS,
                    );
                }
            }
            Gallery => {
                for s in [-1., 1.] {
                    self.bay(s * 9., w, 2.4, r, p);
                    self.slab([s * 9., r, 0.], [w, 0.55, 19.], STEEL);
                }
                self.slab([0., r, 7.], [14., 0.55, 4.], STEEL);
                for f in 1..(self.height / STOREY) as i32 {
                    self.slab(
                        [0., STOREY * f as f32 - self.height, -10.],
                        [19., 0.35, 2.],
                        BRASS,
                    );
                }
            }
            Gardens => {
                for j in 0..4 {
                    let x = (j as f32 - 1.5) * 6.;
                    let level = j as f32 * 0.6;
                    self.bay(x, 5.8, 1. + level, 3.6, p);
                    self.gable(x, w, r - level, -4., 14.);
                    self.slab(
                        [x, -self.height + 3.6 + level, -11.],
                        [5.8, 0.7, 1.5],
                        0x568055,
                    );
                }
            }
            Hall => {
                for s in [-1., 1.] {
                    self.bay(s * 10.5, 2.5, 1.8, 3.6, STEEL);
                    self.slope([s * 12., 3.5], [s * 9., r - 1.6], -3., 15., 0.65, STEEL);
                    self.slope([s * 9., r - 1.6], [s * w / 2., r], -3., 15., 0.5, p);
                }
                self.slab([0., r + 0.65, -3.], [w, 1.5, 15.], GLASS);
                self.slab([0., r + 1.5, -3.], [w + 1., 0.4, 15.5], STEEL);
            }
            Ice => {
                for j in 0..3 {
                    let x = (j as f32 - 1.) * 8.;
                    self.bay(x, 2., 1., 3.7, p);
                    self.slope(
                        [x - w / 2., 3.5],
                        [x + w / 2., 3.5 + r],
                        -1.,
                        17.,
                        0.45,
                        STEEL,
                    );
                    self.slab([x + w / 2., 3.5 + r / 2., -1.], [0.24, r, 17.], GLASS);
                }
            }
            Silo => {
                self.bay(-8., w, 2.4, 3.8, p);
                for j in 0..10 {
                    let a = j as f32 * std::f32::consts::TAU / 10.;
                    let (s, c) = a.sin_cos();
                    self.part(
                        [-6. + w * s, 3.5 + r / 2., -5. + w * c],
                        [3.35, r, 0.45],
                        p,
                        [a, 0., 0.],
                    );
                    if self.detail {
                        self.part(
                            [-6. + w * s, 3.6 + r * j as f32 / 10., -5. + w * c],
                            [3.4, 0.35, 1.6],
                            BRASS,
                            [a, 0., -0.2],
                        );
                    }
                }
                self.slab([-6., 3.5, -5.], [9., 0.55, 10.], STEEL);
            }
            Customs => {
                for j in 0..4 {
                    let t = j as f32;
                    self.bay(9. - t * 5., w / 2., 2.6 - t * 0.6, r - t * 2., p);
                }
                self.slope([-12., 3.6], [12., r], -9., 5., 0.65, STEEL);
            }
            Market => {
                for s in [-1., 1.] {
                    self.bay(s * 10., 3., 2., r, p);
                    for j in 0..3 {
                        let t = j as f32;
                        self.slab(
                            [s * (13.5 - t * 0.5), -self.height * (0.73 - 0.24 * t), 0.],
                            [3. - t, self.height * 0.24, w],
                            STEEL,
                        );
                    }
                    self.slab([s * 9., r, -4.], [6., 0.55, 14.], BRASS);
                }
                self.slab([0., r, -9.], [18., 0.55, 2.], STEEL);
            }
            Hotel => {
                self.bay(7., w, 2.5, r, STEEL);
                self.bay(-8., 5., 1.2, 3.6, p);
                self.slope([-12., 3.5], [8., r + 2.], -5., 11., 0.75, GLASS);
                self.slope([8., r + 2.], [12., 3.5], -5., 11., 0.6, p);
                self.slab([8., (r + 3.5) / 2., -5.], [1.5, r - 3.5, 10.], STEEL);
            }
            School => {
                for s in [-1., 1.] {
                    self.bay(s * 9., w, 1.2, r, p);
                    self.part(
                        [s * 9., r + 1.5, -1.],
                        [w, 0.55, 19.],
                        STEEL,
                        [0., s * 0.15, 0.],
                    );
                }
                self.slab([0., -self.height + 3.6, -10.], [24., 0.6, 2.], BRASS);
                for x in [-5., -2.5, 0., 2.5, 5.] {
                    self.slab([x, r, 9.25], [0.3, 2. * r, 0.4], STEEL);
                }
            }
            Spiral => {
                self.bay(-10., 3., 1.6, r, p);
                for j in 0..(self.height / STOREY) as i32 {
                    let y = 5.5 + j as f32 * STOREY - self.height;
                    self.slope([-12., y - 0.9], [12., y + 0.9], -10.3, 2.6, 0.5, STEEL);
                    self.part([12.65, y + 1.8, 0.], [1.3, 0.5, 19.], BRASS, [0., 0.1, 0.]);
                }
                self.slab([-6., r, -5.], [w + 2., 0.55, 11.], STEEL);
            }
        }
    }
}
const GLASS: u32 = 0x44657e;
pub(super) fn emit(h: House, d: f32, paint: u32, out: &mut Vec<Block>) {
    let top = h.y(h.floors);
    let mut shell = Shell {
        origin: Pos::new(h.c.x, top, h.c.z),
        height: top - h.c.y,
        paint,
        detail: d <= 95.,
        out,
    };
    let Rect(x, z, w, b) = ROOF_PLANT;
    shell.slab([x, 1., z], [w, 2., b], STEEL);
    if let Some(e) = HEROES
        .iter()
        .find(|e| e.x as f32 == h.c.x && e.z as f32 == h.c.z)
    {
        shell.hero(e)
    } else {
        let (profile, v) = infill(h);
        shell.infill(profile, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn parcel(e: &Hero) -> House {
        let h = nearby(Pos::new(e.x as f32, 0., e.z as f32))
            .unwrap_or_else(|| panic!("missing {:?}", e.id));
        assert_eq!((h.c.x, h.c.z), (e.x as f32, e.z as f32));
        h
    }
    // Project all eight rotated corners, not just the unrotated dimensions.
    fn corners(h: House, b: &Block) -> [Pos; 8] {
        std::array::from_fn(|n| {
            let half = |bit| if n & bit == 0 { -0.5 } else { 0.5 };
            let v = Pos::new(b.size.x * half(1), b.size.y * half(2), b.size.z * half(4))
                .rotated(b.yaw, b.pitch, b.roll);
            Pos::new(
                b.pos.x - h.c.x + v.x,
                b.pos.y - h.y(h.floors) + v.y,
                b.pos.z - h.c.z + v.z,
            )
        })
    }
    fn clear(h: House, b: &Block) {
        assert!(b.size.x > 0. && b.size.y > 0. && b.size.z > 0.);
        let v = corners(h, b);
        assert!(
            v.iter().all(|p| p.y + STOREY * h.floors as f32 >= 3.
                && p.x.abs() < 15.5
                && p.z.abs() < 12.9),
            "street clearance {:?} {b:?}",
            h.c
        );
        assert!(
            v.iter().all(|p| p.y > 2.6)
                || v.iter().all(|p| p.x >= 11.99)
                || v.iter().all(|p| p.x <= -11.99)
                || v.iter().all(|p| p.z <= -8.99)
                || v.iter().all(|p| p.z >= 8.99),
            "shell intrusion {:?} {b:?}",
            h.c
        );
    }
    #[test]
    fn citywide_coverage_and_clearance() {
        let mut count = 0;
        let mut variants = BTreeSet::new();
        let mut out = Vec::new();
        for i in -62..62 {
            for j in -50..50 {
                houses(i, j, |h| {
                    count += 1;
                    variants.insert(infill(h));
                    out.clear();
                    emit(h, 0., 0, &mut out);
                    for b in &out[1..] {
                        clear(h, b);
                    }
                });
            }
        }
        eprintln!("{count} parcels, {} infill", count - HEROES.len());
        assert_eq!(variants.len(), 128);
    }
    #[test]
    fn distinct_hero_elevations_and_lod() {
        let mut shapes = BTreeSet::new();
        let mut addresses = BTreeSet::new();
        for e in HEROES.iter() {
            let h = parcel(e);
            assert!(addresses.insert((e.x, e.z)));
            let mut far = vec![];
            emit(h, 150., 0, &mut far);
            let mut near = vec![];
            emit(h, 0., 0, &mut near);
            let key = |b: &Block| {
                corners(h, b).map(|v| {
                    [
                        (v.x * 10.).round() as i32,
                        (v.y * 10.).round() as i32,
                        (v.z * 10.).round() as i32,
                    ]
                })
            };
            for b in &far {
                assert!(near.iter().any(|n| key(n) == key(b)));
            }
            // Monochrome X elevation: max height per metre, ignoring plant and trim.
            let mut outline = [0; 30];
            for b in &far[1..] {
                let v = corners(h, b);
                for (i, bin) in outline.iter_mut().enumerate() {
                    let x = i as f32 - 14.5;
                    // Intersect the twelve projected edges with the sample
                    // column. An AABB would turn every pitch into a flat roof.
                    for (n, a) in v.iter().enumerate() {
                        for bit in [1, 2, 4] {
                            let b = v[n ^ bit];
                            if a.x <= x && x < b.x {
                                let y = a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x);
                                *bin = (*bin).max((y * 4.).round() as i32);
                            }
                        }
                    }
                }
            }
            assert!(shapes.insert(outline), "duplicate profile {:?}", e.id);
            let mut p = Pos::new(h.c.x, h.c.y, h.c.z - 12.);
            p = walk(p, 0., 12., 0);
            assert!(inside(p), "{:?}", e.id);
            // Use the west stair in both directions. Each flight ends at
            // +Z; return along the aisle for the next flight.
            p = walk(p, -6., 0., 0);
            for floor in 1..=h.floors {
                for (dx, dz) in [(0., -6.), (-4., 0.), (0., 12.), (4., 0.), (0., -6.)] {
                    p = walk(p, dx, dz, 0);
                }
                assert!((p.y - h.y(floor)).abs() < 0.01, "{:?} {floor}", e.id);
            }
            for floor in (0..h.floors).rev() {
                for (dx, dz) in [(0., 6.), (-4., 0.), (0., -12.), (4., 0.), (0., 6.)] {
                    p = walk(p, dx, dz, 0);
                }
                assert!((p.y - h.y(floor)).abs() < 0.01, "{:?} {floor}", e.id);
            }
            p = walk(p, 6., 0., 0);
            p = walk(p, 0., -12., 0);
            assert!(!inside(p));
        }
    }
}
