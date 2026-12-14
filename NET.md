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

## Limits

- Target 30 Hz, even when empty. Disconnected actors stay in the world with neutral commands. Checkpoints on new allocations and about every five seconds; stopping the process can lose recent changes. Saves and snapshot encoding run on the tick thread, so slow storage or large worlds can delay ticks.
- Protocol v1: TCP/TLS request/response, one or two seats per connection, 16 total saved player slots (including disconnected actors), at most 20 socket workers. These are safety caps, not benchmarked capacity. Socket inactivity timeouts are five seconds, not absolute session deadlines. Use a firewall: shared-token members can fill all seats and slow peers can occupy worker slots.
- Length-prefixed JSON: 2 KiB for hello/commands, 2 MiB for a full snapshot. An oversized world stops hosting when a snapshot is needed. All connected friends can see all replicated game state, including other players' messages and balances. No per-seat privacy, moderation, content negotiation, deltas, prediction or interpolation.
- Join blocks for TLS and initial state. Thereafter the UI polls a latest-frame slot; a worker exchanges at most one command batch per server tick, limited by round-trip time. Eight pending samples and eight queued actions per seat; overload can drop input. Actions apply once, movement expires after 250 ms without refresh, and solo fast-forward is ignored. High latency can make movement uneven.

Run `cargo test net::` and `cargo test --no-default-features net::` for bounds and ephemeral-port TLS loopback tests (wrong pin/token, split and solo clients, identity takeover, saved world restart).
