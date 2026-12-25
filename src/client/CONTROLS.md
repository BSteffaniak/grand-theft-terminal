# Local controls

Use **Tab** (seat 2: **Backspace**) for the live key list. Move forward/back to scroll it. **M** / **.** opens the map. Panels consume only their seat's movement; the world keeps running. **Esc** backs out for seat 1, **Delete** for seat 2. They cancel pending confirmation, close that seat's panel or release its pointer. Esc on an idle solo street quits. Use **Ctrl+C** to quit either layout. **X** / **N** cancels a job, not a panel.

## Solo phone waits

During a local solo wait, the terminal checks for input between batches of up to 64 simulation steps. Each batch targets 3 ms, but one step can take longer. The display stays on the last completed city state. Movement and actions entered during the wait apply after it finishes, not during the skipped time.

Quitting stops new frames. The game finishes an accepted wait before saving, so closing during a long wait can take longer than usual.

## Terminal presentation

Experimental: `GTT_PREPARE=1` with solo `GTT_PRESENT_HZ=60` or `120` allows one disposable preview to paint while the previous frame is being written. The terminal still computes damage only after a successful flush. Endpoint paints wait for output ownership. Traces include `prepared_us` for paint completion and `discarded=true` for consumed publications with no displayed frame. Use `scripts/perf_pty.py --prepare` to measure this path.

With tracing enabled, the `GTT_TRACE producer` summary covers the **whole run**, including warmup, even when individual tick records have rolled off. It counts prepared grids and the subset discarded before an output attempt. Failed writes count as attempts, not discarded work. This summary has no presentation ordinal. Compare paint CPU (when available) separately from wall time spent preparing a grid or waiting for terminal output.

`GTT_TRACE=1` also emits one `GTT_TRACE terrain` summary (`gtt_terrain` in PTY run.json) before any producer summary. It covers the whole run, including warmup, discarded grids and ticks no longer retained, without a receipt or presentation ordinal. `workers` counts successful thread starts, not the requested cap. For near tiles and far sides separately, `submitted` counts accepted jobs, `rejected` failed queue sends, and `canceled` expired tickets skipped before starting. `start_delay_us` sums wall time from submission attempt to build start over `started`; `build_us` sums mesh generation wall time over `built`. `published` counts successful slot writes, not consumption. Workers can overlap; these sums are not frame latency. Reporting samples counters without waiting for queued or in-flight work.

With `GTT_TRACE=1`, add `GTT_TRACE_FAR=1` (PTY: `--trace-far` sets both) for the first 1,024 horizon send attempts. `GTT_TRACE far` rows precede terrain totals; `far_summary omitted` counts later attempts (`gtt_far.tickets` and `gtt_far.omitted` in run.json). Each retry gets a new ticket. `x,z` are signed 40 m tile coordinates, `side` is 0–3, and `predicted` describes the submission path, not the survey's later selection. `admitted=false` means the send failed. No ticket is created for synchronous work without a submission.

Ticket timestamps use the terminal trace clock in microseconds. Compare `submit_us` (just before send), worker `start_us`, and `published_us` (observed after slot write) with presenter `consumed_us` or `fallback_us` (local build start; `fallback_wall_us` is its duration). `ready_unconsumed=false` means pending at the existing miss sample. A queued miss can later show `canceled_us` when a worker skips the expired ticket; an in-flight miss can still publish. Publication logging can lag consumption. Missing stamps mean unobserved at report time, not zero or proof of cancellation. Rows include discarded work and are not additional frames.

Set `GTT_PRESENT_HZ=60` or `GTT_PRESENT_HZ=120` before launching to interpolate live street views between completed snapshots. In solo Photo mode, moving the camera interpolates only its controls over the frozen shot. Split views require both seats in live street views. Panels, calm mode and replay disable interpolation. Only completed endpoints enter camera and replay history. Unset, `30`, and other values keep the original 30 Hz path. Input and simulation still run at 30 Hz. This trades up to about one tick of pose latency for smoother motion. Slow output skips display slots; cuts, missing ticks and time jumps snap to the newest snapshot. The rate is a target, not a guarantee. `GTT_PERF=1` counts all successful draws; `GTT_TRACE=1` records every draw for the last 2048 local ticks after terminal restoration. `presentation` is the zero-based draw ordinal from launch. `interpolation_delay_us` is nominal pose lag behind the target tick (zero on endpoints and cuts), separate from measured sample-to-completion time.

Paced `GTT_TRACE terminal` draw attempts (including cuts and endpoints) add three fields together. `slot_deadline_us` is the deadline passed to the mailbox, `slot_wake_us` is sampled immediately on return, and `slot_rebased=1` means the **next** deadline was anchored to that wake (at least half a period late); `0` keeps the schedule. Both timestamps share the `render_us` epoch. `render_us` remains render start, after resampling and any prepared endpoint reservation. Unpaced draws, discard-only rows and older traces omit the group.

## Movement and traversal

Defaults assume a shared keyboard. In solo, ← / → turn your character on foot but only pan the camera in a car. ↑ / ↓ tilt the camera outside calm mode. In split, arrows control seat 2 instead. **V** / **,** switches between first-person and follow views.

| Action | Seat 1 | Seat 2 |
| --- | --- | --- |
| Forward / reverse | W / S | ↑ / ↓ |
| Turn or steer | A / D | ← / → |
| Strafe | Q / R | `[` / `]` |
| Run | Shift + movement | Shift + movement |
| Jump on foot / handbrake driving | Space | `\` |
| Swap turn and strafe on foot | 4 | 9 |
| Terminal pointer capture | 5 | 0 |

Hold **Shift** before pressing a movement key. Each seat uses the Shift state of its latest movement, turn or strafe press or repeat. Shift alone, key releases, solo look and jump don't update it. To change pace mid-stride, press the movement key again with or without Shift. Turning in place doesn't run.

To vault, run from outdoor ground (not a perch) and tap jump when your next step reaches a ledge 0.35–0.90 m higher. Jumping earlier or walking gives a normal jump instead. For a higher outdoor ledge, hold jump and move into it through the apex; the pull-up can cover the last 0.30 m. Steer in the air; release jump and press again after landing for another jump. Step off a perch before interacting or boarding. Terminals without release reports can drop a hold if the key stops repeating. See [mouse controls](MOUSE.md) for how capture changes turning, not jumping or steering.

## Lift banks

- **3** / **8** switches guidance between stairs and lift. It doesn't call a car.
- **E** / **Enter** calls at the landing. At a two-car bank, follow the assigned letter to the correct door, then press again at **Board lift**.
- Inside, tap **L** / **;** separately to cycle that car's served floors from F1, then back to no selection. Outside, the same key cycles attractions. Each rider chooses privately; **E** / **Enter** submits the displayed stop to the shared queue. With no selection, press it at **Exit lift** when the doors open. See [lift routes and express stops](../../INTERIORS.md).

## Street interactions and view options

- **E** / **Enter** interacts once, including boarding and entering owned or parked vehicles. For an occupied traffic car, read the heat warning, then press again within two seconds for that same car. A reported repeat does not count. On legacy terminals tap separately, at least 1/6 second apart: a terminal that sends repeated presses instead of repeat events cannot distinguish a hold. Movement expires without refresh on terminals without releases. Losing focus clears held input and confirmation.
- **1** / **6** toggles high contrast. **2** / **7** toggles calm (reduced motion): a floor plan or overhead map replaces the moving camera. Turn calm off before capturing the mouse. Both options are independent per seat.

## Remap before launch

`GTT_KEYS='e=f,enter=u,delete=equals,up=i' ./target/release/gtt play`

Each comma-separated pair swaps two physical keys before seat selection, including press and release. Here F interacts for seat 1, U interacts for seat 2, = backs out for seat 2 and I replaces Up. In solo the same I tilts the view. Swapping across seats transfers the controls. Unset `GTT_KEYS` to restore defaults.

Use ASCII letters, digits, punctuation or `esc`, `delete`, `enter`, `space`, `tab`, `backspace`, `left`, `right`, `up`, `down`, `home`, `end`, `pageup`, `pagedown`, `insert`. Spell comma and = as `comma` and `equals`. Case and shifted US punctuation name the same physical key. Each key may appear only once. Shift run, Ctrl+C quit and mouse capture **5** / **0** are reserved. Invalid settings stop terminal startup. Use keys your keyboard and terminal actually send; native windows keep OS pointer release on Escape. See [native keyboard pairing](../../NATIVE.md) for optional separate keyboards and `GTT_KEYS2`.

## Resizing

Two seats stack on narrow or tall displays and sit side by side on wide or short ones. Allow at least 48×8 cells across or 24×16 stacked (24×8 solo); use a larger window for longer directions. Below those limits one resize notice replaces both views. The city keeps running. Enlarge the window to return to the same panels.
