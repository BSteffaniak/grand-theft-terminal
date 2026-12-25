# Private multiplayer

Use matching builds on a trusted LAN or private VPN. The host is authoritative. No directory service, port forwarding, or public account system is involved.

## Start and join

1. Set `GTT_TOKEN` on the host and every client to the **same** strong random secret (e.g. generate once with `openssl rand -hex 32`, then distribute privately). Supply it via a secret manager or shell environment, not a command argument. Missing, blank or over-256-byte values fail. Changing it and restarting revokes the previous group token.
2. Start a dedicated host. For a local test, in the project directory:

   ```sh
   cargo run --release --no-default-features -- server 127.0.0.1:4410 --world .gtt/server
   ```

   For friends, substitute the host's private interface address on both sides and allow TCP 4410 only from that network. Keep the world directory private and run only one writer. First start creates `server.der` (public certificate) and `server.key` (private PKCS#8 key) there. Back up both securely. Missing half of a pair or mismatched keys cause startup failure rather than silent rotation.
3. Copy **only `server.der`** to each client over an authenticated channel. Set `GTT_CERT` to the trusted copy's path. The default `.gtt/server/server.der` works when testing from the same checkout. The client verifies TLS 1.3 with the fixed certificate name `gtt.local` and checks the exact DER leaf before sending credentials, independently of the TCP address. Never accept a replacement pin from an unverified host.
4. In another terminal with the same token set:

   ```sh
   cargo run --release -- join 127.0.0.1:4410
   # Or two seats on one client:
   cargo run --release -- join 127.0.0.1:4410 --split
   ```

## Reconnecting and recovery

Run `join` again with the same token, pin, identity file and seat count. By default a client stores a random 32-byte bearer secret in `.gtt/client/<certificate SHA-256>-<count>.id` relative to its working directory. `GTT_ID` overrides the **file path**, not the secret. Its parent directory must exist. Set a different path for each independent client sharing a checkout. New files are created mode 0600 on Unix; use private directories on all platforms. A second connection using the same secret replaces the first; both split seats move together. Never share an identity file, reuse it across untrusted servers, or commit secrets.

The host saves a SHA-256 verifier and the seat range in the world checkpoint (`net:v1:` entries); these are stripped from snapshots. World backup/restore includes the mapping, not TLS files or client secrets. Keep the original certificate/key across restarts. If deliberately rotating the pin, redistribute it securely and point `GTT_ID` at the original identity file to keep the same seats. Lost identities cannot reclaim seats. There is no automatic reconnection or seat recycling.

## Roster, moderation and consent

The token and pin are always required. After inviting the intended group, use `server --locked-roster` on each launch or create a regular file named `LOCK` in the world directory while running. Either blocks new identities, not returning seats. Remove `LOCK` to reopen enrollment unless the launch flag is set. Locking an empty world admits nobody.

The host prints zero-based seat numbers on admission, not secrets. To eject and refuse seats 1 and 4, run in the world directory:

```sh
printf '1\n4\n' > DENY.next && mv DENY.next DENY
```

Replace the complete list atomically; remove `DENY` to lift all bans. Each line must be a decimal seat index (0–127), no whitespace or comments, at most 4096 bytes total. Both files are checked between ticks, even while paused. Malformed or unreadable policy stops hosting rather than opening access. A denied seat blocks its **whole connection**, including a split pair, before input sampling. It never frees a saved slot. Denying a future index also blocks any allocation crossing that index. Lock enrollment first: otherwise a token holder can use a new identity. These local files aren't included in checkpoint backups; transfer them separately and review seat numbers after rollback.

PvP defaults off. With `--pvp`, both seats must individually select Duel with J, be on foot without heat and more than 35 m from spawn. X or cycling away revokes consent before seat-order resolution. Stale input, disconnect detected by the host, ejection, replacement, reconnect and host restart all end participation. A saved Duel is not standing permission. The public PvP flag describes host policy, not individual choices.

## Capacity, saving and shutdown

Set `GTT_MAX_PLAYERS` on the server before launch (default **16**, valid **1–128**). For example, `GTT_MAX_PLAYERS=32 cargo run --release --no-default-features -- server 127.0.0.1:4410 --world .gtt/server`. This caps **saved actors**, not sockets. Disconnected actors retain their slots and continue with neutral controls. Split admission needs two free slots. A full world still accepts returning owners. Startup fails if the cap is below the saved player count; raising it does not require a migration. This is a resource limit, not a tested service guarantee.

To stop, create an empty `STOP` file in the active world directory:

```sh
touch .gtt/server/STOP
```

The host checks between ticks, closes admission and sockets, joins workers, checkpoints the last completed tick, then removes the request. Wait for successful process exit before backup or restart. A stale request also stops the next launch. Check errors before removing a leftover request; failed final saves leave it in place. In-flight commands need not have been applied. Killing the process or sending Ctrl-C bypasses this path.

By default the host targets 30 Hz even when empty. Add `--pause-when-empty` to `server` or `host` on each launch to freeze simulation whenever no admitted connection remains, including before the first join. Saved seats and pending handshakes do not count. A silent connection can still count until its worker detects the disconnect or times out. The host checkpoints once on becoming empty, keeps checking admission and `STOP`, and resumes on the next tick without catching up idle time. `net::recovery::empty_host_live_reconnect` checks both policies over pinned TLS with a returning owner at full capacity.

New seats, sampled E interactions and any tick that changes a cash balance require a successful checkpoint **before** publishing that tick; a save error stops hosting. Otherwise the running host saves about every five seconds. An abrupt stop can roll back intervening non-cash changes. Synchronous saves and encoding can stall simulation.

## Upgrading a world to checkpoint v7

Stop the old host. Keep its binary, world directory and matching TLS files. With the **old binary**, back up to a fresh filename. With the **new binary**, test the restore in a separate directory:

```sh
gtt backup before-survey.gtt --world .gtt/server     # old binary
gtt restore before-survey.gtt --world .gtt/restored # new binary
```

Restore converts v1–v6 to v7 without changing the input file. Restoring v7 copies the validated checkpoint bytes. For rollback use the old binary with the original backup, not a v7 save. Restore the matching TLS files separately. The checkpoint version changed for the street survey, not the network protocol (still v9).

Reading v1–v6 does not rewrite the database. The first successful replacement archives the original checkpoint bytes in `world.sqlite3` (`gtt_before_migration`, one row per old version) in the same transaction. Backups taken before replacement still contain the old bytes, not the archive table. Unknown versions, overlapping seat claims and out-of-range split mappings are refused. Loading a session clears saved Duel selections, including in local play. Scheduled coach counts are rebuilt from surviving tickets, even if the last rider left; rail transfers retain their separate slots. These repairs do not rewrite the source backup.

### What moves on the first upgrade

**Expanded v6 worlds (including `cb6f931`).** The [regional survey](TERRAIN.md#regional-survey) changes streets and water levels around Sunhaven, Redstone and ten towns. The migration checks each anchor separately, so a player downtown can still have a garage car or home repaired out of town. It skips the original core (|X| ≤ 5000 and |Z| ≤ 4000). Supported walkers and homes can stay in place. Stranded walkers, homes and goals are checked against live floors and dry ground; a lost street target can move to a nearby surveyed road. Cars need clearance across the body on one layer. Displaced cars move with their drivers and lose stale wheel and body motion. Fleet indices, ownership, paint, upgrades, balances, seat verifiers and receipts survive.

Check active jobs, locked bikes and ice counters on the restored copy. Regional closures retain their countdown, but a responder may need a new route. Completed assistance is not paid twice. **Once the world is saved as v7 these relocations do not repeat.** Loading the untouched v6 source again repeats the conversion in memory.

**Older v1–v5 worlds.** Anchors outside the original footprint do not acquire addresses in the expansion. A displaced walker may move to a same-level lobby, nearby ground or the opening apartment. The v1 terrain/train conversion and v2–v3 traffic reseeding still apply. Saves store coordinates rather than stable room IDs: removed rooms cannot be reconstructed, and keys for retired addresses may be inactive.

### Rider recovery and historical fixtures

The first Jade checkpoints stored only a bus ID. On load we reserve existing player and transfer seats first, then fill missing rail-transfer slots from the rear and missing player seats from the front. Old Jade had no capacity limit. Riders beyond the twelve available places return to a supported home or the starting apartment without a reward. These repairs also apply to previously upgraded v6 saves and do not advance the clock. Invalid or conflicting passenger assignments fail validation rather than sharing a seat.

`historical_writers_through_sqlite_and_backup` reads seven frozen checkpoints in `src/store/fixtures`. The filename is the source commit: v1 `6876484`, v2 `0d9355f`, v3 `ac72c2c`, v4 `3ab7bbe`, v5 `943974a` and `5cae2a6`, v6 `031adbd`. For each, a temporary test module used that revision’s `src/model.rs` through `Game` and `src/store.rs` from `MAGIC` through `encode`, with the current locked dependencies. The writer inputs are controlled, not player data or captures of old gameplay: tick 330, two actors, a dummy zero verifier, one owned car, and either a driver, two Jade riders, or bus/ferry riders with construction and receipt state. The early v6 case adds two onboard rail transfers without slots. The tests check raw backup and archive bytes, restore, seat separation and disembarkation. Keep the binaries unchanged when updating the reader.

## What crosses the connection

Protocol v9 rejects mismatched versions before seat admission. Public poses now include the gait blend and travel heading alongside stride phase so observers can reconstruct the same walk, run and stop transitions. Upgrade both ends together; keep existing TLS pins, identities and saved seat mappings. The shared portion contains the tick, PvP flag, cars, service state, room lights, bakery stock and each actor's indexed pose, car and train. At each publication the host unions the two seats' subscriptions before building the public baseline. Each seat covers a 240 m horizontal radius around itself, its home and goal, and the upcoming train or ferry stop when aboard. All floors in range are included, as are shared train, bus and ferry riders, owned cars and visible actors' cars. Bus stops enter by proximity; the headless host has no separate bus prediction feed. Service and bakery summaries stay global. Out-of-range lights are omitted; hidden actors and vehicles keep their v9 indices with blank records at an off-map position. A change of interest replaces those records, including on delta frames. A reciprocal Crew link keeps the partner’s pose and occupied car visible without subscribing to nearby strangers or rooms. Visible perched actors are listed in an optional public JSON field (absent means none). Only the owning connection receives its seat IDs, complete player records, `lift/panel/{seat}` choices and corresponding `jobs:` and `places:` entries. A split client sees **both** of its seats. Other actors' private fields are default placeholders on the receiving client. Unknown change keys and reconnect verifiers are not sent. This is not location privacy, and the operator can inspect the save.

- Each connection starts with a full public baseline (tag 0). The next valid input advances the sender’s baseline in stream order, not necessarily after display. The worker retains only that public baseline for the next delta (tag 1, SHA-256 of baseline, big-endian u32 output length, then runs). Each run copies from the same offset if the high bit is set, otherwise supplies literals; low seven bits plus one give the length. A full frame wins ties. Private records always travel in full, never in the delta or its hash.
- Missing or mismatched baseline: discard the paired private body. If another input is outstanding, drain its observation too, accepting a full update if available. Otherwise request the latest outstanding observation with `[]` once instead of input. The worker returns the same tick and private suffix with a full baseline. No command is replayed or queued for repair. A second repair request for that frame, a malformed frame or a broken TLS stream requires reconnect. This is application-level recovery, not datagram transport.
- The server encodes the public portion once per distinct visibility mask per publishing tick and adds a private portion per ready connection. The worker sends both length-prefixed bodies together to avoid tiny TLS writes. The reconstructed bodies together are limited to 2 MiB plus one wire tag; an oversized observation stops hosting. The decoded public body starts with a big-endian u32 car count and 69 bytes per car (16 finite big-endian f32 values, u32 color and one traffic flag), followed by public JSON. The car record preserves position, yaw, speed, pitch, roll, lateral velocity, yaw rate, steering, vertical velocity, spin and four suspension values. The private body is JSON. Hello and input frames are capped at 2 KiB.
- At 1–16, 17–48 and 49+ connected clients, the host targets at most 30, 15 and 10 updates/s respectively. The worker still exchanges one command for one observation. Previously a slow reply blocked the next input for a full round trip. Now, if no plaintext arrives within one estimated publication interval (using saved seat count) plus 5 ms, the client sends one more batch. The window stays bounded at two, with one command at a time entering the authority. This overlaps RTT, not host processing; TCP stalls can still delay both batches. A second batch waiting in the transport is not timed by the host until read and validated. Join blocks; the UI then polls the latest decoded frame. The client coalesces held controls, including `handbrake`, and queues up to eight actions per seat. X replaces that seat’s unsent queue, not commands already on the wire. Held controls expire after 250 ms without refresh. The host times this from receipt of a validated input batch, not the tick that processes it. If a host stall leaves a whole batch stale, the client still gets a reply but its actions and held controls do not run. Brief taps can be superseded, and overload or expiry can drop actions. Solo fast-forward is ignored.
- `look_yaw` is a one-shot radian delta, not a turn rate. The client sums pending deltas per seat modulo a full turn, sends them in [−π, π] and clears them. The server rejects non-finite or out-of-range values and applies each accepted delta once. For players outside cars the client previews pending and in-flight yaw on the latest authoritative pose; the ordered reply retires only the corresponding batch’s turns (both batches on a two-frame repair). A preview can reuse the same simulation tick. Disconnects do not replay pending input. Vehicle motion, movement and interactions remain authoritative; there is no vehicle prediction.
- Between replies, the remote display blends other walkers and cars over one observed tick interval (up to six ticks), without extrapolation. Both local seats, their cars, train and ferry supports, handoffs, visibility changes, jumps and large discontinuities use the latest state. Bus tickets are private, so when buses carry riders, non-stepping poses also snap. Render samples may repeat a tick and never become a network baseline or host input.
- Allow for up to `GTT_MAX_PLAYERS + 4` socket threads, plus file descriptors and network bandwidth. Five-second socket inactivity timeouts are not absolute session deadlines. Keep the firewall restriction: shared-token members can exhaust saved seats, and slow connections can occupy workers.

## Checks and limits of the measurement

Run the focused release checks, including the opt-in 100-client load test, with enough descriptors and threads:

```sh
cargo test --release --locked --offline --no-default-features -- net:: store:: --include-ignored --test-threads=1 --nocapture
```

- `missed_delivery_windows_over_wire` checks competing deliveries and retries on the last payable tick, at closing and on the next opening for market setup, noon parcels and night food. Exact tick checks use framed owner and observer snapshots. The six missed cases also reload the checkpoint, reconnect over pinned TLS and retry: both seats must return the cargo unpaid.
- `reconnect_split_during_two_moving_services` runs two split connections during a street closure. One pair rides a bus and ferry while the other queues and earns the stall reward. Both see the closure countdown, loads and shared receipt, but not the other pair’s private queue ticket, bus ticket or payout. **Ferry occupancy is public** (`service/ferry/…`). The test replaces both live connections, checks the prior clients disconnect and verifies both mappings in the stopped host’s save. `hundred_mixed_reconnect` adds 98 single-seat TLS clients (102 actors total); each must observe its own authoritative turn between replacements, the shared closure and stall receipt, and no private payout or tickets. This tests concurrent input, not 100 full journeys.
- `v5_workshop_and_receipts_survive_upgrade_and_restore` uses synthetic JSON based on revision `5cae2a6`, not a collected historic save. It checks a retained stop, construction stage, incident and receipts through upgrade and backup/restore, then retries a paid task. Save validation rejects non-finite jump and drift state before JSON can turn it into `null`.

### Impaired clients and sustained authority

`net::client::second_split_batch_precedes_first_reply_over_tls` withholds the first command reply until a second split input arrives. `net::client::pipelined_repair_drains_old_suffix_and_retires_split_turns_in_order` checks two outstanding turns and a missing delta chain. The scripted impairment harness below deliberately serializes exchanges to isolate decoded loss; its historical numbers do not measure the new window.

`net::recovery::impaired_ridge_late_join_reconnect_and_restart` uses two independent pinned `Remote` connections, not the solo client. It checks the same departure and cabin-relative pose at different ticks, a camera turn confirmed by the other socket, an owner-only balance and shared stall receipt through SQLite, disconnect aboard, rejoin and graceful host restart. After the initial baseline, the test exchange adds 50/100/65/85 ms each way in a repeating cycle (100–200 ms **injected** RTT plus scheduling, host and publication waits). It holds reply 2 until after 3, duplicates 3 and drops 4 along with the public baseline. A subsequent delta triggers a full repair. The mailbox rejects stale ticks even after polling; 5 repairs the gap without replaying an action. On ordinary ordered TLS an unexpected non-increasing reply ends the session. This is decoded observation loss, not TCP packet loss; commands still travel reliably and discarded frames still cost bytes. No network configuration changes or external targets.

```sh
GTT_TEST_SEATS=4 cargo test --release --locked --offline --no-default-features net::sustained::sustained_tls -- --ignored --exact --nocapture
```

Choose 4 (default), 16, 32, 64 or 100. Run serially. Each population runs four 60-second samples after admission, one real TLS client per seat. Compare a rainy night at Salt Exchange with one platform witness and widely spread drivers, moving lanes seeded at 27 m/s. Everyone turns, one driver applies throttle. This changes physics **and** spacing, not just interest distance. The host retains up to three ticks of scheduling debt to recover from transient stalls without skipping rules or changing the timestep. The test fails below 29.9 Hz or at work p95 ≥22 ms or p99 ≥33 ms. Work includes simulation, saves and snapshot preparation, not sleep, socket threads or presentation.

Read `misses` as the sum of two disjoint counts. `work_alone_misses` counts ticks whose work exceeded one tick even without a late start. `lateness_only_misses` counts ticks whose work fit but whose start delay pushed completion past the deadline. A delayed start can reflect an earlier overrun or a late wake-up. Neither count changes the qualification thresholds. The five `work_tail` lines rank ticks by work duration, not by start delay. Each zero-based `sample_index` refers to the measured window; simulation, driver and checkpoint details on that line all belong to that tick. Do not add nested durations or subtract independently ranked percentiles.

`miss_overlap` covers the entire measured window, not just the five slowest ticks. For each miss class it counts ticks with checkpoints and how many would meet the deadline after subtracting checkpoint wall while keeping the recorded start delay. For work-alone misses it also counts work that would fit ignoring start delay, and separately counts driver scope wall strictly over one tick, with or without a checkpoint. These counts can overlap. Subtraction is arithmetic, not evidence of causation or a new gate.

### macOS host scheduling

On macOS the host runs the same fixed-step loop on a dedicated thread and waits for it to finish. The thread requests user-initiated scheduling; connection workers request default scheduling before TLS work. These are best-effort hints, not real-time guarantees. The calling thread keeps its own scheduling policy. Other platforms run the loop directly.

In a 100-seat release headless loopback comparison on a heavily loaded 10-logical-CPU Mac, `970bd55` and the scheduling change (`cbca25d` before rebase) ran in ABBA then BAAB order at nice 15. Each run included all four 60-second scenarios above. All four candidate runs passed, versus zero of four baseline runs. Across equal observation windows, deadline misses fell from 2,190 to 58. The candidate's lowest rate was 29.983 Hz and worst work p99 was 23.222 ms. Minimum client frame counts did not improve in every case. The test already launched its baseline host on a separate thread, and client and host shared one machine. These numbers do not establish standalone server capacity, WAN latency or display cadence. The default remains 16 seats.

### Historical measurements

Historical measurements below predate v9 deltas and live moderation. Apple M4, macOS arm64, release headless tests on a shared machine. Cells are **Hz · p95/p99 ms**, one run each; bold misses a gate.

| Seats | Platform impaired | Dispersed impaired | Platform clean | Dispersed clean |
|---:|---:|---:|---:|---:|
|4|29.998 · 1.82/3.64|29.996 · 2.80/14.18|29.995 · 1.97/5.20|29.996 · 2.73/9.84|
|16|29.999 · 1.88/3.67|29.996 · 5.87/10.96|29.994 · 2.64/6.38|29.995 · 6.47/18.64|
|32|29.962 · 1.83/2.50|29.995 · 8.69/13.32|29.993 · 3.18/7.95|29.996 · 8.89/18.95|
|64|29.991 · 3.29/7.36|29.993 · 16.52/25.34|29.998 · 4.57/5.90|**29.780 · 26.06/53.62**|
|100|29.999 · 4.28/10.96|**21.248 · 93.05/122.20**|29.997 · 5.53/7.43|**29.848 · 22.49/37.06**|

Keep the default 16-seat cap unless retested. 32 was the largest passing all four; platform alone passed 100. At 100 dispersed impaired, simulation alone reached 118.99 ms p99 with 998 late completions; do not infer causality from link labels. Even the passing 32 platform impaired run saw a 179.76 ms save. The test prints maximum start lateness, deadline misses, slowest save, simulation p99, minimum observed frames and average encrypted socket bytes per player (up/down). Four impaired platform clients each saw at least 165 frames and averaged 50,084/3,653,302 bytes versus ≥1,797 and 273,486/19,944,804 clean. `/usr/bin/time -l` on the four-seat test binary reported 38,371,328 B peak RSS for host, clients and harness combined. No chunk/path-query or physics substep counters are exposed here; this does not measure rendering, streaming stalls or a WAN.

### Dispersed driving follow-up

The matrix above predates this optimization. In a two-second macOS `sample` of the 100-seat simulation, 1,077 of 1,466 samples hit `world::solid` under the vehicle step, mostly street geometry and road searches. With ≥12 drivers and multiple cores, up to six scoped workers now compute tyre and wall substeps. The authority still resolves service and fleet contacts in order, discarding affected predictions and continuing serially from the impact. Traffic decisions remain serial. Dense collisions can waste work.

```sh
cargo test --release --locked --offline --no-default-features net::sustained::dispersed_ -- --ignored --nocapture --test-threads=1
```

On a shared Apple M4, 300 fixed-input ticks with 100 dispersed seats (no sockets or saves) took **5.419 → 1.210 s** summed simulation time, p95 **18.97 → 4.47 ms**, p99 **21.31 → 6.17 ms**, with identical final hash `9c3e3e24cddd8389` (baseline `d5789e6` plus timing harness). One post-change 60-second impaired TLS run at 100 dispersed seats passed: **29.998 Hz**, work p95/p99 **6.42/9.24 ms**, simulation p99 **7.11 ms**, one missed deadline, slowest of 12 saves **15.52 ms**, minimum 150 frames/client. This is not a paired TLS comparison or a rerun of the full matrix; retain the default cap.

### Measured loopback traffic

One macOS arm64 release run, 100 one-seat TLS clients joining in groups of eight and turning in place. Each client observed 48–50 full-population frames in 5.025 seconds after admission.

| Client socket counters | Client → host | Host → client |
| --- | ---: | ---: |
| Through last admission, including earlier clients’ updates | 201,188 B | 17,915,408 B |
| Timed interval | 744,800 B | 106,219,360 B |
| Timed aggregate rate | 0.148 MB/s | 21.140 MB/s |
| Cumulative through end of sample | 945,988 B | 124,134,768 B |

Test-only counters sum successful socket reads and writes below TLS, including handshakes, framing and encrypted records, not TCP/IP headers, retransmissions, shutdown or the separate stalled socket. Sampling across concurrent clients is not atomic. The final seat-0 snapshot alone was 21,211 public + 455 private bytes before framing; the rates above are measured, not extrapolated from it.

Running the release test executable directly under macOS `/usr/bin/time -l` with `--exact net::tests::hundred_loopback --ignored --nocapture` reported 59,457,536 bytes maximum RSS versus 28,721,152 for `--exact net::tests::concurrent_join_and_stop --nocapture` (four clients, one-second sample). These are whole-process peaks including host, clients and test harness, not server-only memory or a historical comparison. Short loopback runs do not establish sustainable capacity, WAN behavior or terminal delivery performance.
