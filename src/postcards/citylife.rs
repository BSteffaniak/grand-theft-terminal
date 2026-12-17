//! K03: canonical blind sheets. Archive the directory (including the key)
//! between revisions. Give reviewers only the images and numbered ANSI frames.
use super::*;
use crate::{env, transit};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    f32::consts::PI,
    fmt::Write,
    fs,
};

mod comparison;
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

fn ridge_window(tick: u64) -> Shot {
    Shot {
        name: "Ridge window",
        pos: transit::passenger(tick, 0, 3., 0.),
        yaw: 0.,
        pitch: 0.,
        train: Some(0),
    }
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
    // Look past the produce counter from inside the terrace. At z=19
    // the counter was behind us and the near parapet filled the foreground.
    let mut roof = street("market roof", 504., 26., 2.8, -0.16);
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
        // Sight along the girders to the abutment, not straight out of the span.
        street("underpass", -3., 118., 0.83, 0.35),
        roof,
        street("Jade curb", 25., 87.6, -1.9, 0.),
        far,
        ridge_window(tick),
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
                yaw: 0.,
                pitch,
                zoom: 1.,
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

// A01 key.tsv in panel order. Keep fixed sites absolute and the train seat
// carriage-relative. Never retime a panel to chase a weather front.
const REGISTER: [(&str, [u64; 7]); 5] = [
    ("day", [145000; 7]),
    ("peak", [73000, 73000, 73000, 74800, 74800, 73000, 73000]),
    (
        "rain",
        [793000, 793000, 793450, 802000, 802000, 793000, 797500],
    ),
    (
        "night",
        [433000, 433000, 433000, 433000, 433000, 433000, 436600],
    ),
    (
        "wet-night",
        [
            1801000, 1801000, 1801000, 1809550, 1809550, 1801000, 1807300,
        ],
    ),
];

fn register() -> [Shot; 7] {
    let view = |name, x, y, z, yaw, pitch, train| Shot {
        name,
        pos: Pos::new(x, y, z),
        yaw,
        pitch,
        train,
    };
    [
        view("bakery exit", 24., 0., 16., -1.95, 0., None),
        view("Salt Exchange", 0., 0., 13., PI, 0., None),
        view("Market arcade", 504., 0., 12., 0., 0.15, None),
        view("dock pier", 4736., 0., 276., PI, -0.08, None),
        view("ridge crest", 4680., 7.2, 414., PI / 2., -0.08, None),
        // Freeze one live pose for every pair; the register test checks
        // that all five service phases still put this seat here exactly.
        ridge_window(REGISTER[0].1[5]),
        view(
            "country South Divide",
            -1800.,
            120.545296,
            -3450.,
            1.2,
            0.,
            None,
        ),
    ]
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
        // Only the country witness stands at a different grade.
        if shot.name == "country South Divide" {
            witness.pos.y = 120.49274;
        }
        witness.yaw = shot.yaw + PI;
        g.players.push(witness);
    }
    g
}

#[test]
fn register_keeps_camera_and_changes_foreground() {
    let base = register();
    assert_eq!(base[4].pos.y, world::drive_height(4680., 414., 7.2));
    assert!(base[3].pos.y > world::height(4736., 276.));
    for ((case, ticks), (label, tick)) in REGISTER.into_iter().zip(CASES) {
        assert_eq!(case, label);
        assert_eq!(base[5].pos, transit::passenger(tick, 0, 3., 0.));
        for (shot, t) in base.into_iter().zip(ticks) {
            assert_eq!(t, local_tick(case, tick, shot), "{case} {}", shot.name);
            assert_eq!(env::light(t) < 0.2, case.ends_with("night"));
        }
    }
    let split = reference_game(REGISTER[0].1[6], base[6], 2, true);
    assert_eq!(
        split.players[1].pos,
        Pos::new(-1799.692, 120.545296, -3450.7922)
    );
    assert_eq!(
        split.players[2].pos,
        Pos::new(-1797.6699, 120.49274, -3449.094)
    );
    for shot in base {
        let empty = reference_game(CASES[0].1, shot, 1, false);
        let full = reference_game(CASES[0].1, shot, 1, true);
        assert_eq!(empty.players[0].pos, full.players[0].pos);
        assert_eq!(empty.players[0].yaw, full.players[0].yaw);
        assert!(crate::scene::with_avatar(&full, 0).1 > crate::scene::with_avatar(&empty, 0).1);
    }
}

// Test binary only. Count Rust allocation requests on the drawing thread,
// including the full requested size of reallocs, not net growth or peak RSS.
// Excludes the parallel cold horizon workers; use process RSS for those runs.
// Keep the allocator path allocation-free, non-panicking and destructor-free.
struct DrawAllocator;
#[global_allocator]
static ALLOCATOR: DrawAllocator = DrawAllocator;
thread_local! {
    static DRAW: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}

fn requested(size: usize) {
    let _ = DRAW.try_with(|counter| {
        if let Some((n, bytes)) = counter.get() {
            counter.set(Some((n.saturating_add(1), bytes.saturating_add(size))));
        }
    });
}

// SAFETY: forward every operation to System with the original pointer,
// layout and size; no allocation contents or lifetimes are changed.
unsafe impl GlobalAlloc for DrawAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        requested(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        requested(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        requested(size);
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn draw_cost(draw: impl FnOnce()) -> (u128, usize, usize) {
    let now = std::time::Instant::now();
    DRAW.set(Some((0, 0)));
    draw();
    let (calls, bytes) = DRAW.take().unwrap();
    (now.elapsed().as_micros(), calls, bytes)
}

#[test]
fn draw_cost_counts_only_scoped_requests() {
    let (_, calls, bytes) = draw_cost(|| {
        let mut v = std::hint::black_box(vec![0u8; 32]);
        v.reserve_exact(64);
        std::hint::black_box(v);
    });
    assert_eq!((calls, bytes), (2, 32 + 96));
    assert_eq!(DRAW.get(), None);
    let (_, calls, bytes) = draw_cost(|| {});
    assert_eq!((calls, bytes), (0, 0));
}

#[test]
#[ignore = "A01 paired foreground controls; distribute only numbered images and ANSI"]
fn reference_sheets() {
    let mut key = String::from(
        "sheet\tpanel\tcase\tname\ttick\tw\th\tseats\toccupied\tpitch\tplayers(x,y,z,yaw,train)\tdraw\n",
    );
    let mut costs = String::from(
        "sheet\tpanel\tsolid_us\tglyph_us\tscene_vec_capacity_bytes\tsolid_alloc_requests\tsolid_requested_bytes\tglyph_alloc_requests\tglyph_requested_bytes\n",
    );
    let mut id = 0;
    let views = register();
    for (case, ticks) in REGISTER {
        for (w, h) in SIZES {
            let area = Rect::new(0, 0, w, h);
            for seats in 1..=2 {
                id += 1;
                let name = format!("citylife/reference/{id:02}");
                fs::create_dir_all(format!("target/{name}")).unwrap();
                sheet(&name, area, views.len(), 2, |i, cx| {
                    let index = i % views.len();
                    let (t, s) = (ticks[index], views[index]);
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
                    key.push_str("\tfresh;no-step;first;look-yaw=0;zoom=1;no-hud;solid-then-glyph;thread-alloc-v1\n");
                    let (solid, sn, sb) =
                        draw_cost(|| paint_views(cx, area, &g, s.pitch, false, seats));
                    let mut buf = Buffer::empty(area);
                    let mut frame = Frame::new(&mut buf);
                    let mut glyph_cx = PaintCx::new(&mut frame);
                    let (glyph, gn, gb) = draw_cost(|| {
                        paint_views(&mut glyph_cx, area, &g, s.pitch, true, seats);
                    });
                    let reserved: usize = (0..seats)
                        .map(|seat| crate::scene::blocks(&g, seat).capacity() * size_of::<Block>())
                        .sum();
                    writeln!(
                        costs,
                        "{id:02}\t{panel:02}\t{solid}\t{glyph}\t{reserved}\t{sn}\t{sb}\t{gn}\t{gb}"
                    )
                    .unwrap();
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
