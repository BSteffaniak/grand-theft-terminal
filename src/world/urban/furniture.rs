//! Furnishing strip outside the carriageway. One survey for drawing, walking and jumps.
use super::*;
use crate::impact::{self, Material};
use crate::model::Shape;
use Kind::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Tree,
    BinBox,
    Post,
    Sign,
    Glass,
    Fence,
    Hydrant,
    Cabinet,
    Fountain,
    Flowers,
    CitrusStall,
    Chess,
    Blossom,
    LunchLocker,
    Seat,
    Lantern,
    CraneGuard,
    News,
    Rack,
    Washroom,
    TokenBooth,
    RingCourt,
}
pub(crate) struct Fixture {
    pub(crate) foot: Pos,
    kind: Kind,
    pub(crate) yaw: f32,
    lateral: Option<f32>,
}
impl Fixture {
    pub(crate) fn material(&self) -> Option<Material> {
        Some(match self.kind {
            BinBox => Material::Bin,
            Flowers => Material::Pot,
            Post | Sign => Material::Sign,
            Glass => Material::Glass,
            Fence | CraneGuard | Rack => Material::Fence,
            Seat => Material::Wood,
            Hydrant | Cabinet => Material::Metal,
            _ => return None,
        })
    }
    // Full local dimensions of the solid base. Crowns and lamp arms overhang above head height.
    pub(crate) fn size(&self) -> (f32, f32, f32) {
        match self.kind {
            Tree => (0.42, 3.6, 0.42),
            // The locked lunch hatch shares the bin envelope.
            BinBox | LunchLocker | Cabinet => (0.74, 0.86, 0.74),
            Sign => (0.34, 2.1, 0.34),
            Glass => (1.8, 1.55, 0.45),
            Fence => (1.8, 0.94, 0.44),
            Post | Hydrant => (0.34, 0.96, 0.34),
            Flowers | Fountain => (0.8, 0.76, 0.8),
            CitrusStall => (0.8, 2.6, 0.8),
            Chess => (1.12, 0.74, 1.12),
            Blossom => (0.46, 4.2, 0.46),
            Seat => (2.4, 0.46, 0.84),
            Lantern => (0.32, 3.5, 0.32),
            CraneGuard => (1.8, 0.94, 0.44),
            News => (1.6, 2.35, 0.84),
            Rack => (1.8, 0.82, 0.45),
            Washroom => (0.96, 2.5, 1.8),
            TokenBooth => (0.88, 2.3, 1.6),
            RingCourt => (0.88, 1.6, 2.4),
        }
    }
    fn local_point(&self, p: Pos) -> Pos {
        Pos::new(p.x - self.foot.x, p.y - self.foot.y, p.z - self.foot.z)
            .unrotated(self.yaw, 0., 0.)
    }
    fn serves(&self, p: Pos) -> bool {
        let q = self.local_point(p);
        let (w, _, d) = self.size();
        q.y.abs() <= 0.35 && q.x.abs() < w / 2. + 0.08 && (d / 2. + R..1.65).contains(&q.z)
    }
    fn hits(&self, p: Pos) -> bool {
        let (w, _, d) = self.size();
        let q = self.local_point(p);
        q.x.abs() < w * 0.5 + R && q.z.abs() < d * 0.5 + R
    }
}

// Different rhythms as well as silhouettes. Keep workshop gates low and open.
fn rhythm(name: &str, p: Pos) -> (&'static [Kind], f32) {
    match name {
        "Silk Exchange" | "Tea House Lane" | "Chinatown Gate" | "East Market" => {
            (&[Lantern, CitrusStall, Seat, Lantern, Post], 4.4)
        }
        "Copper Quay" => (&[CraneGuard, Post, Post, LunchLocker], 6.),
        "Railcut Road" => (&[CraneGuard, Post, Post, BinBox], 6.),
        _ => match neighborhood(p) {
            "Chinatown" => (&[Lantern, Seat, Flowers, Tree], 5.),
            "Old Town" => (&[Tree, Seat, Flowers, Seat, Post], 5.6),
            "Docklands" => (&[Post, CraneGuard, BinBox, CraneGuard], 6.),
            "University" => (&[Rack, Tree, Rack, Seat], 5.),
            "Exchange" => (&[Tree, News, Seat, Tree, Rack, BinBox], 5.4),
            _ => (&[Tree, Flowers, Tree, Seat], 8.),
        },
    }
}

type Strip = BTreeMap<Bin, Vec<Fixture>>;
static STRIP: LazyLock<Strip> = LazyLock::new(|| {
    let mut strip = Strip::new();
    // The reading ledge faces the open south apron, away from the flour porter.
    for (x, z, kind) in [
        (14., 11., Tree),
        (19., 11., Seat),
        (22., 11., Flowers),
        (12., 20., BinBox),
        (9.5, 32., Washroom),
        (9.5, 37., TokenBooth),
        (9.5, 56., RingCourt),
    ] {
        strip.entry(bin(x, z)).or_default().push(Fixture {
            foot: Pos::new(x, height(x, z), z),
            kind,
            yaw: 0.,
            lateral: None,
        });
    }
    for &(cx, cz, feature) in parks::GREENS {
        // Two conversation bays inside the loop; the cardinal walks pass
        // between them. Both drinking spouts and boards face the seats.
        use std::f32::consts::{FRAC_PI_2, PI};
        let centre = match feature {
            parks::Garden::Common => Chess,
            parks::Garden::Winter => Blossom,
            parks::Garden::Saddle => Lantern,
        };
        for (dx, dz, kind, yaw) in [
            (-2.4, 2.65, centre, 0.),
            (-2.4, 4.7, Seat, PI),
            (2.4, -2.65, Fountain, PI),
            (2.4, -4.7, Seat, 0.),
            (3., 3., Flowers, 0.),
            (-3., -3., Flowers, 0.),
            (-10.5, 0., Seat, FRAC_PI_2),
            (10.5, 0., Seat, -FRAC_PI_2),
            (-8., -7., Blossom, 0.),
            (8., 7., Blossom, 0.),
            (-8., 7., Tree, 0.),
            (8., -7., Tree, 0.),
        ] {
            let (x, z) = (cx + dx, cz + dz);
            strip.entry(bin(x, z)).or_default().push(Fixture {
                foot: Pos::new(x, height(x, z), z),
                kind,
                yaw,
                lateral: None,
            });
        }
    }
    // Use the same degree-three nodes as the crossing survey, not every bend.
    let mut graph = faces::Graph::default();
    for (_, road) in road_routes() {
        for ab in road.windows(2) {
            if terrain::downtown(ab[0].x, ab[0].z) && ab[0].dist(ab[1]) > 0.001 {
                graph.link(ab[0], ab[1]);
            }
        }
    }
    let junctions = graph.trace().nodes;
    for (name, road) in road_routes() {
        let mut chain = 0.;
        let mut next = 3.;
        let mut index = 0;
        for ab in road.windows(2) {
            let (a, b) = (ab[0], ab[1]);
            let length = a.dist(b);
            if length < 0.001 {
                continue;
            }
            let (dx, dz) = ((b.x - a.x) / length, (b.z - a.z) / length);
            while next < chain + length {
                let u = a.x + (next - chain) * dx;
                let v = a.z + (next - chain) * dz;
                let (kinds, step) = rhythm(name, Pos::new(u, 0., v));
                next += step;
                index += 1;
                if !terrain::downtown(u, v)
                    || junctions.iter().any(|j| (u - j.x).hypot(v - j.z) < 15.)
                {
                    continue;
                }
                for side in [-1., 1.] {
                    // Keep the opposite curb for refuse and planting, not a
                    // second row of vendors on the same block.
                    let slot = (index + usize::from(side > 0.)) % kinds.len();
                    let kind = match (kinds[slot], side > 0.) {
                        (LunchLocker, true) => BinBox,
                        (CitrusStall, true) => Flowers,
                        (kind, _) => kind,
                    };
                    // Place outside protected cycle and freight strips, even on the taper.
                    let offset = match name {
                        "Meridian Street"
                        | "Ridge Street"
                        | "Jade Street"
                        | "Observatory Boulevard"
                        | "Copper Quay"
                        | "Railcut Road" => 12.85,
                        _ => 10.65,
                    };
                    let x = u + side * dz * offset;
                    let z = v - side * dx * offset;
                    if !terrain::downtown(x, z)
                        || terrain::reserved(x, z)
                        || terrain::park(x, z)
                        || road_distance(x, z) < offset - 0.45
                        || (x.abs() < 34. && (z - 120.).abs() < 7.)
                        || z.abs() < 9.
                        || (z + 960.).abs() < 12.
                        || (x + 480.).abs() < 12.
                        || (x.abs() < 15. && (8.0..75.).contains(&z))
                        || links::path(x, z)
                        || crate::transit::trench(x, z)
                    {
                        continue;
                    }
                    let p = Pos::new(x, height(x, z), z);
                    if settlement::close(x, z).iter().any(|h| h.contains(p, 2.)) {
                        continue;
                    }
                    // Never query ground/contact here: bypass detection walks this index.
                    if LAND.index.get(&bin(x, z)).is_some_and(|ids| {
                        ids.iter().any(|&i| {
                            let plot = &LAND.plots[i];
                            let (u, v) = plot.house.metric(p);
                            v < 0. && (u - plot.entry).abs() < 3.6
                        })
                    }) {
                        continue;
                    }
                    if bins(x, z, 4., 4.).any(|k| {
                        strip
                            .get(&k)
                            .is_some_and(|items| items.iter().any(|f| f.foot.dist(p) < 4.))
                    }) {
                        continue;
                    }
                    let yaw = (-side * dz).atan2(side * dx);
                    // Only trade a slot for an equal-sized utility if the
                    // service cover can sit flush on the street side.
                    let service = match (kind, side > 0.) {
                        (Post, true) => Some(Hydrant),
                        (BinBox, true) => Some(Cabinet),
                        (Flowers, false) => Some(Fountain),
                        _ => None,
                    };
                    let (kind, lateral) = if let Some(use_as) = service
                        && let Some(grade) = service_grade(p, yaw)
                    {
                        (use_as, Some(grade))
                    } else {
                        (kind, None)
                    };
                    // Reuse surveyed footprints, never add a new obstacle to a walk.
                    let kind = match kind {
                        Post if index % 3 != 0 => Sign,
                        Rack if index % 3 != 0 => Glass,
                        CraneGuard if index % 3 != 0 => Fence,
                        other => other,
                    };
                    strip.entry(bin(x, z)).or_default().push(Fixture {
                        foot: p,
                        kind,
                        yaw,
                        lateral,
                    });
                }
            }
            chain += length;
        }
    }
    strip
});

pub(crate) fn local(p: Pos, r: f32) -> impl Iterator<Item = &'static Fixture> {
    bins(p.x, p.z, r, r)
        .filter_map(|k| STRIP.get(&k))
        .flatten()
        .filter(move |f| f.foot.dist(p) < r)
}
#[cfg(test)]
pub(in crate::world) fn top(p: Pos) -> Option<f32> {
    local(p, 1.8)
        .find(|f| f.hits(p))
        .map(|f| f.foot.y + f.size().1)
}

pub(crate) fn top_live(p: Pos, changes: &Changes) -> Option<f32> {
    local(p, 1.8)
        .find(|f| f.hits(p) && !impact::damaged(changes, f))
        .map(|f| f.foot.y + f.size().1)
}

// A collapsed prop has no jump top. Check its whole landing envelope against
// protected access, traffic and solid structures, not just the centre line.
pub(crate) fn slide_clear(p: Pos) -> bool {
    [(0., 0.), (-0.5, -0.5), (-0.5, 0.5), (0.5, -0.5), (0.5, 0.5)]
        .into_iter()
        .all(|(dx, dz)| {
            let (x, z) = (p.x + dx, p.z + dz);
            let y = height(x, z);
            (p.y - y).abs() < 0.18
                && road_distance(x, z) > 8.7
                && !terrain::reserved(x, z)
                && !links::path(x, z)
                && !solid(Pos::new(x, y + 0.12, z))
                && nearby(Pos::new(x, y, z)).is_none()
        })
}

/// Additional fixed vehicle contacts only. Never replace terrain::solid.
pub(crate) fn rigid(p: Pos) -> bool {
    local(p, 1.8).any(|f| {
        if f.material().is_some() {
            return false;
        }
        let q = f.local_point(p);
        let (w, h, d) = f.size();
        (0.0..=h).contains(&q.y) && q.x.abs() <= w / 2. + 0.08 && q.z.abs() <= d / 2. + 0.08
    })
}

// The noon fair uses the city clock. The paid ring survives closing time;
// never charge a second time for a throw the player hasn't taken yet.
pub(in crate::world) fn fair(tick: u64) -> bool {
    (720..1080).contains(&crate::env::minutes(tick))
}

pub(in crate::world) fn lit_peg(tick: u64) -> f32 {
    [0., 0.75, 0., -0.75][(tick / 45 % 4) as usize]
}

const CLEANING: &str = "service/street/plaza/cleaning";

fn counter(p: Pos) -> Option<&'static Fixture> {
    if !(8.0..9.4).contains(&p.x) || !(31.0..58.0).contains(&p.z) {
        return local(p, 2.)
            .find(|f| matches!(f.kind, CitrusStall | LunchLocker | Fountain) && f.serves(p));
    }
    local(p, 2.5).find(|f| {
        matches!(f.kind, Washroom | TokenBooth | RingCourt)
            && p.x <= f.foot.x - f.size().0 / 2. - R
            && (p.z - f.foot.z).abs() < f.size().2 / 2.
            && (p.y - height(p.x, p.z)).abs() < 0.25
    })
}

fn plaza_offer(g: &Game, i: usize) -> Option<(Result<Kind, &'static str>, f32)> {
    let f = counter(g.players.get(i)?.pos)?;
    let ring = || {
        g.changes
            .contains_key(&format!("service/street/plaza/ring/{i}"))
    };
    let offer = match f.kind {
        CitrusStall | LunchLocker if g.players[i].hp >= 100 => Err("Already at full health"),
        CitrusStall if g.players[i].cash < 3 => Err("Market oranges · need $3"),
        LunchLocker if g.players[i].cash < 8 => Err("Shift lunch · need $8"),
        CitrusStall | LunchLocker => Ok(f.kind),
        // A free recovery stop, not a substitute for a meal.
        Fountain if g.players[i].hp >= 60 => Err("Drinking fountain · already refreshed"),
        Fountain => Ok(Fountain),
        Washroom
            if g.changes
                .get(CLEANING)
                .is_some_and(|&end| end > (g.tick / 30) as i32) =>
        {
            Err("Public toilet · cleaning")
        }
        Washroom => Ok(Washroom),
        _ if !fair(g.tick) => Err("Ring fair · open 12:00–18:00"),
        TokenBooth if ring() => Err("Ring in hand · play past the bench"),
        TokenBooth if g.players[i].cash < 1 => Err("Fair kiosk · need $1"),
        RingCourt if !ring() => Err("Ring toss · buy a ring at the striped kiosk"),
        kind => Ok(kind),
    };
    Some((offer, f.foot.z))
}

pub(crate) fn plaza_prompt(g: &Game, i: usize) -> Option<String> {
    let text = match plaza_offer(g, i)?.0 {
        Ok(CitrusStall) => "E market oranges $3 · +12 HP",
        Ok(LunchLocker) => "E shift lunch $8 · +40 HP",
        Ok(Fountain) => "E drink water · recover to 60 HP",
        Ok(Washroom) => "E use public toilet · wash up",
        Ok(TokenBooth) => "E fair kiosk · one ring $1",
        Ok(RingCourt) => "E toss · line up with the green light",
        Err(reason) => reason,
        _ => return None,
    };
    Some(text.into())
}

// Called only on E after the street controller has ruled out travel modes.
pub(crate) fn plaza_use(g: &mut Game, i: usize) -> bool {
    let Some((offer, z)) = plaza_offer(g, i) else {
        return false;
    };
    let p = &mut g.players[i];
    let key = format!("service/street/plaza/ring/{i}");
    let result = match offer {
        Ok(CitrusStall) => {
            p.cash -= 3;
            p.hp = (p.hp + 12).min(100);
            "Fresh market oranges"
        }
        Ok(LunchLocker) => {
            p.cash -= 8;
            p.hp = (p.hp + 40).min(100);
            "Copper Quay · shift lunch"
        }
        Ok(Fountain) => {
            p.hp = 60;
            "Refreshed at the drinking fountain"
        }
        Ok(Washroom) => {
            g.changes.insert(CLEANING.into(), (g.tick / 30) as i32 + 10);
            p.hp = (p.hp + 5).min(100);
            "Washed up · toilet cleaning for 10s"
        }
        Ok(TokenBooth) => {
            p.cash -= 1;
            g.changes.insert(key, 1);
            "One ring · pass the bench to find the court"
        }
        Ok(RingCourt) => {
            g.changes.remove(&key);
            if (p.pos.z - z - lit_peg(g.tick)).abs() <= 0.25 {
                p.score = p.score.saturating_add(1);
                "Ringer! +1 point"
            } else {
                "Miss · watch for the green light"
            }
        }
        Err(reason) => reason,
        _ => return false,
    };
    p.say(g.tick, result);
    true
}

// Sales hatch faces the street. Don't sell through the back wall, from
// another level, or in place of the driver's entry action.
pub(in crate::world) fn newsstand(p: Pos) -> bool {
    local(p, 2.).any(|f| f.kind == News && f.serves(p))
}

#[test]
fn newsstand_serves_only_the_street_face() {
    let f = STRIP.values().flatten().find(|f| f.kind == News).unwrap();
    let at = |z| {
        let d = Pos::new(0., 0., z).rotated(f.yaw, 0., 0.);
        Pos::new(f.foot.x + d.x, f.foot.y, f.foot.z + d.z)
    };
    let mut g = Game::default();
    g.players.push(crate::model::Player {
        pos: at(1.1),
        hp: 80,
        cash: 5,
        ..Default::default()
    });
    assert!(prompt(&g, 0).unwrap().contains("Newsstand"));
    assert!(interact(&mut g, 0));
    assert_eq!((g.players[0].cash, g.players[0].hp), (3, 88));
    let inside = at(f.size().2 / 2. + R - 0.005);
    assert!(f.hits(inside) && !newsstand(inside));
    assert!(newsstand(at(f.size().2 / 2. + R + 0.005)));
    assert!(!newsstand(at(-1.1)));
    assert!(!newsstand(Pos {
        y: f.foot.y + 4.,
        ..at(1.1)
    }));
}

// A short reinstated trench from the base to its street-side access lid.
// Follow the local grade, including across the lid; leave steep or broken
// ground bare rather than projecting a flat cover out over a drop.
fn service_grade(foot: Pos, yaw: f32) -> Option<f32> {
    let reach = 1.6;
    let (s, c) = yaw.sin_cos();
    let level = |x: f32, z: f32| height(foot.x + x * c + z * s, foot.z + z * c - x * s);
    let rise = level(0., reach) - foot.y;
    if rise.abs() > 0.12 {
        return None;
    }
    let grade = rise / reach;
    for z in [0., 0.55, 1.1, reach] {
        for x in [-0.25, 0.25] {
            if (level(x, z) - foot.y - grade * z).abs() > 0.022 {
                return None;
            }
        }
    }
    Some(grade)
}

fn service_lateral(f: &Fixture, grade: f32, out: &mut Vec<Block>) {
    let scale = grade.hypot(1.);
    let mut strip = |z, width, length, color| {
        out.push(Block::part(
            f.foot,
            Pos::new(0., -0.012, z * scale),
            Pos::new(width, 0.054, length * scale),
            color,
            f.yaw,
            grade.atan(),
            0.,
        ));
    };
    strip(0.55, 0.26, 1.1, 0x847e75);
    strip(
        1.35,
        0.50,
        0.50,
        if f.kind == Cabinet {
            0x475255
        } else {
            0x365859
        },
    );
}

// Stock, shutter and lintel fill the old crate footprint. Only cloth
// projects over the customer, well above the walking capsule.
fn citrus(f: &Fixture, range: f32, out: &mut Vec<Block>) {
    let (w, h, d) = f.size();
    let mut add = |x, y, z, w, h, d, color, shape| {
        out.push(
            Block::part(
                f.foot,
                Pos::new(x, y, z),
                Pos::new(w, h, d),
                color,
                f.yaw,
                0.,
                0.,
            )
            .shaped(shape),
        )
    };
    let cloth = if f.foot.x < -100. { 0xd82f42 } else { 0x00887a };
    let cream = 0xffe5ad;
    add(0., 0.44, 0., w, 0.88, d, 0x91402b, Shape::Box);
    add(0., 1.69, -0.125, w, 1.62, 0.55, 0x4b2a2c, Shape::Box);
    add(0., h - 0.1, 0.34, 2.34, 0.2, 1.64, cloth, Shape::Box);
    if range >= 45. {
        add(0., 1., 0.275, w, 0.24, 0.25, 0xff8817, Shape::Box);
        return;
    }
    for x in [-0.35, 0.35] {
        add(x, 1.69, 0.22, 0.1, 1.62, 0.14, 0xd69b55, Shape::Box);
    }
    for j in -3..=3 {
        add(
            j as f32 * 0.33,
            2.33,
            1.1,
            0.33,
            0.18,
            0.12,
            if j % 2 == 0 { cream } else { cloth },
            Shape::Bevel,
        );
    }
    for (y, tint) in [(1.08, 0xff9e13), (1.38, 0xeb3741), (1.68, 0xbdd244)] {
        add(0., y - 0.1, 0.28, w, 0.08, 0.24, 0xefaf61, Shape::Box);
        if range < 22. {
            for x in [-0.21, 0., 0.21] {
                add(x, y, 0.31, 0.19, 0.18, 0.18, tint, Shape::Bevel);
            }
        } else {
            add(0., y, 0.28, 0.6, 0.18, 0.22, tint, Shape::Bevel);
        }
    }
    // Citrus roundel with a jade leaf, repeated on the serving hatch.
    add(0., 2.04, 0.18, 0.32, 0.32, 0.07, 0xff8817, Shape::Bevel);
    add(0.11, 2.22, 0.18, 0.18, 0.08, 0.07, 0x67ba59, Shape::Bevel);
    add(0., 0.65, 0.391, 0.62, 0.24, 0.018, cloth, Shape::Box);
    for x in [-0.16, 0., 0.16] {
        add(x, 0.65, 0.4, 0.11, 0.11, 0.009, cream, Shape::Bevel);
    }
}

#[cfg(test)]
fn emit(eye: Pos, out: &mut Vec<Block>) {
    emit_live(&Game::default(), eye, out);
}

pub(crate) fn emit_live(g: &Game, eye: Pos, out: &mut Vec<Block>) {
    const IRON: u32 = 0x34444a;
    const GOLD: u32 = 0xffbf52;
    for f in local(eye, 110.) {
        let near = f.foot.dist(eye) < 45.;
        if near && let Some(grade) = f.lateral {
            service_lateral(f, grade, out);
        }
        if impact::wreckage(g, f, out) {
            continue;
        }
        let (w, h, d) = f.size();
        let mut add = |x, y, z, w, h, d, color| {
            out.push(Block::part(
                f.foot,
                Pos::new(x, y, z),
                Pos::new(w, h, d),
                color,
                f.yaw,
                0.,
                0.,
            ))
        };
        match f.kind {
            Tree => {
                add(0., 1.8, 0., w, h, d, 0x77533b);
                add(0., 3.55, 0., 3.1, 1.9, 3.1, 0x346347);
                if near {
                    add(0., 4.65, 0., 2.35, 1.05, 2.35, 0x609149);
                    add(0., 0.045, 0., 1.6, 0.09, 1.6, 0x805c44);
                }
            }
            Seat => {
                add(0., 0.17, 0., w - 0.22, 0.34, d - 0.14, IRON);
                add(0., 0.4, 0., w, 0.12, d, 0xbd7841);
                if near {
                    for z in [-0.21, 0., 0.21] {
                        add(0., 0.457, z, w, 0.006, 0.018, 0x613b25);
                    }
                }
            }
            CitrusStall => citrus(f, f.foot.dist(eye), out),
            Blossom => {
                add(0., 1.6, 0., w, 3.2, d, 0x603836);
                for (x, y, z, r, tint) in [
                    (-0.74, 3., 0., 2.4, 0xd95874),
                    (0.72, 3.16, 0.32, 2.24, 0xff9190),
                    (0., 3.6, -0.4, 2.2, 0xffc1ae),
                ] {
                    out.push(
                        Block::part(
                            f.foot,
                            Pos::new(x, y, z),
                            Pos::new(r, 1.2, r),
                            tint,
                            f.yaw,
                            0.,
                            0.,
                        )
                        .shaped(Shape::Bevel),
                    );
                }
            }
            Chess => {
                add(0., 0.31, 0., 0.86, 0.62, 0.86, IRON);
                add(0., 0.67, 0., w, 0.1, d, 0xba6a45);
                add(0., 0.73, 0., 0.96, 0.02, 0.96, 0xffebbe);
                // Inlaid rather than raised: the whole board is a jump top.
                if f.foot.dist(eye) < 16. {
                    for i in 0..8 {
                        for j in 0..8 {
                            if (i + j) % 2 == 0 {
                                add(
                                    (i as f32 - 3.5) * 0.12,
                                    0.739,
                                    (j as f32 - 3.5) * 0.12,
                                    0.12,
                                    0.004,
                                    0.12,
                                    0x205554,
                                );
                            }
                        }
                    }
                }
            }
            LunchLocker => {
                add(0., 0.37, 0., w, 0.74, d, IRON);
                add(0., 0.8, 0., w, 0.12, d, GOLD);
                if near {
                    for y in [0.22, 0.55] {
                        add(0., y, 0.37, 0.64, 0.28, 0.012, 0x8d9ba1);
                        add(0., y, 0.38, 0.26, 0.05, 0.016, IRON);
                    }
                }
            }
            Lantern => {
                // Cantilever the market shades off the existing solid poles.
                // Their low edge is above the lantern and clear of the walk.
                add(0., 3.45, 0.48, 3.6, 0.1, 1.8, 0x23564f);
                add(0., 3.31, 1.32, 3.6, 0.18, 0.12, 0xa23023);
                add(0., h * 0.5, 0., w, h, d, 0x672d28);
                add(0., 3.35, 0.48, 0.22, 0.18, 1.4, 0x23564f);
                add(0., 2.84, 0.91, 0.7, 0.84, 0.7, 0xd6321c);
                if near {
                    add(0., 2.84, 0.91, 0.73, 0.32, 0.73, 0xffcb6a);
                    for y in [2.46, 3.2] {
                        add(0., y, 0.91, 0.73, 0.08, 0.73, GOLD);
                    }
                }
            }
            News => {
                add(0., 1.1, 0., w, 2.2, d, 0x23564f);
                // Broad street-facing reading canopy, with the same solid kiosk.
                add(0., 2.275, 0.57, 3.2, 0.15, 2.24, 0x309699);
                if near {
                    for x in [-0.7, 0.7] {
                        add(x, 2.16, 0.98, 0.08, 0.08, 1.18, IRON);
                    }
                    for y in [0.64, 1.16, 1.68] {
                        add(0., y, 0.42, 1.36, 0.4, 0.04, 0xf6e5bb);
                        add(-0.23, y + 0.07, 0.45, 0.76, 0.08, 0.02, IRON);
                    }
                }
            }
            Sign => {
                add(0., 0.88, 0., 0.09, 1.76, 0.09, IRON);
                add(0., 1.82, 0., w, 0.56, 0.06, 0x166987);
                add(0., 1.94, 0.034, 0.22, 0.06, 0.01, 0xffefcd);
                add(0., 1.73, 0.034, 0.09, 0.24, 0.01, 0xffefcd);
            }
            Glass => {
                for x in [-0.85, 0.85] {
                    add(x, h / 2., 0., 0.1, h, d, IRON);
                }
                add(0., 1.5, 0., w, 0.1, 0.16, IRON);
                add(0., 0.86, 0., 1.6, 0.08, 0.09, GOLD);
                out.push(
                    Block::part(
                        f.foot,
                        Pos::new(0., 0.77, 0.),
                        Pos::new(1.6, 1.36, 0.055),
                        0x89cdd6,
                        f.yaw,
                        0.,
                        0.,
                    )
                    .shaped(Shape::Glass),
                );
            }
            Fence => {
                for x in [-0.84, 0.84] {
                    add(x, h / 2., 0., 0.12, h, d, IRON);
                }
                for y in [0.22, 0.8] {
                    add(0., y, 0., w, 0.12, 0.14, 0xc37a44);
                }
                if near {
                    for i in -3..=3 {
                        add(i as f32 * 0.22, 0.51, 0., 0.07, 0.58, 0.06, IRON);
                    }
                }
            }
            Rack | CraneGuard => {
                let guard = f.kind == CraneGuard;
                add(
                    0.,
                    h - 0.08,
                    0.,
                    w,
                    0.16,
                    d,
                    if guard { GOLD } else { IRON },
                );
                for x in [-0.79, 0.79] {
                    add(x, h * 0.5, 0., 0.18, h, d, IRON);
                }
                if near {
                    for x in [-0.4, 0., 0.4] {
                        if guard {
                            add(x, h - 0.08, 0., 0.16, 0.17, d + 0.02, IRON);
                        } else {
                            add(x, h * 0.5, 0., 0.07, h, 0.1, IRON);
                        }
                    }
                }
            }
            Washroom => {
                // Recess the door so even its pull stays inside the surveyed face.
                add(0.06, h / 2., 0., w - 0.12, h, d, 0x497e80);
                for z in [-0.725, 0.725] {
                    add(-0.42, h / 2., z, 0.12, h, 0.35, 0x497e80);
                }
                add(-0.42, 2.29, 0., 0.12, 0.42, 1.1, 0x497e80);
                add(-0.37, 1.04, 0., 0.04, 2.08, 1.1, 0xdbe7de);
                add(-0.43, 1., 0.39, 0.1, 0.07, 0.21, IRON);
                for z in [-0.16, 0.16] {
                    add(-0.41, 1.65, z, 0.05, 0.23, 0.15, IRON);
                    add(-0.41, 1.85, z, 0.05, 0.11, 0.11, IRON);
                }
            }
            TokenBooth => {
                add(0., 0.5, 0., w, 1., d, 0xa74632);
                add(0.2, 1.6, 0., 0.48, 1.2, d, IRON);
                add(-0.06, 1.4, 0., 0.06, 0.1, 0.44, GOLD);
                for j in -2..=2 {
                    add(
                        0.,
                        2.2,
                        j as f32 * 0.32,
                        w,
                        0.2,
                        0.32,
                        if j % 2 == 0 { GOLD } else { 0xffefcd },
                    );
                }
            }
            RingCourt => {
                add(0., 0.34, 0., w, 0.68, d, 0x287169);
                add(0.38, 1.14, 0., 0.12, 0.92, d, IRON);
                for z in [-0.75, 0., 0.75] {
                    add(0., 0.88, z, 0.09, 0.4, 0.09, GOLD);
                    add(0., 1.1, z, 0.16, 0.1, 0.16, 0xffefcd);
                }
            }
            Fountain => {
                add(0., 0.30, 0., 0.54, 0.60, 0.54, 0x537476);
                add(0., 0.66, 0., w, 0.12, d, 0xbabbb1);
                add(0., 0.73, 0.04, 0.59, 0.02, 0.48, 0x459dac);
                add(0., 0.74, -0.29, 0.13, 0.04, 0.14, IRON);
            }
            Hydrant => {
                add(0., 0.43, 0., 0.24, 0.86, 0.24, 0xb34232);
                add(0., 0.91, 0., w, 0.10, d, GOLD);
                add(0., 0.56, 0., w, 0.16, 0.18, IRON);
                add(0., 0.06, 0., w, 0.12, d, IRON);
            }
            Cabinet => {
                add(0., 0.40, 0., w, 0.80, d, 0x637976);
                add(0., 0.83, 0., w, 0.06, d, IRON);
                if near {
                    add(0., 0.41, 0.37, 0.02, 0.76, 0.01, IRON);
                    for y in [0.18, 0.24, 0.30] {
                        add(-0.18, y, 0.37, 0.24, 0.024, 0.01, IRON);
                    }
                }
            }
            Post | BinBox => {
                add(0., h * 0.5, 0., w, h, d, IRON);
                add(
                    0.,
                    h - 0.15,
                    0.,
                    w + 0.01,
                    0.12,
                    d + 0.01,
                    if f.kind == Post { GOLD } else { 0x198677 },
                );
            }
            Flowers => {
                add(0., 0.23, 0., w, 0.46, d, 0xb37451);
                add(0., 0.58, 0., 0.75, 0.24, 0.75, 0x608733);
                if near {
                    add(0., 0.72, 0., 0.49, 0.08, 0.49, GOLD);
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
        assert!(contact(f.foot, 0).is_none(), "{:?}", f.foot);
        assert_eq!(top(f.foot), Some(f.foot.y + f.size().1));
        let (w, _, d) = f.size();
        for x in [-w / 2., w / 2.] {
            for z in [-d / 2., d / 2.] {
                let q = Pos::new(x, 0., z).rotated(f.yaw, 0., 0.);
                assert!(
                    road_distance(f.foot.x + q.x, f.foot.z + q.z) > 8.7,
                    "{:?}",
                    f.foot
                );
            }
        }
    }
    println!("{count} surveyed street fixtures");
    assert!(count > 500);
    for kind in [Lantern, CraneGuard, News, Rack, Seat, Sign, Glass, Fence] {
        assert!(
            STRIP.values().flatten().any(|f| f.kind == kind),
            "missing {kind:?}"
        );
    }
    // Preserve the paper, cycle dock and bench approach on the promenade.
    for z in [29., 34., 48., 61.] {
        let p = Pos::new(8.5, height(8.5, z), z);
        assert!(top(p).is_none() && contact(p, 0).is_some());
    }
    assert!(local(Pos::new(-1800., 120., -3450.), 100.).next().is_none());
}

#[cfg(test)]
#[test]
fn bakery_reading_ledge_jump_and_leave() {
    let mut player = crate::model::Player {
        pos: Pos::new(19., height(19., 9.5), 9.5),
        ..Default::default()
    };
    for t in 0..40 {
        // A jump carries momentum until landing, even on key release.
        motion(&mut player, 0., if t < 26 { 0.057 } else { 0. }, t == 0, t);
    }
    assert!(player.perched);
    assert!((player.pos.y - height(19., 11.) - 0.46).abs() < 0.01);
    for t in 40..65 {
        motion(&mut player, 0., -0.08, false, t);
    }
    assert!(!player.perched && !player.gait.airborne && player.pos.z < 10.);
}

#[cfg(test)]
fn plaza_press(g: &mut Game, i: usize, expected: &str) {
    use crate::city::{street_prompt, street_ride};
    let prompt = street_prompt(g, i).unwrap();
    assert!(
        prompt.contains(expected),
        "{prompt} at {:?}",
        g.players[i].pos
    );
    assert!(street_ride(
        g,
        i,
        crate::model::Input {
            action: 'e',
            ..Default::default()
        }
    ));
}

#[test]
fn curb_market_and_quay_walk_buy_and_leave() {
    for (kind, label, price, gain) in [
        (CitrusStall, "market oranges", 3, 12),
        (LunchLocker, "shift lunch", 8, 40),
    ] {
        let f = STRIP.values().flatten().find(|f| f.kind == kind).unwrap();
        let at = |z| {
            let d = Pos::new(0., 0., z).rotated(f.yaw, 0., 0.);
            let (x, z) = (f.foot.x + d.x, f.foot.z + d.z);
            Pos::new(x, height(x, z), z)
        };
        let start = at(1.9);
        let face = at(1.1);
        let step = |p: Pos, q: Pos| walk(p, q.x - p.x, q.z - p.z, 0);
        let pos = step(start, face);
        assert!(pos.dist(face) < 0.002 && counter(start).is_none());
        assert!(counter(at(-1.1)).is_none() && counter(f.foot).is_none());
        assert!(
            counter(Pos {
                y: pos.y + 4.,
                ..pos
            })
            .is_none()
        );
        let mut g = Game::default();
        g.players.push(crate::model::Player {
            pos,
            hp: 55,
            cash: price,
            ..Default::default()
        });
        plaza_press(&mut g, 0, label);
        plaza_press(&mut g, 0, "need $");
        assert_eq!((g.players[0].cash, g.players[0].hp), (0, 55 + gain));
        assert!(g.changes.is_empty());
        assert!(step(g.players[0].pos, start).dist(start) < 0.002);
    }
}

#[test]
fn curb_market_and_exchange_canopies_keep_the_street_face_open() {
    for (kind, width, y) in [(Lantern, 3.6, 3.45), (News, 3.2, 2.275)] {
        let f = STRIP.values().flatten().find(|f| f.kind == kind).unwrap();
        let mut scene = Vec::new();
        emit(f.foot, &mut scene);
        let roof = scene
            .iter()
            .find(|b| {
                b.pos.dist(f.foot) < 1.
                    && b.size.x == width
                    && (b.pos.y - f.foot.y - y).abs() < 0.001
            })
            .unwrap();
        assert_eq!(roof.yaw, f.yaw);
        assert!(roof.pos.y - roof.size.y / 2. > f.foot.y + 2.1);
        for x in [-0.9, 0., 0.9] {
            let d = Pos::new(x, 0., 1.1).rotated(f.yaw, 0., 0.);
            let p = Pos::new(f.foot.x + d.x, f.foot.y, f.foot.z + d.z);
            assert!(top(p).is_none());
        }
    }
}

#[test]
fn plaza_fair_walk_wash_buy_sit_throw_and_exit() {
    let mut g = Game {
        tick: (720 - 350) * 450,
        ..Default::default()
    };
    let at = |z| Pos::new(8.5, height(8.5, z), z);
    g.players.push(crate::model::Player {
        pos: at(29.),
        cash: 2,
        hp: 80,
        score: 0,
        ..Default::default()
    });
    let go = |g: &mut Game, z| {
        let p = &mut g.players[0].pos;
        *p = walk(*p, 0., z - p.z, g.tick);
        assert!(
            p.dist(at(z)) < 0.002 && (p.y - at(z).y).abs() < 0.002,
            "{p:?}"
        );
    };
    plaza_press(&mut g, 0, "Meridian Post");
    go(&mut g, 32.);
    plaza_press(&mut g, 0, "use public toilet");
    plaza_press(&mut g, 0, "cleaning");
    assert_eq!(g.players[0].hp, 85);
    go(&mut g, 37.);
    plaza_press(&mut g, 0, "fair kiosk");
    plaza_press(&mut g, 0, "Ring in hand");
    assert_eq!(g.players[0].cash, 1);
    go(&mut g, 48.);
    plaza_press(&mut g, 0, "E sit");
    assert!((g.players[0].pos.y - height(9.6, 48.) - 0.44).abs() < 0.002);
    plaza_press(&mut g, 0, "stand up");
    assert!(g.players[0].pos.dist(at(48.)) < 0.002);
    go(&mut g, 56.);
    plaza_press(&mut g, 0, "E toss");
    plaza_press(&mut g, 0, "buy a ring");
    assert_eq!(g.players[0].score, 1);
    go(&mut g, 61.);
    go(&mut g, 37.);
    plaza_press(&mut g, 0, "fair kiosk");
    g.tick += 45;
    go(&mut g, 56.);
    plaza_press(&mut g, 0, "E toss");
    assert!(g.players[0].msg.contains("Miss"));
    assert_eq!(g.players[0].score, 1);
    go(&mut g, 29.);
}

#[test]
fn washroom_door_clears_the_full_public_walk() {
    let p = Pos::new(8.5, height(8.5, 32.), 32.);
    let f = counter(p).unwrap();
    let mut scene = Vec::new();
    emit(p, &mut scene);
    let face = f.foot.x - f.size().0 / 2.;
    let mut parts = 0;
    for b in scene.iter().filter(|b| b.pos.dist(f.foot) < 1.) {
        assert!(b.pos.x - b.size.x / 2. >= face - 0.001, "{:?}", b.pos);
        parts += 1;
    }
    assert!(parts >= 7);
    let start = Pos::new(face - R - 0.01, p.y, 31.);
    let end = walk(start, 0., 2., (720 - 350) * 450);
    assert!(end.dist(Pos::new(start.x, p.y, 33.)) < 0.002);
    assert!(walk(p, 1., 0., 0).x < face);
}

#[test]
fn plaza_fair_solids_faces_and_refusals() {
    let mut g = Game {
        tick: (720 - 350) * 450 - 1,
        ..Default::default()
    };
    let at = |x, z| Pos::new(x, height(x, z), z);
    for z in [32., 37., 56.] {
        let stop = walk(at(8.5, z), 2., 0., g.tick);
        assert!(stop.x > 8.6 && stop.x < 9.4, "{stop:?}");
        assert!(counter(stop).is_some());
        assert!(counter(at(11.5, z)).is_none());
        assert!(
            counter(Pos {
                y: stop.y + 1.,
                ..stop
            })
            .is_none()
        );
    }
    for cash in [1, 0] {
        g.players.push(crate::model::Player {
            pos: at(8.5, 37.),
            cash,
            ..Default::default()
        });
    }
    plaza_press(&mut g, 0, "open 12:00");
    assert_eq!(g.players[0].cash, 1);
    g.tick += 1;
    plaza_press(&mut g, 1, "need $1");
    plaza_press(&mut g, 0, "fair kiosk");
    for p in &mut g.players {
        p.pos = walk(p.pos, 0., 19., g.tick);
    }
    plaza_press(&mut g, 1, "buy a ring");
    g.tick = (1080 - 350) * 450;
    plaza_press(&mut g, 0, "open 12:00");
    g.tick += 1080 * 450;
    plaza_press(&mut g, 0, "E toss");
    assert_eq!(g.players[0].cash, 0);
}

#[test]
fn curb_incident_paper_racks_and_bench_round_trip() {
    use crate::city::{street_prompt, street_ride};
    use crate::model::{Input, Player};

    let at = |z| Pos::new(8.5, height(8.5, z), z);
    let mut g = Game::default();
    g.players.push(Player {
        pos: at(29.),
        ..Default::default()
    });
    let press = |g: &mut Game| {
        assert!(street_ride(
            g,
            0,
            Input {
                action: 'e',
                ..Default::default()
            }
        ));
    };
    press(&mut g);
    assert!(g.players[0].msg.contains("Morning edition"));
    g.changes.insert("service/street/incident".into(), 120);
    g.changes.insert("service/street/site".into(), 40);
    press(&mut g);
    assert!(g.players[0].msg.contains("emergency access"));
    for z in [34., 48., 61., 48., 34., 29.] {
        let p = &mut g.players[0];
        p.pos = walk(p.pos, 0., z - p.pos.z, g.tick);
        assert!(p.pos.dist(at(z)) < 0.002 && (p.pos.y - at(z).y).abs() < 0.002);
        let prompt = street_prompt(&g, 0).unwrap();
        if z == 48. {
            assert_eq!(prompt, "E sit");
            press(&mut g);
            assert_eq!(street_prompt(&g, 0).as_deref(), Some("E stand up"));
            press(&mut g);
            assert!(g.players[0].pos.dist(at(z)) < 0.002);
        } else if z == 29. {
            assert!(prompt.contains("Meridian Post"));
        } else {
            assert!(prompt.contains("rent bike"));
        }
    }
    // Same controller, but aimed through the solid bench instead of past it.
    assert!(walk(at(48.), 1.5, 0., g.tick).x < 9.6);
}

#[test]
fn curb_lantern_shelter_and_jade_rack_clearance() {
    let stop = crate::buses::lantern();
    let mut g = Game::default();
    g.players.push(crate::model::Player {
        pos: stop,
        ..Default::default()
    });
    let mut scene = Vec::new();
    crate::buses::blocks(&g, 0, &mut scene);
    let pad = scene
        .iter()
        .find(|b| b.color == 0xbdb6a1 && b.pos.dist(stop) < 0.81)
        .unwrap();
    // Follow the actual shelter heading, not an axis-aligned bounding box.
    for side in [-0.6, 0., 0.6] {
        let d = Pos::new(side, 0., -3.).rotated(pad.yaw, 0., 0.);
        let step = Pos::new(0., 0., 3.).rotated(pad.yaw, 0., 0.);
        for (x, z, dx, dz) in [
            (stop.x + d.x, stop.z + d.z, step.x, step.z),
            (31., 72. + side, 6., 0.),
            (8. + side, 27., 0., 37.),
            (-8. + side, 19., 0., 45.),
        ] {
            let start = Pos::new(x, height(x, z), z);
            let end = walk(start, dx, dz, 0);
            assert!(end.dist(Pos::new(x + dx, 0., z + dz)) < 0.002, "{end:?}");
            assert!(walk(end, -dx, -dz, 0).dist(start) < 0.002);
        }
    }
}

// Test the street layer separately from the passenger camera, boarding
// prompts and timetable. Use the surveyed exit, not the nominal stop stake.
#[cfg(feature = "client")]
#[test]
fn curb_jade_and_east_market_walks_clear_both_ways() {
    let at = walks::surface_point;
    let salt = crate::buses::atlas::stop(at(25., 87.6));
    let routes: &[&[Pos]] = &[
        &[crate::buses::lantern(), at(-135., 112.), at(-135., 139.)],
        &[salt, at(7.6, 87.6), at(7.6, 15.), at(24., 15.)],
        &[
            crate::places::market_entrance(),
            at(480., 16.),
            at(480., 6.),
        ],
    ];
    for route in routes {
        for pair in route.windows(2) {
            for (a, b) in [(pair[0], pair[1]), (pair[1], pair[0])] {
                let end = walk(a, b.x - a.x, b.z - a.z, 0);
                assert!(
                    end.dist(b) < 0.01 && (end.y - b.y).abs() < 0.01,
                    "{a:?} to {b:?} stopped at {end:?}"
                );
            }
        }
    }
}

#[test]
fn service_covers_follow_grade_and_keep_the_old_solid_envelopes() {
    for (kind, former) in [(Hydrant, Post), (Cabinet, BinBox), (Fountain, Flowers)] {
        let mut checked = 0;
        for f in STRIP.values().flatten().filter(|f| f.kind == kind) {
            let original = Fixture { kind: former, ..*f };
            assert_eq!(f.size(), original.size());
            let Some(grade) = f.lateral else { continue };
            let mut parts = Vec::new();
            service_lateral(f, grade, &mut parts);
            assert_eq!(parts.len(), 2);
            let end = |b: Block, side: f32| {
                let step = Pos::new(0., 0., side * b.size.z / 2.).rotated(b.yaw, b.pitch, 0.);
                Pos::new(b.pos.x + step.x, b.pos.y + step.y, b.pos.z + step.z)
            };
            let a = end(parts[0], 1.);
            let b = end(parts[1], -1.);
            assert!(a.dist(b) < 0.002 && (a.y - b.y).abs() < 0.002);
            let lid = end(parts[1], 1.);
            assert!((lid.y - height(lid.x, lid.z)).abs() < 0.04);
            assert!(top(lid).is_none());
            checked += 1;
        }
        assert!(checked > 0, "missing {kind:?} service");
    }
}

#[test]
fn public_fountain_serves_the_walk_without_charging_or_overhealing() {
    let f = STRIP
        .values()
        .flatten()
        .find(|f| f.kind == Fountain && f.lateral.is_some())
        .unwrap();
    let at = |z| {
        let d = Pos::new(0., 0., z).rotated(f.yaw, 0., 0.);
        walks::surface_point(f.foot.x + d.x, f.foot.z + d.z)
    };
    let mut g = Game::default();
    g.players.push(crate::model::Player {
        pos: at(1.1),
        hp: 53,
        cash: 0,
        ..Default::default()
    });
    assert!(plaza_prompt(&g, 0).unwrap().contains("drink water"));
    assert!(plaza_use(&mut g, 0));
    assert_eq!((g.players[0].cash, g.players[0].hp), (0, 60));
    assert!(plaza_prompt(&g, 0).unwrap().contains("already refreshed"));
    g.players[0].hp = 90;
    assert!(plaza_use(&mut g, 0));
    assert_eq!(g.players[0].hp, 90);
    for p in [
        at(-1.1),
        Pos {
            y: f.foot.y + 3.,
            ..at(1.1)
        },
    ] {
        g.players[0].pos = p;
        assert!(!plaza_use(&mut g, 0));
    }
}

#[test]
fn citrus_stock_lods_preserve_the_solid_and_serving_side() {
    let f = STRIP
        .values()
        .flatten()
        .find(|f| f.kind == CitrusStall)
        .unwrap();
    let (w, h, d) = f.size();
    for (range, limit) in [(0., 31), (30., 25), (65., 4)] {
        let mut parts = Vec::new();
        citrus(f, range, &mut parts);
        assert!(!parts.is_empty() && parts.len() <= limit);
        let mut roof = 0_f32;
        for part in parts {
            let q = f.local_point(part.pos);
            roof = roof.max(q.y + part.size.y / 2.);
            if q.y - part.size.y / 2. < 2.2 {
                assert!(q.x.abs() + part.size.x / 2. <= w / 2. + 0.01);
                assert!(q.z.abs() + part.size.z / 2. <= d / 2. + 0.01);
            }
        }
        assert!((roof - h).abs() < 0.001);
        assert_eq!(top(f.foot), Some(f.foot.y + h));
    }
}
