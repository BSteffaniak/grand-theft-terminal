# Port Meridian rail

Three bidirectional services, 36 line stops (34 station complexes counting each walking interchange once). Coordinates in metres; north is +Z. The old `station(x)` lookup still names Ridge stops only. Station names are not district boundaries.

| Service | Train IDs | Track centre | Direction and boarding side |
| --- | --- | --- | --- |
| Ridge | 0–19 | Z=0, X=−4800…4800 | East at Z=6, west at Z=−6 |
| North (violet) | 20–24 | X=−480, Z=−928…1472 | North at X=−486, south at X=−474 |
| Coast (blue) | 25–32 | Z=−960, X=−1920…1920 | East at Z=−954, west at Z=−966 |

Stops are 480 m apart. End platforms serve the return direction on either side. `TRAIN_COUNT` is 33, exclusive upper bound for saved IDs.

- **Ridge** retains its 21 original stops, including Switchback (−480), Salt Exchange (0) and High Lantern (480).
- **North**, south to north: Lock Junction (−928), Lower Steps (−448), Switchback North (32), Fern Hill (512), Quarry (992), North Heights (1472).
- **Coast**, west to east: Breakwater Quay (−1920), Gull Point (−1440), Ship Canal (−960), Lock Junction (−480), Harbor Mouth (0), Marina (480), Prism Link (960), Racecourse (1440), Lap Bell (1920). See PLACES.md for the nearby counters in Breakwater, Old Cut, Glass Mile and South Circuit.

## Example: Salt Exchange to Prism Link

1. At (0, −6), wait for **E board** westbound. Press E, then **E exit** at Switchback.
2. Walk to (−474, 32) for North line southbound. Ride through Lower Steps and exit at Lock Junction.
3. Walk to (−480, −954) for Coast eastbound. Exit at Prism Link after three stops. Reverse the walks for the return trip, choosing the opposite platforms. The 32 m hints measure centre to centre, not the player's exact walk.

Ordinary movement works inside the carriage. E transfers between platform and carriage only while doors are open. Each leg takes 24 real seconds including an 8 s dwell, occasionally extended by 3 s with recovery in motion. Doors close one second before departure. Arrivals in each direction repeat every 48 s. The 12-person gate includes scheduled city passenger reservations where available.

These are straight services with turnbacks, not the speculative orbital alignment in PLAN.md. Tracks and shelters are scene geometry; they do not add road closures or pedestrian collision to the world mesh.
