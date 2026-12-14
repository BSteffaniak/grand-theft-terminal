# Port Meridian rebuild — motion, land and architecture

Planning only, against `c42236b74a16`. This revises the physical world and content strategy in [PLAN.md](PLAN.md). Keep the BMUX-only client, both looks, local and remote seats, persistence and playable city activities. Use [LANES.md](LANES.md) for coordination, not its original launch sequence. No existing test count constitutes acceptance of handling or art direction.

## What to prove first

**Build one memorable trip, not a bigger generator.** Start at the Switchback apartment, look down at the bakery through the stair window, walk into the arcade, then take a rear-drive compact from the quay up to High Lantern. The direct road follows a long contour, crosses a shallow saddle, bends around a retaining wall and tightens into a climbing hairpin. An older, steeper shortcut cuts through the hillside. Descend in rain. Leave the car, ride Ridge back under the saddle and watch the same crossing from the street. A second seat can stand on the bend and watch the wheels. Repeat at dusk in glyph mode.

A player should recognize where they are with the minimap, labels and color turned off. The outside observer should see the same contacts the driver feels. A good uphill turn should require a different throttle and steering choice from the same turn downhill. If the trip fails any of those tests, fix it here instead of adding districts.

### Source findings, not new measurements

| Symptom | Current cause | Replace with |
|---|---|---|
| Level cars float into a grade | `src/city.rs::drive` snaps the center to ground; `vehicle` rotates offsets only in yaw. The wheels are boxes. `src/model.rs::Car` stores just speed and yaw for motion. | Four wheel contacts, sprung chassis, wheel hubs and true local-to-world transforms |
| Level train, stepped track | `src/transit.rs::Run::pos` samples one point, `carriage` offsets parts horizontally, `infrastructure` draws overlapping 8 m level pieces. `ride` transfers translation. | Continuous rail alignment, bogie-constrained rigid body and local passenger poses |
| Building-sized stairs in the landscape | `src/world.rs::height` makes 80 m terraces with 20 m transitions; the central strip is flat. `src/render.rs::ground` independently paints roads from grid distances. | Sculpted land, engineered profiles and a common collision/render surface |
| Driving feels more primitive than City Racer | GTT moves scalar speed toward a target, directly rotates heading and zeroes speed on contact. The sibling `../bmux/packages/tui-components/examples/city_racer/game/{physics,input,collision}.rs` already models axle slip, steering response, shared tire grip and substeps. | Benchmark parity first; then add wheel-specific loads, camber, suspension and material response |
| Same block everywhere | `world.rs::houses` places up to four 24 × 18 m shells per cell. `world/view.rs`, `client.rs` floor logic and `places.rs` decorations assume their dimensions. | Editable parcels and individual buildings with actual massing, interior plans and approach routes |

## 1. Establish the physical contract before tuning

- Keep meters, Y up, +Z forward at zero yaw and a 30 Hz authoritative tick. Use a rigid pose (translation plus unit quaternion or orthonormal basis), distinct from the player's look direction. Add point, vector, inverse and composition tests. Work in local coordinates near each contact. Keep the BMUX Z reflection at the render boundary only: for reflection S, map orientation R to S·R·S, position p to S·p. Verify composition order with a marked front-left wheel. Never apply yaw twice.
- Replace `height(x,z)` as a universal answer. A surface query takes origin, direction, reach, layer/previous support and returns point, normal, surface ID, material, velocity and distance. Use a swept volume for the chassis and wheels, not nearest height in a column. Pavement, rail, bridge, tunnel, stairs and lift can share X/Z. Keep bare-earth sampling for landscape tools. Test opposing traffic over a train and a player beneath a bridge.
- Compile surface triangles and connectivity once. Physics uses canonical geometry; near rendering uses the same vertices and edge splits. Distant simplification must preserve seams and transitions. The road ribbon includes bank and crown, shoulders, curb cuts and sidewalks. Junctions are joined patches, not overlapping ribbons. Render track beds and rails as indexed meshes, not stacked boxes. Reuse static buffers by content revision.
- Separate render assemblies from collider shapes. Give a car a body, four wheel nodes, hubs, lights and seat sockets; give a train a shell, bogies, wheelsets, doors and floor. Local pivots move with the parent, including glass and lights. Use full inverse transforms for camera obstruction, culling bounds, shadows and boarding. Replace the renderer's color/order-based avatar removal with entity IDs. Smooth the camera independently: follow the road ahead, filter horizon roll, retain grade cues, never smooth the tires away from the pavement.
- Test on a purposely simple ramp and crowned road before authoring downtown. A static plane fit is a useful diagnostic reference, **not** the shipping suspension model. Flat-road parity, reversed headings and diagonals expose sign errors that a single uphill screenshot hides.

## 2. Driving that earns the comparison

**Roads guide traffic; they do not confine cars.** In `src/city.rs`, `on_street` rejects a car corner beyond 8.85 m from a grid road, and `tick` rolls the car back and sets speed to zero. Remove that road-membership test from physics. Keep lanes for AI navigation only. Separate map extent, actual obstacles and missing support from material choice. Any supported terrain is driveable, including grass, dirt, gravel, sidewalks, open lots and hillsides. Give off-road areas real collision geometry for buildings, trees, walls and other solid objects; a missing surface means falling or landing, not an invisible fence. Allow leaving, parking, re-entering and recovering a vehicle off-road without snapping it to a street.

Sample grip, rolling resistance and wetness at each wheel. Grass reduces steering and braking grip and increases rolling resistance; wet grass slides more. Loose gravel and soft dirt respond differently from pavement. A curb produces a suspension impulse according to height and approach speed. **Material transitions change forces, never overwrite velocity.** Momentum carries across the verge; hills can slow a car naturally or let it coast downhill. No off-road speed clamp, position rollback or forced return to asphalt.

**Required driving test:** Leave asphalt diagonally with two wheels on grass, cross a wet field, climb and descend a hill, park, save/reload and drive back onto a different road. Compare dry asphalt and grass at equal throttle and braking input. Log wheel loads, slip and velocity across the boundary; require continuous motion, lower grass acceleration and longer grass braking distance. Repeat in reverse and with a remote observer. As a negative control, a solid wall must still block the car.

**Baseline first.** Run identical input traces on comparable flat courses in both games: launch/coast/brake, low-speed circle, slalom, constant-radius corner, lane change, handbrake recovery and glancing curb/wall contact. Capture speed, steering angle, yaw rate, sideslip, stopping distance, trajectory and input latency. Match speed and car class; record any course/model differences. Use City Racer's behavior as the minimum, not its planar world assumptions.

**Production approach.** Prototype a six-degree-of-freedom sprung body with four swept wheel contacts and a shared rigid-body collision solver. Evaluate a maintained Rust physics library against the fixture before committing to a dependency; require headless operation, deterministic same-build replay, stable stacks and bounded CPU. Use 120 Hz substeps initially, continuous collision detection for fast movement and explicit caps. Allocate full simulation to occupied and nearby traffic; distant traffic follows the same lane profiles and must promote without a pose or velocity jump. Test frame-rate independence at 15/30/60 Hz presentation.

- Each wheel measures compression and compression rate along suspension travel. Apply spring, damper, bump stop and anti-roll forces at the appropriate contact arms. Let mass, inertia, gravity, center of mass and force application produce pitch, roll and load transfer; do not add a second cosmetic lean. In air there is no ground grip. Handle crests, bottoming, wheel droop, landings and settling at rest.
- Resolve longitudinal slip and lateral slip angle in the contact plane with a combined friction limit per loaded wheel. Blend stable low-speed behavior into rolling dynamics. Model engine force/power, gears, braking, handbrake, rolling drag, engine braking, wet surfaces and downhill acceleration. Brake to a stop before reverse. Use steering rate limits, self-centering and speed-sensitive maximum lock for digital input. Preserve quick taps, true held inputs and release fallback. Avoid steering that changes yaw without tire forces.
- Collisions use impulses and friction at contact points so a scrape carries on, an off-center hit rotates, and a parked car can be displaced. Model actual wheel spin and steering with round wheels and visible wheel arches. All cars, including traffic, remote peers and patrols, use the same orientation contract. Drive AI through steering and speed targets rather than writing poses near the player.
- Tune three distinct vehicles on the same route: agile compact, long/heavy delivery van, rear-drive sports coupe. Use real parameter differences, not only speed caps. Validate braking, wheelbase, turning radius and body response on a dry/wet matrix. Conduct back-to-back keyboard playtests against City Racer; ask specifically about precision, predictability at the limit, recovery and downhill control.

## 3. Rail as a constrained physical system

Ridge currently repeats a 6 m rise over 72 m and 7 m descent over 64 m. Smoothstep's peak derivative is 1.5, giving **12.5% and 16.4%** peak grades. Across half an 18 m carriage, a level shell can miss the grade by roughly 1.5 m. The current 480 m trip in 13–16 moving seconds implies 162–199 km/h peak speed. Fixing pitch alone would reveal the implausible profiles.

- Author one arc-length-indexed 3D centerline per track with curvature, vertical curves, cant transitions and level platform envelopes. Target ≤4% mainline grades. A 7 m smoothstep ramp alone needs ≥262.5 m; place crossings across multiple legs and use natural terrain cover. Don't force a tunnel and viaduct between every pair of stops. Check swept carriage clearance, platform gap, gauge, track separation and overhead cover through the full route.
- Sample the front and rear bogie pivots along the actual track with fixed body pivot spacing (start around 12–14 m for the current shell; solve the chord on curves). Derive body orientation from their chord and track normals. Bogies yaw and pitch independently; wheelsets follow rail heads, secondary suspension absorbs residuals. Track curvature limits must make articulation feasible. At turnback reverse direction of travel, not the physical shell or the passenger's viewpoint.
- Integrate along-track velocity from tractive effort, grade, resistance and service braking, with jerk limits and a stopping curve. Start with ~60 s legs, 8–11 s dwell, ~1.2 m/s² service acceleration and a 55–65 km/h cap. Simulate feasibility before publishing a timetable. Increase service frequency or use more trains to avoid doubling long waits. Delays propagate to signs, commuters, transfers and job deadlines. Replace duplicated `LEG` and clock constants in `city/commute.rs` with actual run events.
- Keep riders and NPCs in car-local coordinates and compose one world pose per tick. Door transfer checks side, alignment, stop and capacity atomically. Restore the same local seat/floor after reconnect. Test on foot inside a moving car, watching it from outside and watching a passenger walk while the car pitches.

## 4. Design the land and street network first

**Author from the skyline down.** Draw coastline, drainage, ridgelines, saddles, valleys, reclaimed quay and protected views in plan and section. Use a low-frequency sculpted heightfield constrained by breaklines; use meshes for overhangs, tunnels, cliffs and structures. Do not replace the terrace function with uniform noise or random street jitter.

- **Salt Exchange:** nearly level freight apron, tight rectilinear warehouse streets interrupted by a canal, station shed and quay. A grid belongs here for a reason.
- **Switchback:** contour streets with uneven block lengths, steep pedestrian stair cuts, retaining walls, a tram-era diagonal and tight uphill bends. Split-level entrances make the same building accessible at two different floors.
- **High Lantern:** long approach over a saddle, curving ridge boulevard, switchback alternative, lookout and distant market canopy. A player can look back down and recognize the journey.
- Give the remaining districts individual land-use constraints: industrial sidings and service roads, a canal fan with footbridges, civic superblocks, a stadium ring, causeways, a reservoir rim and sparse ridge roads. Preserve stretches of flat road; not every street needs an event.

Fit roads to the land with horizontal curves, crossfall and continuous vertical profiles. Start with ≤6% arterials, ≤10% local streets and explicitly reviewed short exceptions. Check crest visibility, drainage, retaining walls and curb transitions. Cut/fill only where needed: a foundation can step down a hill without flattening the neighborhood. Plot longitudinal sections and grade-change histograms; investigate regular 80 m spikes and repeated track profiles. Sample footprints and compare views at eye height, not just from the editor.

**Migration order:** build queries over the old map first. Then move street paint and reflections, vehicle constraints and signals, traffic routing, pedestrian navigation, job destinations, minimap, rail transfers, camera and room/floor identification onto those queries. Search `world.rs`, `world/view.rs`, `render.rs`, `scene.rs`, `city.rs`, `city/commute.rs`, `transit*`, `client.rs`, `jobs.rs` and `places.rs` for coordinate arithmetic. Retain regular cells only as spatial indices. Validate that every crossing has a declared support layer, every job lands at an accessible entrance, and every station is connected to sidewalks. No invisible old-grid barriers or phantom minimap roads.

## 5. Generate once, edit forever

**Runtime loads an authored world, not a fresh city recipe.** Build an offline seed/import command that proposes lots, building shells and infill. Save a human-readable, version-controlled source per district and building with permanent IDs. Authors can move a wall or replace a whole block without changing seeds. Generation writes a proposal/diff, never silently overwrites accepted edits. Store generation provenance, lock accepted features, preview conflicts and verify a no-op regeneration is stable. A clean build compiles source into a reproducible indexed pack and content manifest. Keep derived meshes out of source review where possible.

Prioritize tools that make iteration cheap: top-down footprint and street editor with control handles, grade section and clearance overlay, floor/roof inspector, in-game jump-to-ID preview, fixed cameras, hot reload of affected chunks in development, and an exportable contact sheet. Provide a text-editable path first. Require the normal BMUX player view for final judgment.

**Individual buildings, not palettes.** For every parcel record its use, outline, orientation, frontage, section, entrance(s), roofline, circulation, interior function, relationship to adjoining streets and one recognizable detail. Compile setbacks, courtyards, pitched or sawtooth roofs, arches, balconies, colonnades and glazed voids into real meshes. Use reusable parts; avoid repeating complete buildings. Model the large silhouette first, street frontage second and signs/trim last. Give the skyline, mid-distance and walk-up versions matching outlines. Keep rooms, openings, stairwells, lifts, lock state, colliders and roof access derived from the same design.

**First twelve hero designs, not the end of the content pass:**

| Switchback | Salt Exchange | High Lantern |
|---|---|---|
| Split-level apartment above a stepped alley | Arched iron train hall with a clerestory | Setback observatory with an open market underneath |
| First Rise bakery with a corner oven and loading court | Sawtooth cold store facing a canal | Narrow triangular hotel at a fork |
| U-shaped tenement with exterior galleries | Converted silo with circular stair core | Hillside school wrapped around a playing terrace |
| Terraced row houses with linked gardens | Wedge-shaped customs house ending a vista | Open-sided parking spiral and pedestrian lookout |

Preserve the opening apartment/bakery connection. For each building review four monochrome elevations, a pedestrian approach and an interior-to-street view. Flag near-identical normalized silhouettes, blank frontages and repeated interior routes. Disable signs, color and rooftop props; if adjacent buildings become indistinguishable, revise their shapes. Record review coverage per parcel. Generated-only infill is unfinished content, not counted as authored work. If the present map size makes a full pass infeasible, report remaining parcels explicitly rather than declaring completion after twelve examples.

## 6. Safe rollout and agent coordination

Use the Bcode `orchestrate-lanes` workflow. Each row is an ownership boundary, not a required worker count. Assign concrete paths after inspecting the current checkout; separate modules before parallel writes to `city.rs`, `world.rs`, `render.rs` or `client.rs`. I owns central interfaces, manifests, defaults and release acceptance. Keep one writer per file, shared build and benchmark reservations, and review actual output before handoff.

| Lane | First independently reviewable output | Depends on |
|---|---|---|
| Q — baseline | Same camera/input traces on current GTT and City Racer, contact debug views and map sections | Current builds |
| D — urban design | Contours, road/rail profiles, three-district plan and twelve elevations | Current journey and desired sightlines |
| I — contracts | Surface IDs, pose conventions, stable feature IDs, test fixture and version policy | Q + D constraints |
| S — surfaces | Graded bend, crowned road, bridge and tunnel from shared triangles | I |
| R — BMUX | Nested transforms, wheel and rail meshes, camera collision, both styles | I; integrate with S |
| V — vehicles | Handling rig, four wheel contacts, three vehicle tunes, collision responses | I + S |
| T — transit | Alignment solver, continuous meshes, timing and passenger transforms | I + S + D |
| A — author tools | Editable source, provenance, diff/rebake and review tools | I + D |
| B — architecture | Building compiler, shared portals and twelve playable buildings | A + S |
| N — street life | Road/foot graph, commutes, jobs, signals and minimap conversion | S + A; integrate B + T |
| P — state | Save conversion, content handshake, remote pose interpolation and replay | I; verify V + T + B |
| Q — independent acceptance | New versus old captures, handling comparison and normal startup trip | Integrated default build |

**Sequence by evidence.** Start Q and D together. After I, run S, R and A on the shared fixture; run V and T independently against validated surfaces. Move B and N forward as authored inputs become stable. P tests representative updates early, not just at release. Keep a single production path: the legacy adapter is for regression and save import, not a permanent second game. Do not widen the map until the first route passes. Then author and review connected district pairs, preserving cross-boundary trips, and finish with a citywide audit.

**Save and network rule:** version map, generator, physics, checkpoint and wire formats. On a copy of an existing save, map old parcel/floor/room keys, garage IDs, jobs, trains and actors to stable IDs plus local anchors. Retain money, ownership, stamps and identities. Report unmapped features and use an explicit safe fallback for displaced positions only. Reject incompatible peers before play. Test backup, interrupted migration, restore and an old client. Replicate enough velocity, orientation and suspension state for both seats to see coherent motion. Interpolate poses in the correct parent frame; do not derive remote pitch from packet-to-packet position differences.

## 7. Definition of done

Proposed calibration budgets below are not measured results. Keep before/after artifacts with revision, world hash, camera, inputs, car, weather and terminal dimensions. Use release builds, one and two views, 80×24 and 120×40, both looks and the real terminal output. Inspect sequences, not just isolated frames.

| Check | Required evidence |
|---|---|
| Contact | Park, crawl and brake at 0/45/90/180° to a grade. On a steady planar test surface, loaded tire contact error ≤2 cm, rail wheel contact ≤1 cm; distinguish genuine suspension unloading from gaps. Show side-on footage over crown, crest, dip and downhill reverse. No visible stepping or body parts separating. |
| Dynamics | Compare dry/wet stopping, constant-radius corner, lane change, recoverable slide, downhill coast, curb and oblique impacts against baseline. Same car and speed; wet braking longer, throttle affects line, scrape keeps tangential motion, stopped cars hold with brake, no artificial yaw at rest. Require playtester preference on precision and recovery, not telemetry alone. |
| Transit | Full trip both ways, level platform boarding, two observers, doors, transfers, late run, moving save/restore and opposite heading. Plot speed, acceleration, jerk, clearance and grade. No lateral jump or spun passenger at reversal. |
| Place | Review land sections, monochrome contact sheets and street captures. Navigate from bakery to lookout without HUD. Confirm players distinguish districts and individual buildings by form, not signs. Check every authored building for walkable entrances, reachable rooms, believable service access and return routes. |
| Integrity | Same-build deterministic replay for 10,000 ticks with headless, one and two views. Existing opening journey, contracts, traffic, weather, backups and private multiplayer still work; map migrations preserve ownership. Verify normal `gtt play`, not only an isolated lab. |
| Performance | Measure actual presentation time/bytes, physics substeps, streaming stalls, memory and server p95/p99 separately. Target 30 fps at 120×40 and 30 Hz authority with p99 under 33 ms on recorded hardware. Retest crowded and dispersed clients including impaired links. Reduce distant cost before sacrificing near contacts. |

**First implementation handoff:** capture the present car and train from a fixed side view; drive the City Racer comparison; sketch the actual hillside route; agree the shared contact/pose fixture. The first review should show a car parked diagonally on a banked grade, a train spanning a crest and a recognizable street frontage in the same BMUX build. Do not substitute additional game modes, map size or test counts for that evidence.
