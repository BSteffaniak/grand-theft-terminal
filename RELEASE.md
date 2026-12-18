# GTT local release runbook

**Private candidate only.** Use matching client and server builds on a trusted LAN or VPN. Do not publish or expose the host to the Internet.

Already extracted the archive? Start at [Private start and join](#private-start-and-join). This package runs on the build platform and includes the terminal client and dedicated server, not `--native`. Use a true-color terminal, preferably 120×40 or larger. The Cargo and `./verify` examples in the guides are for source checkouts.

## Package and check (Z2)

From a clean GTT Git checkout with a clean `../bmux` Git checkout, Python ≥3.12, Rust and cached locked dependencies, run in a POSIX shell:

```sh
unset CARGO_BUILD_TARGET
export CARGO_TARGET_DIR="$PWD/target/package"
python3 scripts/package.py
python3 scripts/check-release.py "$CARGO_TARGET_DIR/dist/gtt.tar.gz"
```

Packaging runs `cargo build --release --locked --offline` separately for the default client and `--no-default-features` server. Keep `dist/gtt.tar.gz` and `dist/gtt.tar.gz.sha256` together under `$CARGO_TARGET_DIR`. The checker verifies the sidecar, installs into a fresh temporary directory and exercises private defaults and backup/restore. Stop on failure. The checksum detects corruption, not an untrusted publisher.

Use a dedicated target directory with no concurrent builds. The archive fixes paths, order, permissions, owners and timestamps. Run packaging twice and compare printed SHA-256 values with identical sources, host, toolchain, SDK, Python/zlib, flags and paths; this is not a cross-host reproducibility claim. Record both revisions from `BUILD.txt`, the digest and checker output. The checker uses a disposable home, 120×40 pseudo-terminal, ephemeral loopback ports and the checkout’s seven frozen v1–v6 fixtures. It checks installed guide links, runs `verify-world` on both binaries and exercises split save/reopen, TLS admission, locked split rejoin, STOP, byte-exact current restore and rejection of damaged or unknown formats. It checks historical progress, seat ownership, Jade and ferry tickets, and early v6 rail transfer repairs on restore and their persistence through a paused v7 host restart. It does not run an old binary or play through a journey.

Extract into a **new** directory. Keep writable state outside the installation:

```sh
mkdir "$HOME/gtt-candidate" && tar -xzf "$CARGO_TARGET_DIR/dist/gtt.tar.gz" -C "$HOME/gtt-candidate"
```

Expect `gtt/` containing `bin/gtt`, `bin/gtt-server`, `BUILD.txt`, `README.md`, `NET.md` and `RELEASE.md`, plus the linked guides (including `INTERIORS.md` and `src/client/` controls) and `data/landmark-sites.in` for reference. World data is compiled in; editing the survey will not change the city. Check `BUILD.txt` against the intended revision.

## Private start and join

In each terminal set `bin="$HOME/gtt-candidate/gtt/bin"` and `umask 077`. Use a private working directory outside the installation and one writer per world.

For offline play run `"$bin/gtt" play --world local --split` (omit `--split` for solo). Use Ctrl+C in the client to exit normally, then back up `local` as below. For a first trip, follow the cue to the east lift. Use **E** to call, then **E** to board. Tap **L** once for F1, **E** to submit, then **E** at the open doors on F1 to leave. Seat two uses **Enter** and **;** for **E** and **L**. See [interior walks](INTERIORS.md) and [controls](src/client/CONTROLS.md).

For network play only, export the same strong random `GTT_TOKEN` from a secret manager on host and clients (generate once with `openssl rand -hex 32`). Never pass it as an argument. Never use Ctrl+C for server shutdown.

```sh
# Host: loopback trial, PvP off, simulation runs even when empty
"$bin/gtt-server" server 127.0.0.1:4410 --world world
```

For remote play substitute the host's private address on both ends and restrict TCP 4410 to invited peers. First start creates `world/server.der` and `world/server.key`. Send **only the certificate** over an authenticated channel to each client as `server.der` in its working directory.

```sh
# Client: omit --split for one seat
export GTT_CERT="$PWD/server.der" GTT_ID="$PWD/pair.id"
"$bin/gtt" join 127.0.0.1:4410 --split
```

Use a separate private ID file per client. Rejoin manually with the same ID, pin, token and seat count. After enrollment, `touch world/LOCK` on the host blocks new identities; the token alone does not lock the roster. See `NET.md` for bans and key rotation.

## Stop, back up and restore

From another terminal in the host working directory, `touch world/STOP`. Wait for successful server exit and removal of `STOP` before continuing. Investigate a leftover request; it can stop the next launch. Ctrl-C or killing the process bypasses the final checkpoint.

```sh
# Use a fresh backup name and unused destination each time
"$bin/gtt" backup before.gtt --world world
"$bin/gtt" restore before.gtt --world restored
```

For a local world, substitute `local` for `world` and reopen with `"$bin/gtt" play --world restored --split` (omit `--split` for solo). No TLS or roster files are needed.

For a hosted world, the backup includes saved seat verifiers, not credentials or policy files. Securely retain and copy the matching `server.der`, `server.key` and any `LOCK` and `DENY` into `restored/` before starting it. Review denied seat numbers. Keep the token and client ID files separately. Repeat startup with `--world restored`; verify returning seats, location and balances, then stop using `restored/STOP`.

## Upgrade and rollback

Stop and back up **with the old build**. Retain that package, original world, backup and matching secrets unchanged. Install the candidate alongside it. Use the candidate to restore into a fresh directory as above; supported v1–v6 checkpoints migrate to v7 on restore. Current v7 restore preserves the checkpoint bytes. On an in-place upgrade, loading does not rewrite the database; the first successful save archives the old checkpoint in `gtt_before_migration`. Verify balances, ownership, riders, investments and job progress. Check vehicles, homes and service targets around Sunhaven, Redstone and the ten towns: the new survey can move stranded actors and assets to safe support. Older Jade and rail transfer assignments are repaired during migration. See [network and rollback guidance](NET.md). Reject unknown formats. Network protocol **v9** requires matching peers. Test privately before switching all clients and the host together.

To roll back, stop the candidate, use the **old** package to restore the untouched pre-upgrade backup to another fresh directory, reinstate matching keys and policy, then restart with old clients and verify seats and state. Never point old binaries at migrated data. Changes since the backup will be lost.

## Capacity and outstanding gates

Keep `GTT_MAX_PLAYERS` at **16** by default (range 1–128). It counts saved actors, not connections. Disconnects do not free slots; new split pairs need two. A cap below the saved count prevents startup.

Historical M4 headless TLS results from `NET.md`, not candidate guarantees:

| Seats | Platform, clean/impaired | Dispersed, clean/impaired |
|---|---|---|
| 4, 16, 32 | pass/pass | pass/pass |
| 64 | pass/pass | fail/pass |
| 100 | pass/pass | fail/fail |

One later 100-seat impaired dispersed pass did not repeat the matrix. These tests do not establish WAN or terminal performance.

- **Z2:** Record clean-install, private-default, graceful-stop and restore evidence for this archive.
- **Z4:** After Z1–Z3, independently repeat installation, upgrade and migration rollback. Take two local seats plus a remote player on a trip; check independent controls, menus, disconnect/rejoin and real server restore.
- **G7:** Require prior gates, independent verification, exact build revisions and checksum, current capacity evidence, known limits and demonstrated rollback. Confirm distribution rights before any publication. Packaging alone clears no gate.
