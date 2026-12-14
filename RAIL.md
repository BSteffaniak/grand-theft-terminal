# Port Meridian rail

Three bidirectional services, 36 line stops (34 station complexes counting each walking interchange once). Coordinates in metres; north is +Z. The old `station(x)` lookup still names Ridge stops only. Station names are not district boundaries.

| Service | Train IDs | Track centre | Direction and boarding side |
| --- | --- | --- | --- |
| Ridge | 0–19, 33–52 | Z=0, X=−4800…4800 | East at Z=6, west at Z=−6 |
| North (violet) | 20–24, 53–57 | X=−480, Z=−928…1472 | North at X=−486, south at X=−474 |
| Coast (blue) | 25–32, 58–65 | Z=−960, X=−1920…1920 | East at Z=−954, west at Z=−966 |

Stops are 480 m apart. End platforms serve the return direction on either side. `TRAIN_COUNT` is 66, exclusive upper bound for saved IDs.

- **Ridge** retains its 21 original stops, including Switchback (−480), Salt Exchange (0) and High Lantern (480).
- **North**, south to north: Lock Junction (−928), Lower Steps (−448), Switchback North (32), Fern Hill (512), Quarry (992), North Heights (1472).
- **Coast**, west to east: Breakwater Quay (−1920), Gull Point (−1440), Ship Canal (−960), Lock Junction (−480), Harbor Mouth (0), Marina (480), Prism Link (960), Racecourse (1440), Lap Bell (1920). See PLACES.md for the nearby counters in Breakwater, Old Cut, Glass Mile and South Circuit.

## Example: Salt Exchange to Prism Link

1. At (0, −6), wait for **E board** westbound. Press E, then **E exit** at Switchback.
2. Walk to (−474, 32) for North line southbound. Ride through Lower Steps and exit at Lock Junction.
3. Walk to (−480, −954) for Coast eastbound. Exit at Prism Link after three stops. Reverse the walks for the return trip, choosing the opposite platforms. The 32 m hints measure centre to centre, not the player's exact walk.

Ordinary movement works inside the carriage. Approach the centre door on the indicated side (within 2.5 m along the platform). E transfers between street and carriage only while doors are open. The 12-person gate includes scheduled city passenger reservations.

## Timetable and survey

- At 30 Hz, arrivals are 1,800 ticks (60 s) apart, both per direction and between stops. IDs 33–65 fill the former empty slots. Each arrival opens doors for 210 ticks, or 300 under a 3 s hold. Doors close 30 ticks before departure. The longer dwell uses scheduled recovery in the following run. Switchback North holds southbound departures until both Ridge trains can clear the crossing.
- Train 0 starts at Salt Exchange. Its first viaduct crest is near tick 1,020 at X=240; its next leg runs below the street near tick 2,865 at X=720. Switchback–Salt Exchange also runs in tunnel. The Ridge uses distinct flat, viaduct and cut legs. North and Coast join local station elevations with smooth vertical transitions. All platforms have level track envelopes.
- The 2 m arc-length table maps integrated speed to track position. Each 49 or 52 s movement has 18 s of acceleration, cruise, then 18 s braking. Three-second jerk ramps keep service acceleration below 1.2 m/s². This is a prescribed motion profile checked against a traction and resistance budget, not a live motor or adhesion simulation.
- The 18 m shell spans a 13 m pivot chord. Each truck independently follows its 2.2 m axle chord. Wheel centres ride 0.30 m above the rail heads on a 1.435 m gauge. Carriage +Z stays aligned with increasing chainage in either direction. Saved player feet are transformed back through the preceding frame and commuters use fixed local offsets. Run `cargo test --offline transit::physics_tests -- --nocapture` for sampled limits and contact checks.
- Geometry uses pitched blocks, not a shared indexed mesh. The turnouts have no cant or movable switches. Platform ledges are visual; E connects street-level walking support to the floor. Open trenches exclude ground contact; the tunnel centre retains the street above.
