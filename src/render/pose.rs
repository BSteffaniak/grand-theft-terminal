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
    let o = offset.unrotated(b.yaw, b.pitch, b.roll);
    let d = delta.unrotated(b.yaw, b.pitch, b.roll);
    let (mut enter, mut end) = (0f32, 1f32);
    for (o, d, size) in [
        (o.x, d.x, b.size.x),
        (o.y, d.y, b.size.y),
        (o.z, d.z, b.size.z),
    ] {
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

pub(super) fn camera(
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
    let (length, down) = if driving {
        (8.65, 0.30)
    } else if inside {
        (2.65, 0.16)
    } else {
        (4.55, 0.255)
    };
    let length = length * zoom;
    let pitch = (look.pitch + grade - down).clamp(-1.42, 1.42);
    let mut delta = Pos::new(0., 0., -length).rotated(yaw, pitch, 0.);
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
                let floor = world::height(x, z) + 0.28;
                delta.y = delta.y.max((floor - eye.y) / f);
            }
        }
        for b in blocks {
            // The local avatar is omitted by the caller; do not ignore nearby walls.
            let reach = length + 0.5 * (b.size.x + b.size.y + b.size.z) + 0.2;
            if (b.pos.x - eye.x).abs() > reach || (b.pos.z - eye.z).abs() > reach {
                continue;
            }
            t = t.min(hit(eye, delta, b, 0.19));
        }
    }
    let at_eye = t * length < 0.85;
    let (angle, fov) = if at_eye {
        (
            (look.pitch + grade - 0.10).clamp(-1.45, 1.45),
            (59. * zoom.sqrt()).clamp(32., 90.),
        )
    } else {
        eye.x += delta.x * t;
        eye.y += delta.y * t;
        eye.z += delta.z * t;
        let angle = (-delta.y).atan2(delta.x.hypot(delta.z));
        (
            angle
                + if driving {
                    0.065
                } else if inside {
                    -0.085
                } else {
                    0.
                },
            59.,
        )
    };
    let dir = point(Pos::new(0., 0., 1.).rotated(yaw, angle, 0.));
    let eye = point(eye);
    (
        Camera::new(eye, eye.add_scaled(dir, 1.))
            .fov(f64::from(fov).to_radians())
            .clip(0.08, 155.),
        at_eye,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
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
