//! K03: canonical blind sheets. Archive the directory (including the key)
//! between revisions. Give reviewers only the images and numbered ANSI frames.
use super::*;
use crate::{env, transit};
use std::{f32::consts::PI, fmt::Write, fs};

mod costs;

// Train zero is eastbound out of Salt at this phase. Repeat its 40-leg
// circuit, avoiding signal holds so even the window view matches exactly.
const CASES: [(&str, u64); 5] = [
    ("day", 145000),
    ("peak", 73000),
    ("rain", 793000),
    ("night", 433000),
    ("wet-night", 1801000),
];
const SIZES: [(u16, u16); 3] = [(80, 24), (120, 40), (200, 64)];

#[derive(Clone, Copy)]
struct Shot {
    name: &'static str,
    pos: Pos,
    yaw: f32,
    pitch: f32,
    train: Option<usize>,
}

fn shots(tick: u64) -> [Shot; 12] {
    let street = |name, x, z, yaw, pitch| Shot {
        name,
        pos: Pos::new(x, world::height(x, z), z),
        yaw,
        pitch,
        train: None,
    };
    let front = |i: usize| {
        let (name, c, yaw, _, depth) = world::landmarks()[i];
        let (s, k) = yaw.sin_cos();
        let d = depth * 0.5 + 9.;
        street(name, c.x - s * d, c.z - k * d, yaw, 0.15)
    };
    let mut roof = street("market roof", 504., 19., PI, -0.12);
    roof.pos.y = world::roof(roof.pos).expect("market");
    let mut deck = street("deck", -8., 120., PI / 2., 0.);
    deck.pos.y = world::drive_height(-8., 120., deck.pos.y + 5.);
    let mut far = street("1 km west", -1000., 0., PI / 2., 0.1);
    far.pos.y += 85.; // elevated sightline, not a walkable viewpoint
    [
        street("bakery exit", 24., 16., -1.95, 0.),
        front(1),
        street("Meridian approach", 0., 108., 0., 0.14),
        street("country South Divide", -1800., -3450., 1.2, 0.),
        street("Salt Exchange", 0., 13., PI, 0.),
        front(3),
        deck,
        street("underpass", 0., 119., 0., 0.38),
        roof,
        street("Jade curb", 25., 87.6, -1.9, 0.),
        far,
        Shot {
            name: "Ridge window",
            pos: transit::passenger(tick, 0, 3., 0.),
            yaw: 0.,
            pitch: 0.,
            train: Some(0),
        },
    ]
}

fn fixture(tick: u64, shot: Shot, seats: usize) -> Game {
    let mut g = crate::fresh(seats);
    g.tick = tick;
    for (i, p) in g.players.iter_mut().enumerate() {
        p.pos = shot.pos;
        p.train = shot.train;
        p.yaw = shot.yaw;
        if i == 1 {
            p.yaw += PI;
            p.pos.x += 0.85 * shot.yaw.cos();
            p.pos.z -= 0.85 * shot.yaw.sin();
        }
    }
    g
}

// As in client::viewport, all three reference sizes split horizontally
// across the width. Omit HUD and map on both seats.
fn paint(cx: &mut PaintCx<'_, '_>, area: Rect, g: &Game, pitch: f32, glyph: bool) {
    let width = area.width / g.players.len() as u16;
    for seat in 0..g.players.len() {
        let r = Rect::new(seat as u16 * width, 0, width, area.height);
        render::draw_look(
            cx,
            r,
            g,
            seat,
            glyph,
            true,
            Look {
                pitch,
                ..Look::default()
            },
        );
    }
}

fn ansi(buf: &Buffer, area: Rect) -> String {
    let mut text = String::new();
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = buf.get(Point::new(x, y)).unwrap();
            let bg = cell.style.bg.unwrap().rgb().unwrap();
            let fg = cell.style.fg.and_then(|c| c.rgb()).unwrap_or(bg);
            write!(
                text,
                "\x1b[38;2;{};{};{};48;2;{};{};{}m{}",
                fg.r,
                fg.g,
                fg.b,
                bg.r,
                bg.g,
                bg.b,
                cell.symbol.as_str()
            )
            .unwrap();
        }
        text.push_str("\x1b[0m\n");
    }
    text
}

#[test]
fn matched_cameras_and_weather_controls() {
    let reference = shots(CASES[0].1);
    for (case, tick) in CASES {
        for (s, base) in shots(tick).iter().zip(reference) {
            assert_eq!(s.pos, base.pos, "{} {case}", s.name);
            if s.train.is_some() {
                assert!(s.pos.dist(transit::passenger(tick - 1, 0, 3., 0.)) > 0.1);
            }
        }
        assert_eq!(
            env::rain_at(tick, 0., 0.),
            matches!(case, "rain" | "wet-night")
        );
        assert_eq!(env::light(tick) < 0.2, case.ends_with("night"));
    }
    assert!(reference[6].pos.y - reference[7].pos.y > 4.);
}

#[test]
#[ignore = "street-level integration review: portals, layered freight, service and pedestrians"]
fn regional_sheets() {
    let area = Rect::new(0, 0, 160, 56);
    let views = [
        (4644., 390., PI / 2., 0., 120),
        (4694., 390., PI / 2., 0., 200),
        (4680., 414., PI / 2., 7.2, 160),
        (4680., 78., 0., 0., 200),
        (4680., 100., PI / 2., 5.8, 180),
        (4772., 185., 0., 0., 150),
        (24., 12., 0., 0., 10784),
        (104., 12., 0., 0., 9024),
        (2., 26., 0., 0., 13590),
    ];
    sheet("regional", area, 3, 3, |i, cx| {
        let (x, z, yaw, y, tick) = views[i];
        let mut g = crate::fresh(1);
        g.tick = tick - 120;
        for _ in 0..120 {
            crate::advance(&mut g, &[]);
        }
        g.players[0].pos = Pos::new(x, y, z);
        g.players[0].yaw = yaw;
        paint(cx, area, &g, 0., false);
    });
}

#[test]
#[ignore = "blind solid contact sheets and truecolor terminal frames"]
fn recognition_sheets() {
    let mut key = String::from("case\tpanel\tname\ttick\tclock\tx\ty\tz\tyaw\tpitch\train\n");
    for (case, tick) in CASES {
        let mut views = Vec::new();
        for (index, s) in shots(tick).into_iter().enumerate() {
            let p = s.pos;
            // Fronts are spatial: pick the first matching minute locally,
            // never paint artificial rain or shift the moving train.
            let wet = matches!(case, "rain" | "wet-night");
            let t = (0..54)
                .map(|m| tick + m * 450)
                .find(|&t| env::rain_at(t, p.x, p.z) == wet)
                .unwrap();
            if s.train.is_some() {
                assert_eq!(t, tick);
            }
            writeln!(
                key,
                "{case}\t{:02}\t{}\t{t}\t{}\t{}\t{}\t{}\t{}\t{}\t{wet}",
                index + 1,
                s.name,
                env::clock(t),
                p.x,
                p.y,
                p.z,
                s.yaw,
                s.pitch
            )
            .unwrap();
            views.push((t, s));
        }
        for (w, h) in SIZES {
            let area = Rect::new(0, 0, w, h);
            for seats in 1..=2 {
                let name = format!("citylife/{case}-{w}x{h}-{seats}p");
                fs::create_dir_all(format!("target/{name}")).unwrap();
                sheet(&name, area, 3, 4, |i, cx| {
                    let (t, s) = views[i];
                    let game = fixture(t, s, seats);
                    paint(cx, area, &game, s.pitch, false);
                    let mut buf = Buffer::empty(area);
                    paint(
                        &mut PaintCx::new(&mut Frame::new(&mut buf)),
                        area,
                        &game,
                        s.pitch,
                        true,
                    );
                    fs::write(format!("target/{name}/{:02}.ansi", i + 1), ansi(&buf, area))
                        .unwrap();
                });
            }
        }
    }
    fs::write("target/citylife/key.tsv", key).unwrap();
}
