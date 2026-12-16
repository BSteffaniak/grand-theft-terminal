# Mouse look

In the terminal, press **5** (first local seat) or **0** (second) in the street view. The pointer belongs to that seat, even over the other viewport. Press the same key or that seat's back key (**Esc** / **Delete**) to release; press the other seat's key to transfer. Cancel any pending traffic confirmation first. Opening the owner's map/phone, enabling calm view, losing focus, changing terminal size or exiting also releases. Turn calm off before capturing. Release clears accumulated motion and recenters the camera, not the character. See [controls and remapping](CONTROLS.md).

- Move or drag to look. On foot **A/D** strafe and **Q/R** turn; seat two uses left/right to strafe and brackets to turn. The mouse turns your character, not just the picture.
- In CELL, PIXEL and REL, capture overrides the owner's walking swap (**4** / **9**); release restores that preference. When switching capture, press turn, strafe or look keys again. Held forward/back and jump or handbrake carry through a handoff.
- On foot, tap **Space** or seat two's **backslash** to jump. Hold forward and jump to pull onto a reachable ledge. Use the keyboard for lift controls too: **L** / **;** selects a floor inside, **E** / **Enter** submits. The wheel only zooms.
- In a car the mouse looks around without steering; A/D or left/right steer regardless of capture or walking swap. Hold the jump key for handbrake. Terminals without release events use a short hold timeout.
- Wheel up zooms in, down zooms out. The HUD reports the active mode and reciprocal camera distance scale. **Z** or **-** toggles optional CELL edge turning on foot (outermost terminal columns; move away to stop). It is off by default.

In the [native window](../../NATIVE.md), click to request pointer lock for seat 1 and press **Esc** to release. Terminal negotiation and the **5** / **0** transfer keys don't apply there.

## Terminal protocol

`CSI` means the two bytes `ESC [`; spaces separating fields below are notation, not bytes. Capture starts with `CSI ?1003h` (any motion) and `CSI ?1006h` (SGR). Standard `CSI <Cb;X;YM` / `m` uses 1-based absolute positions. Cb 35 is motion, 32–34 drag, 64/65 wheel up/down, with modifier bits ignored. The first position establishes the origin, not a turn.

On macOS and Linux GTT sends `CSI ?20299$p` then `CSI ?1016$p`. These are DECRQM probes. Only the supported/reset DECRPM replies below enable extensions; no reply, unknown status or unsupported mode leaves CELL working without waiting.

| HUD | Reply | Set | Reset | Motion |
| --- | --- | --- | --- | --- |
| PIXEL | `CSI ?1016;2$y` | `CSI ?1016h` | `CSI ?1016l` | Same SGR, absolute pixel positions |
| REL | `CSI ?20299;2$y` | `CSI ?20299h` | `CSI ?20299l` | `CSI <128;dx;dyM` signed decimal pixel deltas, including zero |

REL takes precedence and resets PIXEL if necessary. In REL ordinary motion is ignored, but wheel events still work. Positive dx turns right; positive dy looks down. At 1×, sensitivity is 0.004 radians/pixel or 0.035/0.070 radians per column/row. Pitch is bounded to ±1.25 radians. Yaw is accumulated and consumed once per simulation tick, capped at ±π. Vehicle look stays local. Release resets 20299, 1016, 1006, 1015, 1003, 1002 and 1000. The terminal guard also restores keyboard, screen and cursor state on normal exit.

The local adapter frames CSI before BMUX keyboard decoding because the ordinary unsigned SGR path cannot preserve signed Cb=128 reports. Other targets use BMUX events with CELL only. Absolute motion stops at terminal boundaries; only a terminal implementing 20299 can supply unbounded relative motion. A multiplexer may filter probes or reports. No OS pointer lock or separate hardware devices are assumed.

Run `cargo test --locked --offline client` for fragmented input, negotiation, release, zoom, movement and split-seat tests.
