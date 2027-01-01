# Agent Instructions — Umi

**Umi** is a fast, lightweight Wayland desktop environment built in Rust with Smithay 0.7.

Before making changes, review:
- `docs/SPEC.md` — performance budgets, architecture, and invariants
- `docs/ROADMAP.md` — feature checklist (mark completed items `[x]`)
- `CHANGELOG.md` — chronological history (prepend new entries)

---

## Core Engineering Rules

1. **Respect Performance Budgets** — 0% idle CPU, ≤ 1 ms compositor work per frame, ≤ 60 MB private memory. Measure rather than assume.
2. **Never Block the Event Loop** — No blocking I/O, D-Bus calls, or sleeps inside event handlers.
3. **Keyboard Focus Safety** — Always update keyboard focus via `refresh_focus()`, never from inside the `KeyboardHandle::input` filter (deadlock risk). Return a `KeyAction` and execute afterward.
4. **Damage-Driven Buffers** — Redraw CPU buffers only when content changes and report exact damage rects. Perform animations via GPU transforms.
5. **Scaled Buffer Bounds** — Always set `src` when scaling a low-resolution `MemoryRenderBufferRenderElement`, otherwise Smithay samples out of bounds.
6. **Global Coordinates** — `under_from_surface_tree(surface, point, location, ..)` expects a **global** `point` and subtracts `location` internally.
7. **Protect Live Sessions** — Never kill the compositor by process name (e.g. `pkill -x umi`). Always terminate test instances by PID.
8. **Isolate Input Tests** — Never inject keystrokes or clicks into unrelated host windows during testing.

---

## Verification

- **Build:** `cargo build --release --workspace` (zero errors, zero warnings)
- **Tests:** `cargo test --release --workspace`
- **Visual Check (Nested):**
  `XDG_CONFIG_HOME=/tmp/ucfg UMI_DEBUG_OPEN=launchpad|menu-app|menu-window|cc UMI_DEBUG_SCREENSHOT=/tmp/x.png timeout 6 target/release/umi --windowed`
- **Wayland Protocol Debug:** `WAYLAND_DEBUG=1 <program>`
- **DRM Session:** Verified by the user on a TTY (`~/.local/state/umi/drm.log`).

---

## Common Pitfalls

- Single-instance apps (Telegram, Electron desktops) forward launch commands to an already-running instance in another session.
- Respect client-side decoration (CSD) requests from Electron/Chromium; do not force server-side frames.
- On `xdg_toplevel.move`/`resize`, always call `unset_grab` and send `wl_pointer.leave` to the client.
- A window is visible only after its first committed buffer (`mapped`), and only visible windows may receive focus.
