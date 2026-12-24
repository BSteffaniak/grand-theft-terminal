# Native window

```sh
cargo run --release --features native -- play --native
```

The optional window uses winit for local events and BTerm's native renderer for the same BMUX presentation as the terminal client. It does not require a BTerm terminal, send terminal escape sequences, or grant capture to remote output.

- Left-click in the focused window to request OS pointer lock. The cursor disappears only after the OS accepts. Move to look; scroll to zoom.
- Press **Esc** to release. When unlocked, Esc goes to the normal UI. Losing focus, hiding the window, suspending or exiting also releases the pointer. Returning requires another click.
- If the backend rejects `Locked`, the cursor stays visible and keyboard controls remain available. There is no confinement or cursor-warp fallback. Motion uses winit's relative device units, not absolute screen coordinates; sensitivity can vary by device and platform.

For a manual check, move continuously past what would be the screen edge, switch applications, return without clicking, then click again and test Esc. Confirm the system cursor is visible and free after closing while captured.

## Solo fast-forward

A phone wait advances the same simulation as ordinary play, in batches of at most 64 steps. Each batch targets 3 ms, but a single step can take longer. The window can process events between batches. The city stays at the previous completed state until the wait finishes; the painter then discards any stale frame and requests a fresh one. Closing the window finishes an accepted wait before saving, so shutdown can take longer than usual.

To check this manually, start a one-hour wait, resize the window, switch away and return. Check that the new time does not jump back after the first updated frame. Repeat in a disposable world, close during the wait and reopen to check that the full wait was saved.

## Measuring native presentation

Run `GTT_PERF=1 cargo run --release --locked --features native -- play --native` and exit normally. The `native_ui_wall` line reports count, mean and maximum time in microseconds for renderer initialization, resizing, scale changes, fresh presentations and exposure redraws. Operations with no samples are omitted. Presentation times include failed attempts and retries, not just successful frames. They measure how long the event loop spent in the call, not when pixels reached the screen. The CPU painter can work on the next frame during presentation, so do not add these durations to paint time.

The same line breaks down CPU wall time within fresh and exposure attempts: `surface_acquire_us` for acquiring the surface texture, `previous_submission_wait_us` for waiting on the **previous** submission, `gpu_encode_submit_us` for encoding and submitting the current frame, and `gpu_validation_us` for resolving its validation scope. These are not GPU execution times. Only nonzero nanosecond samples count, so a failed acquisition can contribute without counting later phases, and sub-microsecond values can display as zero.

## Two local keyboards (backend dependent)

Run `cargo run --release --locked --features native -- play --native --split`.
Start with [shared controls](src/client/CONTROLS.md). With the window focused,
tap **F9** on seat one's keyboard, then **F9** on seat two's. Check the window
title: only **paired keyboards** means the switch succeeded. If nothing happens
or the title still says shared, keep using shared controls. Pairing requires
winit raw key events with two distinct device IDs and reliable key releases;
some backends merge keyboards or don't send raw keys. This isn't gamepad
support, identification of physical hardware, or a guarantee of rollover.

- Paired: both keyboards use solo keys (US physical positions), including
  arrows for looking, Tab for phone and Esc for back. Shift is per keyboard.
  `GTT_KEYS` remaps the first and `GTT_KEYS2` independently remaps the second,
  e.g. `GTT_KEYS2='e=f,tab=enter'`. Shared mode uses only `GTT_KEYS`.
  The single mouse stays with seat one. Ctrl+C exits.
- **F8** returns to shared controls or cancels setup. A reported removal of a
  claimed device also resets pairing. If unplugging doesn't notify the game,
  use F8. Switching clears queued and held input; losing focus clears input
  and cancels incomplete pairing. Assignments aren't saved.
- Check with both holding W, only one using Shift. Release W on one keyboard,
  open its map, then close it. The other should keep walking. Try F8 and verify
  arrows move seat two again.
