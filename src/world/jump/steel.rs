//! Fire escapes on the +X flank, clear of both street and yard entrances.
use super::*;

const GAP: f32 = 0.48;
const END: f32 = 3.2;
const REACH: f32 = 36.;

// Work in parcel metres, not normalized house coordinates. On screened
// elevations stay clear of the centre fin (or between the two middle fins).
fn lane(h: House) -> f32 {
    if h.modern() && h.landmark().is_none() {
        -0.9
    } else {
        0.
    }
}

fn wall(h: House, f: i32) -> f32 {
    h.plate(f).2 * 0.5
}

fn depth(h: House) -> f32 {
    // Keep the entire tread inside nearby()'s scaled one-unit margin.
    h.sx.min(0.96)
}

pub(super) fn ladder(h: House, p: Pos) -> bool {
    let (x, z) = h.metric(p);
    if (z - lane(h)).abs() > GAP || p.y < h.c.y - 0.05 {
        return false;
    }
    // floor rounds to the nearest storey. At a terrace the lower flight
    // and the foot of the next flight are both reachable, but not the void
    // above the old facade.
    let f = h.floor(p.y);
    ((f - 1).max(0)..=f).any(|i| {
        (x - wall(h, i) - 0.50).abs() <= 0.18 && p.y >= h.y(i) - 0.05 && p.y <= h.y(i + 1) + 0.01
    })
}

pub(super) fn platform(h: House, p: Pos) -> Option<f32> {
    let (x, z) = h.metric(p);
    let along = (z - lane(h)).abs();
    if along <= GAP || along > END {
        return None;
    }
    // The landing belongs to the flight *below* it. Looking down past a
    // setback can therefore find a lower landing on a different wall.
    (0..=h.floor(p.y)).rev().find_map(|f| {
        let y = h.y(f + 1);
        (y <= p.y + 0.01 && (0.0..=depth(h)).contains(&(x - wall(h, f)))).then_some(y)
    })
}

pub(crate) fn escape_blocks(eye: Pos, out: &mut Vec<Block>) {
    // Lots are indexed by centre, up to 75 m from the hotel flank.
    let range = REACH + 80.;
    for i in cell(eye.x - range)..=cell(eye.x + range) {
        for j in cell(eye.z - range)..=cell(eye.z + range) {
            houses(i, j, |h| {
                let (x, z) = h.metric(eye);
                let dz = z - lane(h);
                if dz.abs() > REACH || x < wall(h, h.floors - 1) - 4. {
                    return;
                }
                let first = h.floor(eye.y - REACH);
                let last = h.floor(eye.y + REACH);
                for f in first..=last {
                    let dx = x - wall(h, f);
                    let dy = (h.y(f) - eye.y).max(eye.y - h.y(f + 1)).max(0.);
                    let r2 = dx * dx + dz * dz + dy * dy;
                    if dx >= -4. && r2 < REACH * REACH {
                        flight(h, f, r2 < 18. * 18., out);
                    }
                }
            });
        }
    }
}

fn flight(h: House, f: i32, close: bool, out: &mut Vec<Block>) {
    const IRON: u32 = 0x293944;
    const ZINC: u32 = 0x91a4a9;
    const PAINT: u32 = 0xe6a342;
    let base = h.y(f);
    let top = h.y(f + 1);
    let rise = top - base;
    let lip = depth(h);
    let origin = h.point(wall(h, f), top, lane(h));
    let (s, c) = h.yaw.sin_cos();
    let mut part = |[x, y, z]: [f32; 3], [w, dy, d]: [f32; 3], color, roll| {
        let pos = Pos::new(origin.x + c * x + s * z, top + y, origin.z + c * z - s * x);
        let mut b = Block::new(pos, w, dy, d, color);
        b.yaw = h.yaw;
        b.roll = roll;
        out.push(b);
    };

    // Rungs sit between the wall and the climber. The last pair of
    // stiles projects above the roof as grab handles, without a crossbar.
    let handles = if f + 1 == h.floors || h.plate(f) != h.plate(f + 1) {
        1.1
    } else {
        0.
    };
    let count = (rise / 0.31).round() as i32;
    for n in (1..=count).rev().step_by(if close { 1 } else { 2 }) {
        let y = rise * (n as f32 / count as f32 - 1.);
        part(
            [0.31, y, 0.],
            [0.065, 0.045, 0.8],
            if n == count { PAINT } else { ZINC },
            0.,
        );
    }
    for sign in [-1., 1.] {
        let rail = sign * 0.4;
        part(
            [0.31, (handles - rise) * 0.5, rail],
            [0.075, rise + handles, 0.065],
            IRON,
            0.,
        );
        if close {
            for y in [-rise + 0.25, -0.25] {
                part([0.15, y, rail], [0.32, 0.07, 0.085], IRON, 0.);
            }
        }
        // Split balconies: no floor, brace or guard crossing the ladder.
        let mid = sign * (GAP + END) * 0.5;
        let len = END - GAP;
        part([lip * 0.5, -0.055, mid], [lip, 0.11, len], IRON, 0.);
        for z in [sign * (GAP + 0.04), sign * (END - 0.04)] {
            part([lip - 0.04, 0.5, z], [0.06, 1., 0.06], IRON, 0.);
            if close {
                part(
                    [lip * 0.5, -0.49, z],
                    [lip.hypot(0.8), 0.075, 0.07],
                    IRON,
                    0.8_f32.atan2(lip),
                );
            }
        }
        part([lip - 0.04, 1., mid], [0.075, 0.07, len], PAINT, 0.);
        if close {
            part([lip - 0.04, 0.53, mid], [0.045, 0.045, len], ZINC, 0.);
            part(
                [lip * 0.5, 1., sign * (END - 0.04)],
                [lip, 0.07, 0.07],
                IRON,
                0.,
            );
            part([lip * 0.5, -0.05, sign * GAP], [lip, 0.1, 0.025], PAINT, 0.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_lane_and_one_way_landings() {
        let h = house(0, 0, 0).unwrap();
        let y = h.y(2);
        let feet = h.point(12.5, y, 0.);
        assert!(ladder(h, feet));
        assert_eq!(platform(h, feet), None);
        for z in [-1., 1.] {
            let p = h.point(12.5, y, z);
            assert!(!ladder(h, p));
            assert_eq!(platform(h, p), Some(y));
            assert_eq!(platform(h, Pos { y: y - 0.02, ..p }), Some(h.y(1)));
        }
        let mut blocks = vec![];
        escape_blocks(feet, &mut blocks);
        assert!(
            blocks
                .iter()
                .any(|b| b.pos.dist(feet) < 0.2 && (b.pos.y - y).abs() < 0.01)
        );
        assert!(
            !blocks
                .iter()
                .any(|b| b.size.x > 0.5 && b.pos.dist(feet) < 0.4)
        );
    }

    #[test]
    fn rotated_infill_uses_physical_metres() {
        let h = House {
            yaw: 1.2,
            sx: 0.8,
            sz: 0.95,
            ..house(0, 0, 0).unwrap()
        };
        let x = h.w() * 0.5;
        let feet = h.point(x + 0.5, h.y(1), -0.9);
        assert!(ladder(h, feet));
        assert_eq!(platform(h, feet), None);
        assert_eq!(platform(h, h.point(x + 0.5, feet.y, 0.)), Some(feet.y));
        assert_eq!(platform(h, h.point(x + 0.85, feet.y, 0.)), None);
        let mut blocks = vec![];
        flight(h, 0, true, &mut blocks);
        assert!(blocks.iter().all(|b| b.yaw == h.yaw));
        assert!(
            blocks
                .iter()
                .any(|b| { b.pos.dist(feet) < 0.2 && (b.pos.y - feet.y).abs() < 0.01 })
        );
    }

    #[test]
    fn surveyed_flanks_and_setbacks() {
        for &h in plan::sites() {
            assert!(!ladder(h, h.point(h.layout().entry, h.c.y, -h.d() * 0.5)));
            for f in 0..h.floors {
                let x = h.plate(f).2 * 0.5 + 0.5;
                let y = h.y(f + 1);
                assert!(ladder(h, h.point(x, h.y(f), 0.)));
                assert!(ladder(h, h.point(x, y, 0.)));
                assert_eq!(platform(h, h.point(x, y, 1.)), Some(y));
                if f + 1 < h.floors && h.plate(f) != h.plate(f + 1) {
                    assert!(!ladder(h, h.point(x, y + 1., 0.)));
                    assert_eq!(platform(h, h.point(x, h.y(h.floors), 1.)), Some(y));
                    assert_eq!(platform(h, h.point(wall(h, f + 1) + 0.5, y, 1.)), None);
                }
            }
        }
    }
}
