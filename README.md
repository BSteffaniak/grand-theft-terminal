# Grand Theft Terminal

An original, playable Rust city sandbox for the BMUX terminal. Start on the sixth floor in Switchback at 05:50. The easiest first trip is to descend to First Rise Bakery, catch the eastbound Ridge service at Salt Exchange and find High Lantern's rooftop market. No campaign or compulsory missions.

## Play

This checkout currently expects the BMUX repository at `../bmux` (tested with `0c1e84b2c`). Use a recent Rust toolchain (tested with 1.99.1) and a true-color terminal. Prefer 120×40 or larger, especially for split-screen. Cargo uses the checked-in lockfile; the sibling BMUX workspace must be present even when resolving a server-only build. On macOS the project uses the system SDK linker.

```sh
cargo run --release --locked -- play
cargo run --release --locked -- play --split
```

Or run `./target/release/gtt` after building. Use `play --world .gtt/another` for a new save. Menus do **not** pause the city. Escape backs out of seat one's pending confirmation, panel or pointer capture; on an idle solo street it quits. Delete backs out for seat two. Use Ctrl+C to exit either layout. See [controls and remapping](src/client/CONTROLS.md). Let the program exit normally to save your most recent position.

| Action | Player 1 | Player 2 |
|---|---|---|
| Walk / reverse and turn | W S / A D | Up Down / Left Right |
| Strafe, run | Q R, Shift | [ ], Shift |
| Jump on foot / handbrake driving | Space | `\` |
| Capture / release mouse | 5 | 0 |
| Cell-edge turning | Z | − |
| Interact, board, mount or exit | E | Enter |
| Job action / arcade ability | F | U |
| Cycle jobs / cancel | J / X | I / N |
| Buy / service car, garage / job option, property | B / K / H | O / Y / P |
| Phone / map / next attraction | Tab / M / L | Backspace / . / ; |
| First-person toggle / glyph mode | V / G | , / slash |
| Contrast / calm map mode | 1 / 2 | 6 / 7 |
| Lift vs stairs guidance / swap turn & strafe | 3 / 4 | 8 / 9 |

### Phone guide and free rides

Press **Tab** for the phone, **Q/R** for previous/next card and **W/S** to scroll (seat two: **Backspace**, **[ / ]**, **↑ / ↓**). Each seat gets live bearings without changing jobs or pins. To follow a Nearby place, note its tap count, open **M**, cycle **R** to Walk and from no selection tap **A** that many times (seat two: **.**, **]**, **←**).

On foot, press **E** at the **Jade motorcycle (52, 74.8)** or **Mill Creek motorboat (4479, 240)**. The first throttle input starts the clock. **W/S** accelerate/reverse, **A/D** steer, **Space** brakes. Follow gold gates in order. Gold pays $120 within 24s on the bike or 22s on the boat; silver pays $60 up to 40s or 36s respectively. Keep riding after finishing or timing out. **E** dismounts the bike in place or returns you to shore.

Try the [four alternate events](JOBS.md#alternate-events), [Copper Quay garage](JOBS.md#vehicles-recovery-and-home), [First Rise flats](INTERIORS.md#first-rise-homes) or [Wind Atlas](JOBS.md#wind-atlas). Coordinates are (X, Z); north increases Z.

In solo local play (terminal or native), open the phone and use **A/D** to choose a 1, 5, 15, 30 or 60 minute wait, then **C** to advance. The default is one hour. This runs ordinary simulation ticks, not a faster physics clock. Terminal key-release support and keyboard rollover affect which simultaneous keys work. The table assumes a shared keyboard. In [native split-screen](NATIVE.md), try **F9** on each keyboard. Only use solo bindings on both if the title confirms pairing; **F8** restores shared controls.

### City services

At an active district court, stand on amber for two seconds, cross to mint and stay for the displayed time. Try Marble Arch lunch at 12:30 or weekend Garden Belt sports at 14:20. The place is shared; a completed turn pays once per player per day. For a night ride back from Jade Arcade, cross to the gold taxi sign at (40, 87.4). Press **E** for Meridian West or hold **W** and press **E** for First Rise West ($6).

Look for the teal Jade Street shelters near (25, 88), north of Salt Exchange. **E** joins the queue; press **E** at open doors to board. A full bus leaves you at the curb. On board, **E** requests the next stop or exits during a dwell. Jade holds for Meridian lights, Night 4 can detour around incidents, and Quay 6 connects with the ferries. For Northlight Works, board **Works 5** at Salt Exchange North (near 99, 80), not the Jade bay. Check the through-service prompt before boarding; stay on through Switchback North and Lock Approach. Use the opposite curb for the return. Ridge forecasts include walking time and check train doors and available seats. They don't reserve a place. At the closing chime, look for the next train. Check the bus destination too: a short turn may end your trip early, and a closed bay can allow exits but no boarding. Quay 6 runs across the service-day change.

Watch the station rows around shift changes. Workers and couriers walk between buildings and platforms; some groups visiting the courts head back indoors during bad weather or a nearby closure and return if time allows.

At a free origin bay, **J** starts a one-leg relief shift; hold **W** while pressing **J** for a full circuit. **E** loads at rest. Wait for the doors to shut, then use **W/S** to accelerate and brake. Stop within 2 m before the marker and press **E** again. A rough stop can cost the payout; **J** abandons the duty.

### Atlas and job options

Open **M** for the atlas. **Q** cycles Transit → Ground → Deck → Below. Transit combines levels. Zoom in to compare individual parcels, the deck over a road or rail cut, and the tracks or garage below. A blank patch on one layer doesn't mean there’s nothing above or below it. Live markers depend on the selected level and view.

**R** cycles Bus → Rail → Ferry → Walk → Changes → Off. In the first four modes, **A/D** (←/→) select a stop, platform, pier or walking destination. Walk starts with Ridge shortcuts and continues through surveyed doorways; changing modes resets that seat’s target. Close the atlas for street directions. **3** toggles access guidance (second seat: **[** layer, **]** mode, **8** access). Step-free guidance checks a bounded path on public ground, including marked crossings. An unverified bearing is not a safe route. Watch the lights and traffic before crossing. At Basin Steps (4780, 263), use **E** to board or leave a ferry. Away from a relief shift, try these [job options](JOBS.md) before collecting anything:

- **J** to Market setup, then **K** for Roll cart. Buy trays at the Jade 1 Lantern Court stop and sell them at First Rise. Local ice deliveries can boost your sale.
- **J** to Roof to quay, then **K** for Postcard hunt. Try the market entrance and roof in different weather.
- For a two-player Ice run, both choose Crew and pair with **K** before one cycles to the job. On a shared keyboard seat two uses **I** to cycle, **Y** for the option and **U** for job actions.

### Harbor post and street services

Select **Harbor post** with **J**. At Basin Steps (4780, 263), press **F** to collect mail and **E** to board. Leave at Crane Quay with **E** and sign with **F** for $145 base pay once daily. Follow the waterfront west for Quay 6. North of the port, try the Stonecut tunnel (4708, 390) and the summit road (4708, 414). Follow the lit paving inland from the piers. Look for the tide marks, flood stairs and slips along the working bank; the industrial fence still separates the public walk from the yard. Beyond the waterfront, look for coastal spurs and branching ridges above the roads.

At Berth 1, press **E** at the weighbridge (4756, 134.5), pump controls (4784, 161.8), then east fence (4767.6, 185) to release the launch. The work order is shared. For stacked parking, approach Copper Quay garage (−84, −68) facing north: left goes down, center stays level, right goes up.

At a district workbench, press **E** on green for a shift kit or unpack a delivery when prompted. Take kits to a food stand and use **E** for each stage (frame, roof, stove), then return for a daily meal.

When hurt, approach the serving side of a market fruit crate or Copper Quay lunch locker. Press **E** for oranges ($3, up to 12 HP) or a shift lunch ($8, up to 40 HP).

Look for water points beside marked bays: **E** restores up to 5 HP with a 60-second refill. At a covered motor court, stand at the kiosk and use **K** to recall an owned car into the bay. Occupied courts refuse delivery.

### Jumping and health

Tap **Space** on foot (second seat: **`\`**). Run before takeoff for more distance. Steer in the air; release and press again after landing for another jump. Run north and press jump just as you reach the low wall at (24, 40) behind First Rise to vault it. For a higher ledge, start near (9.5, 54.4), walk north and **hold forward and jump** through the top of the jump. You can pull up the last 30 cm onto the court. This needs a solid outdoor foothold and clearance, not just a wall. You can't catch yourself on the way down. Step off a perch before interacting or boarding.

Landing damage depends on speed at contact. You can jump over a roof parapet, but a long drop can cost all 100 HP. Ordinary jumps on level ground are safe. When you're not wanted or dueling, you recover 2 HP per second. Food and treatment also restore HP. At zero HP you return home or to spawn; outstanding heat can mean a fine.

### Walk the neighborhoods

Hold **Shift + W** to run. The avatar blends over five simulation ticks, using actual distance traveled for foot placement. Walking and running have separate stance times, arm swing, knee lift and torso lean. A blocked character settles back to standing.

Open **M** and compare Greektown (585, −245) around Marble Arch with Little Italy (105, 362), Chinatown and Old Town. Look at rooflines and entrances first, then compare floor inlays, joinery, ceiling treatments, stairs and lift cabins. Neighborhood materials follow the whole address; building use influences the details. These are architectural districts over existing streets, not replacement roads or new transit stops.

### Find a landmark

Open the atlas with **M** (player 2: **.**). Tap **W/S** (↑/↓) to zoom in/out. Outdoors, north is up. Indoors, set **Q** to Transit and **R** to Off, then zoom all the way in for your current floor, aligned to the building; the legend tells you which compass direction is up. Zoom out to see streets and rail again.

With trip guidance off or on Changes, open the map and tap **A/D** (←/→) to cycle backward/forward through six landmarks and off. Try **D** once from off for Tidal Crown. Close the map to walk. The selection stays with that local seat and takes priority over the usual goal cue without changing the job. It guides you around the building to the front and toward the ground-floor service point, not through every street or errand step.

For a first [landmark errand](PLACES.md), select Lantern Court, enter from Silk Exchange and walk past the tea counter. Follow the task bearing and press **E** (Enter) when the action appears. These one-time errands are separate from the **L** stamp tour and **J** jobs.

### Beyond downtown

For a high-country trip follow the North Line to Quarry Lane, then Basalt Pass and Cloud Road to **Cloudline Inn (−4487, 3371)**. Walk in from the road and press **E** in the front room for a hot meal. See [the other cliff stops](TERRAIN.md).

### Try the hills

Take a car to **X−480 Z80** and head north onto [Lantern Drive](TERRAIN.md). The optional [Lantern Drive job](JOBS.md) guides you through the bends. Try cutting across an open verge, braking on mixed surfaces and returning to asphalt. Drive with **W/S** (forward/reverse; the opposite direction brakes first), steer with **A/D**, and use **Space** for the rear handbrake. The wheels spin and load independently. Watch the body pitch under braking and lean over uneven ground. Braking and turning compete for grip, especially on wet bends and grades. Slow before turning and leave room for the suspension to settle after a crest. Different cars can turn at different radii; repainting doesn't change handling. Walls, guardrails and open rail cuts still block travel.

Press **5** to look around, scroll to zoom and **Esc** to release. On foot A/D now strafe; while driving they steer independently of the camera. Ordinary terminals report absolute positions, so try **Z** for continuous turning at a screen edge. See [mouse modes](src/client/MOUSE.md). For true relative motion on supported desktops, run `cargo run --release --locked --features native -- play --native` and click inside the [native BMUX window](NATIVE.md).

See the [interior walks and lift controls](INTERIORS.md), [architecture](ARCHITECTURE.md) for the six landmark sites, ordinary streets and twelve historic elevations, and [rail](RAIL.md) for the three services.

### Your first ride

- Follow the bottom cue through the room door to the east lift. Press **E** to call, then **E** again at **Board lift**. Inside, tap **L** once for F1 and **E** to submit. Press **E** to leave when the doors open at F1. This lift shuttles when idle. Or press **3** and take the west stairs. Go through the ground floor to the front entrance at X24 Z18.
- Stand at X24 Z21 for three seconds to work at the bakery. If you're hurt, **F** with no active job buys breakfast for $5 while stock lasts. The morning delivery and other customers affect availability.
- Walk to X0 Z6. Read the next departure, wait for **E board**, and ride one stop east. Missing the doors doesn't end the trip. You can walk in the carriage. Step off at High Lantern and go to X504 Z18. Take the lift to the highest floor, then the final stairs to the open roof. The counter is at X504 Z21.
- Explore [all three rail lines](RAIL.md), [the ten-stop stamp tour](PLACES.md), [jobs, pursuits and crew play](JOBS.md), or [host a private server](NET.md).

## Saves and self-hosting

**Checkpoint v6 · network protocol v9.** Upgrade client and host together. Back up before upgrading: v1–v5 checkpoints are migrated on load, and the first successful replacement archives the old bytes. Changed parcels and floor plans can move walkers, homes, goals and vehicles. See [migration and rollback](NET.md#upgrading-a-world-to-checkpoint-v6).

To reclaim hosted seats, run `join` again with the same identity, certificate pin, token and seat count. There's no automatic reconnect. A returning seat can retain its ride, but Duel requires fresh consent. Remote views show visible players' perched poses. Look for the cyan marker over your paired Crew partner. Other clients don't see your unsubmitted lift choice. The host saves **E** interactions and cash changes before sending the next update. Slow replies can still delay feedback; don't press twice just because a purchase hasn't appeared yet.

Local saves default to `.gtt/local`, hosted worlds to `.gtt/server`. A world directory permits one writer. To test a backup without replacing the original, restore to a new directory:

```sh
./target/release/gtt backup my-city.gtt --world .gtt/local
./target/release/gtt restore my-city.gtt --world .gtt/restored
./target/release/gtt play --world .gtt/restored
```

Keep backups private. They include world state and hosted seat identity verifiers, not TLS keys. Keep server keys and client identities separately. For dedicated hosting build `cargo build --locked --release --no-default-features` in a separate target directory or copy the binary before rebuilding the client. See [NET.md](NET.md) for the required token, certificate pin, shutdown and player cap. `host` is an alias for `server`; join from another terminal. Use trusted private networks only.

## Verification

For development use `./verify` (Python 3.11+, POSIX, Git, cached Cargo dependencies and the sibling BMUX checkout). It builds the locked offline release harness in **this checkout's** `target/verify/cargo`, independent of `CARGO_TARGET_DIR`. Never symlink targets across worktrees. Use `cargo fetch --locked` first if the dependency cache is empty.

```sh
./verify quick                         # 14 smoke tests, not release qualification
./verify explain changed --base HEAD~1 # preview selection and exclusions
./verify changed --base HEAD~1         # default base is HEAD, incl. local edits
./verify driving                       # also architecture, transit, network
./verify integration -j 4              # journeys, net, store, authority, client
./verify profile --exact tests::invalid_axes_are_idle
./verify visual                        # includes ignored capture checks
./verify endurance                     # all ignored tests for one build
./verify release                       # fresh default + headless + all features
./verify status                        # latest result, costs, freshness
```

Development scopes normally exclude ignored tests; add `--include-ignored` to include selected expensive checks. Unknown paths and empty diffs fall back to the full ordinary inventory. Use `--feature headless` or `--feature native` to select a configuration. Changed mode automatically switches to all features for native-sensitive edits. Review exclusions; the impact map is **not** proof of equivalent coverage. Release never narrows, deduplicates across features or reuses results. Keep the separate lint, world and live presentation gates below.

Each run writes logs and `report.json` under `target/verify/runs/`. Batched timings are completion intervals; `profile` isolates tests. `--resume` on a development run requires matching validated evidence from the last run, including inputs, environment, binary and log digests. Changed environments (including background vs interactive shells) can invalidate results. Interrupted runs aren't trusted. Exclusive groups, including load, capture, persistence and journey checks, always rerun. The lock coordinates `./verify` instances across linked worktrees, not unrelated Cargo jobs. Run long checks in the background on a pinned checkout; avoid competing builds during benchmarks.

Archive `target/citylife` outside the capture directory before regenerating it. Run `python3 scripts/verification/visuals.py BEFORE AFTER NEW_REPORT` to compare matched trees (0 equal, 1 differences, 2 invalid). Inspect the contact sheets; this does not replace human review. To check the verifier itself:

```sh
python3 -B -m unittest discover -s scripts/verification
python3 -B -m unittest discover -s scripts
python3 -B scripts/verify_mutations.py --run  # opt-in, builds disposable local clones
```

Direct Cargo reference commands:

```sh
cargo test --locked --release
cargo test --locked --no-default-features
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --no-default-features --all-targets -- -D warnings
cargo test --locked --release render::tests::frame_cost -- --ignored --nocapture
cargo test --locked --release net::tests::hundred_loopback -- --ignored --nocapture
cargo test --locked --release fleet_benchmark -- --ignored --nocapture
cargo run --locked --release -- verify-world
cargo run --locked --release -- bench 7200 4
cargo run --locked --release -- bench 7200 100 --spread
```

For the twelve-view 200×64-cell contact sheet, run `cargo test --release --locked postcards::postcards -- --ignored --exact` and open `target/postcards.ppm`. For the six landmark inspections use `cargo test --release --locked postcards::inspections -- --ignored --exact`. These are visual review aids, not acceptance scores.

The three explicit benchmarks are opt-in. The loopback test creates hundreds of local threads and sockets. `bench` measures fixed-step simulation, not terminal FPS or remote throughput. The journey checks exercise movement, missed connections, save/reload, public doorways, mountain driving and repeated service days. These scripted trips aren't a live playtest.

## Scope

This is a playable build, not every feature in [the design](PLAN.md). Surveyed roads determine parcels and frontage across town and countryside. Look for Chinatown around (−260, 100), Old Town at (200, −130) and the Exchange at (410, 95). The current 1,601 addresses include single-storey homes, a 56-floor tower and two single-level halls. Interiors, furnishings and roof terraces vary by address, but layouts repeat and not every roof is accessible. Look for people travelling in pairs, working at counters and taking breaks. Shops share some stock between players, not a citywide market simulation. Flood tides can divert ferries. Some decorative objects lack colliders. Ridge runs below street level between open cuts; the two other services remain above ground. Remote play uses pinned TLS/TCP with snapshot deltas, split-seat interest and interpolated remote views. See [private hosting](NET.md) for roster controls, `--pause-when-empty` and measured limits. Public hosting, WAN performance, universal keyboard pairing and cross-platform packaging have not been established. [LANES.md](LANES.md) is the development plan, not a record of passed acceptance gates.
