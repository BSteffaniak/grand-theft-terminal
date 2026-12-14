# Port Meridian — the city between the buildings

Design and delivery plan, not shipped features. Baseline: `34fb82f`. Goal: from a pavement, a train window or a rooftop, you should be able to tell what a place does, how to get around it and what time of day it is without the HUD.

## 1. Start with a walk, not a prop catalog

At 07:40, leave First Rise. Cross the bakery apron, pass the flour van in its marked bay and follow a continuous sidewalk to Salt Exchange. A line forms under the shelter as a train empties. Take the westbound bus. See the street narrow, shopfronts come right to the curb, and delivery carts turn into service alleys. Get off at Lantern Court. Walk under the awnings to a produce market. Come back after dark in rain: stalls have folded, workers wash the paving, a late bus reflects in the wet road, and people wait under cover. Miss it and there is still a lit walking route to the train.

Build that whole journey first. Also build a contrasting industrial block by Northlight Works, and keep a country road as a control. If an empty daytime screenshot with no cars, pedestrians or signs still looks like grass with buildings, more crowd simulation is not the fix.

## 2. Shape the ground and the blocks (highest priority)

`src/render.rs` samples the nearest road; `src/render/paving.rs` cuts road bands against the surrounding land. `src/world/terrain.rs` derives grip separately. `src/world/settlement.rs` supplies oriented parcels, `src/city/drive_streets.rs` crossings and foot trips. Keep these surveys, but explicitly design the space between them. Do not turn every green pixel gray.

- **Account for the whole block.** Trace faces from at-grade intersections, including curved edges, dead ends and station cuts. Split a big face into actual frontage, through passage, back court, private yard, parking, planted ground and utility access. Classify tiny leftovers with their neighbor; flag large unassigned patches for deliberate design. Let a busy corner have a chamfered shop, kiosk or pocket square. Keep view corridors and fire access. No arbitrary green moat around each house.
- **Start at the door.** Connect every public entrance to a walkable edge by steps and a parallel ramp where necessary, a flush threshold, stoop, portico or forecourt. Follow the real entrance offset and survey slope. Add retaining walls, split-level paths, steps with landings and switchbacks where the ground falls away. Never put a lamp, planter or bench across a door or boarding path.
- **Give streets a section, not just paint.** Market lane: shared stone surface, drainage channel, removable bollards, deliveries before opening. Local street: two modest lanes, intermittent parked cars, tree pits, raised crossings. Avenue: bus bays, refuge islands, protected cycle tracks and service lanes. Freight route: reinforced aprons, turning space and loading queues. Hillside: one-sided path, stairs, rock cuts and guardrails. Country: ditch, gravel shoulder, farms, hedges, no urban curb by default. Taper between sections over a block. Start with 1.8 m clear paths, 3–6 m busy sidewalks, 3–3.4 m travel lanes and 10–15 cm rolled curbs; fit each site rather than forcing these everywhere.
- **Finish the junctions.** Swept corners, stop bars behind crossings, dropped curbs, tactile strips, pedestrian phases, curb extensions, drain grates, utility covers, patched trenches, corner signs and sensible sight lines. Continue the sidewalk across driveway cuts. Place parked vehicles, delivery windows, taxi stands, bins and hydrants according to a curb allocation, not independent random spawns.
- **Make green intentional.** Continuous tree canopies in residential streets, rain gardens in medians, fenced play courts, allotments, small squares, maintained parks with worn desire paths. Open lawns belong near campuses and parks; vacant lots show foundations, fencing, weeds or construction. Preserve the suburban and mountain transition.

## 3. Give the city a reason to be here

Survey a watershed from the hills to an estuary serving Docklands. Plot existing roads, jobs, stations, tunnel roofs and lots over height contours before cutting anything. Reserve a navigable main channel, feeder creek and a former industrial basin only where the terrain and access work. Decide where tidal water ends and controlled levels begin. Put warehouses, a rail spur, pump house, dry dock and crane rails on the working bank; public steps, ferry landing, flood marks and an uninterrupted promenade on the other. Give each bank multiple ways out. Keep walkable shallow edges or explicit barriers and rescue points until water traversal is defined.

| Proposed crossing | Reason and experience | Must work underneath |
| --- | --- | --- |
| Quay viaduct | Freight bypass from yards to the port, concrete piers, long approaches and noise screens | Local shops, lit pedestrian route and separate service street |
| Old masonry arch | Narrow slow route over the creek at an older trading street | Towpath, steps up to market, wet stone and shadow |
| Harbor span | Long skyline landmark, separate bus and cycle access, truss or cable silhouette chosen for the surveyed span | Water channel with pier clearance and visible opposite-bank destinations |
| Station footbridge | Connect neighborhoods divided by an open rail cut | Trains clear the deck; stairs and working step-free path at both ends |

Sites are proposals, not coordinates. Reject crossings that need impossible grades, destroy existing journeys or bridge nothing. Prototype the layered system on the existing short span near (0, 120) before excavating. Give bridges approach embankments, abutments, expansion joints, parapets, underside girders, lighting and shadows. Preserve the distinction between a tunnel, an intersection and two routes that cross at different heights. Make one real walk that goes **over**, descends, and returns **under** the same bridge. Add an interchange only when the traffic network needs it.

## 4. Districts with different daily economies

| Place | Ground and street silhouette | What changes through the day |
| --- | --- | --- |
| First Rise / Salt Exchange | Bakery queue, tiled station plaza, newspaper stand, taxi line, racks and underpass | Morning flour delivery, commuter pulses, evening food carts |
| Chinatown / Lantern Court | Narrow stone lanes, covered passages, stacked shop signs, rear courts | Wholesale unloading, busy lunch tables, night market and cleanup |
| Old Town | Irregular paving, fountain square, restored facades beside worn party walls | Archive visitors, buskers, market closures, bell-hour crowds |
| Greektown / Little Italy | Marble Arch shaded steps and cafe terraces versus planted courtyards, corner bakeries and long tables | Lunch rush, evening dining, chair stacking and closing shutters |
| Exchange | Tall street walls, stone plazas, basement garage ramps, glass canopies | Office rush, couriers, empty late plazas and lit cleaning floors |
| University | Car-free axis, bike parking, courts, library steps and planted paths | Class changes, sports fixtures, study nights |
| Docklands | Fenced yards, weighbridge, warehouses with yard doors, rail sidings, oil-stained slabs | Shift changes, truck appointments, crane cycles, night work lights |
| Garden Belt / outer towns | Front gardens, school, corner store, recreation field, local high street, then farms | School pickup, weekend sport, fewer and later buses |

Use ordinary connective buildings too: row houses sharing walls, tiny infill businesses, corner stores with flats, clinic, laundromat, public toilets, workshops, fire station, depot, multistorey parking and a half-built site. New buildings should close an edge or serve a trip. Let redevelopment leave old alignments, brick arches under modern tracks and older shops beside new construction. Do not rebuild every neighborhood from one kit.

## 5. Public transport that changes street life

Start with a bidirectional **Salt Exchange – Lantern Court – Switchback – Northlight Works** local. Survey turns and layovers; the names are desired catchments, not straight lines through lots. Then add University–Exchange–Old Town, a Garden Belt feeder and a sparse night loop. Test 250–450 m stop spacing in town and longer express gaps; scale headways against the game clock and real player wait, not a literal real-world timetable.

1. Reserve stop pairs by direction near crossings with safe walking links. Busy stops get a bay or boarding island, shelter, route flag, seating, lighting and live arrivals. Minor stops get a pole, hard standing and a clear path. Hubs get numbered bays and onward signs visible from the train exit.
2. Drive the bus through the same lanes and signals as traffic. Model swept turns, suspension on grades, braking, dwell, accessible boarding, queue priority, capacity, merge and recovery time. Open doors only alongside the correct curb. Cars queue behind or pass only where legal. No decorative buses locked to scenery.
3. Walk to the stop, check destination and next two arrivals, board with the existing interaction key, walk or ride relative to the vehicle, request a stop, get off on the sidewalk and transfer to rail. Show delays, route direction, next stop and last service on map and HUD. Persist riders across saves and reconnects. A missed service must not strand the player.
4. Use rail arrivals to generate transferring passengers. Give riders destinations, not endless loops: queue, board, leave, cross, enter work, return later. If full, wait or choose another route. Provide alternatives on foot and by bike.

## 6. Activity with visible causes

- **Daily rhythm:** link home, shift, lunch, errands and leisure to entrances and actual capacity. Extend `src/city/commute.rs` and indoor residents. School release, shift change and the final train produce short crowds, not uniform density. Keep people together across a doorway. Let groups talk, sit, browse, carry purchases or shelter from rain.
- **Curb economy:** parking search, garage turns, taxis taking passengers, couriers using alleys, refuse collection and shop restocking. A full bay delays a delivery. A truck leaves when unloading finishes. Tie the first route to the existing bakery stock rather than inventing a second economy.
- **Municipal life:** timed street sweeping, maintenance crews, cones and detours, construction progressing in stages, utility cabinets and service hatches. A closed lane must change routing and information boards before the barriers appear. Avoid permanent gridlock and stranded saves.
- **Weather and night:** gutters draining downhill, patchy wet reflections, puddles at low points, lights under viaducts, occupied windows by use, last shops closing in sequence. Use high contrast silhouette and pools of light before spending cells on texture. Optional environmental sound only with a supported backend; visual cues must stand on their own.
- **Player reasons to explore:** a bus shift scored for smooth stops, parcel runs with time windows, ferry transfers, market setup, rooftop-to-quay shortcuts, park events, playing courts and late-night food. Make benches usable, courtyards traversable and new ledges jumpable. An event changes access, people and service, not just a banner.

## 7. Implementation contract and orchestration

One deterministic survey, many consumers. Store stable IDs, local geometry, material, elevation layer, access rules, occupancy windows, entrances and links. Compile in order: bare terrain and reserved corridors → grade-separated routes and sites → block edges and public surfaces → fixtures and navigable links → service schedules. Avoid recursive terrain/parcel initialization. Keep existing addresses, train IDs and successful jobs stable. A regraded site needs explicit save migration and safe recovery, never silent relocation of everyone.

Replace single-height assumptions incrementally. A contact query needs candidate supports and overhead clearance by layer and direction of travel. Use those for walking, jumping, landing, wheels, bus riders, camera and routing. Share ground materials between tire response, rendering and map. Grass, curbs and cobbles affect handling, not invisible walls. Cache static geometry by tile with shared seam vertices. Preserve block masses, water, spans and major pavement at distance; thin details by projected size. Simulate nearby individuals in detail, distant trips by timetable and aggregate occupancy. Stable trip IDs prevent duplicate people on approach. Authority owns traffic, disruption and rewards; clients interpolate visuals only.

| Lane | Exclusive deliverable | Dependency / handoff |
| --- | --- | --- |
| A Survey | Baseline captures, lot/road/rail overlays, public-space and grade audit | First; identifies conflicts and pilot limits |
| B Ground | Block boundaries, surfaces, curb sections, seam tests | A; publishes material and edge queries |
| C Structures | Layered support, clearance, water and bridge sections | A; prove existing span before new cuts |
| D Streets | Frontage links, alleys, plazas, furniture and lighting | B, C; publishes clear routes and curb allocations |
| E Traffic | Lane turns, signals, reservations, parking and deliveries | B, D; supplies usable stop approaches |
| F Transit | Stop pairs, bus physics, schedules, boarding and transfers | E and rail interface; publishes live arrivals |
| G Population | Home/work trips, queues, resident handoff and weather behavior | D; connect F when ready |
| H District art | Authored pilot blocks, industrial counterpart and day/night compositions | A for sketches, B–D for placement |
| I Navigation | Layer-aware atlas, foot routes, transit overlays and accessible transfer guidance | B, C, F |
| J Gameplay | Activities, progression, persistent changes and multiplayer synchronization | F, G; validate reconnect and old saves |
| K Review | Independent route, image, performance and simulation regression checks | Starts at A; gates every expansion |

Coordinator owns shared module declarations, world initialization order, schema decisions and merges. Assign non-overlapping files before implementation. Do not let independent lanes create separate copies of the same road or stop. Phase 1: A/K baseline, B/C prototypes and H sketches. Phase 2: finish the pilot street, underpass and dock block with D/E/H, start G. Phase 3: F/G/I/J deliver the complete bus journey. Phase 4: expand one district and one crossing at a time, only after the pilot passes. Phase 5: citywide continuity, events and performance review. Defer ferry fleets, elaborate interchanges and construction progression until basic walking and bus transfers are excellent.

## 8. Acceptance: prove a place, not a feature count

- Capture identical before/after views at player eye level, train window, bridge deck, underneath, rooftop and 1 km. Include empty scenes, rush hour, rain and night in solid and glyph at 80×24, 120×40, 200×64 and split. Ask a reviewer to identify the station, market and freight street without labels and explain where they would walk. Record failures, not just favorite shots.
- Classify every exposed pilot patch; no unexplained grass between sidewalk and public threshold. Check all designated public doors and stops with continuous walking and step-free routes; no detour through traffic except at crossings. Audit empty blocks, street frontage gaps and obvious repeated scenes beside the pilot. Compare against the country control.
- Run input-driven round trips: apartment → bus → market → rail → home; bridge over/under on foot and by vehicle; jump onto a quay ledge, land safely, leave; wheelchair-width path to each transfer. Test the same routes in both directions, including missed connection, full bus, night, closure and save/reload aboard.
- Run a full service day with deterministic replay and multiple observers. Report actual waits, bunching, queues, stranded travelers, collisions, door clipping and cross-layer snaps. Verify published arrivals against observed stops. Include a night service gap and recovery from disruption.
- Compare to baseline: target 30 Hz authority and 120×40 single-view p95 draw below 33 ms on the same host; measure cold tile loads, p99, worst transition, memory, split seats, terminal presentation and network volume separately. Run strict Clippy, locked release tests across client/headless/native and `verify-world` before release. Human review is separate from automated success.
