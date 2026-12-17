//! A projecting frame spans one stack of real openings. Unlike the small
//! tenant fittings this stays readable across the 110 m shell handoff.
use super::*;

impl Street<'_> {
    // Return the two piers we dressed, so the ordinary elevation can skip them.
    pub(super) fn stack(&mut self) -> Option<[i32; 2]> {
        let h = self.h;
        let edge = -h.d() * 0.5;
        let proxy = self.range >= 110.;
        let domestic = matches!(self.family, Family::Home | Family::Hotel | Family::Flats);
        // The occupied shell has actual openings. Only the opaque proxy needs
        // a dark reveal to keep the entrance visible from the opposite block.
        if proxy {
            self.slab(
                [h.layout().entry, h.y(0), edge - 0.04],
                [2.4, if domestic { 2.3 } else { 2.55 }, 0.09],
                self.style.wood,
            );
        }
        if h.floors == 1 {
            // One-storey houses have no upper grid. Give a run beside the
            // porch a separate gable, carried on two actual ground piers.
            let entry = h.layout().entry;
            let side = if entry > 0. { -1. } else { 1. };
            let width = h.w() * 0.5 - side * entry - 1.2;
            let (n, pitch, pier) = self.grid(width);
            let count = (1 + ((self.key >> 16) & 1) as i32).min(n);
            let span = pitch * count as f32;
            let x = side * (h.w() - pier - span) * 0.5;
            let head = h.y(1) - 0.48;
            let depth = 1.18 + ((self.key >> 18) & 3) as f32 * 0.21;
            for sign in SIDES {
                self.slab(
                    [x + sign * span * 0.5, head - 0.4, edge - depth * 0.5],
                    [pier * 0.62, 0.42, depth],
                    self.style.wood,
                );
            }
            self.piece(
                [x, head, edge - depth * 0.5],
                [span + pier, 0.82, depth],
                self.style.trim,
                Hip,
            );
            if proxy {
                self.slab(
                    [x, h.y(0) + 0.83, edge - 0.045],
                    [span - pier, head - h.y(0) - 0.95, 0.1],
                    0x35434b,
                );
            }
            return None;
        }
        let (n, pitch, pier) = self.grid(h.w());
        let signature = self.signature();
        let (first, count) = signature.unwrap_or_else(|| {
            let count = (1 + (self.key >> 17) as i32 % 3).min(n);
            let first = (self.key >> 21) as i32 % (n - count + 1);
            (first, count)
        });
        let span = pitch * count as f32;
        let x = (first as f32 - (n - count) as f32 * 0.5) * pitch;
        if signature.is_none() {
            let base = h.y(1);
            let top = h.y(h.floors);
            let Style {
                idiom,
                trim,
                wood,
                accent,
                ceiling,
                ..
            } = self.style;
            let (color, cap, depth) = match idiom {
                Lantern => (accent, Hip, 1.55),
                Heritage => (wood, Bevel, 0.98),
                Marble => (ceiling, Hip, 1.35),
                Terracotta => (ceiling, Vault, 1.16),
                Academic => (ceiling, Bevel, 1.24),
                Glass | Steel => (trim, Shape::Box, 1.68),
                Garden | Alpine => (wood, Hip, 1.08),
            };
            let depth = depth + ((self.key >> 14) & 3) as f32 * 0.14;
            let z = edge - depth * 0.5;
            for sign in SIDES {
                self.slab(
                    [x + sign * span * 0.5, base, z],
                    [pier * 0.92, top - base - 0.42, depth],
                    color,
                );
            }
            self.slab([x, base - 0.14, z], [span + pier, 0.31, depth + 0.03], trim);
            self.piece(
                [x, top - 0.42, z],
                [span + pier + 0.36, 0.56, depth + 0.18],
                accent,
                cap,
            );
        }
        if proxy {
            // Merge mullions at distance. Keep the first and last floor lines
            // on tall buildings rather than emitting unbounded window rows.
            for f in (1..h.floors.min(3)).chain((h.floors > 3).then_some(h.floors - 1)) {
                let y = h.y(f) + if domestic { 0.83 } else { 0.68 };
                let head = h.y(f + 1) - if domestic { 0.60 } else { 0.48 };
                self.slab([x, y, edge - 0.045], [span - pier, head - y, 0.1], 0x35434b);
            }
        }
        signature.is_none().then_some([first, first + count])
    }
}

#[test]
fn repeated_plans_keep_distinct_stacks_across_the_proxy_boundary() {
    let mut profiles = std::collections::HashSet::new();
    let mut finishes = std::collections::HashSet::new();
    for i in 0..7 {
        // Same use, orientation, dimensions and tenant seed. Compare the
        // projected frame alone, without its paint, roof or world position.
        let h = House {
            c: Pos::new(-1021. + 32. * i as f32, 11., 515.),
            sx: 1.1,
            sz: 1.,
            yaw: 0.,
            seed: 0,
            floors: 4,
        };
        let style = h.style();
        finishes.insert(style.wall);
        let frame = |range| {
            let mut out = Vec::new();
            let mut street = Street {
                h,
                out: &mut out,
                family: Family::Flats,
                style,
                key: h.frontage_key(),
                range,
            };
            assert!(street.stack().is_some());
            out
        };
        let near = frame(109.);
        let mid = frame(150.);
        assert_eq!((near.len(), mid.len()), (4, 8));
        for (a, b) in near.iter().zip(&mid[1..]) {
            assert_eq!((a.pos, a.size, a.shape), (b.pos, b.size, b.shape));
            assert!(a.pos.y - a.size.y * 0.5 > h.y(0) + 2.55);
        }
        let profile = near
            .iter()
            .map(|b| {
                let (x, _) = h.metric(b.pos);
                [
                    (x * 100.).round() as i32,
                    (b.size.x * 100.).round() as i32,
                    (b.size.z * 100.).round() as i32,
                ]
            })
            .collect::<Vec<_>>();
        assert!(profiles.insert(profile));
        let mut emitted = Vec::new();
        emit(h, h.point(0., h.y(1), -h.d() * 0.5 - 150.), &mut emitted);
        assert_eq!(emitted[0].color, style.wall);
        assert!(emitted.iter().any(|b| b.color == 0x35434b));
        assert!(emitted.len() <= 30);
    }
    assert!(finishes.len() >= 3);
}
