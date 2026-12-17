//! All fittings follow the same pitched frame and door clock as the rider.
use super::*;

const GLASS: u32 = 0x223e54;
const SILVER: u32 = 0xd4dfde;
const GO: u32 = 0x45edac;
const STOP: u32 = 0xe92936;

pub(super) fn carriage(out: &mut Vec<Block>, r: Run, inside: bool) {
    let (body, pivots) = r.body();
    track::bogies(out, r, pivots);
    // Shell dimensions are length, height, width. Local +Z is along-track.
    if !inside {
        out.push(
            body.part(Pos::new(0., 2.91, 0.), Pos::new(3.6, 0.38, 18.), SILVER)
                .shaped(crate::model::Shape::Vault),
        );
    }
    let mut part = |x: f32, y, z: f32, w, h, d, color| {
        out.push(body.part(Pos::new(-z, y, x), Pos::new(d, h, w), color));
    };
    // A level tread over the vault, with matching gold hatch markings on
    // both decks. The roof is hidden for the cabin camera only.
    if !inside {
        part(0., roof::DECK - 0.07, 0., 17.6, 0.14, 2.9, IRON);
    }
    for end in [-1., 1.] {
        let y = if inside { 0. } else { roof::DECK };
        part(
            end * (roof::HATCH + 0.7),
            y + 0.005,
            0.,
            1.4,
            0.01,
            1.4,
            GOLD,
        );
        if inside {
            for rung in 0..6 {
                part(
                    end * 8.58,
                    0.28 + rung as f32 * 0.23,
                    0.,
                    0.12,
                    0.05,
                    0.82,
                    GOLD,
                );
            }
        }
    }
    let paint = if r.line != Line::Ridge {
        r.line.color()
    } else if r.dir > 0. {
        0x158d90
    } else {
        0xc05039
    };
    part(0., -0.15, 0., 18., 0.3, 3.5, IRON);
    // Keep the walking envelope (+/-1.2 m) clear of the tip-up seats.
    for side in [-1., 1.] {
        part(8.9 * side, 1.35, 0., 0.2, 2.7, 3.5, paint);
        part(9.01 * side, 1.92, 0., 0.04, 0.97, 2.86, GLASS);
        part(9.04 * side, 1.92, 0., 0.04, 0.97, 0.09, SILVER);
        part(9.04 * side, 0.28, 0., 0.15, 0.32, 3.15, IRON);
        part(9.14 * side, 0.28, 0., 0.22, 0.22, 0.48, 0x171e27);
        let z = side * 1.68;
        let open = r.open() && (side == r.dir || r.line.terminal(r.x));
        let signal = if open {
            if r.departure() - r.elapsed <= 3 * HZ {
                GOLD
            } else {
                GO
            }
        } else {
            STOP
        };
        part(0., 2.55, z, 18., 0.45, 0.14, paint);
        part(0., 2.51, z, 1.8, 0.13, 0.2, signal);
        part(0., 0.025, side * 1.48, 2., 0.05, 0.32, GOLD);
        for end in [-1., 1.] {
            part(
                9.05 * side,
                1.,
                end * 1.18,
                0.12,
                0.26,
                0.42,
                if side == r.dir { LIGHT } else { STOP },
            );
            part(end * 5., 0.47, z, 8., 0.94, 0.14, paint);
            part(end * 5., 0.76, z, 7.8, 0.15, 0.17, SILVER);
            for a in [1., 3., 5., 7.] {
                part(end * a, 1.62, z, 0.13, 1.44, 0.14, IRON);
            }
            // Split leaves slide into pockets beside the centre vestibule.
            let leaf = end * if open { 1.56 } else { 0.5 };
            part(leaf, 1.16, z, 0.98, 2.32, 0.16, GOLD);
            part(leaf, 1.61, z, 0.69, 0.98, 0.19, GLASS);
            if inside {
                part(end * 5., 0.48, side * 1.43, 5.8, 0.13, 0.34, 0x395979);
                part(end * 5., 0.76, side * 1.55, 5.8, 0.47, 0.1, 0x517698);
                part(end * 2., 1.15, side * 1.35, 0.06, 2.3, 0.06, GOLD);
                part(end * 5., 2.31, side * 1.35, 6.1, 0.06, 0.06, GOLD);
                part(end * 5., 2.65, side * 0.8, 6., 0.08, 0.18, LIGHT);
                for a in [3., 5., 7.] {
                    part(end * a, 2.16, side * 1.35, 0.04, 0.3, 0.04, SILVER);
                    part(end * a, 2., side * 1.35, 0.21, 0.05, 0.06, GOLD);
                }
            }
        }
    }
    if inside {
        // Illuminated stop strip on both end bulkheads. Position tracks
        // chainage, including reverse journeys, rather than elapsed time.
        let progress = (r.along() - r.line.start()) / (r.line.end() - r.line.start());
        for end in [-1., 1.] {
            part(end * 8.76, 1.85, 0., 0.08, 0.58, 2.9, GLASS);
            part(end * 8.70, 1.85, 0., 0.04, 0.04, 2.5, SILVER);
            for i in 0..=r.line.legs() {
                let z = 2.5 * (i as f32 / r.line.legs() as f32 - 0.5);
                part(end * 8.67, 1.85, z, 0.04, 0.1, 0.06, LIGHT);
            }
            part(
                end * 8.64,
                1.85,
                2.5 * (progress - 0.5),
                0.05,
                0.22,
                0.09,
                GO,
            );
        }
    }
}

pub(super) fn station(
    g: &Game,
    line: Line,
    x: f32,
    side: f32,
    add: &mut impl FnMut(f32, f32, f32, f32, f32, f32, u32),
) {
    let p = line.platform(x, side);
    let dir = line.outbound(x, side);
    let run = line
        .ids()
        .map(|id| Run::at(g.tick, id))
        .find(|r| r.x == x && r.dir == dir);
    let signal = if connections::disrupted(g, p, p) {
        STOP
    } else if let Some(r) = run.filter(|r| r.open()) {
        if occupancy(g, r.id, g.tick) >= CAPACITY {
            STOP
        } else if r.departure() - r.elapsed <= 3 * HZ {
            GOLD
        } else {
            GO
        }
    } else {
        IRON
    };
    let accent = match line {
        Line::Ridge => 0x158d90,
        Line::North => 0xb393ee,
        Line::Coast => 0x62cee1,
    };
    let z = side * (line.track(x) + 4.35);
    let top = line.head(x) + FLOOR - HEAD + 4.25;
    // Above the crossing: suspended signal and line band with direction arrow.
    add(x, top - 0.55, z, 3.6, 0.9, 0.2, GLASS);
    add(x, top - 0.94, z, 3.6, 0.12, 0.24, accent);
    add(x - dir, top - 0.49, z, 0.45, 0.45, 0.25, signal);
    add(x + dir * 0.45, top - 0.49, z, 1.25, 0.12, 0.25, LIGHT);
    for sign in [-1., 1.] {
        add(
            x + dir * 0.87,
            top - 0.49 + sign * 0.15,
            z,
            0.22,
            0.18,
            0.25,
            LIGHT,
        );
        // Waiting bays at the ends leave the cross-platform walk open.
        let a = x + sign * 10.;
        let back = z + side * 2.12;
        let y = line.ground(a, back);
        add(a, y + 1.32, back, 5., 2.64, 0.14, 0x516775);
        add(a, y + 2.54, back, 5., 0.2, 0.2, accent);
        add(a, y + 1.8, back - side * 0.1, 3.8, 0.98, 0.09, SILVER);
        add(a, y + 1.8, back - side * 0.16, 3.3, 0.09, 0.06, accent);
        for n in -2..=2 {
            add(
                a + n as f32 * 0.77,
                y + 1.8,
                back - side * 0.2,
                0.12,
                0.25,
                0.05,
                IRON,
            );
        }
        for offset in [-1.45, 1.45] {
            add(
                a + offset,
                y + 0.24,
                back - side * 0.48,
                0.16,
                0.48,
                0.54,
                IRON,
            );
            add(
                a + offset,
                y + 0.49,
                back - side * 0.48,
                2.28,
                0.12,
                0.64,
                0xbe8559,
            );
            add(
                a + offset,
                y + 0.83,
                back - side * 0.18,
                2.28,
                0.54,
                0.12,
                0xd19c6c,
            );
        }
        add(a, top - 0.2, z, 0.25, 0.4, 4.8, IRON);
        add(a, top - 0.43, z, 0.18, 0.06, 3.8, LIGHT);
    }
}

#[test]
fn vestibule_and_platform_signals_match_last_open_tick() {
    let run = Run::at(0, 0);
    let close = run.departure() - HZ;
    for (tick, color, blocked) in [
        (0, GO, false),
        (close - 1, GOLD, false),
        (close, STOP, true),
    ] {
        let mut scene = Vec::new();
        let r = Run::at(tick, 0);
        carriage(&mut scene, r, true);
        let local = |b: &Block| r.body().0.local(b.pos);
        assert!(
            scene
                .iter()
                .any(|b| b.color == color && local(b).x < -1.6 && (local(b).y - 2.51).abs() < 0.01)
        );
        assert_eq!(
            scene.iter().any(|b| b.color == GOLD
                && b.size.y > 2.3
                && local(b).x < -1.6
                && local(b).z.abs() < 1.),
            blocked
        );
        let g = Game {
            tick,
            ..Default::default()
        };
        let mut lamps = vec![];
        station(&g, Line::Ridge, 0., 1., &mut |_, _, _, w, h, _, c| {
            if w == 0.45 && h == 0.45 {
                lamps.push(c)
            }
        });
        assert_eq!(lamps, [if blocked { IRON } else { color }]);
    }
}
