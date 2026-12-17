//! Thin relief fixed to existing core walls, never to the moving cabin.
use super::*;
use crate::world::interiors::Collection;

pub(super) fn emit(h: House, eye: Pos, out: &mut Vec<Block>) {
    let f = h.floor(eye.y);
    let y = h.y(f);
    if eye.y < y - 3. || eye.y >= h.y(f + 1) - 0.18 {
        return;
    }
    let plan = h.layout();
    let (u, v) = h.metric(eye);
    let collection = Collection::at(h);
    let s = collection.palette(h.style());
    let height = h.rise(f) - 0.34;
    let mut dress = |face: Face, span: f32, base: f32, height: f32| {
        relief(
            collection,
            s,
            span,
            height,
            |offset, up, length, width, angle, color, raised| {
                // Sink the backing into both the 70 mm stair and 80 mm shaft
                // half-walls. Even the raised work ends at 98 mm, inside the
                // 100 mm wall allowance in floor_contact, before player radius.
                let (depth, t) = if raised {
                    (0.093, 0.010)
                } else {
                    (0.077, 0.024)
                };
                let mut b = match face {
                    Face::Side(x, z, normal) => {
                        let p = h.point(x + normal * depth, base + up, z + offset);
                        let mut b = Block::new(p, t, width, length, color);
                        b.pitch = angle;
                        b
                    }
                    Face::End(x, z, normal) => {
                        let p = h.point(x + offset, base + up, z + normal * depth);
                        let mut b = Block::new(p, length, width, t, color);
                        b.roll = angle;
                        b
                    }
                };
                b.yaw = h.yaw;
                out.push(b);
            },
        );
    };
    if let Some(r @ Rect(x, z, w, d)) = plan.stair
        && r.encloses(u, v, -12.)
    {
        // The ends are open all the way across. Dress the hall side and
        // both inside faces, so the motif also reads from the landings.
        let hall = -x.signum();
        dress(
            Face::Side(x + hall * w / 2., z, hall),
            d - 0.24,
            y + 0.08,
            height,
        );
        for side in [-1., 1.] {
            dress(
                Face::Side(x + side * w / 2., z, -side),
                d - 0.24,
                y + 0.08,
                height,
            );
        }
    }
    if let Some(r @ Rect(x, z, w, d)) = plan.lift
        && r.encloses(u, v, -12.)
    {
        let hall = -x.signum();
        dress(
            Face::Side(x + hall * w / 2., z, hall),
            d - 0.32,
            y + 0.08,
            height,
        );
        dress(Face::End(x, z + d / 2., 1.), w - 0.32, y + 0.08, height);
        // Outside the portal's widest post (1.28 m); stop below the
        // lantern brackets. Split the right stile around the call plate.
        let stile = |side: f32| Face::End(x + side * 1.45, z - d / 2., -1.);
        dress(stile(-1.), 0.26, y + 0.08, 1.87);
        dress(stile(1.), 0.26, y + 0.08, 0.82);
        dress(stile(1.), 0.26, y + 1.51, 0.44);
    }
}

enum Face {
    Side(f32, f32, f32),
    End(f32, f32, f32),
}

// Work in elevation: the same cutting list fits a long stair wall, the
// shaft return and the narrow patches of exposed jamb. All offsets are
// relative to the bottom centre of the available face.
fn relief(
    collection: Collection,
    s: Style,
    span: f32,
    height: f32,
    mut add: impl FnMut(f32, f32, f32, f32, f32, u32, bool),
) {
    use Collection::*;
    let short = span < 0.3;
    let field = match collection {
        Joinery | Streamline => s.wood,
        Foundry | Conservatory => s.trim,
    };
    add(0., height / 2., span, height, 0., field, false);
    let mut strip = |u: f32, v: f32, w: f32, h: f32, color| {
        add(u * span, v * height, w * span, h * height, 0., color, true)
    };
    match collection {
        Joinery => {
            // Bookmatched walnut panels with a brass picture rail.
            let bays = if short { 1 } else { 4 };
            for i in 0..bays {
                let u = (i as f32 + 0.5) / bays as f32 - 0.5;
                strip(u, 0.54, 0.78 / bays as f32, 0.61, s.trim);
            }
            strip(0., 0.17, 1., 0.035, s.accent);
            strip(0., 0.91, 1., 0.04, s.trim);
        }
        Streamline => {
            // An asymmetric speed stripe with a stepped porcelain wake.
            strip(0., 0.36, 1., 0.21, s.trim);
            strip(-0.07, 0.53, 0.86, 0.07, s.accent);
            strip(-0.19, 0.61, 0.62, 0.035, s.accent);
            strip(0., 0.1, 1., 0.06, s.trim);
        }
        Foundry => {
            // Rust chevron truss. Inset endpoints leave room for the
            // rotated corners even on the short call-side patches.
            strip(0., 0.08, 1., 0.1, s.wood);
            strip(0., 0.92, 1., 0.1, s.wood);
            let run = span * 0.42;
            let rise = height * 0.58;
            for sign in [-1., 1.] {
                add(
                    sign * span * 0.245,
                    height / 2.,
                    run.hypot(rise),
                    span.min(height) * 0.058,
                    -sign * rise.atan2(run),
                    s.accent,
                    true,
                );
            }
        }
        Conservatory => {
            // Graduated pale ribs rising out of a green planting band.
            let ribs = if short { 3 } else { 7 };
            for i in 0..ribs {
                let t = i as f32 / (ribs - 1) as f32 - 0.5;
                let h = 0.72 - 0.76 * t.abs();
                strip(t * 0.80, 0.19 + h / 2., 0.52 / ribs as f32, h, s.wood);
            }
            strip(0., 0.12, 1., 0.14, s.accent);
        }
    }
}
