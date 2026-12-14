# Citylife acceptance — code 9b5f4fd (base cc21780)

**Not release accepted.** This is an engineering audit, not a signed independent `release_review`. Each row gives the evidence reached and the limit of the result. “Not verified” does not imply missing code. Test names refer to the locked offline release runs with `-- --include-ignored --test-threads=1 --nocapture` (default 411, no-default 327, all-features 412; zero failed or ignored). Strict locked offline all-target Clippy in those configurations, rustfmt, diff checks and `verify-world` passed. Additional isolated runs: 10 ignored postcard tests and one `frame_cost`. Local logs: `target/integration-final*.log`, `target/integration-clippy*.log`, `target/integration-{world,postcards,frame}.log`.

Two integration failures were reproduced and fixed. Switchback’s platform ends fell outside the street routing surface; the atlas now checks the west crossing instead of drawing a straight line or stopping at the platform. In the split reconnect test, repeated F while waiting could overwrite the reward notice. The client now retains a press across mailbox contention and the test presses once, then polls with neutral input. Twelve focused headless reruns passed before the final matrix.

| ID | Evidence in this tree | Limit or open requirement |
|---|---|---|
| A01 | `postcards::citylife` matched cameras and weather, three sizes and split | No matched pre-change capture review on this revision |
| A02 | Urban and district ledgers; 104,564 approach samples | No complete overlay of jobs, cuts and parcel conflicts reviewed |
| A03 | Terrain pass, trench and crossing tests | No ranked watershed/alternative site comparison verified |
| A04 | `apartment_bus_tea_market_rail_home` links First Rise, Salt Exchange and Lantern Court; Works, port and rural controls separate | No contiguous reservation or lost-door/track/delivery audit |
| B01 | `drive_streets` rejects stacked and disconnected chords | Not a closed-face census of curved blocks and dead ends |
| B02 | `pilot_square_metre_ledger` and district field-gap counts | No regional parcel partition proof |
| B03 | Continuous avenue, Basalt ditch and ridge walks | Not every profile transition sampled in both directions |
| B04 | Surveyed pavement, rural shoulders and `bisector_preserves_edges_but_not_directional_paint` | Utility/median continuity through all bends unverified |
| B05 | Player turns onto avenue and uses dropped crossing | No exhaustive corner sightline or vehicle sweep |
| B06 | Urban ground classes, stone collectors, gravel links and grass driving regression | Not every material checked in wet and dry play |
| B07 | Horizon rings and district inlays follow support | Gutter and seam fidelity at every LOD not verified |
| B08 | `regional_accessible_walks` requires **1,601/1,601**, 213 sidewalk + 1,388 shoulder, 29,058.9 m one way, longest 135 m; negative controls reject gaps, stairs, private and wrong layer | Door to verge with continuation, not arbitrary destinations; atlas distinguishes partial exits from through routes. Separate straight probe rejects 38 |
| B09 | Tree anchor/canopy LOD and rural field controls | Continuous rain gardens and allotment coverage not verified |
| B10 | Architecture body/clearance and frontage ledger | No before/after party-wall gap or sealed-window census |
| C01 | Legacy landing, fill and same-crossing reverse tests | Sampled span, not arbitrary stacked jumps |
| C02 | Wet channel and dry deck tests | Complete connected river-to-estuary boundary not demonstrated |
| C03 | Port bank fixtures, pier exits and retaining geometry | Controlled weir and flood-step operation not verified |
| C04 | Regional water views and ferry ramp movement | Wake, reflection and shade comparisons across tides missing |
| C05 | Pier/towpath reject cars; flooded saves, recovery and `over_the_market_edge_is_not_a_quay_landing` | Not every deep edge or recovery exit walked |
| C06 | `terrain::structures`, side stairs and clearance/culling tests | Not every girder and ramp checked at speed |
| C07 | Freight over/under walk and real wheels on both layers | No continuous shop visit between drive legs demonstrated |
| C08 | Arch soffit jump and bank stair tests | Old Town stair-to-market journey not verified |
| C09 | Harbor crossing, truss and ferry clearance | Alternative span survey, protected bike and bus traversal not established |
| C10 | Footbridge test verifies open rail cut | No simultaneous two-player accessible crossing with passing train witnessed |
| C11 | Stonecut tunnel, lit ribs, summit and hairpin circuits | Night portal transition not inspected in motion |
| C12 | Quay bypass, layer-aware braking, six cars over 4,500 ticks; peak support error below 0.023 m | No loaded-truck merge capacity proof |
| C13 | `work_order_round_trip`: weighbridge → drain → reflood and release; second operator refused at each step | Shared berth state, not a physical water-to-truck load transfer |
| C14 | Pier, Quay service and `market_forecourt_to_basin_steps_without_jumping` via Crane Quay ferry | Marina and dining itinerary not verified |
| D01 | `public_services_and_covered_recall`: 203 sites, 11 motor courts; active reservations | Not every accessible bay and hydrant conflict audited |
| D02 | Promenade bench and `bakery_reading_ledge_jump_and_leave` (0.46 m perch, grounded exit) | Not all shelter and rack clearances swept |
| D03 | Promenade finishes on existing fixtures | Network continuity of buried services and cables unverified |
| D04 | `night_sources_not_paint_and_nearest_pools_win`: nearest 24 pools, daylight and paint controls; tunnel guides | No in-motion station-exit visibility survey |
| D05 | `garage_drive_park_and_retrieve` and `stacked_walks`: Copper Quay −4/0/+4 m, exit, re-enter and reverse out; covered recall and full-court retry | One garage, not simultaneous traffic or automated parking search there |
| D06 | Tactile crossings, docks and cyclist clearance | Continuous protected bridge-to-dock ride not shown |
| D07 | Bench, dispenser, court and `newsstand_serves_only_the_street_face` (rear and height controls) | Complete plaza amenity loop not shown |
| E01 | Normal traffic uses 128 eligible junctions (91 beyond 500 m), 286 directed links, 960 movements. Meridian → Jade → Library Hill on live wheels; pocket, merge, blocked exit, wrong-way, gap and grade controls | Excludes rail cuts, short arms and closely spaced nodes; max sampled centre offset 4.85 m is not a swept-body proof |
| E02 | Jade requests, tail clearance, bus hold and `crossing_signal_is_live_on_map_and_street_without_replanning` | No network-wide phase and spillback proof |
| E03 | `commute_reverses_and_weekends_move_the_peak`: Exchange/home demand flips at 08:00 vs 17:00; full courts retry without counting failures | Scheduled demand, not calibrated regional trips or NPC garage entry |
| E04 | First Rise and Meridian to Jade; at (40,87.4), E to Meridian West or W+E to First Rise West. Night input, occupied bay, cancellation, fare and shared bus/map reservation | Fixed destinations, not arbitrary addresses |
| E05 | Shift cyclist and rental stock/lock/return tests | Limited commuter paths |
| E06 | `concurrent_exit_cuts_redirect_live_wheels_and_reopen`; 12 regional approaches retain an exit after two cuts. `regional_warning_reload_and_staggered_reopening`; concurrent medic credited once | Regional cordons do not dispatch a separate ambulance to every call |
| E07 | Flour receipts; `blocked_delivery_retries_its_address_and_finishes_once` carries the 08:58 slot past cutoff for one address credit | Not general alley routing or end-to-end inventory |
| F01 | Seven lines, 46 bay entries; `every_advertised_ridge_exit_supports_both_wheel_tracks` checks 30 exit paths in both directions | Not a door-to-platform journey at every stop |
| F02 | Works 5 one-seat Salt–Lantern–Switchback–Lock–Northlight, return and missed-door controls. `works_lock_approach_walk` replays eight atlas trips between both Lock curbs and both Switchback platforms, including reverse guidance | No blind wayfinding test; walking guidance does not guarantee a timed transfer |
| F03 | Bus contact, braking, door-side refusal and following-car tests | All turn envelopes against live obstacles unverified |
| F04 | `day_of_boardings_from_both_wheel_tracks`: 5,717 daily calls × 2 approaches; p95 wait ticks including overnight Jade 2,610, Works 2,597, Campus 3,406, Garden 3X 6,200 / local 4,336, Night 5,371, Quay 2,220 | Timetable probes around door close, not observed passenger demand or delay distributions |
| F05 | FIFO, wrong side, reload, request and thirteenth rider held; `quay_full_dwell_is_skipped_without_poisoning_next_sailing` | Two offsets and approach times, not a mixed-mobility crowd replay |
| F06 | Campus, Garden 3 local vs 3X (`garden_express_passes_both_local_platforms_in_each_direction`), `night_four_detour_rejoins_the_clear_run` (2.45 m lateral difference vs clear at tick 455,115) | Dedicated lane enforcement unverified |
| F07 | 82 m dry diversion, closure signals, rail boarding and missed transfer; 2,592,000-tick tide/fleet control | Not a manual review of all onboard views |
| F08 | Rail transfers walk or alight; `every_metre_to_gallery` checks each walk tick within 5 mm through entry; wall controls | One home approach, not every destination |
| G01 | Household roster, weekend release and `split_lod_replays_the_same_pair_and_default_path_serves_lunch` | Station-row schedules stop at the corner, not complete regional household trips |
| G02 | Reading/dinner reservations and terrace aisle walking | General crowd yielding and group conservation unverified |
| G03 | `regional_counts_match_unique_local_ids_through_release_and_night`: 42 at lunch, 14 walking at 15:02, 42 sweeping at 21:40, zero out at 23:10 | Sampled station rows, not citywide school-to-night conservation |
| G04 | Cart receipts and last serving; `bench_shifts_build_shared_stand_and_feed_visitors` checks three stages and visitor HP 60 → 80; one builder per delivered kit | Complete market teardown cycle not observed |
| G05 | Two reserved shelter places, wet split LOD and `night_market_closes_then_rainy_return` | No regional drainage or storm diversion proof |
| G06 | Collection retries after fair, sweeping and ground-only service | Recycling and maintenance crew routes not established |
| G07 | Scaffold collision, moving delivery point, once-only payment and `workshop_and_permit_marks_follow_the_district_program_on_reload` | Navigation and occupied tenancy at every stage not verified |
| G08 | `district_windows_and_signal_edges`, fair, sports and `frontages::shift` paths: no early score, complete once, paid return within 5 cm of start | Many errands share the same pickup and dwell mechanics; not every site played |
| G09 | Local bell pulses and reversing crane cue | No complete spatial cue/accessibility review |
| H01 | Bakery ledge, street-face newsstand, hail and `first_rise_to_real_boarding_window_and_back` | Sparse approaches remain visible beyond active frontage |
| H02 | `apartment_bus_tea_market_rail_home` and `night_market_closes_then_rainy_return`: stack vs share tea, 22:40 noodle closure without charge and rail return | Scripted paths, not independent passage or stall legibility review |
| H03 | `guild_square_on_the_hour`: closed and empty → bell procession, ring response and return | No independent crowd or restored-arch inspection |
| H04 | Terrace guest aisle and `marble_arch_lunch` closed → tray service → return | Same table via both stairs and ramp not proven |
| H05 | Dinner reservation/release and `family_supper` closed → shared table → return | Family court dinner versus dawn comparison missing |
| H06 | `office_mail_and_after_hours_cleanup`: same Tidal Crown approach at two openings | Lobby-to-garage exodus not traced |
| H07 | Study seats, Campus calls and `campus_class_change_and_night_study` | No complete class-change-to-sports journey |
| H08 | `northlight_public_gate_to_shift_handoff`: hoist cue → gate ledger, +6 and back outside | Scripted public approach, not an independent yard operations review |
| H09 | Garden local/express, 444 surveyed frontages, `garden_belt_release` and `school_release_to_crossing_duty` | School pickup through civic-service density transition not demonstrated |
| H10 | Hill Country 512, Countryside 367 doors; Basalt ditch and field controls | Village and quarry approach variety not independently reviewed |
| H11 | `strip_has_solid_feet_and_leaves_country_open` checks contact, jump tops, promenade access and rural control; 1,601 routed walks | Earlier comparisons showed broad lanes and repeated towers; no new all-land visual review |
| I01 | Rotated floors and `sampled_layers_match_ground_and_deck_at_each_detail_zoom`: four sites, ground/deck glyphs at 2/5/10 m | Not all parcel and water classes compared at every zoom |
| I02 | A/D or ←/→ selects split targets independently; `ridge_destination_includes_both_frontages_and_replays_in_reverse`, real boarding and `incomplete_exit_never_becomes_street_guidance` | Exit-only and bearing fallbacks do not prove accessible onward travel |
| I03 | Split bell/alight hints survive reload; `full_bus_reports_load_to_rider_and_queue_to_other_seat` distinguishes 12/12 from Full · Enter queue | All capacity and delay combinations not visually checked |
| I04 | Live crossing cues, workshop/permit marks, `regional_cordon_avoids_only_its_deck_then_restores_after_reload` and `step_free_detour_replays_and_restores_after_reload` | Sampled corridors and events, not arbitrary reroutes |
| J01 | `full_duties_return_to_origin_on_every_line`: forward+J, E boarding and controlled stops; reload, skip pays zero, completion pays 50 per stop at origin | Scripted braking, not independent handling or timetable review |
| J02 | `missed_delivery_windows_over_wire`: market setup, noon parcel and night food; last payable tick vs closing and next opening, six unpaid reload/TLS retries | Exact boundaries use framed snapshots, not live network timing |
| J03 | `market_rim_to_basin_steps` and no-jump forecourt variant via rail and ferry (+360); fall resets unpaid. `missed_volley_retry_and_park_opening` (+65/+95) | Separate scripted outings, not unaided human wayfinding |
| J04 | v1–v5 fixtures, v6 terrain, drivers and tickets; `v5_workshop_and_receipts_survive_upgrade_and_restore` retains stop, works, incident and paid-task state | Synthetic v5 JSON, not a corpus of historic saves |
| J05 | `reconnect_split_during_two_moving_services`: two split pairs, bus/ferry, closure, queue and reward; shared receipt vs private tickets/payout, reconnects and host save | Separate 100-client loopback, not 100 simultaneous mixed trips |
| J06 | `regional_counts_match_unique_local_ids_through_release_and_night`: 126 unique IDs, local counts match aggregates at eight weekday samples; weekend controls and split LOD replay | Scheduled station-row pairs, not continuous conservation of every regional trip |
| K01 | `citylife::corridor`: apartment → Jade → Lantern tea market → Switchback → Ridge → home (24,18,33). Day: 11,116 inputs ending tick 17,316; closing and rainy night: 12,106 ending 1,757,916. Separate night detour, eight frontage tests and 20,402-input forecourt–Basin Steps walk | Not a single run combining every disruption or every transport mode |
| K02 | 1,601/1,601 bidirectional door walks (213 sidewalk, 1,388 shoulder), 29,059.1 m one way; gap/stair/private/layer negatives and F01–02 checks | Reaching a verge does not prove an onward route; not exhaustive for vehicle turns or water boundaries |
| K03 | Inspected BMUX sheets in `target/citylife` (camera poses in `key.tsv`): 120×40 day and 200×64 peak show a distinct crossing, deck and underpass; 120×40 split rain retains curb markings. At 80×24 split wet night the dark approaches and bright patches obscure detail | Agent inspection, not blind human identification, matched before/after review or live terminal play |
| K04 | `journey::day::actual_service_day`: 657,001 continuous bus and road ticks per observer through next morning, 141 vehicles retained, traffic moving every tick and equal near/far service ledgers. 365 rail arrivals, 261 boarded, 260 alighted, 102 chose walking, 360 home, five new-day active. Max boarded wait 2,610 ticks; player waits 2,640/36,930; one missed coach, one detour, zero stuck over 30 game minutes or Lantern bunches | 1,860 rider samples with no car proximity, blocked landing or vertical jump alarms, not continuous citywide collision/clipping proof |
| K05 | Horizon handoff, bridge detail and skyline budget tests | No continuous 1 km inspection of every water and road seam |
| K06 | Default 120×40 crossing draw p95/p99 ms: single solid 4.35/14.13, glyph 5.03/14.25; split 24.88/33.95 and 5.09/14.68. Split solid crossing hitch 39.49 ms at tick 72,550, x=40.08. Single solid authority p95 324 µs, scene blocks 169 µs, BMUX encode 130 µs. Isolated single-view `frame_cost` max scene p95 20.95 ms. 100 clients: 50–51 frames each over 5.03 s, timed TLS 0.151 MB/s up, 21.540 MB/s down | Split can exceed 33 ms. In-memory encode is not terminal delivery; no matched RSS or pre-change baseline |
| K07 | All 87 criteria indexed here; automated inventory rejects stale/duplicate rows | Independent human replay and acceptance outstanding; no signed TSV supplied |
