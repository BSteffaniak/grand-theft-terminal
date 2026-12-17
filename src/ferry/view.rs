//! Launches and shore signals share the simulation clock, including the
//! eight-second ramp window and the berth chosen before departure.
use super::*;
use crate::model::{Block, Shape};

const NAVY: u32 = 0x203449;
const IVORY: u32 = 0xffefd2;
const BRASS: u32 = 0xe4ac51;
const OPEN: u32 = 0x60ffc2;
const STOP: u32 = 0xff5946;
const WAIT: u32 = 0xffbe44;

pub fn blocks(g: &Game, seat: usize, out: &mut Vec<Block>) {
    let eye = g.players[seat].pos;
    for stop in [Steps, Works, Mouth, Relief] {
        let distance = eye.dist(stop.edge());
        if distance <= 360. {
            terminal(g, stop, distance < 85., out);
        }
    }
    for (id, p) in fleet(g.tick).enumerate() {
        let distance = eye.dist(p);
        if distance <= 600. {
            launch(g.tick, id, p, distance < 95., out);
        }
    }
}

fn terminal(g: &Game, stop: Stop, detail: bool, out: &mut Vec<Block>) {
    let p = stop.edge();
    let s = stop.inland();
    let id = alongside(stop, g.tick);
    let next = g.tick / LEG + u64::from(g.tick % LEG >= DWELL);
    let expected = alongside(stop, next * LEG);
    let light =
        if closed(g, stop) || expected.is_none() || id.is_some_and(|i| vacant(g, i).is_none()) {
            STOP
        } else if id.is_some() {
            OPEN
        } else {
            WAIT
        };
    let trim = match stop {
        Steps => 0x298ba4,
        Relief => 0xe37c37,
        Mouth => 0x3c957a,
        Works => 0xd6a532,
    };
    let mut part =
        |x, y, z, w, h, d, c| out.push(Block::new(Pos::new(p.x + x, y, p.z + s * z), w, h, d, c));
    // Paired lanterns on a station-coloured shelter. Keep the centre aisle
    // and the transverse bus transfer at z=199 unobstructed.
    part(0., 3.12, 3.6, 3.96, 0.24, 3.6, trim);
    part(0., 2.91, 2., 3.85, 0.25, 0.3, NAVY);
    for side in [-1., 1.] {
        for z in [2., 5.1] {
            part(side * 1.68, 1.5, z, 0.15, 3., 0.15, NAVY);
        }
        part(side * 1.68, 3.5, 2., 0.34, 0.54, 0.34, light);
        if detail {
            part(side * 1.68, 3.8, 2., 0.42, 0.08, 0.42, NAVY);
            part(side * 1.68, 1., 3.65, 0.09, 0.1, 3.1, BRASS);
            part(side * 1.68, 0.16, 0.28, 0.24, 0.32, 0.24, NAVY);
            part(side * 1.68, 0.34, 0.28, 0.38, 0.09, 0.38, BRASS);
            part(side * 0.96, 0.024, 2.7, 0.1, 0.03, 5.3, IVORY);
        }
    }
    if detail {
        // Incoming launch's livery and one, two or three matching bars.
        if let Some(i) = expected {
            for k in 0..=i {
                part(
                    (k as f32 - i as f32 / 2.) * 0.34,
                    2.91,
                    2.,
                    0.23,
                    0.19,
                    0.34,
                    COLORS[i],
                );
            }
        }
        part(0., 2.96, 3.6, 1.8, 0.08, 0.24, IVORY);
        part(-1.36, 0.47, 3.6, 0.5, 0.14, 2.2, trim);
        for z in [2.8, 4.4] {
            part(-1.36, 0.2, z, 0.32, 0.4, 0.12, NAVY);
        }
        part(0., 0.034, 0.45, 1.84, 0.03, 0.16, light);
    }
    if id.is_some() {
        let h = deck(g.tick);
        let d = stop.ramp();
        let mid = Pos::new(p.x, h * 0.5, p.z - s * d * 0.5);
        let pitch = -s * h.atan2(d);
        let run = d.hypot(h);
        out.push(Block::part(
            mid,
            Pos::default(),
            Pos::new(1.8, 0.08, run),
            0xefbd65,
            0.,
            pitch,
            0.,
        ));
        if detail {
            for side in [-1., 1.] {
                for y in [0.08, 0.92] {
                    out.push(Block::part(
                        mid,
                        Pos::new(side * 0.86, y, 0.),
                        Pos::new(0.08, 0.08, run),
                        NAVY,
                        0.,
                        pitch,
                        0.,
                    ));
                }
                for z in [-0.45, 0., 0.45] {
                    out.push(Block::part(
                        mid,
                        Pos::new(side * 0.86, 0.48, z * run),
                        Pos::new(0.06, 0.88, 0.06),
                        IVORY,
                        0.,
                        pitch,
                        0.,
                    ));
                }
            }
        }
    }
}

fn launch(tick: u64, id: usize, p: Pos, detail: bool, out: &mut Vec<Block>) {
    let paint = COLORS[id];
    // Double-ended, low-profile pilothouses: even at high tide the roof
    // stays below the 2.6 m bridge envelope. No fittings in the seat grid.
    out.push(Block::new(Pos::new(p.x, p.y - 0.49, p.z), 9., 0.8, 3.8, paint).shaped(Shape::Bevel));
    let mut part =
        |x, y, z, w, h, d, c| out.push(Block::new(Pos::new(p.x + x, p.y + y, p.z + z), w, h, d, c));
    part(0., -0.15, 0., 9.2, 0.11, 3.96, NAVY);
    part(0., -0.055, 0., 9.16, 0.11, 4., 0xd4b689);
    part(0., 2.24, 0., 8.72, 0.16, 3.58, paint);
    part(0., 2.36, 0., 7.92, 0.08, 3.14, IVORY);
    let docked = tick % LEG < DWELL;
    let bank = call(id, tick / LEG).inland();
    for side in [-1., 1.] {
        let x = side * 3.27;
        part(x, 0.49, 0., 1.66, 0.98, 2.8, IVORY);
        part(x, 1.43, 0., 1.6, 0.9, 2.72, 0x25536a);
        part(x, 2.02, 0., 1.78, 0.28, 2.98, IVORY);
        if !detail {
            continue;
        }
        part(x, 0.79, 0., 1.7, 0.14, 2.86, paint);
        part(x, 1.43, 0., 1.66, 0.92, 0.09, IVORY);
        for end in [-1., 1.] {
            for corner in [-1., 1.] {
                part(x + end * 0.78, 1.43, corner * 1.33, 0.09, 0.92, 0.09, IVORY);
            }
            // Bracketed rescue ring on each outboard cabin wall.
            let z = end * 1.48;
            for edge in [-1., 1.] {
                part(x + edge * 0.23, 0.45, z, 0.12, 0.4, 0.12, 0xf36531);
                part(x, 0.45 + edge * 0.23, z, 0.46, 0.12, 0.12, IVORY);
            }
            let z = end * 1.92;
            for y in [0.46, 0.92] {
                part(side * 2.64, y, z, 3.24, 0.07, 0.07, IVORY);
            }
            for post in [1.06, 2.6, 4.22] {
                part(side * post, 0.46, z, 0.07, 0.92, 0.07, NAVY);
            }
            part(side * 3.74, -0.12, z, 0.24, 0.56, 0.14, 0x182432);
            part(
                side * 4.12,
                1.96,
                end * 1.22,
                0.15,
                0.13,
                0.22,
                if side == end { STOP } else { OPEN },
            );
        }
        // Only the shore-side midship gate opens. The illuminated sill
        // remains visible from the deck, even on a full (exit-only) boat.
        let open = docked && side == bank;
        if !open {
            part(0., 0.82, side * 1.92, 2.1, 0.09, 0.07, BRASS);
        }
        part(
            0.,
            0.012,
            side * 1.78,
            1.84,
            0.024,
            0.13,
            if open { OPEN } else { NAVY },
        );
        part(
            0.,
            2.12,
            side * 1.42,
            1.9,
            0.08,
            0.16,
            if open { OPEN } else { IVORY },
        );
        for k in 0..=id {
            part(
                (k as f32 - id as f32 / 2.) * 0.34,
                2.24,
                side * 1.8,
                0.22,
                0.14,
                0.04,
                IVORY,
            );
        }
    }
}
