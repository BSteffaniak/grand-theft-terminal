//! The model builds assemblies in world space. Mirror Z once, at the BMUX boundary.
use super::{point, rgb};
use crate::{
    model::{Block, Car, Look, Player, Pos},
    world,
};
use bmux_tui_components::{
    raster3d::{Affine, Mesh, Transform},
    world::{Camera, Vec3},
};

pub(crate) fn transform(b: &Block) -> Affine {
    // Static scenery needs neither trigonometry nor rotation products.
    if b.yaw == 0. && b.pitch == 0. && b.roll == 0. {
        return Affine {
            translation: point(b.pos),
            matrix: [
                [b.size.x.into(), 0., 0.],
                [0., b.size.y.into(), 0.],
                [0., 0., b.size.z.into()],
            ],
        };
    }
    // S R_y(yaw) R_x(-pitch) R_z(roll) S, S = diag(1,1,-1).
    Transform::at(point(b.pos))
        .rotated(-f64::from(b.yaw), -f64::from(b.pitch), f64::from(b.roll))
        .scaled(Vec3::new(b.size.x.into(), b.size.y.into(), b.size.z.into()))
        .affine()
}

pub(super) fn wheel() -> Mesh {
    // BMUX cylinders stand on Y. Bake the axle turn before applying the part's
    // non-uniform scale so thickness always follows local X, even on a bank.
    let mut mesh = Mesh::new();
    let unit = Mesh::cylinder(
        Vec3::new(0., -0.5, 0.),
        0.5,
        1.,
        20,
        rgb(0xffffff).rgb().unwrap(),
    );
    mesh.append(
        &unit,
        &Transform::IDENTITY
            .rotated(0., 0., -std::f64::consts::FRAC_PI_2)
            .affine(),
    );
    mesh
}

// Clip a segment in the block's local frame. The camera uses a small clearance;
// rain uses the same test with no expansion so tilted canopies have exact edges.
pub(super) fn hit(start: Pos, delta: Pos, b: &Block, clearance: f32) -> f32 {
    let offset = Pos::new(start.x - b.pos.x, start.y - b.pos.y, start.z - b.pos.z);
    let (o, d) = if b.yaw == 0. && b.pitch == 0. && b.roll == 0. {
        (offset, delta)
    } else {
        (
            offset.unrotated(b.yaw, b.pitch, b.roll),
            delta.unrotated(b.yaw, b.pitch, b.roll),
        )
    };
    clip(o, d, b.size, clearance)
}

fn clip(o: Pos, d: Pos, size: Pos, clearance: f32) -> f32 {
    let (mut enter, mut end) = (0f32, 1f32);
    for (o, d, size) in [(o.x, d.x, size.x), (o.y, d.y, size.y), (o.z, d.z, size.z)] {
        let r = size * 0.5 + clearance;
        if d.abs() < 1e-6 {
            if o.abs() > r {
                return 1.;
            }
            continue;
        }
        let a = (-r - o) / d;
        let h = (r - o) / d;
        enter = enter.max(a.min(h));
        end = end.min(a.max(h));
        if enter > end {
            return 1.;
        }
    }
    enter
}

// Keep presentation history in the viewport pass, not at a Player address:
// network snapshots may replace the entire player vector between paints.
#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
struct Boom {
    anchor: Pos,
    indoor: f32,
    distance: f32,
    zoom: f32,
    hidden: bool,
    height: f32,
}

#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
struct Sample {
    tick: u64,
    pos: Pos,
    airborne: bool,
    speed: f32,
    car: Option<usize>,
}

#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
enum Action {
    Door {
        foot: Pos,
        seat: Pos,
        entering: bool,
    },
    Land(f32),
}

#[derive(Default, Clone)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(super) struct Motion {
    boom: Option<Boom>,
    sample: Option<Sample>,
    action: Option<(u64, Action)>,
    elapsed: u32,
}

impl Motion {
    // Replay only the short transfer between observed poses. The collision
    // root, ride ownership and first-person eye always use the current tick.
    pub(super) fn animate(
        &mut self,
        tick: u64,
        p: &Player,
        seat: usize,
        blocks: &mut Vec<Block>,
        start: usize,
    ) {
        let now = Sample {
            tick,
            pos: p.pos,
            airborne: p.gait.airborne,
            speed: p.vertical_speed,
            car: p.car,
        };
        let Some(old) = self.sample.replace(now) else {
            return;
        };
        if !(old.tick..=old.tick.saturating_add(8)).contains(&tick)
            || old.pos.dist(p.pos) > 4.
            || (old.pos.y - p.pos.y).abs() > 2.
        {
            self.action = None;
            self.boom = None;
            return;
        }
        self.elapsed = (tick - old.tick) as u32;
        // The replicated slide/roll already owns the entire landing pose.
        if now.airborne || crate::people::ground_action(p) {
            self.action = None;
        } else if now.car != old.car {
            // A direct seat transfer has no observed foot pose. Never carry
            // the previous car's door animation across the cut.
            if now.car.is_some() && old.car.is_some() {
                self.action = None;
                return;
            }
            let (foot, seat) = if now.car.is_some() {
                (old.pos, now.pos)
            } else {
                (now.pos, old.pos)
            };
            self.action = Some((
                tick,
                Action::Door {
                    foot,
                    seat,
                    entering: now.car.is_some(),
                },
            ));
        } else if old.airborne {
            self.action = Some((tick, Action::Land((-old.speed / 8.).clamp(0.35, 1.))));
        }
        let Some((at, action)) = self.action else {
            return;
        };
        let t = (tick - at) as f32 / 9.;
        if t >= 1. {
            self.action = None;
            return;
        }
        let mut body = Player {
            pos: p.pos,
            yaw: p.yaw,
            stride: p.stride,
            job: p.job.clone(),
            gait: p.gait,
            perched: p.perched,
            train: p.train,
            ..Default::default()
        };
        let duck = match action {
            Action::Land(weight) => weight * (1. - super::smooth(t)),
            Action::Door {
                foot,
                seat,
                entering,
            } => {
                let u = if entering {
                    super::smooth(t)
                } else {
                    1. - super::smooth(t)
                };
                let from = if entering { foot } else { p.pos };
                let to = if entering { p.pos } else { seat };
                if from.dist(to) > 4. {
                    self.action = None;
                    return;
                }
                body.pos = Pos::new(
                    from.x + (to.x - from.x) * u,
                    from.y + (to.y - from.y + 0.24) * u,
                    from.z + (to.z - from.z) * u,
                );
                let turn = (to.x - from.x).atan2(to.z - from.z) - p.yaw;
                body.yaw += turn.sin().atan2(turn.cos()) * if entering { 1. - u } else { u };
                body.stride = body.stride.wrapping_add((u * 42000.) as u16);
                body.gait.weight = body.gait.weight.max((u * (1. - u) * 20.).round() as u8);
                super::smooth(u * 1.6)
            }
        };
        blocks.truncate(start);
        crate::people::avatar_action(blocks, &body, seat, true, duck, tick);
    }
}

// Test-only observation of the actual pose returned to draw_look. Recomputing
// it after paint would incorrectly advance damping twice per presented frame.
#[cfg(test)]
thread_local! { pub(crate) static LAST_POSE: std::cell::Cell<(f32, bool)> = const { std::cell::Cell::new((0., false)) }; }

#[cfg(test)]
pub(super) fn camera(
    p: &Player,
    blocks: &[Block],
    first: bool,
    inside: bool,
    look: Look,
    car: Option<&Car>,
) -> (Camera, bool) {
    Motion::default().camera(p, blocks, first, inside, look, car)
}

impl Motion {
    pub(super) fn camera(
        &mut self,
        p: &Player,
        blocks: &[Block],
        first: bool,
        inside: bool,
        look: Look,
        car: Option<&Car>,
    ) -> (Camera, bool) {
        let driving = car.is_some();
        let (mut eye, grade) = if let Some(car) = car {
            // Locate the thin roof panel in body space: the van is taller than
            // the coupe. Keep the eye clear of the solid cabin and the boom margin.
            let roof = blocks
                .iter()
                .filter(|b| {
                    b.yaw == car.yaw
                        && b.pitch == car.pitch
                        && b.roll == car.roll
                        && b.size.x > 1.
                        && b.size.z > 1.
                        && b.size.y < 0.2
                        && b.pos.dist(car.pos) < 1.
                })
                .map(|b| {
                    Pos::new(
                        b.pos.x - car.pos.x,
                        b.pos.y - car.pos.y,
                        b.pos.z - car.pos.z,
                    )
                    .unrotated(car.yaw, car.pitch, car.roll)
                    .y + b.size.y * 0.5
                })
                .filter(|y| *y < 2.5)
                .fold(1.55, f32::max);
            let socket = Pos::new(0., roof + 0.33, 0.).rotated(car.yaw, car.pitch, car.roll);
            let local =
                Pos::new(look.yaw.sin(), 0., look.yaw.cos()).rotated(car.yaw, car.pitch, car.roll);
            (
                Pos::new(
                    car.pos.x + socket.x,
                    car.pos.y + socket.y,
                    car.pos.z + socket.z,
                ),
                local.y.clamp(-1., 1.).asin(),
            )
        } else {
            (Pos::new(p.pos.x, p.pos.y + 1.63, p.pos.z), 0.)
        };
        let yaw = p.yaw + look.yaw;
        let zoom = look.zoom.clamp(0.35, 3.);
        let last = self.boom.take().filter(|b| {
            !first
                && !driving
                && b.zoom == zoom
                && p.pos.dist(b.anchor) < 2.5
                && (p.pos.y - b.anchor.y).abs() < 1.
        });
        let dt = if self.sample.is_some() {
            self.elapsed as i32
        } else {
            1
        };
        // Follow each tread softly, but never drag the orbit through a landing
        // or ceiling. Sweep the compensated pivot before extending the boom.
        if let Some(b) = last
            && !p.gait.airborne
            && p.train.is_none()
        {
            let dy = ((b.height - eye.y) * 0.65_f32.powi(dt)).clamp(-0.18, 0.12);
            if dy.abs() > 0.001 {
                let lift = Pos::new(0., dy, 0.);
                if !blocks.iter().any(|b| {
                    let reach = 0.5 * (b.size.x + b.size.y + b.size.z) + 0.4;
                    (b.pos.x - eye.x).abs() < reach
                        && (b.pos.z - eye.z).abs() < reach
                        && (b.pos.y - eye.y).abs() < reach
                        && hit(eye, lift, b, 0.19) < 1.
                }) {
                    eye.y += dy;
                }
            }
        }
        let indoor = if inside { 1. } else { 0. };
        let indoor = last.map_or(indoor, |b| {
            b.indoor + (indoor - b.indoor) * (1. - 0.76_f32.powi(dt))
        });
        let (length, down) = if driving {
            (8.65, 0.30)
        } else {
            (4.55 - indoor * 1.4, 0.255 - indoor * 0.105)
        };
        let length = length * zoom;
        let pitch = (look.pitch + grade - down).clamp(-1.42, 1.42);
        let mut delta = Pos::new(0., 0., -length).rotated(yaw, pitch, 0.);
        // Sweep the whole diagonal including the shoulder, not a final lateral
        // nudge that could put the lens through the jamb. Keep the gaze parallel.
        if !driving {
            delta.x += yaw.cos() * 0.56 * indoor;
            delta.z -= yaw.sin() * 0.56 * indoor;
        }
        let mut t = if first { 0f32 } else { 1. };
        if !first {
            // Lift a low orbit above the grade instead of collapsing the boom into
            // the player. Underground trains must not collide with the surface above.
            if p.train.is_none() {
                let samples = (length / 0.4).ceil() as usize;
                for i in 1..=samples {
                    let f = i as f32 / samples as f32;
                    let x = eye.x + delta.x * f;
                    let z = eye.z + delta.z * f;
                    let floor = world::mesh_height(x, z) + 0.28;
                    delta.y = delta.y.max((floor - eye.y) / f);
                }
            }
            for b in blocks {
                // The local avatar is omitted by the caller; do not ignore nearby walls.
                let reach = length
                    + if driving { 0. } else { 0.56 }
                    + 0.5 * (b.size.x + b.size.y + b.size.z)
                    + 0.2;
                if (b.pos.x - eye.x).abs() > reach || (b.pos.z - eye.z).abs() > reach {
                    continue;
                }
                t = t.min(hit(eye, delta, b, 0.19));
            }
        }
        let mut at_eye = t * length < 0.85;
        if !first && !driving {
            // Retract immediately; damp only recovery, and keep the avatar hidden
            // until its head is safely out of the near field. A deliberately short
            // zoom must still be able to recover from a wall.
            let mut distance = length * t;
            if let Some(b) = last {
                if distance > b.distance {
                    distance = (b.distance
                        + (distance - b.distance + 0.01 / 0.26) * (1. - 0.74_f32.powi(dt)))
                    .min(distance);
                }
                at_eye = distance < if b.hidden { length.min(1.18) } else { 0.85 };
            }
            self.boom = Some(Boom {
                anchor: p.pos,
                indoor,
                distance,
                zoom,
                hidden: at_eye,
                height: eye.y,
            });
            t = distance / length;
        }
        let (angle, fov) = if at_eye {
            (
                (look.pitch + grade - 0.10).clamp(-1.45, 1.45),
                if first || driving {
                    (59. * zoom.sqrt()).clamp(32., 90.)
                } else {
                    59.
                },
            )
        } else {
            eye.x += delta.x * t;
            eye.y += delta.y * t;
            eye.z += delta.z * t;
            let angle = (-delta.y).atan2(delta.x.hypot(delta.z));
            (angle + if driving { 0.065 } else { -0.035 * indoor }, 59.)
        };
        let dir = point(Pos::new(0., 0., 1.).rotated(yaw, angle, 0.));
        #[cfg(test)]
        LAST_POSE.set((eye.dist(p.pos), at_eye));
        let eye = point(eye);
        (
            Camera::new(eye, eye.add_scaled(dir, 1.))
                .fov(f64::from(fov).to_radians())
                .clip(0.08, 155.),
            at_eye,
        )
    }
}

// Non-shipping fixture: go through the same BMUX mesh, depth, lighting and
// cell conversion paths as play, without inserting a room into the world.
#[cfg(test)]
pub(crate) fn calibration(
    cx: &mut bmux_tui::paint::PaintCx<'_, '_>,
    area: bmux_tui::geometry::Rect,
    glyph: bool,
    first: bool,
    step: u16,
) {
    use super::{Environment, Instance, Pass, View, Weather};
    let p = Player {
        pos: Pos::new(0., 0., f32::from(step) * 3.1 / 30.),
        ..Default::default()
    };
    let mut blocks = vec![];
    let mut slab =
        |x, y, z, w, h, d, color| blocks.push(Block::new(Pos::new(x, y, z), w, h, d, color));
    // Seven-metre gallery; 4 m and 9 m deep rooms, with 1 x 2.2 m doors.
    slab(0., -0.09, 5., 12., 0.18, 20., 0x617384);
    slab(0., 7.1, 1., 12., 0.2, 12., 0xb3c5c9);
    for x in [-6., 6.] {
        slab(x, 3.5, 1., 0.1, 7., 12., 0x85b0b5);
    }
    for i in -5..=14 {
        slab(0., 0.005, i as f32, 12., 0.01, 0.045, 0xc1d2da);
    }
    for i in -5..=5 {
        slab(i as f32, 0.006, 5., 0.045, 0.01, 20., 0xc1d2da);
    }
    slab(0., 3.5, 6., 2., 7., 0.15, 0x466275);
    for i in 1..7 {
        slab(0., i as f32, 5.9, 0.45, 0.06, 0.04, 0xffd567);
    }
    for (side, depth) in [(-1., 4.), (1., 9.)] {
        let x = side * 1.5;
        slab(side * 4., 3.5, 6., 4., 7., 0.15, 0x468083);
        slab(x, 4.6, 6., 1., 4.8, 0.15, 0x468083);
        for dx in [-0.56, 0.56] {
            slab(x + dx, 1.1, 5.9, 0.12, 2.2, 0.1, 0xe49c50);
        }
        slab(x, 2.26, 5.9, 1.24, 0.12, 0.1, 0xffcb77);
        slab(side * 3., 1.5, 6. + depth, 6., 3., 0.1, 0xba7761);
        slab(side * 3., 3., 6. + depth / 2., 6., 0.1, depth, 0xe8d9b4);
    }
    slab(0., 1.5, 10.5, 0.1, 3., 9., 0x995c4c);
    let resident = blocks.len();
    crate::people::person(
        &mut blocks,
        Pos::new(0., 0., 4.5),
        std::f32::consts::PI,
        1_000_001,
        0.,
        false,
        true,
    );
    let height = blocks[resident..]
        .iter()
        .map(|b| b.pos.y + b.size.y / 2.)
        .fold(0., f32::max);
    for b in &mut blocks[resident..] {
        b.pos.y *= 1.8 / height;
        b.size.y *= 1.8 / height;
    }
    let (lens, hidden) = camera(&p, &blocks, first, true, Look::default(), None);
    if !hidden {
        crate::people::person(
            &mut blocks,
            p.pos,
            0.,
            1_000_000,
            f32::from(step) * 0.35,
            step > 0,
            true,
        );
    }
    let view = View::new(&lens, area.size(), 2.).unwrap();
    let mut pass = Pass::default();
    let env = Environment::default();
    pass.frame.resize(area.size());
    pass.raster.begin(&mut pass.frame, &view, &env);
    for b in blocks {
        if !crate::mesh::emit(&b, &mut pass.raster, &mut pass.frame, &view, &env) {
            pass.raster.draw(
                &mut pass.frame,
                &view,
                &env,
                &pass.cube,
                &Instance::new(transform(&b)).tinted(rgb(b.color).rgb().unwrap()),
            );
        }
    }
    pass.raster.finish(&mut pass.frame, &env);
    pass.paint(
        cx,
        area,
        &view,
        glyph,
        Weather::new(157500, 1., 0xb8a0ff, false, false),
        None,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn axis_aligned_blocks_match_rotated_path() {
        let b = Block::new(Pos::new(2., 3., -1.), 1.5, 2., 0.25, 0);
        let reference = Transform::at(point(b.pos))
            .rotated(-0., -0., 0.)
            .scaled(Vec3::new(1.5, 2., 0.25))
            .affine();
        assert_eq!(transform(&b), reference);
        for start in [b.pos, Pos::new(2.75, 4., 0.), Pos::new(2., 5., -1.)] {
            let o = Pos::new(start.x - b.pos.x, start.y - b.pos.y, start.z - b.pos.z);
            for delta in [
                Pos::new(0., -3., 0.),
                Pos::new(1e-7, 0., -2.),
                Pos::new(-1., -2., 0.3),
            ] {
                for clearance in [0., 0.15] {
                    let expected = clip(
                        o.unrotated(0., 0., 0.),
                        delta.unrotated(0., 0., 0.),
                        b.size,
                        clearance,
                    );
                    assert_eq!(hit(start, delta, &b, clearance), expected);
                }
            }
        }
    }

    #[test]
    fn mirrored_pose_matches_assembly_and_inverse() {
        let origin = Pos::new(11., -4., 8.);
        let part = Block::part(
            origin,
            Pos::new(0.8, 0.3, 1.2),
            Pos::new(0.3, 0.7, 0.8),
            0,
            1.1,
            0.28,
            -0.17,
        );
        let m = transform(&part);
        for v in [
            Pos::new(1., 0., 0.),
            Pos::new(0., 1., 0.),
            Pos::new(0., 0., 1.),
            Pos::new(-0.5, 0.5, 0.5),
        ] {
            let scaled = Pos::new(v.x * part.size.x, v.y * part.size.y, v.z * part.size.z);
            let offset = scaled.rotated(part.yaw, part.pitch, part.roll);
            let expected = point(part.pos).add_scaled(point(offset), 1.);
            let actual = m.apply(point(v));
            assert!(actual.add_scaled(expected, -1.).length() < 1e-6);
            let local = offset.unrotated(part.yaw, part.pitch, part.roll);
            assert!(point(local).add_scaled(point(scaled), -1.).length() < 1e-6);
        }
        let normal = Pos::new(0., 1., 0.).rotated(part.yaw, part.pitch, part.roll);
        let start = Pos::new(
            part.pos.x + normal.x,
            part.pos.y + normal.y,
            part.pos.z + normal.z,
        );
        let ray = Pos::new(-normal.x, -normal.y, -normal.z);
        assert!((hit(start, ray, &part, 0.) - 0.65).abs() < 1e-5);
    }

    #[test]
    fn tire_rings_are_normal_to_local_x() {
        let mesh = wheel();
        let mut rim = 0;
        for v in mesh.vertices() {
            let p = v.position;
            assert!((p.x.abs() - 0.5).abs() < 1e-6);
            let radius = p.y.hypot(p.z);
            if radius > 1e-6 {
                assert!((radius - 0.5).abs() < 1e-6);
                rim += 1;
            }
        }
        assert!(rim >= 40);
    }

    #[test]
    fn transfer_and_landing_are_local_bounded_and_tick_driven() {
        let mut m = Motion::default();
        let mut p = Player::default();
        let prefix = Block::new(p.pos, 1., 1., 1., 42);
        let mut draw = |tick, p: &Player| {
            let mut v = vec![prefix];
            if p.car.is_none() {
                crate::people::avatar(&mut v, p, 0, true);
            }
            m.animate(tick, p, 0, &mut v, 1);
            assert_eq!(v[0].color, 42);
            v.into_iter()
                .skip(1)
                .find(|b| b.shape == crate::model::Shape::Face)
                .map(|b| b.pos)
        };
        let standing = draw(1, &p).unwrap();
        p.pos.x = 2.;
        p.car = Some(0);
        let step = draw(2, &p).unwrap();
        let mid = draw(6, &p).unwrap();
        assert!(step.x < mid.x && mid.x < 2.);
        assert_eq!(Some(mid), draw(6, &p));
        assert!(draw(11, &p).is_none());
        p.car = None;
        p.pos.x = 0.;
        assert!(draw(12, &p).unwrap().x > 1.5);
        p.gait.airborne = true;
        p.vertical_speed = -6.;
        draw(16, &p);
        p.gait.airborne = false;
        p.vertical_speed = 0.;
        assert!(draw(17, &p).unwrap().y < standing.y);
        assert_eq!(draw(27, &p), Some(standing));
    }

    #[test]
    fn switching_cars_cancels_the_previous_door_pose() {
        for tick in [2, 3] {
            let mut motion = Motion::default();
            let mut p = Player::default();
            let mut blocks = Vec::new();
            motion.animate(1, &p, 0, &mut blocks, 0);
            p.car = Some(0);
            p.pos.x += 1.;
            motion.animate(2, &p, 0, &mut blocks, 0);
            assert!(matches!(motion.action, Some((2, Action::Door { .. }))));
            blocks.clear();
            p.car = Some(1);
            p.pos.x += 1.;
            motion.animate(tick, &p, 0, &mut blocks, 0);
            assert!(motion.action.is_none());
            assert!(blocks.is_empty());
        }
    }

    #[test]
    fn landing_does_not_replace_a_slide_or_roll() {
        for speed in [-0.5, 0.5] {
            let mut m = Motion::default();
            let mut p = Player {
                vertical_speed: -6.,
                ..Default::default()
            };
            p.gait.airborne = true;
            let mut blocks = Vec::new();
            m.animate(1, &p, 0, &mut blocks, 0);
            p.gait.airborne = false;
            p.vertical_speed = speed;
            crate::people::avatar(&mut blocks, &p, 0, true);
            let expected = blocks.clone();
            m.animate(2, &p, 0, &mut blocks, 0);
            assert!(m.action.is_none());
            assert_eq!(blocks.len(), expected.len());
            for (a, b) in blocks.iter().zip(expected) {
                assert_eq!((a.pos, a.pitch), (b.pos, b.pitch));
            }
        }
    }

    #[test]
    fn tread_damping_is_seat_local_and_does_not_lag_first_person() {
        let mut m = Motion::default();
        let mut p = Player::default();
        let mut view = |tick, p: &Player, first| {
            m.animate(tick, p, 0, &mut vec![], 0);
            m.camera(p, &[], first, true, Look::default(), None).0.eye.y
        };
        let base = view(1, &p, false);
        p.pos.y = 0.2;
        let step = view(2, &p, false);
        assert!(step > base && step < base + 0.2);
        assert_eq!(step, view(2, &p, false));
        assert!(view(4, &p, false) > step);
        assert!((view(5, &p, true) - 1.83).abs() < 0.001);
    }

    #[test]
    fn indoor_boom_sweeps_shoulder_and_recovers_only_with_clearance() {
        let p = Player::default();
        let mut motion = Motion::default();
        let mut view =
            |blocks: &[Block]| motion.camera(&p, blocks, false, true, Look::default(), None);
        let (clear, _) = view(&[]);
        assert!(clear.eye.x > 0.5 && clear.eye.z > 3.);
        let jamb = Block::new(Pos::new(0.44, 2., -2.), 0.12, 4., 0.12, 0);
        assert!(view(&[jamb]).0.eye.z < 1.8);
        let wall = |z| Block::new(Pos::new(0., 2., z), 5., 4., 0.1, 0);
        assert!(view(&[wall(-0.95)]).1);
        for _ in 0..10 {
            assert!(view(&[wall(-1.23)]).1);
        }
        let (released, hidden) = view(&[]);
        assert!(!hidden && released.eye.z < 2.);
        for _ in 0..20 {
            view(&[]);
        }
        assert_eq!(view(&[]).0.eye, clear.eye);
    }

    #[test]
    fn square_metres_and_near_clip_match_the_bmux_lens() {
        use bmux_tui_components::raster3d::View;
        let p = Player::default();
        for zoom in [0.35, 1., 3.] {
            let look = Look {
                pitch: 0.1,
                zoom,
                ..Default::default()
            };
            let (lens, _) = camera(&p, &[], true, true, look, None);
            assert!((lens.eye.y - 1.63).abs() < 1e-6);
            let fov = (59. * zoom.sqrt()).clamp(32., 90.);
            assert!((lens.fov_y.to_degrees() - f64::from(fov)).abs() < 1e-5);
            for (w, h) in [(80, 24), (120, 40), (200, 64), (60, 40)] {
                let view = View::new(&lens, bmux_tui::geometry::Size::new(w, h), 2.).unwrap();
                let project = |x, y, d: f64| view.project(Vec3::new(x, lens.eye.y + y, -d));
                assert!(project(0., 0., 0.079).is_none());
                assert!(project(0., 0., 0.081).is_some());
                let a = project(0., 0., 5.).unwrap();
                let b = project(1., 1., 5.).unwrap();
                assert!(((b[0] - a[0]) - (a[1] - b[1])).abs() < 1e-6);
                assert!((b[0] - a[0] - f64::from(h) / (5. * (lens.fov_y / 2.).tan())).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn orbit_uses_relative_heading_positive_pitch_and_distance() {
        let p = Player {
            yaw: 0.4,
            ..Player::default()
        };
        let mut look = Look {
            yaw: std::f32::consts::FRAC_PI_2 - p.yaw,
            pitch: 0.2,
            zoom: 1.,
        };
        let view = |look, first| camera(&p, &[], first, false, look, None).0;
        let a = view(look, false);
        assert!(a.eye.x < -4. && a.eye.z.abs() < 1e-5);
        look.zoom = 2.;
        let b = view(look, false);
        assert!((b.eye.x - 2. * a.eye.x).abs() < 1e-5);
        let c = view(look, true);
        assert!(c.target.y > c.eye.y && c.target.x > c.eye.x);
        look.pitch = -0.55;
        assert!(view(look, false).eye.y > b.eye.y);
    }
}
