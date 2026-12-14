# Citylife acceptance — code 031adbd (base 344c3ab)

**Not release accepted.** This is an engineering audit, not a signed independent `release_review`. Each row gives the evidence reached and the limit of the result. “Not verified” does not imply missing code. Test names refer to the locked offline release runs with `-- --include-ignored --test-threads=1 --nocapture` (default 359, no-default 288, all-features 360; zero failed or ignored). Strict all-target Clippy in those configurations, rustfmt and `verify-world` passed. Local logs: `target/w4-final*.log`, `target/w4-world.log`.

| ID | Evidence in this tree | Limit or open requirement |
|---|---|---|
| A01 | `postcards::citylife` matched cameras and weather, three sizes and split | No matched pre-change capture review on this revision |
| A02 | Urban and district ledgers; 104,564 approach samples | No complete overlay of jobs, cuts and parcel conflicts reviewed |
| A03 | Terrain pass, trench and crossing tests | No ranked watershed/alternative site comparison verified |
| A04 | First Rise avenue walk, Salt Exchange journey, Works loop, port and rural controls | Not one uninterrupted pilot reservation audit |
| B01 | `drive_streets` rejects stacked and disconnected chords | Not a closed-face census of curved blocks and dead ends |
| B02 | `pilot_square_metre_ledger` and district field-gap counts | No regional parcel partition proof |
| B03 | Continuous avenue, Basalt ditch and ridge walks | Not every profile transition sampled in both directions |
| B04 | Surveyed pavement and rural horizon shoulders | Utility/median continuity through all bends unverified |
| B05 | Player turns onto avenue and uses dropped crossing | No exhaustive corner sightline or vehicle sweep |
| B06 | Urban ground classes, stone collectors, gravel links and grass driving regression | Not every material checked in wet and dry play |
| B07 | Horizon rings and district inlays follow support | Gutter and seam fidelity at every LOD not verified |
| B08 | `regional_accessible_walks` requires **1,601/1,601**, 213 sidewalk + 1,388 shoulder, 29,058.9 m one way, longest 135 m; negative controls reject gaps, stairs, private and wrong layer | Door to verge with continuation, not arbitrary destinations; atlas marks unverified onward travel. Separate straight probe rejects 38 |
| B09 | Tree anchor/canopy LOD and rural field controls | Continuous rain gardens and allotment coverage not verified |
| B10 | Architecture body/clearance and frontage ledger | No before/after party-wall gap or sealed-window census |
| C01 | Legacy landing, fill and same-crossing reverse tests | Sampled span, not arbitrary stacked jumps |
| C02 | Wet channel and dry deck tests | Complete connected river-to-estuary boundary not demonstrated |
| C03 | Port bank fixtures, pier exits and retaining geometry | Controlled weir and flood-step operation not verified |
| C04 | Regional water views and ferry ramp movement | Wake, reflection and shade comparisons across tides missing |
| C05 | Pier/towpath reject cars, stranded recovery and flooded-save tests | Not every deep edge or recovery exit walked |
| C06 | `terrain::structures`, side stairs and clearance/culling tests | Not every girder and ramp checked at speed |
| C07 | Freight over/under walk and real wheels on both layers | No continuous shop visit between drive legs demonstrated |
| C08 | Arch soffit jump and bank stair tests | Old Town stair-to-market journey not verified |
| C09 | Harbor crossing, truss and ferry clearance | Alternative span survey, protected bike and bus traversal not established |
| C10 | Footbridge test verifies open rail cut | No simultaneous two-player accessible crossing with passing train witnessed |
| C11 | Stonecut tunnel, lit ribs, summit and hairpin circuits | Night portal transition not inspected in motion |
| C12 | Quay bypass, layer-aware braking, six cars over 4,500 ticks; peak support error below 0.023 m | No loaded-truck merge capacity proof |
| C13 | `terrain/port/bank.rs`, yard and cranes | Working dry dock, pump and weighbridge chain not demonstrated |
| C14 | Pier, landing, Quay service and harbor excursion | Marina and dining itinerary not verified |
| D01 | `public_services_and_covered_recall`: 203 sites, 11 motor courts; active reservations | Not every accessible bay and hydrant conflict audited |
| D02 | Promenade bench, fixture attachment and clear exit tests | Not all shelter and rack clearances swept |
| D03 | Promenade finishes on existing fixtures | Network continuity of buried services and cables unverified |
| D04 | Night-only lamp pools, tunnel guides, parapet lights | Regional station-exit lighting budget not established |
| D05 | Meter detail, covered recall and full-court retry | No multilevel garage drive-through proof |
| D06 | Tactile crossings, docks and cyclist clearance | Continuous protected bridge-to-dock ride not shown |
| D07 | Interactive bench, paper dispenser and court activity | Complete plaza amenity loop not shown |
| E01 | Normal traffic uses 128 eligible junctions (91 beyond 500 m), 286 directed links, 960 movements. Meridian → Jade → Library Hill on live wheels; pocket, merge, blocked exit, wrong-way, gap and grade controls | Excludes rail cuts, short arms and closely spaced nodes; max sampled centre offset 4.85 m is not a swept-body proof |
| E02 | Jade walk requests, tail clearance and bus hold | No network-wide phase and spillback proof |
| E03 | Rush court dispatch and successful-trip counts, continuing-save port allocation | Limited origins and destinations; no regional demand calibration |
| E04 | First Rise and Meridian to Jade; at (40,87.4), E to Meridian West or W+E to First Rise West. Night input, occupied bay, cancellation, fare and shared bus/map reservation | Fixed destinations, not arbitrary addresses |
| E05 | Shift cyclist and rental stock/lock/return tests | Limited commuter paths |
| E06 | Medic, cones, expiry, sweeper and Meridian bus detour | No general detour coverage for concurrent closures |
| E07 | Flour receipts, district unloading and blocked-bay retries | No general alley routing or parcel inventory linkage |
| F01 | Six routes with 36 total bay entries and curb-side checks | Not every stop approached by a wheelchair-width journey |
| F02 | Works 5 through guidance, missed-door control and tick-by-tick one-seat Salt–Lantern–Switchback–Works test, existing return rides | No blind wayfinding test |
| F03 | Bus contact, braking, door-side refusal and following-car tests | All turn envelopes against live obstacles unverified |
| F04 | Boardable daily calls Jade 996, Works 1,320, Campus 1,276, Garden 432, Night 139, Quay 540; hold/recovery tests | Calls are not riders or measured wait distributions |
| F05 | Full queue, wrong side, reload, request, thirteenth rider stays behind | Full mixed-mobility boarding day not replayed |
| F06 | Campus, Garden express and Night loop service-day legs | Dedicated lane enforcement and all express bypasses not verified |
| F07 | 82 m dry diversion, closure signals, rail boarding and missed transfer; 2,592,000-tick tide/fleet control | Not a manual review of all onboard views |
| F08 | Rail transfers walk or alight and enter Gallery tenement; doorway and wall controls | Other home addresses and every metre of approach not audited |
| G01 | Household roster, weekend release, worker thresholds and lunch | Not a regional household trip ledger |
| G02 | Reading/dinner reservations and terrace aisle walking | General crowd yielding and group conservation unverified |
| G03 | Shift controls, cleaners and household clock | No conserved citywide school-to-night population counts |
| G04 | Delivery-backed cart, normal action, shared last serving and market receipts | Complete market teardown cycle not observed |
| G05 | Two reserved rain shelter places and wet split LOD | No regional drainage or storm diversion proof |
| G06 | Collection retries after fair, sweeping and ground-only service | Recycling and maintenance crew routes not established |
| G07 | Scaffold collision, moving delivery point and once-only payment after reload | Navigation and occupied tenancy at every stage not verified |
| G08 | Scheduled court tasks, busker fair, sports, volley and sprint; closed/occupied/repeat controls and normal-input Marble lunch | Many errands share the same pickup and dwell mechanics; not every site played |
| G09 | Local bell pulses and reversing crane cue | No complete spatial cue/accessibility review |
| H01 | Bakery and newspaper street, hail and Salt Exchange journeys | Sparse approaches remain visible beyond active frontage |
| H02 | Chinatown frontage ledger, two non-straight approaches | No continuous tea court/night trade walkthrough |
| H03 | Old Town ledger and bell cues | Guild square crowd at bell hour not demonstrated |
| H04 | Terrace siting and guest aisle-to-service movement | Same table via both stairs and ramp not proven |
| H05 | Dinner seat reservation/release | Family court dinner versus dawn comparison missing |
| H06 | Exchange forecourts and cleaner work pass | Lobby-to-garage exodus not traced |
| H07 | Study seats and Campus calls | No complete class-change-to-sports journey |
| H08 | Yard, shift tests and crane cue | Gatehouse handoff from public viewpoint not independently observed |
| H09 | Garden feeder and 444 surveyed frontages | School pickup through civic-service density transition not demonstrated |
| H10 | Hill Country 512, Countryside 367 doors; Basalt ditch and field controls | Village and quarry approach variety not independently reviewed |
| H11 | 1,154 ground fixtures shared by rendering, walking and jumps; retained all 1,601 accessible walks. Compared bakery tree and planters, Meridian verge and country control | Broad empty lanes and repeated high-rises remain visible; not an all-land proof |
| I01 | Atlas surveyed roads, courts, rotated floors and canal/deck plates | Not all parcel and water classes compared at every zoom |
| I02 | Two real Ridge calls, closure invalidation and verified street exit | Bearing fallback is not an accessible onward itinerary |
| I03 | Split riders retain distinct bell/alight hints after reload | All capacity and delay combinations not visually checked |
| I04 | Snapshot closure and taxi suppression match map and street | Construction/event overlays and general reroute restoration incomplete |
| J01 | Relief boarding, controlled stop and skip-without-pay tests | Full duty scoring across all lines not shown |
| J02 | Noon parcel, roof setup, night order, expiry and shared receipts | Not every missed window replayed over network |
| J03 | Ferry excursion, safe quay jump, volley and two-leg sprint | Combined no-guide rooftop-to-quay outing not observed |
| J04 | Store v1–v5 fixtures; v6 migration checks regraded/flooded cars, layer support, suspension, drivers and ticket holders | Not a corpus of real historic saves at every address |
| J05 | `reconnect_split_during_two_moving_services`, 100-client loopback | No simultaneous closure, private reward and queue stress run |
| J06 | Household identity, split LOD reservations and observer replay | Regional aggregate-to-local conservation not proven |
| K01 | `journey::citylife`, missed train, parked grass save and reverse crossing | No single bidirectional apartment–bus–market–rail–home replay under every disruption |
| K02 | Exact routed census plus gap/stair/private/layer negatives | Not exhaustive for vehicle turns, stops and water boundaries |
| K03 | Reviewed 120×40 empty day against earlier sheet, 200×64 peak, 80×24 rain and 120×40 split night. Bakery edge and street trees clearer; split night remains dark | Not blind human identification or live terminal play |
| K04 | `journey::day::actual_service_day`: every bus tick through next morning, equal near/far ledgers. 365 rail arrivals, 261 boarded, 260 alighted, 102 chose walking, 360 home, five new-day active. Max boarded wait 2,610 ticks; player waits 2,640/36,930; one missed coach, one detour, zero stuck over 30 game minutes or Lantern bunches | Road fleet advanced during rides and incident only. 1,860 rider samples with no car proximity, blocked landing or vertical jump alarms, not continuous citywide collision/clipping proof |
| K05 | Horizon handoff, bridge detail and skyline budget tests | No continuous 1 km inspection of every water and road seam |
| K06 | Default crossing p95 draw ms solid/glyph 4.669/20.667 single, 5.058/4.850 split; glyph single cold 51.51 ms. 100 clients 49–50 frames each in 5.01 s | In-memory encoding is not terminal delivery; no full network volume or RSS comparison |
| K07 | All 87 criteria indexed here; automated inventory rejects stale/duplicate rows | Independent human replay and acceptance outstanding; no signed TSV supplied |
