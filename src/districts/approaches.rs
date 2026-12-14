//! Inlays follow existing ground. They never supply a floor, cut a curb or
//! advertise a walk beyond the part we have actually traversed.
use super::*;
use world::urban::{self, Use};

fn inlay(at: Pos, yaw: f32, w: f32, depth: f32, color: u32) -> Block {
    Block::part(
        at,
        Pos::new(0., 0.009, 0.),
        Pos::new(w, 0.008, depth),
        color,
        yaw,
        0.,
        0.,
    )
}

// Standalone terraces have no house threshold to grant access. Check the
// real player walk in from a roadside landing; never bridge a ditch with art.
// None: blocked. Some(false): field-side access only. Some(true): direct landing.
pub(super) fn walk_in(site: Site) -> Option<bool> {
    let mut last = site.point(0., 3.);
    for i in 7..=34 {
        let next = site.point(0., i as f32 * 0.5);
        if (next.y - last.y).abs() > 0.095 || world::solid(next) || transit::trench(next.x, next.z)
        {
            return None;
        }
        let reached = world::walk(last, next.x - last.x, next.z - last.z, 0);
        if reached.dist(next) > 0.015 || (reached.y - next.y).abs() > 0.03 {
            return None;
        }
        last = reached;
        match urban::ground(next.x, next.z).usage {
            Use::Sidewalk | Use::Shoulder | Use::Drop => return Some(true),
            Use::Ditch if i > 13 => return Some(false),
            Use::Road | Use::Curb | Use::RailCut | Use::ChannelBed | Use::Ditch | Use::Building => {
                return None;
            }
            _ => (),
        }
    }
    None
}

// Survey once, not per viewport. Keep the 1.8 m throat open; end the pair
// together if either side meets a cycle track, street or cut.
static APRONS: LazyLock<Vec<(Kind, Vec<Block>)>> = LazyLock::new(|| {
    SITES
        .iter()
        .map(|&site| {
            let mut marks = Vec::new();
            let mut last = site.point(0., 0.75);
            for row in 1..=18 {
                let d = row as f32;
                let next = site.point(0., d);
                let reached = world::walk(last, next.x - last.x, next.z - last.z, 0);
                if reached.dist(next) > 0.02 || (reached.y - next.y).abs() > 0.03 {
                    break;
                }
                last = reached;
                if ![-1.2, 0., 1.2].into_iter().all(|x| {
                    let p = site.point(x, d);
                    let usage = urban::ground(p.x, p.z).usage;
                    (matches!(usage, Use::Field | Use::Vacant)
                        && matches!(site.kind, Marble | Italy | Garden)
                        || matches!(
                            usage,
                            Use::Threshold
                                | Use::Approach
                                | Use::Forecourt
                                | Use::Passage
                                | Use::Campus
                                | Use::Works
                                | Use::Garden
                                | Use::Service
                        ))
                        && (p.y - next.y).abs() < 0.08
                        && !world::solid(p)
                }) {
                    break;
                }
                for side in [-1., 1.] {
                    let (width, depth, color) = match site.kind {
                        Rise => (0.43, 0.87, if row % 2 == 0 { 0x457686 } else { 0xd7b881 }),
                        Guild => (
                            0.49,
                            if (row + i32::from(side > 0.)) % 3 == 0 {
                                0.62
                            } else {
                                0.85
                            },
                            0x897765,
                        ),
                        Works => (0.2, 0.61, 0xe2a349),
                        Exchange => (0.09, 0.99, 0x43515b),
                        Campus => (0.32, 0.8, 0x995642),
                        Divide | Workshop | Garden if row % 3 != 1 => continue,
                        _ => (0.18, 0.5, site.paint),
                    };
                    marks.push(inlay(
                        site.point(side * 1.2, d),
                        site.yaw,
                        width,
                        depth,
                        color,
                    ));
                }
            }
            (site.kind, marks)
        })
        .collect()
});

pub(super) fn apron(site: Site, out: &mut Vec<Block>) {
    if let Some((_, marks)) = APRONS.iter().find(|(kind, _)| *kind == site.kind) {
        out.extend_from_slice(marks);
    }
}

// Discrete strips of cultivation and quarry spoil, never a continuous
// country pavement. Pick only bare field beyond the ditch and shoulder.
static PLOTS: LazyLock<Vec<(Pos, Vec<Block>)>> = LazyLock::new(|| {
    let mut plots = Vec::new();
    for (name, route) in world::road_routes() {
        let quarry = match name {
            "Old Mine Lane" | "Slate Gorge" => true,
            "Vineyard Run" | "Quarry Lane" | "Cedar Glen" => false,
            _ => continue,
        };
        let mut previous = None::<Pos>;
        for pair in route.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if previous.is_some_and(|p| p.dist(a) < 180.) || a.dist(b) < 0.01 {
                continue;
            }
            previous = Some(a);
            let yaw = (a.x - b.x).atan2(a.z - b.z) + FRAC_PI_2;
            let (sin, cos) = yaw.sin_cos();
            let sample = |x: f32, d: f32| ground(a.x + cos * x - sin * d, a.z - sin * x - cos * d);
            let side = if plots.len() % 2 == 0 { 1. } else { -1. };
            let mut rows = Vec::new();
            for j in 0..if quarry { 3 } else { 6 } {
                let d = side * (16. + j as f32 * 1.65);
                let mut strip = Vec::new();
                for i in -8..=8 {
                    let p = sample(i as f32, d);
                    if urban::ground(p.x, p.z).usage != Use::Field
                        || world::road_distance(p.x, p.z) < 12.
                        || world::solid(p)
                    {
                        break;
                    }
                    let ends = [sample(i as f32 - 0.5, d), sample(i as f32 + 0.5, d)];
                    let rise = ends[1].y - ends[0].y;
                    if rise.abs() > 0.24 || (ends[0].y + ends[1].y - 2. * p.y).abs() > 0.04 {
                        break;
                    }
                    let mut ridge = inlay(
                        p,
                        yaw,
                        1_f32.hypot(rise),
                        if quarry { 0.93 } else { 0.49 },
                        if quarry {
                            0x948670
                        } else if j % 2 == 0 {
                            0x687834
                        } else {
                            0x85713f
                        },
                    );
                    ridge.roll = rise.atan();
                    ridge.size.y = 0.09;
                    strip.push(ridge);
                }
                if strip.len() == 17 {
                    rows.extend(strip);
                }
            }
            if rows.len() >= 34 {
                plots.push((sample(0., side * 20.), rows));
            }
        }
    }
    plots
});

#[cfg(test)]
#[test]
fn country_rows_stay_on_fields_in_the_live_scene() {
    let mut kinds = [false; 2];
    for (center, rows) in PLOTS.iter() {
        let kind = usize::from(rows[0].color == 0x948670);
        if !kinds[kind] {
            let g = Game {
                players: vec![crate::model::Player {
                    pos: *center,
                    ..Default::default()
                }],
                ..Default::default()
            };
            let frame = crate::scene::blocks(&g, 0);
            assert!(
                frame
                    .iter()
                    .any(|b| b.pos == rows[0].pos && b.color == rows[0].color)
            );
            kinds[kind] = true;
        }
        for b in rows {
            assert_eq!(urban::ground(b.pos.x, b.pos.z).usage, Use::Field);
            assert!(world::road_distance(b.pos.x, b.pos.z) >= 12.);
            assert!(!transit::trench(b.pos.x, b.pos.z));
        }
    }
    assert_eq!(kinds, [true, true]);
    let mut out = Vec::new();
    country(crate::places::bakery(), &mut out);
    assert!(out.is_empty());
}

pub(super) fn country(eye: Pos, out: &mut Vec<Block>) {
    if eye.x.hypot(eye.z) < 420. {
        return;
    }
    for (center, rows) in PLOTS.iter() {
        if center.dist(eye) < 92. && (eye.y - center.y).abs() < 55. {
            out.extend_from_slice(rows);
        }
    }
}
