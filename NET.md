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

## Capacity, saving and shutdown

Set `GTT_MAX_PLAYERS` on the server before launch (default **16**, valid **1–128**). For example, `GTT_MAX_PLAYERS=32 cargo run --release --no-default-features -- server 127.0.0.1:4410 --world .gtt/server`. This caps **saved actors**, not sockets. Disconnected actors retain their slots and continue with neutral controls. Split admission needs two free slots. A full world still accepts returning owners. Startup fails if the cap is below the saved player count; raising it does not require a migration. This is a resource limit, not a tested service guarantee.

To stop, create an empty `STOP` file in the active world directory:

```sh
touch .gtt/server/STOP
```

The host checks between ticks, closes admission and sockets, joins workers, checkpoints the last completed tick, then removes the request. Wait for successful process exit before backup or restart. A stale request also stops the next launch. Check errors before removing a leftover request; failed final saves leave it in place. In-flight commands need not have been applied. Killing the process or sending Ctrl-C bypasses this path.

The simulation targets 30 Hz even when empty. New seats and any tick that changes a cash balance require a successful checkpoint **before** publishing that tick; a save error stops hosting. Otherwise the host saves about every five seconds. An abrupt stop can roll back intervening non-cash changes. Synchronous saves and encoding can stall simulation.

## Upgrading a world to checkpoint v6

Stop the old host first. Use `gtt backup before-interiors.gtt --world .gtt/server` with a fresh filename and keep the old binary. Test with `gtt restore before-interiors.gtt --world .gtt/restored` before upgrading the live directory. Restore writes v6 and leaves its input file alone. For rollback use the old binary and the original backup in a separate directory; restore the matching TLS files separately.

Reading v1–v5 does not rewrite the database. The first successful replacement archives the original checkpoint bytes in `world.sqlite3` (`gtt_before_migration`, one row per old version) in the same transaction. Backups taken before replacement still contain the old bytes, not the archive table. Unknown versions are refused.

Migration retains balances, fleet indices, ownership, job progress, seat verifiers and existing change keys. Historic stops including the opening apartment keep their supported coordinates. Walkers, homes and goals use the saved tick to check stairs, lifts, roofs and floors. A blocked anchor can move to a clear same-level lobby, otherwise to nearby open ground or finally the starting apartment. Old saves have coordinates, not stable parcel IDs: removed rooms cannot be reconstructed, and keys for retired addresses may be inactive. Cars blocked by new sites are moved with their drivers; train riders stay attached. The earlier v1 terrain/train conversion and v2–v3 traffic reseeding still apply.

## What crosses the connection

Protocol v8 rejects mismatched versions before seat admission. Public poses now include the gait blend and travel heading alongside stride phase so observers can reconstruct the same walk, run and stop transitions. Upgrade both ends together; keep existing TLS pins, identities and saved seat mappings. The shared portion contains the tick, PvP flag, cars, service state, room lights, bakery stock and each actor's indexed pose, car and train. Everyone can track those public movements. Only the owning connection receives its seat IDs, complete player records and corresponding `jobs:` and `places:` entries. A split client sees **both** of its seats. Other actors' private fields are default placeholders on the receiving client. Unknown change keys and reconnect verifiers are not sent. This is not location privacy, and the operator can inspect the save.

- The server encodes the public portion once per publishing tick and adds a private portion per ready connection. The two bodies together are limited to 2 MiB; an oversized observation stops hosting. The public body starts with a big-endian u32 car count and 69 bytes per car (16 finite big-endian f32 values, u32 color and one traffic flag), followed by public JSON. The car record preserves position, yaw, speed, pitch, roll, lateral velocity, yaw rate, steering, vertical velocity, spin and four suspension values. The private body is JSON. Hello and input frames are capped at 2 KiB.
- At 1–16, 17–48 and 49+ connected clients, the host targets at most 30, 15 and 10 updates/s respectively. Each worker exchanges one command batch for one observation. A slow peer cannot build a snapshot queue; RTT also limits control updates. Join blocks; the UI then polls the latest decoded frame. The client coalesces held controls, including `handbrake`, and queues up to eight actions per seat. Held controls expire after 250 ms without refresh. Brief taps can be superseded, and overload or expiry can drop actions. Solo fast-forward is ignored.
- `look_yaw` is a one-shot radian delta, not a turn rate. The client sums pending deltas per seat modulo a full turn, sends them in [−π, π] and clears them. The server rejects non-finite or out-of-range values and applies each accepted delta once. For players outside cars the client previews pending and in-flight yaw on the latest authoritative pose; the ordered reply retires the in-flight delta. A preview can reuse the same simulation tick. Disconnects do not replay pending input. Vehicle motion, movement and interactions remain authoritative; there is no vehicle prediction, interpolation, interest filtering or snapshot delta compression.
- Allow for up to `GTT_MAX_PLAYERS + 4` socket threads, plus file descriptors and network bandwidth. Five-second socket inactivity timeouts are not absolute session deadlines. Keep the firewall restriction: shared-token members can exhaust saved seats, and slow connections can occupy workers.

## Checks and limits of the measurement

`cargo test --offline net` exercises yaw accumulation and one-shot delivery, handbrake expiry, car round trips, malformed frames, wire privacy, bounds, TLS rejection, reconnect/restart, a purchase read back from disk, concurrent admission and stop with a stalled handshake. The larger test is opt-in:

```sh
cargo test --offline --release --no-default-features net::tests::hundred_loopback -- --ignored --nocapture
```

One macOS arm64 release run used 100 simultaneous one-seat TLS clients on loopback, joining in groups of eight and turning in place. In 5.02 seconds after admission each client observed 49–50 full-population frames, from first observed tick 45 to final tick 192. The v3 final seat-0 sample was 15,128 public + 281 private bytes, excluding framing/TLS (full saved Game JSON: 74,390 bytes). At that sample size, 100 clients × 10 updates/s would require roughly **15.4 MB/s outbound** before overhead. That is an estimate, not measured throughput. This short same-machine run does not establish sustainable capacity, tick tails, performance at 128, WAN behavior, large-world costs or performance under frequent purchases.
