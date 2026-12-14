# Grand Theft Terminal — lane orchestration

[Game design and acceptance criteria](PLAN.md) · **Planned, not dispatched.** This is the execution order, not a second feature spec. The first release candidate for playtesting is the apartment-to-market trip at G2. G3 repeats it with a remote observer. A lane is an ownership boundary, not a permanent worker, crate or branch.

## How to run the plan

Use Bcode’s `~/.config/bcode/skills/orchestrate-lanes/SKILL.md` as the coordination guide. **Outcome → inspect → next useful action → evidence.** The table is a dependency forecast, not a fixed schedule, worker count or instruction to launch sessions. The coordinator owns delivery, including integration and verification.

1. **Start on the real path.** Inspect guidance, existing changes, `../bmux` and the normal entry point. No game exists yet. A0–A2 are independent questions to answer locally or through read-only lanes. In A3 exercise normal startup and inspect an actual BMUX terminal capture before dividing implementation. If that fails, fix the path first rather than building a parallel demo.
2. **Choose lanes from evidence.** `Needs` means verified inputs. Reinspect before dispatch; combine, split or resequence work as discoveries warrant without dropping the original acceptance criteria. Prefer the smallest change that unblocks the playable trip. A failing gate prevents sign-off, not useful independent work.
3. **Share this checkout.** One active writer per file including the coordinator. Resolve overlapping directories, symlinks, generated files and rename targets. I reserves central wiring, manifests, lockfile, shared Cargo target, terminal acceptance and benchmarks unless explicitly handed off. Assign fixture, port, database and service owners before use. No worktrees by default, no staging or commits implied. Leave `../bmux` read-only.
4. **Integrate against current source.** Check the actual files and dependent wiring, not just a handoff or a shared diff. Settle conflicting writers before testing. Reproduce failures and verify repairs on the normal path. Rerun affected checks after later changes. Do not substitute screenshots, unit tests or a worker’s report for playing the route.

## Ownership map

Reserve concrete file paths at dispatch once the code exists. Names below describe responsibilities, not directories to scaffold. The owner writes its unit tests. Q owns cross-lane scenarios and baselines, not everyone's testing.

| Lane | Sole writing responsibility | Boundary with neighbors |
|---|---|---|
| I · Integration | Workspace, dependency pins, root manifests and lockfile, common contracts, entry points, CI, gate record | Coordinates public API changes; no subsystem logic in the glue |
| W · World | World pack compiler, IDs, terrain, spatial queries, streaming, route graphs | Produces immutable geometry and connectivity; no player state |
| B · Buildings | Floor-plan recipes, room validation, lift service and call queues | Uses W geometry and M moving-support rules; no alternate interior coordinates |
| M · Motion | Character movement, contacts, support transfer, camera collision queries | Owns how actors attach and detach, not train or lift schedules |
| S · Simulation | Tick order, command resolution, seat ownership, event journal interface, replay state | Only authority mutates gameplay; no rendering, sockets or wall time |
| E · Environment | Calendar, weather, exposure and wetness fields | Publishes values; R draws them and other lanes consume them |
| T · Transit | Rail paths over W data, runs, capacity, doors, service predictions | Owns actual boarding decisions; C and U never infer them independently |
| C · City life | Resident schedules, trips, promotion, traffic, signals and queue behavior | Uses T services and W routes; no visual-only duplicate population |
| R · Rendering | BMUX raster3d pass, meshes, illuminated surfaces, solid and glyph conversion, per-view buffers | Takes camera and immutable scene; no controls or simulation writes |
| U · Player experience | BMUX runtime input, camera behavior, prompts, maps, accessibility, seat layout and HUD | Owns viewport placement; R paints within each rectangle |
| H · Hosting | Loopback, remote transport, subscriptions, host lifecycle, operator controls | Carries S commands and observations; P owns their durable storage |
| P · Persistence | Save schema, transactions, checkpoints, migration and restore | Only durable writer; never makes economy or ownership decisions |
| V · Vehicles | Player driving, handling, vehicle state and seat transitions | Shares M contacts and C traffic handoff; J resolves property rights |
| J · Jobs and rules | Economy, jobs, ownership, fictional action rules, consequences and opt-in play | Emits S decisions for P to persist; U presents outcomes |
| D · Districts | Authored geography, landmarks, places, routes and content packs | Authors data through W/B tools; never forks engine code per district |
| Q · Verification | Headless scenarios, replay comparisons, visual captures, load drivers and independent gate review | Reports failures to owners; cannot bless its own baseline changes |

## Dispatch graph

Task IDs are stable. A dash means no prerequisite. Rows in the same section are **not** necessarily sequential. G0–G7 correspond to `PLAN.md`; I owns the final acceptance run and Q independently verifies the evidence. Each gate also inherits the full exit test in that plan.

| ID | Lane | Needs | Deliverable and evidence required |
|---|---|---|---|
| A0 | R | - | Inspect actual BMUX public raster, cell, text and input APIs. Return exact feature set, frame access and a fallback if depth is private. No sibling edits. |
| A1 | W | - | Specify a tiny measured ramp/bridge/stair/door fixture, shared X/Z sample points at two heights, negative chunk seam and expected support IDs. |
| A2 | S | - | Specify one tick with two seats: sequenced intent, accepted pose, support identity, view snapshot and replay comparison. Include a conflicting input example. |
| A3 | I | A0,A1,A2 | Land the smallest runnable Rust baseline with real BMUX smoke draw, headless tick and agreed fixture/seat types. Record exact build commands and BMUX revision. No empty packages. |
| F1 | W | A3 | Compile A1 into renderable triangles and collision queries. Assert both stacked hits, clearance and seam continuity. |
| F2 | S | A3 | Step bounded seat commands at 30 Hz; run the same script twice and compare authoritative hashes. |
| F3 | R | A3 | Render a known triangle in both styles in two disjoint rectangles. Check clipped bounds and readable text at both target sizes. |
| F4 | U | A3 | Map raw press/repeat/release, timeout and focus loss to two independent seat intents. Test resize and menu consumption. |
| F5 | M | F1,F2 | Walk the graded fixture, climb the stairs, collide with the underside and cross the bridge. Report support sequence, not just endpoint. |
| F6 | H | F2 | Run two seats through bounded in-process queues. Reject stale commands and ensure presentation stalls cannot block authority. |
| F7 | R | F1,F3 | Draw the actual fixture from two cameras, with depth occlusion, glyph switch and per-view buffers. Record conversion and output cost. |
| F8 | U | F4,F5 | Follow a walker in first and third person; shorten the boom under the bridge. Test that menus and camera toggles stay seat-local. |
| F9 | Q | F5,F6,F7,F8 | Compare one script headless, one view and two views. Capture 80×24 and 120×40, both styles, resize and release fallback. |
| G0 | I | F9 | Play both vertical routes, verify hashes match, record performance and choose the first streaming and glyph budgets. |
| L1 | B | G0 | Generate a complete multi-floor block and tower test case. Check room IDs, stair reachability, exterior openings and intentional locks. |
| L2 | M | G0 | Implement moving support attachment and atomic crossing with a test platform. Check blocked doors, reversal and step-off. |
| L3 | P | G0 | Round-trip a changed room and seat pose by stable IDs using a versioned save. Reject incompatible world manifests. |
| L4 | W | G0 | Stream canonical chunks and portal neighbors, prefetch by route, retain collision until safe. Test slow loading and duplicate references. |
| L5 | B | L1,L2,L4 | Add functioning lift, floor calls, stops, cabin and doors. Run two observers on different floors and a full stair-only route. |
| L6 | D | L1,L4 | Author the Switchback apartment, bakery, street and rooftop anchors. Verify every room and both street entrances with the compiler. |
| L7 | R | L6 | Render indoor/outdoor sightlines and adjacent spaces through windows and doors. Capture interior camera transitions without missing geometry. |
| L8 | U | L5,L6 | Add reachable contextual actions, floor indicators, lift controls and indoor camera preferences. Demonstrate no menu warp. |
| L9 | Q | L3,L5,L7,L8 | Traverse every floor, change a room, leave the chunk, reload, restart and return. Check lift and stairs separately. |
| G1 | I | L9 | Walk from the sixth floor to the bakery and back on the combined build; verify saved changes after restart. |
| N1 | E | G0 | Derive calendar, sun and rain from ticks. Verify accelerated calendar never changes physics or real dwell duration. |
| N2 | T | L2,N1 | Run a short test train on a fixture with real turnbacks, capacity, dwell and predicted times. Reuse moving supports. |
| N3 | C | L4,N1 | Advance households, pedestrian trips, traffic and queues off-screen. Compare promotion with one and two overlapping observers. |
| N4 | H | F6,G0 | Add scripted delay, loss and reordering to test transport. Record duplicate rejection and resync behavior on a tiny fixture. |
| N5 | D | G1 | Build the three-stop strip with grade, elevated span, tunnel, rooftop market and fully planned buildings. Validate all walking and rail links. |
| N6 | E | N1,N5 | Add moving fronts, fog, cover and drainage. Verify no wet interior under stacked surfaces and persistent wet streets after rain. |
| N7 | T | N2,N5 | Run actual route, doors, walking aboard and platform transfers. One delayed run must shift board predictions and next departure. |
| N8 | C | N3,N6,N7 | Connect clerk shift, crowd boarding, vehicle delivery and rain shelter to real events. Test missed service, replan and no duplicated riders. |
| N9 | R | N6,N7 | Draw daylight, night, weather, occupied train and signs in both styles. Verify the same train seen inside and outside. |
| N10 | U | N7 | Present real departures, destination, door side, boarding prompts, map and nearest-sign text. Navigate without a waypoint. |
| N11 | Q | N4,N8,N9,N10 | Replay opening trip twice, miss a train, observe a shift, revisit at night. Run delayed two-observer test and multi-day service soak. |
| G2 | I | N11 | First living-city playtest: an unfamiliar player reaches the market unaided in both styles. Log confusion, stalls and voluntary detours. |
| H1 | H | G2 | Deliver dedicated host and remote join with version checks, authenticated sessions, snapshot baselines, deltas, interpolation and resync. Test nonterminal build. |
| H2 | P | G2 | Store active trips, carriage-relative poses, clocks, room changes and committed events. Recover after forced exit; test removed-run fallback. |
| H3 | S | G2 | Resolve simultaneous last-seat claims once; test ownership, retry, leave/rejoin and pause policy with two local seats plus remote. |
| H4 | H | H1,H2,H3 | Integrate interest unions, private observations, reconnect and host restart. Test separated views, shared carriage and stale baselines. |
| H5 | Q | H4 | Exercise two real clients at 100–200 ms RTT with jitter/loss, then 4 bots crowded and dispersed. Compare observed run IDs and durable state. |
| G3 | I | H5 | Repeat G2 with remote friend; disconnect aboard, restart, reunite. Document tested host configuration and limits. |
| V1 | V | G3 | Implement graded arcade driving, entry/exit, traffic handoff and safe dismount. Check parked, occupied and moving states. |
| V2 | J | G3 | Implement ownership, fares, rent, garage and payout rules. Test purchase conflicts and broke-player recovery against a test ledger. |
| V3 | P | V2 | Persist ledger and garage transfers atomically. Force exit before and after commit and retry without double payment. |
| V4 | J | V1,V3 | Build delivery, taxi and racing contracts with legal and theft choices. Test walking, transit and car completion of the same delivery. |
| V5 | U | V4 | Deliver driving camera, route HUD, job and garage screens. Demonstrate vehicle-to-train transfer with active job. |
| V6 | R | V1 | Render vehicles, occupants, lights and condition in both modes. Check high-speed streaming under rain. |
| G4 | I | V5,V6 | Q witnesses three delivery outcomes and simultaneous claims on one vehicle; reconcile resulting ledger after restart. |
| J1 | J | G4 | Add fictional sandbox action, pursuit, recovery, fines and crew objectives as game rules. Check each outcome has a playable recovery path. |
| J2 | H | G4 | Add private defaults, server policy, moderation, protected spawns and consent enforcement. Test opt-out across reconnects. |
| J3 | U | J1,J2 | Communicate consequences, policy and co-op objectives through accessible prompts; test offline and remote seats. |
| J4 | Q | J3 | Verify legal, illicit and co-op outcomes, protected players and no irreversible loss of basic mobility. |
| G5 | I | J4 | Demonstrate the integrated sandbox without a required campaign or mandatory PvP. |
| X1 | W | G5 | Validate cross-district seams, hierarchical routing, portal residency and transit transfers under fast travel by road and rail. |
| X2 | D | X1 | Produce one district pair per iteration with distinct routes, venues, discoveries, property, weather events and authored landmarks. |
| X3 | C | X2 | Extend shifts, transfer crowds, traffic and destination demand. Check identity continuity across district boundaries. |
| X4 | Q | X3 | Run 4/16/32/64/100+ synthetic clients only while prior tier passes. Test hotspots and spread; record density, memory, tick tails and output costs. |
| G6 | I | X4 | Accept each pair only after cross-city trip, unmarked walk, night revisit and capacity report. Repeat X2–X4 for remaining pairs before closing G6. |
| Z1 | U | G6 | Complete device assignment, independent bindings, split layouts, per-seat menus and accessible resize fallback. |
| Z2 | H | G6 | Package client and server, write operator instructions, verify private defaults, shutdown, backup and restore on a clean install. |
| Z3 | R | G6 | Tune two-view rendering under measured budgets without sharing visibility or dropping legibility. |
| Z4 | Q | Z1,Z2,Z3 | Independent clean install, upgrade, migration rollback, two local plus remote trip, disconnect and restore drill. |
| G7 | I | Z4 | Release only the verified revision with evidence, known limits, server capacity matrix and rollback instructions. |

## Coordinating the first playable

**First decision:** after A3, F1/F2/F3/F4 can overlap only if their interfaces and resources are independent. If the frame looks right but movement is wrong, compare the same input above and below the bridge at identical X/Z. A wrong support ID points to F1/F5; correct contacts with wrong occlusion point to F7/F8. If only two views fail, compare authoritative hashes before changing the renderer. Dispatch for the observed gap, not every possible cause.

**Possible overlap:** after G0 consider L1–L4 alongside N1 and N4 where resources permit. N2 can test a carriage long before stations exist. N3 can validate population continuity on synthetic streets. Keep those tests separate from the gate demonstration: no synthetic train, simulated clerk shortcut or fake departure board counts toward G2. The likely bottleneck is the authored strip (N5), so review the three station footprints during L6 before detailing interiors.

**Cross-lane contract tests:**

| Decision | Producer → consumer | Failure that must be caught |
|---|---|---|
| One immutable world pack | W/B/D → M/R/C/T | Rendered doorway blocks walking; bridge snaps actor to road below |
| One tick and identity space | S → H/P/Q | Adding a camera alters state; reconnect duplicates an actor |
| One moving-support transition | M → B/T/S | A passenger ends a tick on both platform and carriage, or neither |
| One clock and actual run prediction | E/T → C/U | A delayed train departs on the HUD while still at the station |
| One seat-scoped observation | S/H → U/R | A distant second seat leaks private UI or changes the first camera |
| One durable transaction ID | J/S → P/H | A retried purchase is acknowledged twice or disappears after restart |

If a public contract must change, the requester supplies a failing consumer case. I coordinates one compatible change with both owners, reruns the table's affected cases and only then retires the old shape. Fixtures are allowed for parallel development, never as a second source of truth in production.

## Dispatch and acceptance protocol

Use this handoff when execution is requested:

Before delegation and on every resume, call `harness.context`, reconcile existing sessions, limits, paths and source. Use named native `harness.delegate` lanes (`instance_id: "bcode"`), inheriting and verifying the requested runtime selection. No nested delegation or permission bypass by default. Give each child a self-contained prompt; it cannot see the conversation.

```text
Product goal / task / absolute checkout / exact guidance and accepted interfaces:
Exclusive files and exclusions / reserved resources / permitted checks:
Normal player action / expected behavior / negative control:
Preserve others’ changes. No Git mutations, broad formatting, shared service
restarts or delegation. Report contract gaps; continue safe independent work.
Final handoff: changed paths, integration needs, commands/results, evidence,
gaps, next action and whether edits and commands have stopped.
```

Use `harness.wait` with `until: "any"`; handle returned work while other lanes progress. Surface user approvals and continue independent work. Inspect each `latest_result` and actual source. A timeout or interrupt request is not settlement; settlement is not acceptance. Correct the existing settled lane with `harness.continue`. For a misdirected running lane, interrupt and confirm it stopped first. Inspect ambiguous outcomes before retrying. Transfer ownership only after commands stop and changes are reconciled.

Keep concise checkpoints in conversation: original goal, scope changes, child IDs and ownership, evidence gaps and next action. No status files. On user stop interrupt all running lanes and confirm with `harness.wait`. Before concluding, reconcile every child and final result against `harness.context`, verify the integrated route and report measured results separately from suspected issues, unverified behavior and concrete blockers.

After A3, establish the workspace checks from real package names: formatting, workspace check/tests, lint, dedicated host without BMUX when applicable, release-mode scripted route and actual terminal capture. Q compares to the [measurement targets](PLAN.md#measurement-and-quality-bar); measure presentation separately from simulation. A baseline change requires a reason and independent review. Distinguish an unmeasured target from a passing result. No interactive demo, no gate sign-off.
