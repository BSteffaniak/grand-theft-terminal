# Local controls

Use **Tab** (seat 2: **Backspace**) for the live key list. Move forward/back to scroll it. **M** / **.** opens the map. Panels consume only their seat's movement; the world keeps running. **Esc** backs out for seat 1, **Delete** for seat 2. They cancel pending confirmation, close that seat's panel or release its pointer. Esc on an idle solo street quits. Use **Ctrl+C** to quit either layout. **X** / **N** cancels a job, not a panel.

- Solo: **W/S** walk, **A/D** turn, **Q/R** strafe, Shift runs. Left/right arrows turn your view, up/down tilt it. In a car arrows look without steering. With two seats the arrows move and turn seat 2 instead; brackets strafe. See [mouse controls](MOUSE.md) for optional capture.
- **E** / **Enter** interacts once, including boarding and entering owned or parked vehicles. For an occupied traffic car, read the heat warning, then press again within two seconds for that same car. A reported repeat does not count. On legacy terminals tap separately, at least 1/6 second apart: a terminal that sends repeated presses instead of repeat events cannot distinguish a hold. Movement expires without refresh on terminals without releases. Losing focus clears held input and confirmation.
- **1** / **6** toggles high contrast. **2** / **7** toggles calm (reduced motion): a floor plan or overhead map replaces the moving camera. Turn calm off before capturing the mouse. Both options are independent per seat.

## Remap before launch

`GTT_KEYS='e=f,enter=u,delete=equals,up=i' ./target/release/gtt play`

Each comma-separated pair swaps two physical keys before seat selection, including press and release. Here F interacts for seat 1, U interacts for seat 2, = backs out for seat 2 and I replaces Up. In solo the same I tilts the view. Swapping across seats transfers the controls. Unset `GTT_KEYS` to restore defaults.

Use ASCII letters, digits, punctuation or `esc`, `delete`, `enter`, `space`, `tab`, `backspace`, `left`, `right`, `up`, `down`, `home`, `end`, `pageup`, `pagedown`, `insert`. Spell comma and = as `comma` and `equals`. Case and shifted US punctuation name the same physical key. Each key may appear only once. Shift run, Ctrl+C quit and mouse capture **5** / **0** are reserved. Invalid settings stop terminal startup. Use keys your keyboard and terminal actually send; native windows keep OS pointer release on Escape. See [native keyboard pairing](../../NATIVE.md) for optional separate keyboards and `GTT_KEYS2`.

## Resizing

Two seats stack on narrow or tall displays and sit side by side on wide or short ones. Allow at least 48×8 cells across or 24×16 stacked (24×8 solo); use a larger window for longer directions. Below those limits one resize notice replaces both views. The city keeps running. Enlarge the window to return to the same panels.
