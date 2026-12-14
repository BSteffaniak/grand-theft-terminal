# Port Meridian city life — orchestration plan

[Product brief](CITYLIFE.md) · planning baseline `34fb82f` · **forecast, not an implementation report**. All features in the brief are in scope, including its later work. A lane is a bounded responsibility, not a request to start every worker at once. The 11 original workstreams expand into the assignments below. Do not stop at the pilot.

## What the player should notice first

From the bakery door it should be obvious which way to walk **before** seeing the map. A flour van is unloading at the side door, not parked across the sidewalk. People crossing from Salt Exchange start a queue under the shelter. The same bus that appears on the board turns into sight, kneels, boards that queue and takes you to Lantern Court. Return after closing in rain: the market has packed up, the drain is running, the shelter is full, and a late worker can still get home. On the industrial bank a truck passes overhead while you walk under the bridge. Looking back from the train you can trace the whole trip.

**First decision:** build the empty street first. No extra actors, signs or atmospheric effects until a still view separates station plaza, market lane, working dock and country verge. The visible problem is the unplanned space between the pavement bands in `src/render/paving.rs` and the oriented lots in `src/world/settlement.rs`. Increasing prop density alone cannot solve it.

## Operating agreement

- Follow `~/.config/bcode/skills/orchestrate-lanes/SKILL.md` and its `references/lane-contract.md` and `references/completion-checklist.md`. At execution, inspect the current checkout, instructions, user changes, child capacity and actual render/simulation path first. Use native `harness.delegate` with `instance_id: bcode` and the verified current selection. One shared checkout; no worker Git operations, delegation, global formatting, installs, permission escalation or sibling BMUX edits. No provider substitution if delegation fails: serialize ready work locally.
- **Coordinator owns all existing files** unless explicitly transferred for the entire file, plus registries, module roots, shared schemas, save/protocol versions, Cargo files and integration. Keep the live grants in conversation. Each row grants just the named **proposed** leaf below, its inline tests and `target/citylife/<ID>/` scratch. No speculative files: use an existing home instead if better, explicitly reassign it before dispatch. Route cross-file requests back to the coordinator. Never split a file by function between writers.
- Path shorthand: `w/` = `src/world/urban/`, `s/` = `src/city/life/`, `r/` = `src/render/urban/`, `u/` = `src/client/urban/`, `q/` = `src/city_checks/` (test only), `d/` = `data/city/`. Append `.rs` except `.in` for `d/`. These are ownership suggestions, not a requirement to create a module per lane. Consolidate related leaves under one writer when useful. No directory-wide grants.
- Start with at most **four** independent lanes: A01, A02, A03, K01. After measuring capacity, use up to six concurrent writers or fewer if constrained. Only one build/test lease at a time; coordinator reserves full matrix, benchmark machine, real terminal, shared target, network ports, captures, database and migration fixtures. Use isolated copies of checkpoints. Exclude competing benchmarks. Share inputs read-only, not mutable outputs.
- For each child supply the absolute checkout, brief and plan paths, exact row, accepted prerequisite results, permitted commands, exclusions and a positive and negative player scenario. Require changed paths, interface assumptions, actual measurements, reproduction steps and defects. Inspect source and the integrated player path before acceptance. Wait for active work with `harness.wait`; a timeout is not a handoff. Continue a settled owner on a concrete defect; transfer only after its turn and commands stop. Handle blocked approvals explicitly; keep independent work moving. No fixed retry loop.

## Contracts the coordinator freezes before consumers start

1. **Survey:** stable authored IDs, metres, +Y up, +Z north, oriented boundaries, height layer, legal links and clearance. Compile terrain → corridor reservations → blocks/sites → public surfaces → fixtures → links → timetable. No querying the finished city from its own foundation pass. Preserve existing addresses, tour, rail and vehicle IDs. Publish one sample site and negative fixture for each interface.
2. **Ground:** a face owns its polygon, grade, material, wet response, uses, access times and owning site. `src/world/terrain.rs`, `src/render.rs`, `src/render/paving.rs` and atlas read it; no renderer-only roads. Support queries select reachable layers using previous support, feet, head clearance and motion, not nearest Y. Feed `src/world.rs`, `src/world/jump.rs`, car wheel contacts, transit and camera together.
3. **Movement:** directed walk, step-free, cycle, lane, rail and water edges with level, turn restrictions, cost, closure interval and legal transfer nodes. One curb reservation per space and time. `src/city/drive_streets.rs` and `src/city/drive.rs` consume these; no competing signal clocks.
4. **Time:** `src/main.rs` authority at 30 Hz owns schedules, actual trip progress, occupants, capacity, detours, stock and payouts. Stable run + stop + direction + sequence IDs. `src/transit.rs` and `src/city/commute.rs` remain sources for trains and bakery trips. Keep timetable minutes distinct from elapsed player seconds. Renderers never advance a queue.
5. **Continuity:** `src/model.rs`, `src/store.rs`, `src/net.rs` share versioned state. Preserve unrelated saves, private player state and existing jobs. Define fallback for displaced sites, missing vehicles and disrupted services before changing geometry. Atlas, street signs, HUD and physical arrivals use the same live data. Neither a distant observer nor a split seat duplicates agents.

## Lane register

`Needs` means an accepted interface or fixture, not merely that another worker has started. `—` is independent. The last column is the handoff test, not a claim of success.

### A–B · survey and developed land

| ID | Leaf | Needs | Deliverable and proof |
|---|---|---|---|
| A01 | q/baseline | — | Pin bakery, station, market, dock, ridge, train and country cameras. Record empty and occupied day/night views, allocation and frame costs; replay the same inputs. |
| A02 | q/land_audit | — | Overlay roads, lots, setbacks, openings, stations, trenches and jobs. List grass gaps, inaccessible thresholds and ownership conflicts by coordinates. |
| A03 | q/grade_audit | — | Trace watersheds, protected tunnels, rail clearances and approach grades. Rank actual crossing sites, including rejected alignments and reasons. |
| A04 | d/pilot | A02 A03 | Reserve contiguous First Rise–Salt Exchange–Lantern Court frontage, Works block, water corridor and country control. Prove no erased door, track or delivery. |
| B01 | w/faces | A04 | Split only at-grade intersections, trace curved blocks, cul-de-sacs and holes; no phantom turn at a viaduct. |
| B02 | w/land_use | B01 | Partition public right of way, building apron, back court, alley, garden, parking, works and vacant land. Area ledger must balance without overlaps or unnamed scraps. |
| B03 | d/sections | A04 | Author market, local, avenue, freight, hillside and country cross-sections using brief §2 dimensions. Test constrained fits, tapers and a ditch instead of a city curb. |
| B04 | w/sections | B01 B03 | Sweep actual alignments, tree and utility strips, medians, shoulders, refuge islands and service lanes. Check seams on a bend and steep grade. |
| B05 | w/junctions | B04 | Swept corners, daylight triangles, stop bars, tactile curb cuts, continuous driveway crossings and raised tables. Prove a long vehicle turns without clipping a refuge. |
| B06 | w/materials | B02 B04 | Asphalt, patched concrete, brick, setts, timber, gravel, soil, grass and wet friction. Drive road → rolled curb → grass → road, no hard stop or phantom paint. |
| B07 | r/ground | B05 B06 | Triangulate graded surfaces, gutters, inlays, repair seams and markings at shared tile vertices. Compare close, oblique and far captures across tile boundaries. |
| B08 | w/thresholds | B02 B05 C01 | Door-to-street paths, stoops, stairs, ramps, service alleys and public through-passages. Walk both directions without crossing a private wall. |
| B09 | w/planting | B02 B04 | Tree pits, continuous canopy, rain gardens, lawns, allotments, hedges, farms and worn paths. Keep sight lines, school gates and the protected park clear. |
| B10 | w/infill | B08 | Locate party-wall rows, corner shops under flats, small businesses, fenced vacancies and old foundations. Compare street-wall gaps before/after; no sealed side window into a neighbor. |

### C · water, relief and crossings

| ID | Leaf | Needs | Deliverable and proof |
|---|---|---|---|
| C01 | w/layers | A03 | Layered support and overhead clearance on the existing span at (0,120). Foot, jump, car and camera above/below without snapping or driving through an abutment. |
| C02 | d/watershed | A04 C01 | Lock river, creek, canal, industrial basin, estuary and tidal boundaries to surveyed contours. Check channel continuity and protect tunnel roofs and lots. |
| C03 | w/banks | C02 | Cut banks, retaining walls, weirs, flood steps, controlled levels and drainage outlets. Walk bank edges; no water uphill, submerged roads or stranded spawn. |
| C04 | r/water | C03 | Water surface, tide marks, wakes, reflections and under-bridge shade. Keep vessels readable at night and no water through sealed basements. |
| C05 | w/water_access | C03 B08 | Shallow margins, marked deep edges, ladders, barriers, recovery and accessible exits. Jump from a quay; no infinite fall, invisible deep-water road or trapped rider. |
| C06 | w/spans | C01 B04 | Shared decks, girders, joints, piers, parapets, ramps and embankments. Check longitudinal grade, vehicle clearance and seams for every span. |
| C07 | d/quay_viaduct | C06 C03 | Freight overpass over active shops and service street. Drive over, descend and walk underneath during a truck passage. |
| C08 | d/old_arch | C06 C03 | Masonry arch, creek towpath and stairs to Old Town market. Check headroom at the narrowest point and a step-free alternative. |
| C09 | d/harbor_span | C06 C03 | Survey cable, suspension and truss alternatives; build the justified long span with bus and protected cycle access. Verify silhouette from both shores and pier-free vessel passage. |
| C10 | d/rail_footbridge | C06 B08 | Station bridge over a real open cut with stairs, working step-free links and signs. Witness a train clear it while two players cross. |
| C11 | w/hillside | C01 B04 | Rock cuts, switchbacks, stepped lanes, guardrails, lit tunnel and daylight portals. Test grade transitions, roof occlusion and no routing over the wrong surface. |
| C12 | d/interchange | C07 E01 | Grade-separated freight bypass, merge lanes and collector ramps sized from demand. Compare queues against at-grade control; relocate if the initial site fails, not a decorative knot. |
| C13 | d/working_port | C03 C05 | Dry dock, pump house, cranes, siding, warehouse doors, weighbridge and fenced container yards. Trace a load from water to truck without public access through machinery. |
| C14 | d/public_bank | C05 B08 | Promenade, marina, fishing piers, ferry landing, waterfront dining and overlooks. Traverse both ways with multiple exits, including after dark. |

### D–E · useful streets, mobility and traffic

| ID | Leaf | Needs | Deliverable and proof |
|---|---|---|---|
| D01 | w/curb | B05 B08 | Allocate parking, bus, taxi, bins, accessible spaces, loading and hydrant clear zones by time. Reject double bookings and blocked ramps. |
| D02 | w/furniture | D01 | Seats, shelters' clear zones, planters, litter bins, bollards and bike racks. Test actual sitting and leaving, jumpable seat walls, and empty walking clearances. |
| D03 | r/utilities | D01 | Cabinets, poles, cables, hydrants, grates, manholes and patched trenches follow service runs. Check scale, no floating poles and clear entrances. |
| D04 | r/lighting | D01 C06 | Street lamps, underpass pools, shop signs and lit station exits; cap visible lights. Follow a path at night without HUD and compare glyph contrast. |
| D05 | w/parking | D01 C01 | Meters, angled bays, surface lots, underground garages and multistorey decks with ramps, gates and pedestrian exits. Park, exit, return and retrieve on correct level. |
| D06 | w/cycle | B05 D01 | Protected tracks, bike crossings, docking and parking links. Test a junction, a bridge and a dismount without routing through a queue. |
| D07 | w/public_space | B09 D02 | Fountain square, benches, play courts, kiosks, toilets, newsstand and vending. Walk, sit and interact; public paths remain passable during events. |
| E01 | s/lanes | B05 C01 | Directed approaches, turn pockets, legal turns, lane merges and reservations. Check wrong-way, disconnected and grade-separated negative cases. |
| E02 | s/signals | E01 B08 | Vehicle and pedestrian phases, crossing requests, queue spillback and junction clearing. Observe yielding, no permanent red and legal night operation. |
| E03 | s/traffic | E02 D05 | Rush demand, parked-car turnover, parking search and garage entry. Count completed journeys, not just traffic density; recover from a full garage. |
| E04 | s/taxi | E01 D01 | Taxi ranks, hail, pickup, destination, fare and dropoff. Test cancellation, occupied curb and a night last-mile trip. |
| E05 | s/bikes | D06 E02 | Cycling commuters and player rental, locking and return. Track inventory; no simultaneous bike and vehicle occupancy. |
| E06 | s/disruptions | E02 D01 | Collisions, incident response, cones, closures, emergency access, timed detour and reopening. Publish reroute before blocking; prevent stranded travelers. |
| E07 | s/freight | E01 D01 | Legal truck turns, delivery slots, alleys and blocked-bay waiting. Flour van restocks the existing bakery exactly once per receipt. |

### F–G · public transport and human routines

| ID | Leaf | Needs | Deliverable and proof |
|---|---|---|---|
| F01 | d/stops | D01 E01 | Directional pairs, accessible platforms, stop flags, shelters, route numbers, benches and numbered hub bays. Check 250–450 m town spacing against actual walk distances. |
| F02 | d/local | F01 E02 | Both directions Salt Exchange–Lantern Court–Switchback–Northlight Works. Survey loops, terminal layovers, rail entrance walks and safe curb approach. |
| F03 | s/bus_motion | F02 | Full-length bus, wheel contacts, grade pitch, swept turn, brakes, kneeling, door side and merge. Traffic waits or passes legally; no reversing through a crowd. |
| F04 | s/dispatch | F02 | Service calendar, headways, dwell, actual arrivals, delays, bunching recovery and final run. Compare displayed next two arrivals to observed doors-open time. |
| F05 | s/boarding | F03 F04 | FIFO capacity, ramp, boarding, passenger-relative movement, request stop, exit and transfer. No boarding a moving bus or through its far side; full bus leaves an intact queue. |
| F06 | d/network | F05 | University–Exchange–Old Town, Garden Belt feeder, night loop, express gaps and dedicated lanes. Demonstrate missed-train recovery and last-service alternatives. |
| F07 | s/ferries | C09 C14 F04 | Operating ferry fleet, berths, boarding, vessel clearance, timetable, tide-aware ramps and rail/bus connections. Ride across and back; divert on berth closure. |
| F08 | s/transfers | F05 G01 | Rail pulses, passenger handoff, wait versus walk decisions and guaranteed legal exits. Follow one passenger all the way home when a connection is missed. |
| G01 | s/itineraries | B08 E02 | Stable home/work/school/meal/leisure trips, capacities, wall-clock service conversions. Trace a worker through both doors and back, not a loop. |
| G02 | s/crowds | G01 D02 | Groups, yielding, browsing, seating, carrying goods, queues and building handoff. Count entrances/exits; no duplicates when the camera turns. |
| G03 | s/shifts | G01 E07 | School release, lunch rush, dock shift, office exodus, cleaners and last-train pulses. Compare same corner at four times, weekday versus weekend. |
| G04 | s/market | G02 E07 | Unloading, produce stalls, cafes, food carts, shutters, night market, chair stacking and washdown. Stock and hours affect player transactions. |
| G05 | s/weather | G02 D04 | Rain changes routes and shelter occupancy, low points collect puddles, gutters drain, lit windows follow occupancy. Compare dry/rain/night using identical inputs. |
| G06 | s/sanitation | E06 E07 | Refuse collection, recycling, sweeping, maintenance crews and access windows. Bins move, lanes clear, service completes and schedules roll over. |
| G07 | s/construction | E06 B10 | Fenced vacancy → scaffold → active floors → completed tenancy. Each stage updates collision, navigation, deliveries and visual state; reload midway safely. |
| G08 | s/events | G02 E06 | Weekend fair, buskers, school sports, park games, permit closures and cleanup. Confirm the street reopens and event crowds dissipate. |
| G09 | s/ambient | G03 G05 | Spatial event cues for bells, buses, cranes, rain and buskers. Always show a silent equivalent. Verify backend support before optional audio; do not introduce an unapproved dependency. |

### H · authored districts, not palette swaps

These are **exclusive address manifests**, not independent sims. A04 assigns borders and a single owner for shared corners. H lanes reference approved kits and service IDs, never copy geometry owned by C/D/F. Review a busy and a quiet street in each. Draft after A04; the listed needs gate final acceptance.

| ID | Leaf | Needs | Deliverable and proof |
|---|---|---|---|
| H01 | d/station | B08 D01 F01 | First Rise, bakery apron, newspaper kiosk, taxi stand, plaza and station underpass. Follow flour delivery without obstructing a train arrival. |
| H02 | d/lantern | B08 G04 | Chinatown: covered passages, signs, tea merchants, rear courts and night stalls. Watch the same alley change from wholesale to dinner. |
| H03 | d/founders | C08 D07 G08 | Old Town: irregular setts, attached shops, guild square, old arches, restored and worn walls. Hear or see bell-hour crowds cross to towpath. |
| H04 | d/marble | B10 G04 | Greektown: shaded stone steps, cafe terraces and public landings. Reach a lunch table by stairs and by ramp. |
| H05 | d/italy | B10 G04 | Little Italy: family bakeries, planted courts, long dining tables and corner housing. Compare dinner with closed-up morning, distinct from H04 without labels. |
| H06 | d/exchange | D05 G03 | Exchange: continuous tall frontages, lobby forecourts, glass canopies, basement garage and cleaning floors. Office crowd disappears after hours. |
| H07 | d/campus | D06 G08 | University: pedestrian spine, sports fields, bike parking, library stairs and study rooms. Follow class change then a night study trip. |
| H08 | d/dock | C13 E07 G03 | Docklands: Northlight yard, gatehouse, work lights, stained pavement and operating cranes. Watch shift handoff from a safe public edge. |
| H09 | d/belt | B09 F06 G03 | Garden Belt: school pickup, recreation field, laundromat, clinic, fire station, shops and front gardens. Trace density falling toward farms. |
| H10 | d/outskirts | C11 B09 | Outer towns and hill country: workshops, farms, quarry turnouts and mountain villages. Verify there is no endless curb or instant downtown-to-wilderness transition. |
| H11 | q/coverage | H01 H02 H03 H04 H05 H06 H07 H08 H09 H10 | Sweep every remaining block for unclaimed land, repeated storefront runs, disconnected streets and abrupt borders. Assign each defect to a district owner; rerun after fixes. |

### I–K · finding it, playing it, proving it

| ID | Leaf | Needs | Deliverable and proof |
|---|---|---|---|
| I01 | u/ground | B07 C01 | Atlas shows streets, public paving, private yards, canals, park edges, tunnel mouths, piers and selectable layers. Compare over/under positions to street camera. |
| I02 | u/journeys | B08 F04 | Walk and step-free guidance, real station exits, boards, route direction, two arrivals, last run and alternatives. Reject impossible stair-only transfers. |
| I03 | u/onboard | F05 I02 | Next stop, request indicator, capacity, delays and alighting hints. Distinct split-seat journeys retain independent maps and prompts. |
| I04 | u/changes | F06 F07 E06 | Live buses, ferries, closures, construction and event maps; signals on street match HUD. Verify reroute then restoration across a reload. |
| J01 | s/bus_shift | F05 | Drive a service, earn for safe stops, smooth braking and on-time boarding. No payout for skipping passengers. |
| J02 | s/parcel | E07 G04 | Time-window parcels, market setup, loading and late-night food. A missed window changes the task; duplicate delivery cannot pay twice. |
| J03 | s/explore | C14 D07 G08 | Ferry transfer excursion, court games, park event and rooftop-to-quay route with useful jump ledges. Test safe landing, fall and accessible alternative. |
| J04 | q/migration | A04 C01 | Before regrading, build old-checkpoint fixtures, retained address expectations and fallback cases. Reopen after each new service to test riders, construction, rewards and recovery. |
| J05 | q/replication | F05 G01 | Split/network owner and observer agree on vehicles, queues, closures and private rewards. Reconnect aboard moving bus and ferry, no duplicate seats. |
| J06 | s/population_lod | G01 F04 | Distant trips use scheduled aggregates; nearby agents materialize by stable ID. Move across boundary repeatedly and compare occupancy and tick hashes. |
| K01 | q/journeys | — | Record current apartment, bakery, train, driving, jump and save journeys. Extend at each gate with reverse trips, no-HUD route and failure cases. |
| K02 | q/topology | B08 C06 | Exhaustive door, sidewalk, access-width, turn, slope, clearance and water boundary checks. Inject disconnected, steep and wrong-layer controls and prove rejection. |
| K03 | q/recognition | B07 D04 | Produce unlabelled before/after street, rooftop, underpass and moving-train comparisons. Review at each district rollout, report confusing views and route back to owner. |
| K04 | q/day | F08 G03 E06 | Full service-day deterministic replay: waits, boardings, missed runs, bunching, stuck agents, near/far conservation, incidents, detours, next-day reset. |
| K05 | r/distance | B07 C06 | Tile seams, pooled detail, horizon continuity and light budgets. Show bridge, water and street mass at 1 km; no pavement popping back to grass. |
| K06 | q/performance | A01 | Measure baseline and each integration on same equipment. Separate simulation, mesh build, draw, terminal delivery, memory, network and worst crossing hitch. |
| K07 | q/release | H11 I04 J05 K04 K05 | Independent end-to-end replay and coverage review covering **all rows**. A report cannot waive broken gameplay, an absent route or a missing manual review. |

## Dispatch order and gates

Run the ready subset, not a barrier across each entire workstream. A dependency can deliver a narrow fixture early; final acceptance still requires the real integration. In particular H01/H02/H08 provide static compositions early, F01 reserves stop envelopes before buses exist, J04 runs before any migration, K01/K03/K06 repeat throughout. K07 can prepare its harness early but closes last.

1. **Survey gate:** A01–03 + K01, then A04 and K06. Freeze the ground and movement contracts. Record the starting film, locks, grades and protected journeys. No mass regeneration.
2. **Empty city gate:** B01–09, C01, C06, D01–04, E01, F01, H01/02/08 drafts, I01, J04, K02/03/05. Join the actual station walk. Reject unexplained grass, floating props, dead curb cuts or a bike lane to nowhere. The industrial comparison and country control are mandatory.
3. **Living corridor gate:** complete B10, D05–07, E02–07, F02–05, F08, G01–05, H01/02, I02–03, J01–02/05–06, K04. Ride both directions, miss one, transfer to rail, return in rain after closing. Check actual services before multiplying routes. Survey C02–05 in parallel outside the locked pilot.
4. **Regional gate:** complete C02–14 including real interchange and ferry clearance, F06–07, G06–09, H03–11, I04 and J03. Expand by connected street runs, not isolated showcases. Re-run earlier proofs with all changes enabled. The named later items are **not** stretch goals; if a site fails use another surveyed site or record the exact unsatisfied outcome.
5. **Release gate:** all rows accepted in one checkout, full K/J repeat, documentation and coordinator integration. No silent deferrals. Review the entire brief against actual player-visible evidence, not just the dependency graph.

## How to close a lane and the whole effort

- Bring back the exact location, tick, camera, controls, expected vs observed result, a failing control and relevant costs. The coordinator checks the diff and runs the integrated case. A bus shape without a route, a bridge without a usable underside or a timer without a passenger is not accepted. Report remaining defects explicitly. If the problem is shared data, fix the producer once and replay every affected consumer.
- Pilot ground: every exposed face classified, every designated public entrance/stop reachable in both directions, no forced walk in traffic except a crossing. Check step-free alternatives, slopes, dropped curbs and cart widths. Re-audit all districts, not only the hero route.
- Visual review: 80×24, 120×40, 200×64 and split; solid and glyph; empty day, populated peak, rain and night. Review ground level, approach, deck, underside, roof, moving train and 1 km. Ask an independent viewer to identify the place and likely path without labels; distinguish actual feedback from automated checks.
- Run `cargo test --release --locked --offline postcards -- --ignored --test-threads=1` for existing BMUX sheets; extend them to these cases. Run `cargo test --release --locked --offline frame_cost -- --ignored --nocapture` separately from competing workloads. Aim for 30 Hz authority and <33 ms 120×40 single-view p95 draw. Record p99, worst cold tile, split, network load and terminal presentation separately; draw time is not terminal FPS.
- For default, `--no-default-features` and `--all-features`, run strict locked offline all-target Clippy and locked offline release tests including ignored tests serially; then `cargo run --release --locked --offline -- verify-world`, format check, diff check and final status. Verify actual revisions after any authorized commit. No live publishing or external services required by this plan.

**Coverage key:** brief §1 A/H01–02/F/K01; §2 B/D/E; §3 C/F07; §4 H/G; §5 E/F/I; §6 D/E/G/J; §7 contracts, grants and dispatch; §8 J04–06/K and release gates. Diagnostic scripts and tests supplement, never replace, the player's journey.
