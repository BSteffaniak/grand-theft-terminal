//! Public easements in the two twelve-metre surveys. Reservations and paving
//! run during parcel generation; only the finished scene may sample heights.
use super::{Block, Finish, Pos, R, height};
use crate::model::Shape;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
enum Place {
    Quay,
    Cloister,
    Orchard,
    Bluff,
    Mutual,
    Rim,
    Tailings,
    Dray,
}
use Place::*;

struct Site {
    place: Place,
    x: f32,
    z: f32,
    scene: OnceLock<Scene>,
}

const fn site(place: Place, x: f32, z: f32) -> Site {
    Site {
        place,
        x,
        z,
        scene: OnceLock::new(),
    }
}

static SITES: [Site; 8] = [
    // North Quay (149,201), Fishwives Row, Wren Orchard, High Orchard Drive.
    site(Quay, 2588., -6752.),
    site(Cloister, 2408., -6650.),
    site(Orchard, 3944., -4904.),
    site(Bluff, 1616., -7916.),
    // Miners Mutual, above Bullion Bridge, Tailings Track, Dray Park.
    site(Mutual, -7992., 1892.),
    site(Rim, -6576., 1028.),
    site(Tailings, -6996., 2132.),
    site(Dray, -6252., 20.),
];

impl Site {
    // The narrow tails reach the nearest street without taking a whole block.
    fn contains(&self, x: f32, z: f32) -> bool {
        let (u, v) = (x - self.x, z - self.z);
        match self.place {
            Quay => {
                u.abs() <= 60. && (-60. ..=17.).contains(&v)
                    || u.abs() <= 6. && (17. ..=78.).contains(&v)
            }
            Rim => (-84. ..=26.).contains(&u) && v.abs() <= if u < -10. { 6. } else { 23. },
            Dray => u.abs() <= 26. && v.abs() <= 26. || u.abs() <= 6. && (-80. ..0.).contains(&v),
            Tailings => {
                u.abs() <= 24. && v.abs() <= 23. || u.abs() <= 6. && (-70. ..0.).contains(&v)
            }
            _ => {
                u.abs() <= 23. && v.abs() <= 23.
                    || u.abs() <= 6.
                        && v.abs()
                            <= match self.place {
                                Mutual => 72.,
                                Orchard => 62.,
                                _ => 52.,
                            }
            }
        }
    }

    fn scene(&self) -> &Scene {
        self.scene.get_or_init(|| {
            let mut s = Scene::default();
            match self.place {
                Quay => s.quay(self),
                Rim => s.overlook(self),
                Tailings => s.mine(self),
                Dray => s.freight(self),
                Orchard | Bluff => s.garden(self),
                Cloister | Mutual => s.square(self),
            }
            s
        })
    }

    fn foot(&self, u: f32, v: f32) -> Pos {
        let (x, z) = (self.x + u, self.z + v);
        Pos::new(x, height(x, z), z)
    }
}

fn at(x: f32, z: f32) -> Option<&'static Site> {
    if !((1500. ..4100.).contains(&x) && (-8000. ..-4800.).contains(&z)
        || (-8100. ..-6100.).contains(&x) && (-100. ..2250.).contains(&z))
    {
        return None;
    }
    SITES.iter().find(|s| s.contains(x, z))
}

pub(crate) fn reserve(x: f32, z: f32) -> bool {
    at(x, z).is_some()
}

/// Apply behind the sidewalk, on the terrain mesh rather than a level slab.
pub(crate) fn paving(x: f32, z: f32) -> Option<Finish> {
    let s = at(x, z)?;
    let (u, v) = (x - s.x, z - s.z);
    let r = u.abs().max(v.abs());
    match s.place {
        Quay if u.abs() <= 52. && (-5. ..=7.).contains(&v) => Some(if v.abs() < 2. {
            Finish::Stone
        } else {
            Finish::Brick
        }),
        Quay if v < 0. => (u.abs() <= 1.6 && v >= -39.).then_some(Finish::Stone),
        Rim => (((-6. ..=21.).contains(&u) && v.abs() <= 17.) || v.abs() <= 2.)
            .then_some(Finish::Gravel),
        Orchard | Bluff if r <= 18. => {
            (u.abs().min(v.abs()) <= 2. || (12. ..=16.).contains(&r)).then_some(Finish::Gravel)
        }
        Cloister | Mutual if r < 18. => Some(if (12. ..14.).contains(&r) {
            Finish::Brick
        } else {
            Finish::Square
        }),
        Dray | Tailings if r < 21. => Some(Finish::Gravel),
        _ => (u.abs() <= 2.).then_some(Finish::Stone),
    }
}

const IRON: u32 = 0x34434a;
const OAK: u32 = 0xa26c43;
const BRASS: u32 = 0xe7b04f;
const STONE: u32 = 0xc4ac88;
const COPPER: u32 = 0x437d73;
const OXIDE: u32 = 0xa44d32;

#[derive(Default)]
struct Scene {
    parts: Vec<(Block, f32)>,
    contacts: Vec<Block>,
}

impl Scene {
    // Bottom-centred offsets in metres. Structural pieces survive farther
    // than the trim. Only planted solids participate in the foot query.
    fn part(
        &mut self,
        p: Pos,
        [x, y, z]: [f32; 3],
        [w, h, d]: [f32; 3],
        color: u32,
        range: f32,
    ) -> &mut Block {
        let b = Block::new(Pos::new(p.x + x, p.y + y + h / 2., p.z + z), w, h, d, color);
        self.parts.push((b, range));
        &mut self.parts.last_mut().unwrap().0
    }

    fn solid(&mut self, p: Pos, [w, h, d]: [f32; 3]) {
        self.contacts
            .push(Block::new(Pos::new(p.x, p.y + h / 2., p.z), w, h, d, 0));
    }

    fn seat(&mut self, p: Pos) {
        self.solid(p, [2.6, 0.48, 0.65]);
        for x in [-0.92, 0.92] {
            self.part(p, [x, -0.24, 0.], [0.28, 0.62, 0.58], STONE, 125.);
        }
        self.part(p, [0., 0.38, 0.], [2.6, 0.1, 0.65], OAK, 125.);
    }

    fn scope(&mut self, p: Pos, east: bool) {
        self.solid(p, [0.45, 1.55, 0.45]);
        self.part(p, [0., -0.22, 0.], [0.23, 1.51, 0.23], IRON, 125.);
        let lens = if east {
            [0.82, 0.26, 0.32]
        } else {
            [0.32, 0.26, 0.82]
        };
        self.part(p, [0., 1.29, 0.], lens, COPPER, 125.);
        let (x, z) = if east { (0.4, 0.) } else { (0., -0.4) };
        self.part(p, [x, 1.26, z], [0.15, 0.32, 0.15], BRASS, 60.);
    }

    fn garden(&mut self, s: &Site) {
        for a in [-1., 1.] {
            self.seat(s.foot(5. * a, 10.));
            self.scope(s.foot(a * 6., -17.), false);
            for b in [-1., 1.] {
                let p = s.foot(8. * a, 7. * b);
                self.solid(p, [0.52, 6.05, 0.52]);
                self.part(p, [0., -0.22, 0.], [0.52, 3.62, 0.52], 0x674631, 215.);
                let leaf = if matches!(s.place, Orchard) {
                    0x69944d
                } else {
                    0x356552
                };
                self.part(p, [0., 2.65, 0.], [4.7, 3.4, 4.7], leaf, 215.)
                    .shape = Shape::Bevel;
                for x in [-1., 1.] {
                    self.part(
                        p,
                        [x, 2.51, b],
                        [0.32, 0.36, 0.32],
                        if matches!(s.place, Orchard) {
                            0xffbd63
                        } else {
                            0x78975b
                        },
                        54.,
                    );
                }
                let bed = s.foot(4. * a, 6. * b);
                self.solid(bed, [1.4, 0.64, 3.6]);
                self.part(bed, [0., -0.3, 0.], [1.4, 0.74, 3.6], STONE, 126.);
                self.part(bed, [0., 0.44, 0.], [1.16, 0.2, 3.32], 0x477443, 126.);
                for z in [-1., 0., 1.] {
                    self.part(
                        bed,
                        [0., 0.64, z],
                        [0.75, 0.17, 0.46],
                        if b < 0. { 0xad799a } else { 0xf4cd77 },
                        55.,
                    );
                }
            }
        }
    }

    fn square(&mut self, s: &Site) {
        let red = matches!(s.place, Mutual);
        let stone = if red { 0xad6545 } else { STONE };
        // A public clock above the old pump. Keep both crossing axes clear.
        let p = s.foot(-6., 6.);
        self.solid(p, [2.6, 0.65, 2.6]);
        self.solid(p, [1.45, 8.6, 1.45]);
        self.part(p, [0., -0.32, 0.], [2.6, 0.97, 2.6], stone, 245.);
        self.part(p, [0., 0.65, 0.], [1.45, 5.85, 1.45], stone, 245.);
        self.part(p, [0., 5., 0.], [1.86, 1.68, 1.86], IRON, 245.);
        self.part(
            p,
            [0., 6.68, 0.],
            [2.4, 1.92, 2.4],
            if red { BRASS } else { COPPER },
            245.,
        )
        .shape = Shape::Hip;
        for a in [-1., 1.] {
            self.part(p, [0., 5.18, 0.94 * a], [1.32, 1.32, 0.06], 0xffebbe, 170.);
            self.part(p, [0., 5.8, 0.98 * a], [0.08, 0.57, 0.04], IRON, 76.);
            self.part(p, [0.18, 5.8, 0.98 * a], [0.43, 0.08, 0.04], IRON, 76.);
            for b in [-1., 1.] {
                self.seat(s.foot(7. * a, 11. * b));
                let lamp = s.foot(15. * a, 15. * b);
                self.solid(lamp, [0.22, 3.8, 0.22]);
                self.part(lamp, [0., -0.22, 0.], [0.22, 3.42, 0.22], IRON, 140.);
                self.part(lamp, [0., 3.2, 0.], [0.54, 0.6, 0.54], 0xffdf91, 140.);
            }
        }
        let well = s.foot(6., -6.);
        self.solid(well, [3.6, 0.72, 3.6]);
        self.part(well, [0., -0.31, 0.], [3.6, 1.03, 3.6], stone, 145.)
            .shape = Shape::Drum;
        self.part(well, [0., 0.72, 0.], [3.18, 0.03, 3.18], 0x5c9daa, 145.)
            .shape = Shape::Drum;
        self.solid(well, [0.48, 1.9, 0.48]);
        self.part(well, [0., 0.75, 0.], [0.48, 1.15, 0.48], COPPER, 145.);
        self.part(well, [0., 1.76, 0.], [1.32, 0.14, 1.32], BRASS, 90.)
            .shape = Shape::Drum;
    }

    fn overlook(&mut self, s: &Site) {
        // The west lip at v=131 is just over 25 m east of the stake.
        for i in -4..=4 {
            let p = s.foot(20., i as f32 * 4.);
            self.solid(p, [0.48, 1.1, 4.]);
            self.part(p, [0., -0.48, 0.], [0.48, 1.42, 4.], 0xa76648, 180.);
            self.part(p, [0., 0.94, 0.], [0.62, 0.16, 4.], STONE, 180.);
        }
        for side in [-1., 1.] {
            self.scope(s.foot(18., side * 7.), true);
            self.seat(s.foot(8., side * 13.));
        }
    }

    fn quay(&mut self, s: &Site) {
        for i in -6..=6 {
            if i == 0 {
                continue;
            }
            let u = i as f32 * 8.;
            let p = s.foot(u, -4.);
            self.solid(p, [8., 1.05, 0.24]);
            for x in [-3.91, 0., 3.91] {
                self.part(p, [x, -0.5, 0.], [0.18, 1.5, 0.18], IRON, 165.);
            }
            self.part(p, [0., 0.93, 0.], [8., 0.12, 0.24], OAK, 165.);
            self.part(p, [0., 0.49, 0.], [8., 0.07, 0.09], IRON, 76.);
            if i % 2 == 0 {
                self.seat(s.foot(u, 4.));
            }
        }
        // A floating comb at chart zero, outside the through fairway. Guide
        // piles reach the actual bed; the central gangway bites into the bank.
        let p = Pos::new(s.x, 0., s.z - 45.);
        self.part(p, [0., -0.22, 0.], [34., 0.77, 2.], OAK, 210.);
        self.solid(p, [34., 0.55, 2.]);
        self.part(p, [0., -0.04, 3.7], [2., 0.59, 5.4], OAK, 210.);
        self.solid(Pos::new(p.x, 0., p.z + 3.7), [2., 0.55, 5.4]);
        for i in -2..=2 {
            let x = i as f32 * 8.;
            self.part(p, [x, -0.22, -6.], [1.4, 0.77, 10.], OAK, 210.);
            self.solid(Pos::new(p.x + x, 0., p.z - 6.), [1.4, 0.55, 10.]);
            let pile = s.foot(x, -55.);
            let h = 1.6 - pile.y;
            if h > 0. {
                self.part(pile, [0., -0.4, 0.], [0.38, h + 0.4, 0.38], IRON, 210.);
                self.part(pile, [0., h, 0.], [0.42, 0.19, 0.42], BRASS, 112.);
                self.solid(pile, [0.38, h + 0.19, 0.38]);
            }
            if i == 2 || i == -1 {
                continue;
            }
            let boat = Pos::new(p.x + x + 4., 0., p.z - 6.);
            self.solid(boat, [2.65, 0.82, 7.8]);
            self.solid(boat, [2.16, 1.55, 3.8]);
            self.solid(boat, [0.14, 9.55, 0.14]);
            self.part(
                boat,
                [0., -0.45, 0.],
                [2.65, 1.27, 7.8],
                if i == 0 { OXIDE } else { COPPER },
                230.,
            )
            .shape = Shape::Bevel;
            self.part(boat, [0., 0.78, 0.], [2.16, 0.77, 3.8], 0xf5e3bf, 230.);
            self.part(boat, [0., 1.15, 0.], [2.2, 0.24, 3.84], IRON, 112.);
            self.part(boat, [0., 1.55, 0.], [0.14, 8., 0.14], IRON, 230.);
            self.part(boat, [0., 9., 0.61], [0.08, 0.45, 1.14], BRASS, 130.);
        }
    }

    fn mine(&mut self, s: &Site) {
        // Open headframe: the hoist spans the aisle; only its feet block it.
        let p = s.foot(0., 0.);
        for x in [-3., 3.] {
            for z in [-3., 3.] {
                let foot = s.foot(x, z);
                let rise = p.y + 13. - foot.y;
                self.solid(foot, [0.65, rise, 0.65]);
                self.part(
                    foot,
                    [0., -0.45, 0.],
                    [0.65, rise + 0.45, 0.65],
                    OXIDE,
                    300.,
                );
            }
        }
        self.part(p, [0., 13., 0.], [7.6, 0.56, 7.6], IRON, 300.);
        for x in [-3., 3.] {
            for y in [4., 8., 12.] {
                self.part(p, [x, y, 0.], [0.36, 0.35, 6.], OXIDE, 240.);
            }
            self.part(p, [x, 13.56, 0.], [0.5, 3., 0.5], OXIDE, 300.);
        }
        self.part(p, [0., 16., 0.], [6., 0.46, 0.46], IRON, 300.);
        let sheave = self.part(p, [0., 14.43, 0.], [3.6, 0.84, 3.6], BRASS, 300.);
        sheave.shape = Shape::Drum;
        sheave.roll = std::f32::consts::FRAC_PI_2;
        for z in [-1.78, 1.78] {
            self.part(p, [0., 13.56, z], [0.09, 2.67, 0.09], IRON, 150.);
        }
        for z in [-10., 0., 10.] {
            let cart = s.foot(10., z);
            self.solid(cart, [2.2, 2.39, 3.8]);
            for x in [-0.8, 0.8] {
                self.part(cart, [x, -0.2, 0.], [0.23, 0.73, 3.8], IRON, 150.);
            }
            self.part(cart, [0., 0.53, 0.], [2.2, 1.39, 3.8], OXIDE, 150.);
            self.part(cart, [0., 1.92, 0.], [1.95, 0.47, 3.4], 0x52453c, 115.)
                .shape = Shape::Bevel;
        }
    }

    fn freight(&mut self, s: &Site) {
        for side in [-1., 1.] {
            for i in -2..=2 {
                let p = s.foot(11. * side, i as f32 * 6.);
                let tiers = if i % 2 == 0 { 2 } else { 1 };
                self.solid(p, [12., 2.6 * tiers as f32, 2.45]);
                self.part(p, [0., -0.35, 0.], [12., 0.35, 2.45], IRON, 250.);
                for j in 0..tiers {
                    let y = j as f32 * 2.6;
                    let color = [OXIDE, COPPER, 0x44647c, 0xd69a42][(i + 2 + j) as usize % 4];
                    self.part(p, [0., y, 0.], [12., 2.6, 2.45], color, 250.);
                    for x in [-5.85, 5.85] {
                        self.part(p, [x, y, 0.], [0.3, 2.6, 2.51], IRON, 250.);
                    }
                    for x in [-4., -2., 0., 2., 4.] {
                        self.part(p, [x, y + 0.23, 0.], [0.11, 2.23, 2.54], color, 65.);
                    }
                    self.part(p, [-6. * side, y + 1.54, 0.], [0.06, 0.52, 1.1], STONE, 65.);
                }
            }
        }
    }
}

impl Site {
    fn emit(&self, eye: Pos, out: &mut Vec<Block>) {
        let distance2 = (eye.x - self.x).powi(2) + (eye.z - self.z).powi(2);
        if distance2 > 300. * 300. {
            return;
        }
        for &(b, range) in &self.scene().parts {
            // A shared origin keeps supports and their loads in the same LOD.
            if distance2 < range * range {
                out.push(b);
            }
        }
    }
}

pub(crate) fn emit(eye: Pos, out: &mut Vec<Block>) {
    for site in &SITES {
        site.emit(eye, out);
    }
}

fn hits(p: Pos, margin: f32) -> impl Iterator<Item = &'static Block> {
    at(p.x, p.z)
        .into_iter()
        .flat_map(|s| &s.scene().contacts)
        .filter(move |b| {
            (b.pos.x - p.x).abs() <= b.size.x * 0.5 + margin
                && (b.pos.z - p.z).abs() <= b.size.z * 0.5 + margin
        })
}

pub(crate) fn top(p: Pos) -> Option<f32> {
    hits(p, R)
        .map(|b| b.pos.y + b.size.y * 0.5)
        .reduce(f32::max)
}

pub(crate) fn rigid(p: Pos) -> bool {
    hits(p, 0.08).any(|b| (p.y - b.pos.y).abs() <= b.size.y * 0.5 + 0.12)
}

#[test]
fn public_aisles_and_lod() {
    for site in &SITES {
        for i in -12..=12 {
            for lane in [-1., 0., 1.] {
                let (u, v) = match site.place {
                    Quay | Rim => (i as f32, lane),
                    _ => (lane, i as f32),
                };
                let p = site.foot(u, v);
                assert!(paving(p.x, p.z).is_some(), "{p:?}");
                assert!(top(p).is_none() && !rigid(p), "{p:?}");
            }
        }
        let mut parts = Vec::new();
        let eye = site.foot(0., 0.);
        // Moving east from the Cloister also brings the marina into view.
        // Compare the same site at both distances, not the whole scene.
        site.emit(eye, &mut parts);
        assert!(!parts.is_empty());
        let mut distant = Vec::new();
        site.emit(Pos::new(eye.x + 120., eye.y, eye.z), &mut distant);
        assert!(
            !distant.is_empty() && distant.len() < parts.len(),
            "{eye:?}"
        );
        for b in parts {
            assert!(b.size.x > 0. && b.size.y > 0. && b.size.z > 0.);
            assert!(reserve(b.pos.x, b.pos.z), "{b:?}");
        }
        for b in &site.scene().contacts {
            assert!(top(b.pos).is_some() && rigid(b.pos));
        }
    }
    let mut parts = Vec::new();
    emit(Pos::new(0., 0., 0.), &mut parts);
    assert!(parts.is_empty());
}
