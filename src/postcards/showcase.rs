//! cargo test --release --locked --offline postcards::showcase::player_eye -- --ignored --exact --test-threads=1
//! Unfiltered BMUX cells. Compare the camera keys before comparing revisions.
use super::*;
use std::fmt::Write;

const DUSK: u64 = (18 * 60 - 350) * 450;

#[derive(Clone, Copy)]
struct View {
    feet: Pos,
    yaw: f32,
    pitch: f32,
}

fn street(x: f32, z: f32, yaw: f32, pitch: f32) -> View {
    View {
        feet: Pos::new(x, world::height(x, z), z),
        yaw,
        pitch,
    }
}

// One row per bakery: frontage, then both sides of the same sales floor.
// Use the actual door axis, not the footprint centre. Walk through the opening
// so we don't place a camera inside a partition or behind a locked door.
fn bakery(floor: world::AtlasFloor) -> Option<[View; 3]> {
    let door = floor.entry();
    let (s, c) = floor.yaw.sin_cos();
    let front = street(door.x - 13. * s, door.z - 13. * c, floor.yaw, 0.31);
    let start = street(door.x - 2. * s, door.z - 2. * c, floor.yaw, 0.).feet;
    let feet = world::walk(start, 4.5 * s, 4.5 * c, DAY);
    if world::inside(front.feet)
        || world::walk(front.feet, 0.1 * s, 0.1 * c, DAY).dist(front.feet) < 0.09
        || world::inside(start)
        || feet.dist(start) < 4.4
        || !world::inside(feet)
        || world::AtlasFloor::at(feet)?.center != floor.center
        || world::purpose(feet) != Some("Bakery")
    {
        return None;
    }
    let aisle = |turn| View {
        feet,
        yaw: floor.yaw + turn,
        pitch: 0.02,
    };
    Some([front, aisle(-0.72), aisle(0.72)])
}

fn bakeries() -> Vec<View> {
    let mut floors = Vec::new();
    world::buildings(-1000., -900., 1000., 900., |center, _, purpose| {
        if purpose == "Bakery"
            && let Some(floor) = world::AtlasFloor::at(center)
            && floor.modern()
            && floor.site().is_none()
        {
            floors.push(floor);
        }
    });
    // Stable even if the spatial index changes enumeration order.
    floors.sort_by(|a, b| {
        let (a, b) = (a.center, b.center);
        a.dist(world::spawn())
            .total_cmp(&b.dist(world::spawn()))
            .then(a.x.total_cmp(&b.x))
            .then(a.z.total_cmp(&b.z))
    });
    floors.dedup_by_key(|f| f.center);
    let views: Vec<_> = floors
        .into_iter()
        .filter_map(bakery)
        .take(10)
        .flatten()
        .collect();
    assert_eq!(views.len(), 30, "need ten distinct accessible bakeries");
    views
}

fn capture(key: &mut String, name: &str, tick: u64, cols: usize, views: &[View]) {
    assert!(views.len().is_multiple_of(cols));
    sheet(name, PLAY, cols, views.len() / cols, |i, cx| {
        let View { feet, yaw, pitch } = views[i];
        let mut g = crate::fresh(1);
        g.tick = tick;
        g.players[0].pos = feet;
        g.players[0].yaw = yaw;
        draw(cx, &g, true, pitch);
        writeln!(
            key,
            "{name},{},{},{tick},{},{},{},{},{},{yaw},{pitch},{}",
            i / cols + 1,
            i % cols + 1,
            world::district(feet),
            world::neighborhood(feet),
            feet.x,
            feet.y,
            feet.z,
            world::inside(feet)
        )
        .unwrap();
    });
}

#[test]
#[ignore = "writes player-eye BMUX sheets and camera key under target/showcase-*"]
fn player_eye() {
    let mut key =
        String::from("sheet,row,column,tick,district,neighborhood,x,y,z,yaw,pitch,inside\n");
    capture(&mut key, "showcase-bakeries", DAY, 3, &bakeries());

    // Look along the avenue from six districts, west to east.
    let streets = [-2856., -936., -456., 24., 504., 1464.].map(|x| street(x, 6., 1.19, 0.17));
    for view in streets {
        assert!(!world::inside(view.feet));
    }
    capture(&mut key, "showcase-streets", DAY, 2, &streets);

    // Westward at 18:00 from real stair-served roofs, never a free camera.
    // Face down the avenue from the front corners, clear of the stair
    // housings and rooftop plant. Keep feet on the walkable roof deck.
    // Finish by turning south from the market to frame the tower across the avenue.
    let skyline = [(24., -2.15), (424., -1.86), (504., -1.63), (504., -2.58)].map(|(x, yaw)| {
        let mut view = street(x - 10.5, 19.4, yaw, 0.19);
        view.feet.y = world::roof(view.feet).expect("avenue rooftop");
        assert!(world::AtlasFloor::at(view.feet).unwrap().roof);
        assert!(world::walk(view.feet, -0.1, 0., DUSK).dist(view.feet) > 0.09);
        view
    });
    capture(&mut key, "showcase-twilight", DUSK, 2, &skyline);
    std::fs::write("target/showcase-cameras.csv", key).unwrap();
}
