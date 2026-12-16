//! Cut a real opening out of the walking graph by plugging it with a wall.
//! A colour change, moved table or mirrored room must not pass for a new route.
use super::*;

// Flood from service, excluding cores (no shortcuts via another floor).
// Grid steps are shorter than the diameter used by Rect::hits. Align to
// service rather than a wall so even an offset entry is sampled exactly.
fn reaches(h: House, plug: Option<Rect>, goals: &[(f32, f32)]) -> Vec<bool> {
    let plan = h.layout();
    let mut obstacles: Vec<_> = [plan.stair, plan.lift, plan.second, plug]
        .into_iter()
        .flatten()
        .collect();
    visit(h, 0, |p| {
        if p.solid {
            obstacles.push(p.rect);
        }
    });
    let (x, z) = plan.service;
    let cell = |u: f32, v: f32| (((u - x) * 5.).round() as i32, ((v - z) * 5.).round() as i32);
    let mut seen = std::collections::HashSet::new();
    let mut todo = vec![(0, 0)];
    while let Some((i, j)) = todo.pop() {
        let (u, v) = (x + i as f32 * 0.2, z + j as f32 * 0.2);
        if !h.plate(0).encloses(u, v, R + 0.1)
            || seen.contains(&(i, j))
            || obstacles.iter().any(|r| r.hits(u, v))
        {
            continue;
        }
        seen.insert((i, j));
        todo.extend([(i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)]);
    }
    goals
        .iter()
        .map(|&(u, v)| seen.contains(&cell(u, v)))
        .collect()
}

#[test]
fn garden_bath_and_bed_reverse_their_access_order() {
    for seed in [0, 128] {
        // Minimum ordinary bungalow. Change neither handedness nor site.
        let h = House {
            c: Pos::new(-925., 0., 515.),
            sx: 0.65,
            sz: 0.72,
            floors: 1,
            yaw: 0.43,
            seed,
        };
        assert_eq!(h.purpose(0), "Farmhouse");
        let entry = h.layout().entry;
        let front = -h.d() * 0.5 + 3.36;
        let edge = h.w() * 0.5 - 0.34;
        let goals = [
            (edge - 1.36, front + 5.6),  // foot of double bed
            (edge - 1.48, front + 1.42), // inside washroom
            (entry + 3.86, front + 7.7), // kitchen
            (entry - 2.1, front + 5.6),  // other bedroom
        ];
        assert_eq!(reaches(h, None, &goals), [true; 4]);
        let door = Rect(edge - 1.34, front + 4.25, 1.1, 0.14);
        assert_eq!(
            reaches(h, Some(door), &goals),
            [seed == 128, seed == 0, true, true]
        );
        // The physical turn must also work with world-space player collision.
        let hall = edge - 4.15;
        for (z, open) in [(3.18, seed == 0), (5.5, seed == 128)] {
            assert_eq!(
                support(h, h.point(hall, h.c.y, front + z), 0).is_some(),
                open
            );
        }
    }
}

fn business(seed: u32) -> House {
    House {
        c: Pos::new(-260., 0., 100.),
        sx: 1.1,
        sz: 1.,
        floors: 2,
        yaw: 0.7,
        seed,
    }
}

#[test]
fn stock_is_beyond_sales_and_dining_has_a_loop_or_separate_doors() {
    let h = business(132);
    assert_eq!(h.purpose(0), "Greengrocer");
    let front = -h.d() * 0.5 + 3.36;
    let right = h.layout().entry + 1.13;
    let goals = [
        (right + 1.5, front + 2.),
        (right + 1.5, front + 6.),
        (right + 1.5, front + 12.),
    ];
    assert_eq!(reaches(h, None, &goals), [true; 3]);
    let door = Rect(right + 2.03, front + 3.26, 1.8, 0.14);
    assert_eq!(reaches(h, Some(door), &goals), [true, false, false]);
    for seed in [7, 133] {
        let h = business(seed);
        assert_eq!(h.purpose(0), "Tea room");
        let aisle = h.layout().entry - 1.13 - 2.79;
        let goals = [(aisle, front + 1.67), (aisle, front + 5.52)];
        assert_eq!(reaches(h, None, &goals), [true; 2]);
        let door = Rect(aisle, front, 1.64, 0.14);
        assert_eq!(reaches(h, Some(door), &goals), [seed == 7, true]);
    }
}

#[test]
fn fitting_room_remains_open_when_the_showroom_is_closed() {
    // Same plate and partition choice as the grocer, but the studio
    // admits appointments directly from the shared spine.
    let h = business(131);
    assert_eq!(h.purpose(0), "Tailor");
    let front = -h.d() * 0.5 + 3.36;
    let right = h.layout().entry + 1.13;
    let plug = Rect(right + 2.03, front + 3.26, 1.8, 0.14);
    assert_eq!(
        reaches(
            h,
            Some(plug),
            &[(right + 1.5, front + 6.), (right + 1.5, front + 12.)]
        ),
        [true, true]
    );
}

#[test]
fn paired_offices_require_the_client_room() {
    for seed in [129, 261] {
        let h = House {
            c: Pos::new(410., 0., 95.),
            floors: 6,
            ..business(0x0800_0000 + seed)
        };
        assert_eq!(h.purpose(0), "Bank branch");
        let start = -h.d() * 0.5 + 3.36 + 3.45;
        let goals = [(-2.25, start + 1.3), (-2.25, start + 6.7)];
        assert_eq!(reaches(h, None, &goals), [true; 2]);
        let door = Rect(-1.13, start + 1.3, 0.14, 1.64);
        assert_eq!(reaches(h, Some(door), &goals), [false, seed == 129]);
    }
}
