# Grand Theft Terminal — city and engineering plan

[Execution lanes, dependencies and integration gates](LANES.md)

**Decision record · planning only.** Build an original, street-level, open-world Rust game in this repository. BMUX TUI is the entire client presentation layer. No browser, native game window, alternate engine, campaign, or sexual content. Vehicles, theft, fictional gun combat, police chases and other nonsexual mature themes belong in the sandbox. The first playable is about **being a resident**, not a chase.

## The test that matters

At 05:50, walk out of a sixth-floor apartment. Take the stairs through a laundry room to a steep street. A delivery van stops outside the bakery; the clerk arrives on the first train. Walk downhill under the tracks while rain starts. Read the departure board, miss one train, board the next, walk down the carriage and watch the harbor give way to tunnel lights. Get off uphill, ride a lift to a rooftop market, then look back at the lit apartment window across the water. A friend who stayed behind can see the same train crossing the bridge. Switch to glyph mode anywhere. Nothing in that trip is a fast-travel screen or staged cutscene.

This sets three priorities: **continuity** (the same place from any direction), **consequence** (the schedule and weather change what happens), and **legibility** (a player can make the trip without following a floating arrow). The friend is a multiplayer acceptance test; the rest is the first city milestone.

## 1. Port Meridian — working geography

A tidal estuary cuts through a terraced industrial city. A high basalt spine forces transport onto switchbacks, viaducts, tunnels and inclined lifts. A belt of floodable low streets makes the fastest route depend on the hour and weather. Use the shape of the land, not palette swaps, to distinguish districts.

**Scale hypothesis, not a launch promise:** author a roughly 10 × 8 km envelope including water and hills, 10–12 districts, 3–4 rail services and 24–36 stations. At 1.5 m/s a straight 8 km walk is about 89 minutes. That is a travel cost, not proof of fun. Prove density in a 1.2 × 0.8 km strip first; expand only when playtests find reasons to stop. Preserve space for future districts from the first coordinate system.

| District | Recognizable silhouette and movement | A reason to return |
|---|---|---|
| Switchback | Stepped apartments, stairs cutting across hairpins | Dawn bakery route, rooftop shortcuts, night hill climbs |
| Salt Exchange | Iron train shed over a wholesale market | Auctions, arriving shifts, parcel jobs, last train crowds |
| High Lantern | Lift towers and a bridge above the cloud line | Observatory, rooftop market, timed photography |
| Tideworks | Dry docks, cranes and service tunnels | Shift changes, recovery contracts, storm closures |
| Glass Mile | Slender offices joined by skybridges | Business-hour access, penthouses and courier relays |
| Old Cut | Stone canal streets and tiny courtyards | Boat landings, antique stalls and hidden arcades |
| South Circuit | Concrete flyovers and a stadium | Race meets and event traffic that spills into rail |
| Breakwater | Wind farms, beaches and a ferry quay | Coastal drives, salvage, rough-weather detours |
| Reservoir | Forest roads around an upland lake | Trailheads, overlooks, scattered service buildings |
| West Yards | Warehouses, sidings and a freight terminal | Garage space, vehicle auctions, night-shift work |

**Rail sketch.** Ridge line: Tideworks → Salt Exchange → Switchback → High Lantern → Reservoir. Loop: Salt Exchange → Glass Mile → Old Cut → South Circuit → West Yards → Salt Exchange. Coast: Breakwater → Tideworks → Old Cut. Named stops are anchors, not an exhaustive timetable. Give transfers actual walking distances. Start with Switchback, Salt Exchange and High Lantern as three nearby stops on one service, with a visible elevated span, a tunnel and turnbacks. No invisible teleport at the ends.

**Content rule.** Design topography, sightlines, main streets, transit paths, landmarks and district identities by hand. A versioned seed fills parcels, rooms, residents and shop inventories within those rules; it never rolls a new geography on login. Each district needs a landmark visible from elsewhere, three distinct routes through it, a transit connection, public interiors, a secret, two activities and an event that changes by time or weather. Test an unmarked 10-minute walk and a return after dark. Track longest stretches with no meaningful choice, duplicated floor plans and voluntary detours. A long empty map fails.

## 2. Build one world, not separate driving and walking levels

### Spatial contract

- Use meters, Y up, signed horizontal chunk coordinates and chunk-local transforms. Prototype 128 m chunks; use Euclidean division across negative coordinates. Assign every authored feature a stable ID; generated IDs include provenance (parcel, floor, room, slot), not load order. World manifest includes format, generator, content hash and seed. Keep saves pinned to that manifest until explicitly migrated.
- Compile authored contours and constraints into a ground surface. Fit road centerlines with vertical profiles, then build lanes, banking, sidewalks, cuttings, retaining walls, ramps and junctions together. Check slope limits, headroom, curb transitions and tunnel cover at build time. Sample shared boundaries from canonical data, never independently smooth chunk edges.
- A position alone does not identify a street. Represent support as a surface ID plus contact point, normal and velocity. Index candidate triangles and volumes in 3D. A bridge, street, shop basement and rail tunnel can share X/Z. Swept character movement, vehicle contacts, camera collision, rain shelter, navigation and rendering consume the same geometry. Heightfields suffice only for bare ground.
- Bake connected pedestrian polygons, directed lane edges and rail paths from that source, with explicit links for crossings, doors, stairs, lifts and platforms. Route long trips through a district/portal graph, then refine locally. Dynamic closures change edge costs or availability, not the baked city. Validate paths in both directions where appropriate.
- World features spanning chunks have one owner and references from every overlapping chunk. Prefetch by velocity, route, door visibility and transit destination. Load collision before admitting movement; if late, hold safely at the last valid support and count the stall. Never drop through unloaded floors. Render a cheap distant skyline independent of simulation residency.

### Every floor, every room

**Full building simulation means complete topology, not drawing every chair citywide.** Compile each building from a footprint, use, vertical core, service shafts and structural bays. Allocate floors, corridors, rooms, windows, doors and connections, including basements and roof access where appropriate. Validate every floor at build time; persist compact plans or lossless recipes and stable IDs. Reject inaccessible accidental voids, overlapping rooms, dangling stairs and exterior windows backed by a slab. Explicitly mark locked/private spaces; a lock changes access, not existence.

Generate furnishings and detailed colliders on demand from room IDs. Preserve occupancy, lock state, containers and player changes as sparse deltas. Doors and windows expose adjacent geometry through portals; warm the next spaces before a crossing. Use the same street coordinates inside, including sightlines back outdoors. Lifts are moving cabins with call queues and interlocked doors, not a floor picker that warps players. Give each ordinary building a usable entrance and meaningful function. Hand-author special interiors on top of the same format. Include a high-rise stress fixture before authoring a district of them.

### Residents, vehicles and transit

- Residents have persistent identity, home, obligations, destination, schedule, travel plan and exceptions. Simulate nearby people with movement and queues, medium-distance trips as progress along edges, distant life as scheduled events. Keep a single authoritative record per person. At promotion, derive position from the current trip and reserve a valid spot; never duplicate a passenger or materialize a crowd in view. If two players approach, promote once for the union of their interests.
- Cars follow graded lane paths, obey signals, yield at crossings, queue and park. Keep road occupancy across simulation tiers. Detect stalled junctions and log the cause. A delivery that arrives late changes shop stock; rain sends people under awnings. Start with those connections before adding more jobs.
- Trains have run IDs, track distance, car offsets, service calendar, track reservations, speed profiles, dwell and capacity. Use `approach → stop aligned → doors open → boarding → close → depart`; refuse boarding while moving. Derive station displays from actual run predictions including delays. NPCs and players use the same doors and capacity. A missed service changes the trip plan.
- While aboard, positions are relative to a carriage, with one world transform for presentation and collision. Crossing a door transfers support atomically at a tick boundary. Persist run, car and relative pose across save/rejoin; provide a safe platform fallback if a content migration removes a run. A train visible from afar and its occupied interior are one entity. Start with short trains and a straight platform; test curved track and two observers before scaling.

### Time and weather

Use one authoritative monotonic tick and a separate calendar mapping. Start at 4 game minutes per real minute (a 6-hour day), configurable with an accelerated demo and test clock. Specify dwell, driving and walking in real simulation seconds; derive timetable display from the mapping. A typical first-play wait should be under 90 real seconds. Changing clock rate must not accelerate physics. Provide service after midnight, however sparse. Pause or skip time only in a private world with no other participants.

Seed moving weather fronts on a low-resolution world grid. Interpolate cloud, rain, wind, visibility and ground wetness independently of sun position. Wetness persists and drains. Start with clear, overcast, rain and fog; make rain affect foot traffic, reflections, traction and shelter. Sample overhead cover so rain stops inside, in tunnels and beneath bridges. Later: tide-driven closures, rail delays, changing ferry service. The server owns gameplay effects; each view draws its own particles. Test dawn in rain, nighttime fog, and exits from bright interiors into darkness in both styles.

## 3. BMUX client

**Reference inspected:** sibling `../bmux` at HEAD `0c1e84b2c`. See `docs/development/raster3d-and-city-racer.md` and `packages/tui-components/examples/city_racer/` there. `run.rs` demonstrates raw events, release/focus handling and presentation stats; `racer/scene3d.rs` demonstrates reusable buffers, meshes, lighting and text surfaces; `game/city.rs` demonstrates seeded lanes, traffic signals and spatial indexing but uses a planar grid. Follow the separation of deterministic core, headless driver and view. Do not import example internals as a library or expand its flat collision model into the new world. Use local Cargo path dependencies for development; record a tested BMUX revision and verify distribution/licensing before packaging. No BMUX edits assumed.

**One scene, two selectable looks per viewport.** Extract visible meshes, actors, signs and lights into a common camera pass. Use `bmux_tui_components` raster3d for depth-tested solid geometry. Reuse buffers and static mesh batches. Solid mode uses the BMUX cell paint path, with higher resolution where the BMUX presenter supports it. Glyph mode samples the same scene into character cells: aspect-correct luminance ramp, edge orientation from depth breaks, limited color bands and temporal hysteresis to prevent shimmer. Prototype access to color/depth first; if depth isn't public use color gradients or propose a narrow BMUX API. Keep signs and HUD as actual readable text, depth-aware in the world, with a nearest-sign reading prompt when too small. Never send rendered terminal frames over the game protocol.

**Cameras.** Third-person shoulder view on foot, chase behind cars, first-person toggle in either. Shorten the camera boom against walls, fade only the local avatar when obstructed, and smoothly adjust for slopes without rolling the horizon. Riding a train should permit independent looking and walking. Preserve camera preference across transitions. Test low ceilings and stairs early.

**Interaction.** WASD movement, arrows or captured mouse to look, Shift run, E contextual action, V camera, G style, M map, Tab phone, Esc cancel/menu; remappable. Prioritize the target in view at reachable distance and show one verb with its key, e.g. `E Board • Ridge → High Lantern`. Hold to confirm consequential actions such as taking an occupied car. Separate continuous controls from one-shot actions. Clear held state on focus loss, provide tap/timeout fallback without key releases and avoid requiring three-key chords. Menus consume input only for their seat. Provide high contrast, reduced motion, non-color status cues and text equivalents for audible events.

**HUD.** Keep the skyline clear. Default to a street name, compact clock/weather, prompt and optional heading strip. On trains show line, direction, next stop and door side; in cars show speed and route; in buildings show floor and exit. Map layers distinguish ground, underground, transit and current floor. Phone holds jobs, property, messages and route planning. Rasterized in-world boards should share the data used by the accessible text views.

**Split-screen later, not a rewrite.** A connection can own several local seats. Each seat owns bindings, player ID, camera, viewport rectangle, UI stack, accessibility and render buffers. Compose disjoint BMUX rectangles in one present. Share immutable world data and caches, never visibility decisions. Test two rectangles in the first renderer spike, then independent inputs after networking. Benchmark side-by-side and stacked layouts; prefer the one preserving readable aspect. A single keyboard cannot always distinguish simultaneous players: support separate controllers or paired input clients later; do not promise reliable keyboard rollover.

## 4. Simulation and self-hosting

Start with a Rust workspace when implementation begins. These are dependency boundaries, not a request to scaffold empty crates. Split packages only when there is code to share.

```text
 authored geography + recipes → validated immutable world pack
                                      ↓                 ↓
 seat inputs → commands → authoritative simulation → per-seat observations
                   ↑        ↕ persistence             ↓
             loopback or network                 client view cache
                                                       ↓
                                       BMUX solid / glyph → HUD
```

- **World** owns geometry, identities and queries. **Simulation** owns tick, actors, rules, calendar and events, with no BMUX, wall clock, filesystem or socket dependencies. **Host** owns sessions, tick pacing, save store, subscriptions and transport. **Client** owns input, prediction, interpolation, cameras and BMUX. **Headless runner** feeds scripted commands and captures hashes and timing. Dedicated server builds must not require a terminal.
- Solo starts the same authority in-process over bounded queues, not a separate rules path. A listen server adds remote connections; a headless self-hosted server runs without a local player. Plan `gtt play`, `gtt host`, `gtt join ADDRESS`, `gtt server --world …`, `gtt verify-world` and `gtt bench` as future interfaces. Server owners choose player cap, public/private access, pause-when-empty versus continued time, PvP, persistence and moderation policy. Default to private, friendly-fire off, no offline catch-up after shutdown.
- Prototype a **30 Hz** fixed server step with vehicle substeps if measured necessary. Tick order: accept bounded inputs → advance calendar and schedules → plan agents → move supports and actors → resolve interactions → commit events → publish snapshots. Use stable ordering and independent seeded streams by subsystem and entity. No drawing-dependent randomness. Same-build replay hashes are a diagnostic; do not depend on cross-platform float lockstep.
- Commands carry seat, sequence, target tick and intent, never authoritative cash, ownership or position. Validate seat ownership and current world conditions. Resolve simultaneous claims (last seat, same car, same purchase) once in a stable order and acknowledge outcomes. De-duplicate retries. Keep ordered durable transactions separate from replaceable movement updates. Version the protocol and content manifest from the first loopback test.
- Prototype QUIC with a maintained Rust library: authenticated encrypted connections, reliable streams for join, baseline, inventory and transactions; datagrams for sequenced inputs and snapshot deltas. Start around 10–20 snapshots/s, measure. Bound queues; coalesce superseded poses, resync on missing baselines. Predict local movement, reconcile acknowledged inputs, interpolate others. Test train parenting and vehicle handoffs under delay before tuning combat. No custom cryptography.
- Interest follows nearby chunks, visible portals, shared moving cabins, upcoming stops and explicitly subscribed map summaries. Compute the union for transport but respect each seat's private state. Replicate changes, not every resident or room. Clients load matching immutable packs; the server remains authoritative. Prioritize local contacts, doors and vehicle motion over distant cosmetics. Benchmark a crowd at one platform separately from players spread across districts.
- **Capacity is measured, not promised.** Prove two clients, then 4, 16, 32, 64 and 100+ simulated clients on documented hardware. Report the largest passing configuration for each workload. Begin with one authority process per world, parallel pure jobs and deterministic merge. If profiling requires it, partition by regions with ownership epochs and atomic handoff; never let two servers independently sell the same item or move the same train. Do not build distributed infrastructure before a measured bottleneck.
- **Persistence.** Start with a single-writer SQLite store, transactional durable events and periodic versioned checkpoints. Persist calendar, weather state, schedules, household changes, player inventories, vehicles, properties, modified rooms and transit progress. Do not write every ambient pose every tick. Only acknowledge durable purchases after commit. Recover from checkpoint plus later committed events; back up before migrations. Test forced exits during a sale, riding a train, and crossing a chunk. Distinguish safe rollback of recent motion from loss of committed ownership. Expose backup, restore, graceful shutdown and performance counters to operators.

## 5. Gameplay after the city works

The main loop is **notice an opportunity → choose a route and approach → deal with consequences → invest in the city**. Free roam never requires a mission. Jobs are short, replayable world contracts, not a scripted campaign. Reward learning geography rather than repeating the highest-paying task.

| System | First implementation | Deeper play |
|---|---|---|
| Exploration | Transit map, discoveries, viewpoints, stamps | Rooftop trails, rare weather sightings, neighborhood collections |
| Work | Parcels with real pickup windows, transit or foot | Taxi shifts, tow jobs, mechanics, shop supply chains, co-op hauling |
| Driving | Enter/exit, buy, borrow or steal cars; arcade handling on grades | Garages, condition, paint, tuning, rallies, traffic races, motorcycles and boats |
| Crime and response | Fictional theft, escalating heat, chases, fines and impound | Crew contracts, rival crews, district reputation, recovery jobs |
| Combat | Stylized fictional guns, abstract stats, readable hit feedback, health and recovery | Optional PvP zones, team activities, nonlethal alternatives and accessibility assists |
| Economy | Cash ledger, fares, rent, repairs, legal and illicit payouts | Businesses, apartments, vehicle collections and shared crew assets |
| Social | Meet up, ride together, crew markers, opt-in jobs | Shared garages, player events, races, split-screen guests |

Example: a market vendor needs ice before the afternoon heat. The direct hill road is busy after a stadium event. Take the train and carry a small order, rent a van and deliver more, or steal a fast car and risk impound. A friend can take the second pickup. The vendor's stock, vehicle state and payout reflect what actually arrived. Missing the deadline changes the outcome, not the player's ability to keep playing.

Keep consequences recoverable: walking and basic transit remain viable when broke; provide a clear path back from arrest or injury. Make public-server grief controls, protected spawn areas, consent settings and operator tools prerequisites for public play. Never require PvP for ordinary exploration.

## 6. Delivery gates

Each gate ends with a playable route or reproducible benchmark. Do not generate the whole city first.

| Gate | Build | Exit test |
|---|---|---|
| 0 · Prove the stack | Local BMUX dependencies, one graded block, bridge over road, walking capsule, fixed tick, one headless script, one/two view rectangles, style switch | Walk above and below the same crossing; both styles stay readable; resize and focus loss work; capture baseline metrics. Two seats see different views of one tick. |
| 1 · A real address | One complete apartment block, stairwell, working lift, bakery, street, room persistence and indoor camera | Walk from every floor to street and back, verify all rooms, change a room, unload/reload, restore a save. No fade-to-menu transitions. |
| 2 · Living city first playable | Three stops, elevated and tunnel sections, moving carriage, all buildings in the strip complete, schedules, traffic, weather, sun, departure boards | Perform the opening journey solo in both styles. Miss a train, shelter from rain, observe a shift change. Revisit at night. No combat dependency. |
| 3 · Shared city | Dedicated host, real transport, join/rejoin, permissions, persistent world, two remote clients | One rider and one observer agree on the train; split up, reunite, restart host and recover. Race for the last seat. Test two local seats against one host. |
| 4 · Streets as a playground | Graded driving, vehicle ownership/theft, garages, deliveries, taxi, races, economy | Complete one job three ways; switch between walking, driving and rail; contested ownership resolves once. |
| 5 · Action sandbox | Pursuits, fictional combat, recovery, co-op contracts, server rules | Legal and illegal routes have distinct outcomes; players can recover without resetting; PvP opt-out works. |
| 6 · Metropolitan scale | Add districts in pairs, loop transfers, events, property and varied activities; capacity tests | Meet exploration and performance gates per district. Complete an uninterrupted cross-city trip with distant players active. |
| 7 · Local co-op and release | Device assignment, full split-screen UI, packaging, operator documentation, backup and migration drills | Two players can independently travel, use menus and reconnect without input bleed or unreadable views. Restore a real server backup. |

**Early risk probes run ahead of milestones.** At gate 0 run two seats through the command boundary. At gate 1 test a second observer in a different floor and a synthetic tower. At gate 2 run a simulated delayed transport with two observers. Do not wait until gate 3 to discover a single-player assumption.

### Measurement and quality bar

Initial targets, to revise with actual hardware and terminal data:

- At 120 × 40 cells aim for 30 presented fps (33.3 ms/frame), 60 when affordable. Keep controls and core prompts usable at 80 × 24. Measure CPU scene time, cell conversion, terminal output bytes, changed cells and actual presentation separately. Record host, terminal, BMUX revision, resolution, style and scene. Never infer interactive fps from a headless tick benchmark.
- At 30 Hz target server p95 under 22 ms and p99 under 33 ms in a sustained run. Record backlog, active chunks, resident memory, path queries, replicated bytes/player and save latency. Test dense crowds, widely separated players, high-speed streaming, rain at night and two local views. Under load reduce distant detail and presentation rate before changing gameplay. Cap admissions rather than silently slowing time.
- Automate world checks: shared seams, slope and clearance, floor connectivity, reachable public doors, valid service routes, train/platform alignment, no overlapping interiors. Run many seeds plus authored regression fixtures. Test switching support at doors, lifts, bridges and trains.
- Replay scripted trips with no rendering, one view and two views; compare authoritative state. Capture BMUX snapshots at small/normal sizes for both styles, rain, darkness, signs and high contrast. Simulate 100–200 ms round trips, jitter, packet loss, disconnect and late join. Run accelerated multi-day service tests for drift, stuck agents, duplicated items and unbounded memory.
- Maintain a small playtest log: where people get lost, which signs they can read, whether they can board unaided, how often they choose a detour, and whether a second visit feels different. Metrics cannot substitute for the first ten minutes feeling alive.

### First implementation queue

1. Verify the exact sibling BMUX Cargo features, public frame access and release input behavior in a minimal runnable client. Record the supported terminal and a reproducible invocation.
2. Define `WorldId`, `SeatId`, `Command`, `Tick`, `Support` and an immutable view snapshot only as needed for one walking test. Make a headless run produce a repeatable final pose and state hash.
3. Author a compact fixture with a slope, stairs, a bridge, its lower street and a doorway. Implement surface queries and a camera that cannot pass through the bridge. Test both vertical layers at identical map coordinates.
4. Paint the fixture through BMUX, switch styles live, add a second independent viewport, then measure frame and output costs. Decide glyph sampling and view-distance budgets from captures.
5. Connect the fixture to the first apartment and station only after those checks pass. Record decisions and measured limits before expanding content.

**Defer deliberately:** citywide destruction, aircraft, distributed hosting, player-authored scripting and any fixed maximum player claim. They are not prerequisites for a city worth exploring. The first milestone succeeds when somebody misses a train and finds something interesting to do while waiting.
