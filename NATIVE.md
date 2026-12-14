# Native window

```sh
cargo run --release --features native -- play --native
```

The optional window uses winit for local events and BTerm's native renderer for the same BMUX presentation as the terminal client. It does not require a BTerm terminal, send terminal escape sequences, or grant capture to remote output.

- Left-click in the focused window to request OS pointer lock. The cursor disappears only after the OS accepts. Move to look; scroll to zoom.
- Press **Esc** to release. When unlocked, Esc goes to the normal UI. Losing focus, hiding the window, suspending or exiting also releases the pointer. Returning requires another click.
- If the backend rejects `Locked`, the cursor stays visible and keyboard controls remain available. There is no confinement or cursor-warp fallback. Motion uses winit's relative device units, not absolute screen coordinates; sensitivity can vary by device and platform.

For a manual check, move continuously past what would be the screen edge, switch applications, return without clicking, then click again and test Esc. Confirm the system cursor is visible and free after closing while captured.
