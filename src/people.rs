//! Articulation in metres, with the ground between the feet as the root.
use crate::model::{Block, Gait, Player, Pos, Shape};
use std::f32::consts::{PI, TAU};

mod street;
#[cfg(feature = "client")]
pub(crate) use street::receiving_bay;
pub(crate) use street::{blocked, blocks, interact, prompt};

const PLAYER: u32 = 1_000_000;
const SKIN: [u32; 7] = [
    0x784534, 0xcc8862, 0xe8b186, 0x995d40, 0xf0c6a4, 0x58342b, 0xb97550,
];
const HAIR: [u32; 6] = [0x261e26, 0x50322b, 0xbc874c, 0x1d1920, 0x833d2b, 0xaaa29a];
const CLOTH: [u32; 9] = [
    0x296b74, 0x903d50, 0xd28a32, 0x494364, 0x395980, 0x758653, 0xbd5838, 0x444653, 0xc5ad87,
];
const DENIM: [u32; 5] = [0x293d56, 0x343341, 0x46627b, 0x534339, 0x263436];
const SEATS: [u32; 6] = [0x138aa5, 0xe05338, 0x7752b8, 0xe8aa29, 0x388959, 0xcb467e];

// Offset down a bone, with optional forward displacement in the same frame.
fn along(p: Pos, pitch: f32, down: f32, forward: f32) -> Pos {
    let (s, c) = pitch.sin_cos();
    Pos::new(
        p.x,
        p.y - down * c + forward * s,
        p.z + down * s + forward * c,
    )
}

pub(crate) fn person(
    out: &mut Vec<Block>,
    feet: Pos,
    yaw: f32,
    id: u32,
    phase: f32,
    moving: bool,
    near: bool,
) {
    let gait = Gait {
        weight: if moving { Gait::STEPS } else { 0 },
        ..Default::default()
    };
    draw(
        out,
        feet,
        yaw,
        id,
        phase,
        Motion {
            gait,
            ..Default::default()
        },
        near,
    );
}

#[cfg(test)]
pub(crate) fn avatar(out: &mut Vec<Block>, p: &Player, seat: usize, near: bool) {
    avatar_action(out, p, seat, near, 0., 0);
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Task {
    #[default]
    Free,
    Push,
    Study,
    Lunch,
    Cold,
    Mail,
}

#[derive(Default, Clone, Copy)]
enum Move {
    #[default]
    Normal,
    Wall,
    Kick(f32),
    Slide(f32),
    Roll(f32),
}

// Only grounded, unperched players encode action time in the speed field.
pub(crate) fn ground_action(p: &Player) -> bool {
    !p.gait.airborne && !p.perched && p.vertical_speed != 0. && p.vertical_speed.abs() <= 1.
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[derive(Default, Clone, Copy)]
struct Motion {
    gait: Gait,
    action: Move,
    tick: u64,
    task: Task,
    cycle: Option<f32>,
    duck: f32,
    vertical: f32,
    grade: f32,
    pull: f32,
}

// Probe stationary support either side of the root, not the bare terrain
// under a building. Reject layer changes and moving platforms off our level.
fn support_grade(p: &Player, yaw: f32, tick: u64) -> f32 {
    if p.gait.airborne || p.perched || p.train.is_some() || p.gait.weight == 0 {
        return 0.;
    }
    let (s, c) = yaw.sin_cos();
    let rise = |d: f32| {
        let q = Pos::new(p.pos.x + s * d, p.pos.y, p.pos.z + c * d);
        crate::world::walk(q, 0., 0., tick).y - p.pos.y
    };
    let (a, b) = (rise(-0.32), rise(0.32));
    if a.abs().max(b.abs()) > 0.29 || a * b > 0.001 {
        return 0.;
    }
    ((b - a) / 0.64).clamp(-0.7, 0.7)
}

pub(crate) fn avatar_action(
    out: &mut Vec<Block>,
    p: &Player,
    seat: usize,
    near: bool,
    duck: f32,
    tick: u64,
) {
    let drift = p.drift[0].hypot(p.drift[1]);
    let action = if p.perched && p.gait.airborne {
        Move::Wall
    } else if p.gait.airborne
        && p.vertical_speed > 0.
        && drift > 0.21
        && p.drift[0] * p.yaw.sin() + p.drift[1] * p.yaw.cos() < -0.1
    {
        // A kick leaves the wall backwards, faster than a normal run.
        // Forward rooftop leaps share the boost but not the push-off pose.
        Move::Kick(ease((drift - 0.21) / 0.10) * ease(p.vertical_speed / 5.))
    } else if !ground_action(p) {
        Move::Normal
    } else if p.vertical_speed < 0. {
        Move::Slide(1. + p.vertical_speed)
    } else {
        Move::Roll(1. - p.vertical_speed)
    };
    let phase = f32::from(p.stride) * TAU / 65536.;
    let mut gait = p.gait;
    if matches!(action, Move::Wall) {
        gait.heading = 0;
    }
    let yaw = p.yaw + f32::from(gait.heading).to_radians();
    let motion = Motion {
        gait,
        action,
        tick,
        task: match p.job.as_str() {
            "Express" => Task::Mail,
            "Cold drop" => Task::Cold,
            _ => Task::Free,
        },
        cycle: None,
        duck: duck.clamp(0., 1.),
        vertical: p.vertical_speed,
        grade: if near {
            support_grade(p, yaw, tick)
        } else {
            0.
        },
        // The jump solver resolves the ledge on the final rising tick.
        // Animate the attempt, not a persistent hang on every perched pose.
        pull: if matches!(action, Move::Normal)
            && p.gait.airborne
            && p.jump_held
            && p.jump_floor.is_none()
            && drift > 0.01
        {
            (1. - p.vertical_speed.abs() / 2.4).clamp(0., 1.)
        } else {
            0.
        },
    };
    draw(out, p.pos, yaw, PLAYER + seat as u32, phase, motion, near);
}

// Phase zero is mid-stance. In contact, cancel root travel exactly. During
// recovery a cubic matches that velocity at both ends, lifting the heel early.
fn step(t: f32, length: f32, stance: f32, weight: f32, run: f32) -> (f32, f32, f32) {
    let half = stance * 0.5;
    let u = ((t - half) / (1. - stance)).clamp(0., 1.);
    let reach = length * (u * u * (3. - 2. * u) - t);
    let arc = (PI * u).sin().max(0.);
    // Ease vertical and angular velocities to zero at toe-off and touchdown.
    // Use the same envelope so the tilted toe never outruns its clearance.
    let arc = arc * arc * (2. - arc);
    let lift = arc * (0.135 + run * (0.27 + 0.075 * (TAU * u).sin()));
    let pitch = arc * (0.55 - u) * (-0.65 - run * 1.65);
    (weight * reach, weight * lift, weight * pitch)
}

fn draw(
    out: &mut Vec<Block>,
    feet: Pos,
    yaw: f32,
    id: u32,
    phase: f32,
    motion: Motion,
    near: bool,
) {
    let Motion {
        action,
        gait,
        tick,
        task,
        cycle,
        duck,
        vertical,
        grade,
        pull,
    } = motion;
    use Shape::*;
    let player = id >= PLAYER;
    // Mix adjacent street IDs before selecting independent wardrobe details.
    let seed = id.wrapping_add(173).wrapping_mul(0x9e3779b9);
    let bits = (seed ^ (seed >> 16)) as usize;
    let skin = SKIN[bits % SKIN.len()];
    let hair = HAIR[(bits >> 5) % HAIR.len()];
    let top = if player {
        SEATS[(id - PLAYER) as usize % SEATS.len()]
    } else {
        CLOTH[(bits >> 9) % CLOTH.len()]
    };
    let jeans = DENIM[(bits >> 14) % DENIM.len()];
    let trim = if player {
        0xffedc1
    } else {
        CLOTH[(bits >> 19) % CLOTH.len()]
    };
    let pushing = task == Task::Push;
    let coat = !player && !pushing && bits & 3 == 1;
    let bag = !pushing && (bits & 12 == 4 || player || matches!(task, Task::Study | Task::Cold));
    let scale = if player || pushing {
        1.0
    } else {
        0.94 + ((bits >> 22) & 15) as f32 * 0.007
    };
    let build = 0.93 + ((bits >> 26) & 7) as f32 * 0.026;
    let v = Pos::new;
    let scaled = |p: Pos| v(p.x * scale, p.y * scale, p.z * scale);
    // Fold before turning over; unfold only after both soles are underneath.
    let (slide, curl, spin) = match action {
        Move::Slide(t) => (ease(t / 0.16) * ease((1. - t) / 0.28), 0., 0.),
        Move::Roll(t) => (
            0.,
            ease(t / 0.2) * ease((1. - t) / 0.22),
            -TAU * ease((t - 0.16) / 0.66),
        ),
        _ => (0., 0., 0.),
    };
    let fold = slide + curl;
    let wall = matches!(action, Move::Wall);
    let kick = if let Move::Kick(push) = action {
        push
    } else {
        0.
    };
    let travel = ease(vertical.abs() / 0.8);
    let (weight, run) = gait.blend();
    let (sin, cos) = phase.sin_cos();
    // Don't cycle the limbs in mid-air. Speed distinguishes launch,
    // apex and bracing for contact even when stride has stopped advancing.
    let air = if gait.airborne { 1. } else { 0. };
    let rise = air * (vertical / 5.5).clamp(0., 1.);
    let brace = air * (-vertical / 5.).clamp(0., 1.);
    let tuck = air - brace - 0.55 * rise;
    let stairs = weight * (grade.abs() * 2.5).min(1.);
    let climb = weight * (grade * 2.).clamp(0., 1.);
    let drive = weight * (1. - fold) * (1. - air) * (1. - 0.8 * duck);
    let (stride, swing) = (drive * sin, drive * cos);
    // Transfer weight onto the planted side. Turn the chest opposite the
    // leading leg, keeping the head facing travel and both feet on their paths.
    // Never use the stopped stride as a clock. Seed neighbours independently;
    // callers without a simulation tick still get a stable resting pose.
    let idle = (1. - fold) * (1. - weight) * (1. - air) * (1. - duck);
    let beat = (tick % 120) as f32 * TAU / 120. + (bits & 31) as f32;
    let breath = idle * beat.sin();
    let glance = idle * ((tick % 270) as f32 * TAU / 270. + (bits >> 8 & 31) as f32).sin();
    let sway = if pushing {
        0.
    } else {
        -0.036 * swing + 0.023 * glance
    };
    let look = -f32::from(gait.heading).to_radians() * (1. - fold);
    let twist = if pushing {
        0.
    } else {
        (0.17 + 0.11 * run) * stride + 0.36 * look + 0.065 * glance
    };
    let (s, c) = twist.sin_cos();
    let chest = |x: f32, y: f32, z: f32| v(sway + c * x + s * z, y, c * z - s * x);
    let start = out.len();
    let mut bottom = f32::INFINITY;
    let mut emit = |shape, color, mut center: Pos, size: Pos, mut pitch: f32, turn| {
        if curl > 0. {
            // Rotate every attachment in the same local frame. Track the lowest
            // support as it passes from soles to palms, pack and back to soles.
            center = along(
                v(center.x, 0.44, 0.),
                spin,
                0.44 - center.y,
                center.z - 0.31 * curl,
            );
            pitch += spin;
            let (s, c) = pitch.sin_cos();
            bottom = bottom.min(center.y - 0.5 * (c.abs() * size.y + s.abs() * size.z));
        }
        let size = scaled(size);
        let mut b = Block::part(feet, scaled(center), size, color, yaw, 0., 0.).shaped(shape);
        b.yaw += turn;
        b.pitch = pitch;
        out.push(b);
    };
    let mut part = |shape, color, center, size, pitch| emit(shape, color, center, size, pitch, 0.);
    let mut hip = 0.95 - 0.062 * stride * stride;
    let lean = if pushing {
        0.13
    } else {
        0.014 * breath
            + drive * (0.038 + 0.125 * run)
            + 0.16 * climb
            + 0.18 * rise
            + 0.10 * tuck
            + 0.52 * duck
            + 0.22 * pull
    };
    let lean = if wall {
        0.24 + 0.10 * travel + 0.045 * vertical.tanh()
    } else {
        lean * (1. - fold) - 0.32 * slide + 1.36 * curl - 0.55 * kick
    };
    let mut targets = [(0., 0., 0.); 2];
    // Scheduled commuters cover a metre in 22 ticks, one cycle in 30.
    // Cancel body scale so shorter walkers don't slide during contact.
    let length = if player {
        gait.cycle()
    } else {
        cycle.unwrap_or(30. / 22.) / scale
    };
    if player {
        // Walk vaults over the support leg; running compresses it then rebounds.
        let bob = sin * sin;
        hip = 0.95 + drive * (-0.1 * bob + run * (0.195 * bob - 0.12));
    }
    if !wall && (weight > 0. || gait.airborne) {
        let stance = if player { 0.52 - 0.28 * run } else { 0.5 };
        for (i, target) in targets.iter_mut().enumerate() {
            *target = step(
                (phase / TAU + i as f32 * 0.5).rem_euclid(1.),
                length,
                stance,
                weight,
                run,
            );
            if gait.airborne {
                let lead = if i == 0 { 1. } else { -1. };
                let lift = if i == 0 {
                    0.37 * tuck + 0.13 * rise
                } else {
                    0.22 * tuck
                };
                *target = (
                    lead * (0.32 - 0.22 * brace),
                    0.025 + lift,
                    lead * 0.31 * tuck - 0.24 * rise,
                );
            } else {
                // Keep horizontal stance travel; raise the swing foot early
                // enough to clear a riser in either direction.
                let clearance = (target.1 / 0.135).clamp(0., 1.);
                target.1 += (grade * target.0).clamp(-0.23, 0.23) + 0.14 * stairs * clearance;
            }
            let (reach, lift, _) = *target;
            hip = hip.min(0.08 + lift + (0.878_f32.powi(2) - reach * reach).max(0.).sqrt());
        }
    }
    hip -= 0.007 * (idle - breath);
    hip -= 0.245 * duck + 0.055 * brace;
    // Opposite hand and foot recover together. Signed stride reverses the
    // same 1.5 m stroke on descent; planted grips cancel root travel.
    let stroke = |side: f32| {
        let t = (phase / TAU + if side > 0. { 0.25 } else { 0.75 }).rem_euclid(1.);
        let (reach, lift, _) = step(t, 1.5, 0.5, travel, 0.);
        (reach, lift)
    };
    if wall {
        hip = 0.91 + 0.025 * travel * cos * cos;
    } else {
        hip = hip * (1. - fold) + 0.18 * slide + 0.42 * curl;
    }
    for (target, side) in targets.iter_mut().zip([-1., 1.]) {
        if wall {
            let (rise, lift) = stroke(-side);
            *target = (
                0.29 - lift,
                0.41 + rise + 0.05 * side * (1. - travel),
                -0.15,
            );
        } else if kick > 0. {
            target.0 += (0.35 * side - target.0) * kick;
            target.1 += (0.32 + 0.18 * side - target.1) * kick;
        } else if fold > 0. {
            let heel = if side < 0. { 0.84 } else { 0.54 };
            target.0 = target.0 * (1. - fold) + heel * slide + 0.18 * curl;
            target.1 = target.1 * (1. - fold) + 0.015 * slide;
            target.2 = target.2 * (1. - fold) + 0.32 * slide;
        }
    }
    // Vary shoulder and hip breadth independently of stature.
    let shoulders = 0.94 + ((bits >> 11) & 7) as f32 * 0.018;
    let width = 0.43 * build * shoulders;
    // Rotate the whole upper body about the pelvis, including the pack
    // and shoulder sockets, so they stay attached during a deep duck.
    let spine = |x, height: f32, depth| along(v(x, hip, 0.), -lean, -height, depth);
    part(
        Trousers,
        jeans,
        v(0., hip, 0.),
        v(0.36 * build, 0.205, 0.255),
        0.,
    );
    let mut torso = |shape, color, center: Pos, size, pitch| {
        emit(
            shape,
            color,
            chest(center.x, center.y, center.z),
            size,
            pitch,
            twist,
        );
    };
    if coat {
        torso(
            Coat,
            top,
            spine(0., 0.18, 0.),
            v(width + 0.025, 0.77, 0.31),
            -lean,
        );
    } else {
        torso(
            Jacket,
            top,
            spine(0., 0.27, 0.),
            v(width, 0.59, 0.285),
            -lean,
        );
    }
    // The pack and its pocket ride on the same rotating frame as the jacket.
    if bag {
        let cargo = match task {
            Task::Cold => 0x65cedb,
            Task::Mail => 0xe89732,
            _ => 0x253044,
        };
        torso(
            Satchel,
            cargo,
            spine(0., 0.282, -0.178),
            v(0.298, 0.395, 0.192),
            -lean,
        );
        if near {
            torso(
                Satchel,
                if matches!(task, Task::Mail | Task::Cold) {
                    cargo
                } else {
                    top
                },
                spine(0., 0.215, -0.268),
                v(0.23, 0.186, 0.084),
                -lean,
            );
            torso(
                Sole,
                trim,
                spine(0., 0.23, -0.308),
                v(0.18, 0.036, 0.015),
                -lean,
            );
        }
    }
    if near {
        // Reflective workwear and the insulated carrier's white cross.
        if pushing || task == Task::Cold {
            for depth in [-0.142, 0.142] {
                torso(
                    Sole,
                    0xe6f36b,
                    spine(0., 0.29, depth),
                    v(width * 0.92, 0.065, 0.035),
                    -lean,
                );
            }
        }
        if task == Task::Cold {
            torso(
                Sole,
                trim,
                spine(0., 0.23, -0.308),
                v(0.036, 0.14, 0.015),
                -lean,
            );
        }
        // Sloped shoulder caps cover the sleeve socket through arm rotation.
        for side in [-1., 1.] {
            torso(
                Knuckle,
                if player { trim } else { top },
                spine(side * width * 0.46, 0.456, 0.),
                v(0.165, 0.151, 0.191),
                -lean,
            );
        }
        if coat {
            torso(
                Sole,
                jeans,
                spine(0., 0.2, 0.),
                v(width * 0.85, 0.044, 0.28),
                -lean,
            );
        }
        if bag {
            for side in [-1., 1.] {
                torso(
                    Forearm,
                    0x253044,
                    spine(side * width * 0.285, 0.375, 0.11),
                    v(0.055, 0.312, 0.053),
                    0.21 - lean,
                );
            }
        }
    }
    let socket = spine(0., 0.565, 0.);
    let neck = socket.y;
    let pivot = chest(0., neck, socket.z);
    let gaze = look * 0.84 + glance * if player || pushing { 0.07 } else { 0.29 };
    let nod = 0.043 * breath
        - 0.095 * duck
        - 0.055 * (run * drive)
        - if task == Task::Study { 0.24 * idle } else { 0. };
    let nod = nod * (1. - fold) - 1.62 * curl
        + if wall {
            0.17 + 0.26 * vertical.tanh()
        } else {
            0.
        };
    let head = neck + 0.137 * (1. - curl);
    let head_forward = 0.125 * curl;
    let mut part = |shape, color, center: Pos, size, pitch| {
        let local = v(center.x, center.y - head, center.z - socket.z).rotated(gaze, nod, 0.);
        emit(
            shape,
            color,
            v(
                pivot.x + local.x,
                head + local.y,
                pivot.z + local.z + head_forward,
            ),
            size,
            pitch + nod,
            gaze,
        );
    };
    part(
        DistantLimb,
        skin,
        v(0., neck, socket.z),
        v(0.128, 0.16, 0.13),
        0.,
    );
    let z = socket.z + 0.018;
    part(Face, skin, v(0., head, z), v(0.185, 0.253, 0.213), 0.);
    part(
        Hair,
        hair,
        v(0., head + 0.039, z - 0.008),
        v(0.212, 0.211, 0.24),
        0.,
    );
    match (bits >> 16) & 3 {
        0 => part(
            Knuckle,
            hair,
            v(0., head + 0.066, z - 0.114),
            v(0.116, 0.113, 0.115),
            0.,
        ),
        1 => part(
            Sleeve,
            hair,
            v(0., head - 0.05, z - 0.079),
            v(0.204, 0.26, 0.117),
            0.12,
        ),
        2 => {
            part(
                Knuckle,
                top,
                v(0., head + 0.098, z),
                v(0.226, 0.135, 0.251),
                0.,
            );
            part(
                Sole,
                top,
                v(0., head + 0.059, z + 0.104),
                v(0.179, 0.016, 0.152),
                -0.11,
            );
        }
        _ => (),
    }
    if near {
        part(
            Knuckle,
            trim,
            v(0., neck - 0.022, socket.z),
            v(0.256, 0.101, 0.232),
            0.,
        );
        part(
            Forearm,
            skin,
            v(0., head - 0.023, z + 0.105),
            v(0.031, 0.052, 0.041),
            -0.22,
        );
        part(
            Knuckle,
            0x81473e,
            v(0., head - 0.069, z + 0.101),
            v(0.047, 0.009, 0.009),
            0.,
        );
        let blink = ((tick % 137 + (bits % 137) as u64) % 137) as f32;
        let open = if tick == 0 {
            1.
        } else {
            ((blink - 2.).abs() * 0.5).min(1.)
        };
        let smile = if bits & 8 == 0 { 0.006 } else { 0.001 };
        for side in [-1., 1.] {
            part(
                Knuckle,
                0x81473e,
                v(side * 0.024, head - 0.069 + smile, z + 0.099),
                v(0.015, 0.01, 0.012),
                0.,
            );
            part(
                Knuckle,
                0xffefd9,
                v(side * 0.039, head, z + 0.105),
                v(0.033, 0.003 + 0.015 * open, 0.012),
                0.,
            );
            part(
                Knuckle,
                skin,
                v(side * 0.092, head - 0.019, z),
                v(0.036, 0.064, 0.041),
                0.,
            );
            part(
                Knuckle,
                0x241f26,
                v(side * 0.038 + 0.005 * glance, head, z + 0.111),
                v(0.016, 0.004 + 0.013 * open, 0.01),
                0.,
            );
            part(
                Knuckle,
                hair,
                v(
                    side * 0.039,
                    head + 0.023 + side * 0.006 * breath - 0.005 * run * drive,
                    z + 0.104,
                ),
                v(0.039, 0.009, 0.012),
                0.,
            );
        }
    }
    let mut part = |shape, color, center, size, pitch| emit(shape, color, center, size, pitch, 0.);
    for side in [-1., 1.] {
        // Solve two equal leg links to the ankle.
        let x = side * 0.093 * build;
        let (reach, height, pitch) = targets[usize::from(side > 0.)];
        let ankle = v(x, 0.08 + height, reach);
        let drop = hip - ankle.y;
        let bend = (drop.hypot(ankle.z) / 0.88).min(1.).acos();
        let line = ankle.z.atan2(drop);
        let thigh = line + bend;
        let shin = line - bend;
        let root = v(x, hip, 0.);
        let knee = along(root, thigh, 0.44, 0.);
        let limb = |shape| if near { shape } else { DistantLimb };
        part(
            limb(Thigh),
            jeans,
            along(root, thigh, 0.22, 0.),
            v(0.184 * build, 0.51, 0.204),
            thigh,
        );
        part(
            limb(Shin),
            jeans,
            along(knee, shin, 0.22, 0.),
            v(0.144 * build, 0.49, 0.162),
            shin,
        );
        part(
            Sneaker,
            0x27252d,
            along(ankle, pitch, if near { 0.003 } else { 0.013 }, 0.062),
            v(0.131, 0.134, 0.287),
            pitch,
        );
        if near {
            part(Knuckle, jeans, knee, v(0.133 * build, 0.14, 0.148), line);
            part(
                Sole,
                0xd9d3bf,
                along(ankle, pitch, 0.066, 0.062),
                v(0.135, 0.028, 0.294),
                pitch,
            );
        }
        // Contralateral arm swing, with a flexed elbow and relaxed wrist.
        let socket = spine(side * (width * 0.48 + 0.024), 0.466, 0.);
        let shoulder = chest(socket.x, socket.y, socket.z);
        let pump = run * drive;
        let swing_arm = if gait.airborne {
            -0.16 + 0.60 * brace + side * (0.95 * rise + 0.74 * tuck)
        } else {
            -0.09 - 0.52 * pump - (0.43 + 0.39 * run + 0.2 * stairs) * side * stride
        };
        let reach = duck.max(climb * (0.52 - 0.46 * side * stride));
        let arm = swing_arm + (0.96 - swing_arm) * reach;
        let arm = arm + (1.76 + 0.14 * side - arm) * pull;

        let flex = 0.24
            + 0.13 * swing.abs()
            + pump * (1.14 - 0.17 * side * stride)
            + 0.72 * tuck
            + 0.44 * rise;
        let flex = flex + (0.73 - flex) * reach;
        let lower = arm + flex + (0.52 - flex) * pull;
        // Resolve the grip before emitting either link. Both hands share a
        // rigid bar even as the shoulder rises over the supporting leg.
        let (arm, lower) = if pushing || wall {
            // The cart grip follows the forearm. Against the wall solve to
            // the wrist instead, so the palm can stay flat through the pull.
            let (y, z, fore) = if wall {
                let (rise, lift) = stroke(side);
                (1.80 - 0.41 * travel + rise, 0.453 - lift, 0.259)
            } else {
                (1.1, 0.39, 0.335)
            };
            let down = shoulder.y - y;
            let ahead = z - shoulder.z;
            let d = down.hypot(ahead);
            let line = ahead.atan2(down);
            let angle = |a: f32, b: f32| {
                ((a * a + d * d - b * b) / (2. * a * d))
                    .clamp(-1., 1.)
                    .acos()
            };
            (line - angle(0.303, fore), line + angle(fore, 0.303))
        } else if fold > 0. || kick > 0. {
            let free = 1. - fold - kick;
            (
                arm * free
                    + (-0.35 + 0.55 * side) * slide
                    + 0.17 * curl
                    + (1.23 + 0.28 * side) * kick,
                lower * free
                    + (0.28 + 0.86 * side) * slide
                    + 1.53 * curl
                    + (1.85 + 0.38 * side) * kick,
            )
        } else if side > 0. && task == Task::Lunch {
            (0.12 + 0.08 * stride, 1.44 + 0.17 * breath)
        } else if side < 0. && task == Task::Study {
            (0.18 + 0.13 * stride, 1.82 + 0.16 * breath)
        } else {
            // Relax one arm, occasionally lifting the other in conversation.
            let emphasis = if side > 0. && !player && bits & 4 == 0 {
                idle * (0.5 + 0.5 * beat.cos()).powi(3)
            } else {
                0.
            };
            (
                arm + 0.45 * emphasis + side * 0.06 * breath,
                lower + 1.62 * emphasis - side * 0.09 * breath,
            )
        };
        let elbow = along(shoulder, arm, 0.303, 0.);
        let wrist = along(elbow, lower, 0.259, 0.);
        let short = !coat && !player && bits & 64 != 0;
        let sleeve = if player { trim } else { top };
        let fore = if short { skin } else { sleeve };
        part(
            limb(Sleeve),
            sleeve,
            along(shoulder, arm, 0.133, 0.),
            v(0.145, 0.391, 0.162),
            arm,
        );
        part(
            limb(Forearm),
            fore,
            along(elbow, lower, 0.129, 0.),
            v(0.12, 0.305, 0.128),
            lower,
        );
        let palm = if wall { PI } else { lower };
        let hand = along(wrist, palm, 0.076, 0.);
        part(limb(Hand), skin, hand, v(0.077, 0.159, 0.093), palm);
        if side > 0. && task == Task::Lunch {
            let cup = v(hand.x - 0.064, hand.y + 0.04, hand.z);
            part(DistantLimb, 0xffc15a, cup, v(0.11, 0.17, 0.11), 0.);
            part(
                DistantLimb,
                0xffedcf,
                along(cup, 0., -0.086, 0.),
                v(0.125, 0.02, 0.125),
                0.,
            );
        } else if side < 0. && task == Task::Study {
            let book = v(hand.x + 0.092, hand.y, hand.z);
            part(Sole, 0x325688, book, v(0.18, 0.24, 0.044), -0.56);
            if near {
                part(
                    Sole,
                    0xffedcf,
                    along(book, -0.56, 0., -0.023),
                    v(0.157, 0.218, 0.013),
                    -0.56,
                );
            }
        }
        if near {
            part(Knuckle, fore, elbow, v(0.113, 0.116, 0.122), lower);
            if !short {
                part(
                    DistantLimb,
                    if player { top } else { trim },
                    along(wrist, lower, -0.012, 0.),
                    v(0.105, 0.054, 0.111),
                    lower,
                );
            }
            let mut thumb = along(wrist, palm, 0.064, 0.036);
            thumb.x -= side * 0.025;
            part(Knuckle, skin, thumb, v(0.035, 0.065, 0.039), palm - 0.2);
        }
    }
    if curl > 0. {
        for b in &mut out[start..] {
            b.pos.y -= bottom;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    fn pose(yaw: f32, phase: f32, moving: bool, near: bool) -> Vec<Block> {
        let mut parts = Vec::new();
        person(&mut parts, Pos::default(), yaw, PLAYER, phase, moving, near);
        parts
    }

    fn player_pose(stride: u16, run: u8) -> Vec<Block> {
        let mut parts = Vec::new();
        let p = Player {
            stride,
            moving: true,
            gait: Gait {
                weight: Gait::STEPS,
                run,
                heading: 0,
                airborne: false,
            },
            ..Default::default()
        };
        avatar(&mut parts, &p, 0, true);
        parts
    }

    fn action(p: &Player, duck: f32) -> Vec<Block> {
        let mut parts = Vec::new();
        avatar_action(&mut parts, p, 0, true, duck, 0);
        parts
    }

    fn first(parts: &[Block], shape: Shape) -> Block {
        *parts.iter().find(|b| b.shape == shape).unwrap()
    }

    #[test]
    fn hang_and_climb_hold_the_wall_in_world_space() {
        use Shape::*;
        let mut p = Player {
            perched: true,
            gait: Gait {
                airborne: true,
                heading: 45,
                ..Default::default()
            },
            yaw: FRAC_PI_2,
            ..Default::default()
        };
        let hang = action(&p, 0.);
        for hand in hang.iter().filter(|b| b.shape == Hand) {
            assert!((hand.pos.x + hand.size.z * 0.5 - 0.5).abs() < 0.002);
            assert!(hand.pos.y > first(&hang, Face).pos.y);
        }
        p.stride = 16384;
        assert_eq!(first(&hang, Hand).pos, first(&action(&p, 0.), Hand).pos);
        for direction in [-1., 1.] {
            p.pos.y = 0.;
            p.stride = 16384;
            p.vertical_speed = direction * 4.;
            let before = action(&p, 0.);
            p.stride = if direction > 0. { 24576 } else { 8192 };
            p.pos.y = direction * 1.5 / 8.;
            let after = action(&p, 0.);
            let grip = first(&after, Hand).pos;
            assert!((grip.y - first(&before, Hand).pos.y).abs() < 1e-4);
            assert!((grip.x - 0.453).abs() < 1e-4);
            assert!(first(&before, Sneaker).pos.x < first(&after, Sneaker).pos.x);
        }
    }

    #[test]
    fn wall_kick_pushes_off_then_returns_to_free_flight() {
        let mut p = Player {
            vertical_speed: 6.4,
            drift: [0., -0.34],
            ..Default::default()
        };
        p.gait.airborne = true;
        let kick = action(&p, 0.);
        p.drift = [0., -0.2];
        let jump = action(&p, 0.);
        assert!(first(&kick, Shape::Jacket).pitch > 0.);
        assert!(first(&jump, Shape::Jacket).pitch < 0.);
        assert!(first(&kick, Shape::Hand).pos.z > first(&jump, Shape::Hand).pos.z + 0.3);
    }

    #[test]
    fn slides_lead_with_heels_and_rolls_turn_over_without_sinking() {
        use Shape::*;
        let mut p = Player::default();
        let standing = first(&action(&p, 0.), Face).pos;
        for speed in [-1.1, -1., 0., 1., 1.1] {
            p.vertical_speed = speed;
            assert_eq!(first(&action(&p, 0.), Face).pos, standing);
        }
        p.vertical_speed = -0.5;
        let slide = action(&p, 0.);
        assert!(first(&slide, Face).pos.y < 1.);
        assert!(first(&slide, Hand).pos.z < -0.4);
        assert!(first(&slide, Sneaker).pos.z > 0.8);
        p.vertical_speed = 0.5;
        let roll = action(&p, 0.);
        assert!(first(&roll, Face).pos.y < first(&roll, Trousers).pos.y);
        for i in 1..40 {
            p.vertical_speed = i as f32 / 40.;
            let mut bottom = f32::INFINITY;
            for b in action(&p, 0.) {
                let (s, c) = b.pitch.sin_cos();
                bottom = bottom.min(b.pos.y - (s.abs() * b.size.z + c.abs() * b.size.y) * 0.5);
            }
            assert!(bottom.abs() < 1e-4);
        }
        p.perched = true;
        assert_eq!(first(&action(&p, 0.), Face).pos, standing);
    }

    #[test]
    fn duck_keeps_feet_planted_and_reaches_forward() {
        use Shape::*;
        let p = Player::default();
        let mut standing = Vec::new();
        avatar(&mut standing, &p, 0, true);
        let crouched = action(&p, 1.);
        for (duck, expected) in [(-1., &standing), (2., &crouched)] {
            for (a, b) in action(&p, duck).iter().zip(expected) {
                assert_eq!((a.pos, a.pitch), (b.pos, b.pitch));
            }
        }
        assert_eq!(first(&standing, Sneaker).pos, first(&crouched, Sneaker).pos);
        assert!(first(&crouched, Face).pos.y < first(&standing, Face).pos.y - 0.30);
        assert!(first(&crouched, Hand).pos.z > first(&standing, Hand).pos.z + 0.5);
        assert!(first(&crouched, Thigh).pitch > first(&standing, Thigh).pitch);
    }

    #[test]
    fn apex_tucks_then_extends_and_directed_hold_reaches_up() {
        let mut p = Player {
            gait: Gait {
                airborne: true,
                ..Default::default()
            },
            vertical_speed: 5.5,
            ..Default::default()
        };
        let launch = action(&p, 0.);
        p.vertical_speed = 0.;
        let apex = action(&p, 0.);
        p.jump_held = true;
        p.drift = [0., 0.1];
        let pull = action(&p, 0.);
        p.vertical_speed = -6.;
        let landing = action(&p, 0.);
        let foot = |parts: &[Block]| first(parts, Shape::Sneaker).pos.y;
        assert!(foot(&apex) > foot(&launch) && foot(&launch) > foot(&landing));
        assert!(first(&pull, Shape::Hand).pos.y > first(&apex, Shape::Hand).pos.y + 0.4);
        assert!(first(&landing, Shape::Trousers).pos.y < first(&apex, Shape::Trousers).pos.y);
    }

    #[test]
    fn gaze_leads_the_chest_and_stairs_split_foot_heights() {
        let pose = |grade| {
            let mut parts = Vec::new();
            let gait = Gait {
                heading: 90,
                weight: Gait::STEPS,
                ..Default::default()
            };
            draw(
                &mut parts,
                Pos::default(),
                FRAC_PI_2,
                PLAYER,
                FRAC_PI_2,
                Motion {
                    gait,
                    grade,
                    ..Default::default()
                },
                true,
            );
            parts
        };
        let up = pose(0.35);
        assert!(first(&up, Shape::Face).yaw < first(&up, Shape::Jacket).yaw);
        assert!(first(&up, Shape::Jacket).yaw < first(&up, Shape::Sneaker).yaw);
        for grade in [-0.35, 0.35] {
            let parts = pose(grade);
            let mut feet = parts.iter().filter(|b| b.shape == Shape::Sneaker);
            let back = feet.next().unwrap();
            let front = feet.next().unwrap();
            assert!((front.pos.y - back.pos.y) * grade > 0.07);
        }
    }

    #[test]
    fn gait_contact_flight_and_joint_motion() {
        for run in [0, Gait::STEPS] {
            let mut flight = 0;
            let mut max_lift = 0_f32;
            let mut previous: Option<f32> = None;
            let cycle = Gait {
                run,
                ..Default::default()
            }
            .cycle();
            for i in 0..128 {
                let parts = player_pose(i * 512, run);
                let mut contacts = 0;
                for sole in parts
                    .iter()
                    .filter(|b| b.shape == Shape::Sole && b.color == 0xd9d3bf)
                {
                    let bottom = sole.pos.y
                        - (sole.size.y * sole.pitch.cos() + sole.size.z * sole.pitch.sin().abs())
                            * 0.5;
                    assert!(bottom >= -1e-5);
                    contacts += usize::from(bottom < 1e-5);
                    max_lift = max_lift.max(bottom);
                    if sole.pos.x < 0. && i < 15 {
                        assert!(bottom < 1e-5);
                        let world_z = sole.pos.z + f32::from(i) * cycle / 128.;
                        assert!((world_z - 0.062).abs() < 1e-5);
                    }
                }
                flight += usize::from(contacts == 0);
                let head = parts.iter().find(|b| b.shape == Shape::Face).unwrap().pos.y;
                if let Some(last) = previous {
                    assert!((head - last).abs() < 0.025);
                }
                previous = Some(head);
            }
            if run == 0 {
                assert_eq!(flight, 0);
                assert!(max_lift < 0.16);
            } else {
                assert!(flight > 25);
                assert!(max_lift > 0.35);
            }
        }
        let walk = player_pose(16384, 0);
        let run = player_pose(16384, Gait::STEPS);
        let pitch = |parts: &[Block], shape| parts.iter().find(|b| b.shape == shape).unwrap().pitch;
        assert!(pitch(&run, Shape::Jacket) < pitch(&walk, Shape::Jacket) - 0.1);
        for side in [-1., 1.] {
            let limb = |shape| {
                run.iter()
                    .find(|b| b.shape == shape && b.pos.x * side > 0. && b.size.x > 0.07)
                    .unwrap()
            };
            assert!(limb(Shape::Forearm).pitch - limb(Shape::Sleeve).pitch > 1.);
            assert!(limb(Shape::Hand).pos.z * side < -0.12);
            assert!(limb(Shape::Sneaker).pos.z * side > 0.4);
        }
    }

    #[test]
    fn breathing_and_glances_leave_both_feet_fixed() {
        let p = Player::default();
        let sample = |tick| {
            let mut parts = Vec::new();
            avatar_action(&mut parts, &p, 0, true, 0., tick);
            parts
        };
        let a = sample(10);
        let b = sample(40);
        let feet = |parts: &[Block]| {
            parts
                .iter()
                .filter(|b| b.shape == Shape::Sneaker)
                .map(|b| b.pos)
                .collect::<Vec<_>>()
        };
        assert_eq!(feet(&a), feet(&b));
        assert_ne!(first(&a, Shape::Face).pitch, first(&b, Shape::Face).pitch);
        assert_ne!(first(&a, Shape::Face).yaw, first(&b, Shape::Face).yaw);
        assert_eq!(
            first(&a, Shape::Face).pos,
            first(&sample(10), Shape::Face).pos
        );
    }

    #[test]
    fn collection_crew_grips_bar_through_stride_and_plants_at_cart_speed() {
        let mut anchor = None;
        for frame in -15..=44 {
            let z = frame as f32 / 60.;
            let mut parts = Vec::new();
            draw(
                &mut parts,
                Pos::new(0., 0., z),
                0.,
                316_000,
                z * TAU,
                Motion {
                    gait: Gait {
                        weight: Gait::STEPS,
                        ..Default::default()
                    },
                    task: Task::Push,
                    cycle: Some(1.),
                    ..Default::default()
                },
                true,
            );
            let hands: Vec<_> = parts.iter().filter(|b| b.shape == Shape::Hand).collect();
            assert_eq!(hands.len(), 2);
            for hand in hands {
                assert!((hand.pos.y - 1.1).abs() < 1e-5);
                assert!((hand.pos.z - z - 0.39).abs() < 1e-5);
            }
            if frame <= 15 {
                let shoe = first(&parts, Shape::Sneaker);
                let planted: Pos = *anchor.get_or_insert(shoe.pos);
                assert!((shoe.pos.z - planted.z).abs() < 1e-5);
                assert!((shoe.pos.y - 0.077).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn active_delivery_changes_pack_not_seat_or_gait() {
        let normal = action(&Player::default(), 0.);
        for (job, color) in [("Cold drop", 0x65cedb), ("Express", 0xe89732)] {
            let parts = action(
                &Player {
                    job: job.into(),
                    ..Default::default()
                },
                0.,
            );
            assert_eq!(first(&parts, Shape::Satchel).color, color);
            assert_eq!(
                first(&parts, Shape::Jacket).color,
                first(&normal, Shape::Jacket).color
            );
            assert_eq!(
                first(&parts, Shape::Sneaker).pos,
                first(&normal, Shape::Sneaker).pos
            );
        }
    }

    #[test]
    fn commuter_plant_survives_scale_and_lod() {
        for id in [2, 4] {
            for near in [true, false] {
                let mut planted = None;
                for tick in -7..=7 {
                    let mut parts = Vec::new();
                    let t = tick as f32;
                    person(
                        &mut parts,
                        Pos::new(0., 0., t / 22.),
                        0.,
                        id,
                        TAU * t / 30.,
                        true,
                        near,
                    );
                    let shoe = parts
                        .iter()
                        .find(|b| b.shape == Shape::Sneaker && b.pos.x < 0.)
                        .unwrap();
                    assert!(shoe.pitch.abs() < 1e-5);
                    let anchor: Pos = *planted.get_or_insert(shoe.pos);
                    assert!(shoe.pos.dist(anchor) < 1e-5);
                }
            }
        }
    }

    #[test]
    fn pack_follows_chest_but_gaze_stays_forward() {
        for (stride, sign) in [(16384, 1.), (49152, -1.)] {
            let parts = player_pose(stride, Gait::STEPS);
            let find = |shape| parts.iter().find(|b| b.shape == shape).unwrap();
            let jacket = find(Shape::Jacket);
            let pack = find(Shape::Satchel);
            assert!(jacket.yaw * sign > 0.2);
            assert_eq!(pack.yaw, jacket.yaw);
            assert!((pack.pos.x - jacket.pos.x) * sign < -0.03);
            assert_eq!(find(Shape::Face).yaw, 0.);
        }
    }

    #[test]
    fn facing_and_gait() {
        let forward = pose(0., FRAC_PI_2, true, true);
        let right = pose(FRAC_PI_2, FRAC_PI_2, true, true);
        for (a, b) in forward.iter().zip(&right) {
            assert!(a.pos.rotated(FRAC_PI_2, 0., 0.).dist(b.pos) < 0.0001);
        }
        for side in [-1., 1.] {
            let on_side = |shape| {
                forward
                    .iter()
                    .find(|b| b.shape == shape && b.pos.x * side > 0.)
                    .unwrap()
            };
            assert!(on_side(Shape::Sneaker).pos.z * side > 0.16);
            assert!(on_side(Shape::Hand).pos.z * side < -0.12);
        }
    }

    #[test]
    fn idle_ignores_phase_and_lod_keeps_head_position() {
        let idle = pose(0., 0., false, true);
        let far = pose(0., 1., false, false);
        assert!(far.len() * 2 <= idle.len());
        for (a, b) in idle.iter().zip(pose(0., 2., false, true)) {
            assert_eq!((a.pos, a.pitch), (b.pos, b.pitch));
        }
        let face = |parts: &[Block]| parts.iter().find(|b| b.shape == Shape::Face).unwrap().pos;
        assert_eq!(face(&idle), face(&far));
        assert!(face(&idle).z > 0.);
    }
}
