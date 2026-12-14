//! Furnishing strip outside the carriageway. One survey for drawing, walking and jumps.
use super::*;
use Kind::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Tree,
    BinBox,
    Post,
    Flowers,
    Seat,
    Lantern,
    CraneGuard,
    News,
    Rack,
}
struct Fixture {
    foot: Pos,
    kind: Kind,
    yaw: f32,
}
impl Fixture {
    // Full local dimensions of the solid base. Crowns and lamp arms overhang above head height.
    fn size(&self) -> (f32, f32, f32) {
        match self.kind {
            Tree => (0.42, 3.6, 0.42),
            BinBox => (0.74, 0.86, 0.74),
            Post => (0.34, 0.96, 0.34),
            Flowers => (0.8, 0.76, 0.8),
            Seat => (2.4, 0.46, 0.84),
            Lantern => (0.32, 3.5, 0.32),
            CraneGuard => (1.8, 0.94, 0.44),
            News => (1.6, 2.35, 0.84),
            Rack => (1.8, 0.82, 0.45),
        }
    }
    fn hits(&self, p: Pos) -> bool {
        let (w, _, d) = self.size();
        let q = Pos::new(p.x - self.foot.x, 0., p.z - self.foot.z).unrotated(self.yaw, 0., 0.);
        q.x.abs() < w * 0.5 + R && q.z.abs() < d * 0.5 + R
    }
}

// Different rhythms as well as silhouettes. Keep workshop gates low and open.
fn rhythm(name: &str, p: Pos) -> (&'static [Kind], f32) {
    match name {
        "Silk Exchange" | "Tea House Lane" | "Chinatown Gate" | "East Market" => {
            (&[Lantern, Flowers, Seat, Lantern, Post], 4.4)
        }
        "Copper Quay" | "Railcut Road" => (&[CraneGuard, Post, Post, BinBox], 6.),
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
    ] {
        strip.entry(bin(x, z)).or_default().push(Fixture {
            foot: Pos::new(x, height(x, z), z),
            kind,
            yaw: 0.,
        });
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
                    let kind = kinds[(index + usize::from(side > 0.)) % kinds.len()];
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
                    strip.entry(bin(x, z)).or_default().push(Fixture {
                        foot: p,
                        kind,
                        yaw: (-side * dz).atan2(side * dx),
                    });
                }
            }
            chain += length;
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
    local(p, 1.8)
        .find(|f| f.hits(p))
        .map(|f| f.foot.y + f.size().1)
}

// Sales hatch faces the street. Don't sell through the back wall, from
// another level, or in place of the driver's entry action.
pub(in crate::world) fn newsstand(p: Pos) -> bool {
    local(p, 2.).any(|f| {
        if f.kind != News || (p.y - f.foot.y).abs() > 0.35 {
            return false;
        }
        let q = Pos::new(p.x - f.foot.x, 0., p.z - f.foot.z).unrotated(f.yaw, 0., 0.);
        q.x.abs() < 0.88 && (0.73..1.65).contains(&q.z)
    })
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
    assert!(!newsstand(at(-1.1)));
    assert!(!newsstand(Pos {
        y: f.foot.y + 4.,
        ..at(1.1)
    }));
}

pub(in crate::world) fn emit(eye: Pos, out: &mut Vec<Block>) {
    const IRON: u32 = 0x34444a;
    const GOLD: u32 = 0xffbf52;
    for f in local(eye, 110.) {
        let near = f.foot.dist(eye) < 45.;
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
            Lantern => {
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
                add(0., 2.275, 0.15, 2., 0.15, 1.24, 0x309699);
                if near {
                    for y in [0.64, 1.16, 1.68] {
                        add(0., y, 0.42, 1.36, 0.4, 0.04, 0xf6e5bb);
                        add(-0.23, y + 0.07, 0.45, 0.76, 0.08, 0.02, IRON);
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
    for kind in [Lantern, CraneGuard, News, Rack, Seat] {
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
