//! K03/K05. Archive target/citylife/comparison per revision, then use pair.py.
//! Same GTT_CITYLIFE_{HOST,BUILD,REVISION} tags as K06. Never pair on file
//! names alone: even a resurveyed roof or retimed shower invalidates the run.
use super::*;

// Elevated survey views, not walkable positions. Horizontal ranges to the
// road and span samples in kilometre_road_water_and_bridge_handoffs.
fn distant() -> [(Shot, Pos); 2] {
    let survey = |name, target: Pos, yaw: f32| {
        let (s, c) = yaw.sin_cos();
        let pos = Pos::new(target.x - s * 1000., 85., target.z - c * 1000.);
        let pitch = 0.10 + (target.y - pos.y - 1.63).atan2(1000.);
        (
            Shot {
                name,
                pos,
                yaw,
                pitch,
                train: None,
            },
            target,
        )
    };
    [
        survey("Meridian lane", Pos::new(2.2, 0., 40.7), 0.),
        survey(
            "Harbor span and channel",
            Pos::new(4880., 6., 240.),
            PI / 2.,
        ),
    ]
}

fn sequence(case: &str, tick: u64, seats: usize) -> Vec<(Shot, Game)> {
    let a = register();
    let b = shots(tick);
    let far = distant();
    let freight = Shot {
        name: "Railcut Road",
        pos: Pos::new(-560., world::height(-560., -160.), -160.),
        yaw: -1.25,
        pitch: 0.,
        train: None,
    };
    let mut frames = Vec::with_capacity(15);
    for shot in [
        a[0], a[1], a[2], freight, a[3], a[6], b[2], b[6], b[7], b[8], far[0].0, far[1].0,
    ] {
        frames.push((shot, fixture(local_tick(case, tick, shot), shot, seats)));
    }
    // One uninterrupted authority run, no inputs, 0.5 seconds per sample.
    // The last row must stay in temporal order even when pairs are shuffled.
    let mut g = fixture(tick, a[5], seats);
    for offset in [0, 15, 30] {
        for _ in g.tick..tick + offset {
            crate::advance(&mut g, &[]);
        }
        assert_eq!(g.tick, tick + offset);
        assert!(g.players.iter().all(|p| p.train == Some(0)));
        let pos = g.players[0].pos;
        assert!(pos.dist(transit::passenger(g.tick, 0, 3., 0.)) < 0.01);
        if offset > 0 {
            assert!(pos.x > frames.last().unwrap().0.pos.x + 1.);
        }
        frames.push((Shot { pos, ..a[5] }, g.clone()));
    }
    frames
}

#[test]
fn survey_and_ride_controls() {
    for (shot, target) in distant() {
        assert!((shot.pos.dist(target) - 1000.).abs() < 0.001);
    }
    for (case, tick) in CASES {
        let frames = sequence(case, tick, 2);
        assert_eq!(frames.len(), 15);
        for (shot, g) in frames {
            assert_eq!(
                env::rain_at(g.tick, shot.pos.x, shot.pos.z),
                matches!(case, "rain" | "wet-night"),
                "{case} {}",
                shot.name
            );
            assert_eq!(env::light(g.tick) < 0.2, case.ends_with("night"));
        }
    }
}

#[test]
#[ignore = "K03/K05 matched solid and glyph inputs for pair.py"]
fn comparison_sheets() {
    let root = "target/citylife/comparison";
    fs::create_dir_all(root).unwrap();
    // Invalidate an older completion marker before replacing any frames.
    fs::write(format!("{root}/revision"), "").unwrap();
    let mut key = String::from(
        "sheet\tpanel\tcase\tname\ttick\tw\th\tseats\tpitch\tplayers(x,y,z,yaw,train,rain,light)\n",
    );
    let mut id = 0;
    for (case, tick) in CASES {
        for seats in 1..=2 {
            let frames = sequence(case, tick, seats);
            for (w, h) in SIZES {
                id += 1;
                let name = format!("citylife/comparison/{id:02}");
                fs::create_dir_all(format!("target/{name}")).unwrap();
                let area = Rect::new(0, 0, w, h);
                sheet(&name, area, 3, 5, |i, cx| {
                    let (s, g) = &frames[i];
                    let panel = i + 1;
                    write!(
                        key,
                        "{id:02}\t{panel:02}\t{case}\t{}\t{}\t{w}\t{h}\t{seats}\t{}\t",
                        s.name, g.tick, s.pitch
                    )
                    .unwrap();
                    for p in &g.players {
                        let Pos { x, y, z } = p.pos;
                        write!(
                            key,
                            " {x},{y},{z},{},{:?},{},{}",
                            p.yaw,
                            p.train,
                            env::rain_at(g.tick, x, z),
                            env::light(g.tick)
                        )
                        .unwrap();
                    }
                    key.push('\n');
                    paint(cx, area, g, s.pitch, false);
                    let mut buf = Buffer::empty(area);
                    paint(
                        &mut PaintCx::new(&mut Frame::new(&mut buf)),
                        area,
                        g,
                        s.pitch,
                        true,
                    );
                    fs::write(format!("target/{name}/{panel:02}.ansi"), ansi(&buf, area)).unwrap();
                });
            }
        }
    }
    fs::write(format!("{root}/key.tsv"), key).unwrap();
    fs::write(format!("{root}/contract"), costs::contract()).unwrap();
    let tag = |field| std::env::var(format!("GTT_CITYLIFE_{field}")).unwrap_or_default();
    if ["HOST", "BUILD", "REVISION"]
        .iter()
        .all(|k| !tag(*k).trim().is_empty())
    {
        fs::write(format!("{root}/revision"), tag("REVISION")).unwrap();
    } else {
        println!("Untagged comparison: inspection only, not eligible for pairing");
    }
}
