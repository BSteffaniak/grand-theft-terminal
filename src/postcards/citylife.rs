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
    paint_views(cx, area, g, pitch, glyph, g.players.len());
}

fn paint_views(
    cx: &mut PaintCx<'_, '_>,
    area: Rect,
    g: &Game,
    pitch: f32,
    glyph: bool,
    seats: usize,
) {
    let width = area.width / seats as u16;
    for seat in 0..seats {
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

fn local_tick(case: &str, tick: u64, shot: Shot) -> u64 {
    // Follow the real front, not a weather override. Never retime the train.
    let wet = matches!(case, "rain" | "wet-night");
    let t = (0..54)
        .map(|m| tick + m * 450)
        .find(|&t| env::rain_at(t, shot.pos.x, shot.pos.z) == wet)
        .unwrap();
    if shot.train.is_some() {
        assert_eq!(t, tick);
    }
    t
}

// A01: keep the original twelve panels (and their numbering) intact. The
// pier is above the dredged bed; the ridge is above the lower portal road.
fn register(tick: u64) -> [Shot; 7] {
    let old = shots(tick);
    let market = Shot {
        name: "Market arcade",
        pos: Pos::new(504., world::height(504., 12.), 12.),
        yaw: 0.,
        pitch: 0.15,
        train: None,
    };
    let dock = Shot {
        name: "dock pier",
        pos: Pos::new(4736., 0., 276.),
        yaw: PI,
        pitch: -0.08,
        train: None,
    };
    let ridge = Shot {
        name: "ridge crest",
        pos: Pos::new(4680., world::drive_height(4680., 414., 7.2), 414.),
        yaw: PI / 2.,
        pitch: -0.08,
        train: None,
    };
    [old[0], old[4], market, dock, ridge, old[11], old[3]]
}

// Empty/occupied means no added witness vs one in front of camera one.
// Ambient life, the opposite-facing split seat and both viewports stay live.
fn reference_game(tick: u64, shot: Shot, seats: usize, occupied: bool) -> Game {
    let mut g = fixture(tick, shot, seats);
    if occupied {
        let mut witness = crate::new_player(seats);
        witness.train = shot.train;
        witness.pos = shot.pos;
        let distance = if shot.train.is_some() { 0.95 } else { 2.5 };
        witness.pos.x += distance * shot.yaw.sin();
        witness.pos.z += distance * shot.yaw.cos();
        if matches!(
            shot.name,
            "country South Divide" | "bakery exit" | "Market arcade"
        ) {
            witness.pos.y = world::height(witness.pos.x, witness.pos.z);
        }
        witness.yaw = shot.yaw + PI;
        g.players.push(witness);
    }
    g
}

#[test]
fn register_keeps_camera_and_changes_foreground() {
    let base = register(CASES[0].1);
    assert_eq!(base[4].pos.y, 7.2);
    assert!(base[3].pos.y > world::height(4736., 276.));
    for (case, tick) in CASES {
        for (shot, pinned) in register(tick).into_iter().zip(base) {
            let t = local_tick(case, tick, shot);
            assert_eq!(shot.pos, pinned.pos);
            assert_eq!(env::light(t) < 0.2, case.ends_with("night"));
        }
    }
    for shot in base {
        let empty = reference_game(CASES[0].1, shot, 1, false);
        let full = reference_game(CASES[0].1, shot, 1, true);
        assert_eq!(empty.players[0].pos, full.players[0].pos);
        assert_eq!(empty.players[0].yaw, full.players[0].yaw);
        assert!(crate::scene::with_avatar(&full, 0).1 > crate::scene::with_avatar(&empty, 0).1);
    }
}

#[test]
#[ignore = "A01 paired foreground controls; distribute only numbered images and ANSI"]
fn reference_sheets() {
    let mut key = String::from(
        "sheet\tpanel\tcase\tname\ttick\tw\th\tseats\toccupied\tpitch\tplayers(x,y,z,yaw,train)\n",
    );
    let mut costs = String::from("sheet\tpanel\tsolid_us\tglyph_us\tscene_vec_capacity_bytes\n");
    let mut id = 0;
    for (case, tick) in CASES {
        let views = register(tick).map(|s| (local_tick(case, tick, s), s));
        for (w, h) in SIZES {
            let area = Rect::new(0, 0, w, h);
            for seats in 1..=2 {
                id += 1;
                let name = format!("citylife/reference/{id:02}");
                fs::create_dir_all(format!("target/{name}")).unwrap();
                sheet(&name, area, views.len(), 2, |i, cx| {
                    let (t, s) = views[i % views.len()];
                    let occupied = i >= views.len();
                    let g = reference_game(t, s, seats, occupied);
                    let panel = i + 1;
                    write!(
                        key,
                        "{id:02}\t{panel:02}\t{case}\t{}\t{t}\t{w}\t{h}\t{seats}\t{occupied}\t{}\t",
                        s.name, s.pitch
                    )
                    .unwrap();
                    for p in &g.players {
                        let Pos { x, y, z } = p.pos;
                        write!(key, " {x},{y},{z},{},{:?}", p.yaw, p.train).unwrap();
                    }
                    key.push('\n');
                    let now = std::time::Instant::now();
                    paint_views(cx, area, &g, s.pitch, false, seats);
                    let solid = now.elapsed().as_micros();
                    let mut buf = Buffer::empty(area);
                    let mut frame = Frame::new(&mut buf);
                    let now = std::time::Instant::now();
                    paint_views(
                        &mut PaintCx::new(&mut frame),
                        area,
                        &g,
                        s.pitch,
                        true,
                        seats,
                    );
                    let glyph = now.elapsed().as_micros();
                    let reserved: usize = (0..seats)
                        .map(|seat| crate::scene::blocks(&g, seat).capacity() * size_of::<Block>())
                        .sum();
                    writeln!(costs, "{id:02}\t{panel:02}\t{solid}\t{glyph}\t{reserved}").unwrap();
                    fs::write(format!("target/{name}/{panel:02}.ansi"), ansi(&buf, area)).unwrap();
                });
            }
        }
    }
    costs::archive("reference", &key, &costs);
}

#[test]
#[ignore = "split solid hitch inspection, kept outside the timed run"]
fn crossing_triptych() {
    let mut g = costs::crossing_game(2);
    let area = Rect::new(0, 0, 120, 40);
    fs::create_dir_all("target/citylife").unwrap();
    sheet("citylife/72550", area, 1, 3, |i, cx| {
        let tick = 72_547 + i as u64 * 3;
        for _ in g.tick..tick {
            crate::advance(&mut g, &[]);
        }
        assert_eq!(g.tick, tick);
        let x = g.players[0].pos.x;
        assert_eq!(x >= 40., i != 0, "tick {tick}: x={x}");
        println!("split solid panel {} tick {tick} x={x}", i + 1);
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
            let wet = matches!(case, "rain" | "wet-night");
            let t = local_tick(case, tick, s);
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

#[test]
#[ignore = "plaza, receiving stages and occupied workshop at player eye height"]
fn public_space_sheet() {
    let area = Rect::new(0, 0, 120, 40);
    fs::create_dir_all("target/citylife").unwrap();
    sheet("citylife/public-space", area, 3, 3, |i, cx| {
        let (x, z, yaw) = match i {
            0..=2 => (6.1, [32., 37., 56.][i], PI / 2.),
            3..=6 => (-2856., 9., 0.),
            _ => (-2856., 19., 0.),
        };
        let tick = if i == 8 {
            (1080 - 350) * 450
        } else {
            (720 - 350) * 450
        };
        let mut g = fixture(
            tick,
            Shot {
                name: "public",
                pos: Pos::new(x, world::height(x, z), z),
                yaw,
                pitch: 0.,
                train: None,
            },
            1,
        );
        g.changes.insert(
            "service/district/workshop".into(),
            i.saturating_sub(3).min(3) as i32,
        );
        paint(cx, area, &g, 0., false);
    });
}
