//! Six public landmark foyers and all four roadside cliff services. Each
//! fixture starts outdoors; after placement only host inputs move the visitor.
use super::super::*;
use crate::{model::Pos, world::urban};

enum Service {
    Directory(i32),
    Forecast,
    Counter(&'static str, i32, i32),
}

fn visit(name: &str, path: &[Pos], counter: Pos, service: Service) {
    let door = path[0];
    let start = *path.last().unwrap();
    assert!(
        !world::inside(start) && !env::covered(start),
        "{name}: {start:?}"
    );
    let mut initial = fresh(2);
    // Start in a sustained local shower, not just a global weather preset.
    initial.tick = (0..24_300)
        .step_by(300)
        .find(|&t| {
            (0..=900)
                .step_by(300)
                .all(|dt| env::rain_at(t + dt, start.x, start.z))
        })
        .expect("rain window");
    initial.players[0].pos = start;
    initial.players[0].hp = 70;
    let mut trip = Trip {
        game: initial.clone(),
        script: vec![],
    };
    for p in path.iter().rev() {
        trip.walk_to(p.x, p.z);
    }
    trip.walk_to(counter.x, counter.z);
    let feet = trip.game.players[0].pos;
    assert!(
        world::inside(feet) && env::covered(feet),
        "{name}: {feet:?}"
    );
    assert!((feet.y - door.y).abs() < 0.01 && world::roof(feet).unwrap() > feet.y + 2.);
    assert!(env::rain_at(trip.game.tick, feet.x, feet.z));

    let prompt = crate::prompt(&trip.game, 0);
    trip.interact();
    let player = &trip.game.players[0];
    let mut cash = initial.players[0].cash;
    // Passive recovery is on absolute 30 Hz boundaries, including the E tick.
    let recovered = |tick: u64| 2 * (tick / 30 - initial.tick / 30) as i32;
    let mut hp = (initial.players[0].hp + recovered(trip.game.tick)).min(100);
    let served = trip.game.tick;
    match service {
        Service::Directory(floors) => {
            assert_eq!(prompt, format!("E Directory • {name}"));
            assert!(
                player
                    .msg
                    .starts_with(&format!("{name} • {floors} floors • ")),
                "{}",
                player.msg
            );
        }
        Service::Forecast => {
            assert_eq!(prompt, "E Read the local weather report", "{name}");
            let later = trip.game.tick + 15 * 450;
            let outlook = if env::rain_at(later, feet.x, feet.z) {
                "rain"
            } else {
                "clear"
            };
            assert_eq!(
                player.msg,
                format!("Local: rain • {}: {outlook}", env::clock(later)),
                "{name}"
            );
        }
        Service::Counter(label, price, heal) => {
            assert_eq!(
                prompt,
                format!("E {label} • ${price} (+{heal} HP)"),
                "{name}"
            );
            assert_eq!(player.msg, label, "{name}");
            cash -= price;
            hp = (hp + heal).min(100);
        }
    }
    assert_eq!((player.cash, player.hp), (cash, hp), "{name}");
    trip.game = round_trip(&trip.game);
    assert_eq!(trip.game.players[0].pos, feet);
    if hp == 100 {
        trip.interact();
        assert_eq!(trip.game.players[0].msg, "Already at full health");
    }
    for p in path {
        trip.walk_to(p.x, p.z);
    }
    let end = &trip.game.players[0];
    assert!(!world::inside(end.pos) && !env::covered(end.pos), "{name}");
    assert!(
        end.pos.dist(start) < 0.05 && (end.pos.y - start.y).abs() < 0.05,
        "{name}: {:?}",
        end.pos
    );
    let return_hp = (hp + recovered(trip.game.tick) - recovered(served)).min(100);
    assert_eq!((end.cash, end.hp), (cash, return_hp), "{name}");
    assert_eq!(trip.game.players[1].pos, initial.players[1].pos);

    // Reissue the recorded controls without the indoor save/reload.
    for input in trip.script {
        advance(&mut initial, &[input]);
    }
    assert_eq!(crate::hash(&initial), crate::hash(&trip.game), "{name}");
}

#[test]
fn ten_buildings_from_street_to_service_and_back() {
    use Service::*;
    // Published doors (rounded to decimetres), not parcel centres. Follow
    // the complete public verge connection, including any approach detour.
    let landmarks = [
        ("Tidal Crown", 438.5, -87.5, Directory(56)),
        ("Northlight Works", -814.7, -145.2, Directory(1)),
        ("Tide Guildhall", 129.5, -102.9, Directory(2)),
        ("Lantern Court", -85.7, 150., Counter("Jasmine tea", 4, 18)),
        ("Estuary Conservatory", 770., 247.7, Forecast),
        (
            "Overlook Hotel",
            2381.4,
            3234.1,
            Counter("Valley supper", 8, 40),
        ),
    ];
    for (name, x, z, service) in landmarks {
        let (_, door) = urban::door_inventory()
            .find(|(_, p)| p.dist(Pos::new(x, 0., z)) < 0.08)
            .unwrap_or_else(|| panic!("missing door: {name}"));
        let path = urban::street_exit(door).unwrap_or_else(|| panic!("no public approach: {name}"));
        assert_eq!(path[0], door);
        // The first segment leaves perpendicular to the threshold. Continue
        // along its reverse for 2.5 m to the advertised foyer service point.
        let out = path[1];
        let scale = 2.5 / door.dist(out);
        let counter = Pos::new(
            door.x + (door.x - out.x) * scale,
            door.y,
            door.z + (door.z - out.z) * scale,
        );
        visit(name, &path, counter, service);
    }

    // TERRAIN: walk the full 29 m from the road, not just the last few
    // metres of level foundation. The surveyed normals point inland to +Z
    // in building coordinates, toward the ravine behind each building.
    const SCARPS: [(f32, f32, f32, f32, f32, f32); 4] = include!("../../../data/terrain-scarps.in");
    let cliffs = [
        ("Cloudline Inn", Counter("Hot meal", 8, 40)),
        ("Divide Observatory", Forecast),
        ("Cape Signal House", Forecast),
        ("Gorge Rescue Lodge", Counter("Treatment", 18, 80)),
    ];
    for ((name, service), (x, z, nx, nz, _, _)) in cliffs.into_iter().zip(SCARPS) {
        let (s, c) = nx.atan2(nz).sin_cos();
        let front = |d: f32| Pos::new(x - d * s, world::height(x, z), z - d * c);
        let mut road = front(34.);
        road.y = world::height(road.x, road.z);
        assert!(world::road_distance(road.x, road.z) < 2., "{name}");
        visit(name, &[front(9.), road], front(5.), service);
    }
}
