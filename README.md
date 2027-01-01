# Umi

**A lightweight, high-performance Wayland desktop environment written in Rust.**

Umi is a complete desktop shell and application suite built on [Smithay 0.7](https://github.com/Smithay/smithay). Engineered for minimal overhead, responsive frame pacing, and clean visual design, Umi runs directly on DRM/KMS hardware or nested inside an existing Wayland session.

---

## Highlights

- **Strict Performance Budgets** — 0% idle CPU, ≤ 1 ms compositor frame time, and ≤ 60 MB private memory.
- **Direct DRM/KMS & Nested Modes** — Hardware cursor plane, VRR, explicit sync (`wp_linux_drm_syncobj_v1`), direct scanout, and multi-monitor support with multi-GPU fallback.
- **GPU Optical Glass** — Two-level Dual-Kawase blur with SDF refraction, edge caustics, and damage-scoped rendering across panels, menus, Dock, Control Center, and Spotlight.
- **Adaptive Workspaces** — Independent layout modes per workspace (`Free`, `Tile` BSP, and scrollable `Tape`), Mission Control overview, hot corners, and touchpad gestures.
- **First-Class Wayland & XWayland** — Full protocol support (`layer-shell`, `foreign-toplevel`, `ext-session-lock`, `xdg-foreign` v2, `xdg-wm-dialog`, `ext-data-control`, PipeWire screen casting) plus on-demand XWayland with HiDPI scaling and game mode optimizations.
- **Bundled Defaults** — Ships with the `Bibata-Modern-Ice` cursor theme as default, bundled typography (`Inter`, `JetBrains Mono`), and procedural wallpapers.

---

## Built-In Applications

| App | Binary | Purpose |
| --- | --- | --- |
| **Files** | `umi-files` | File manager with tabs, Quick Look, archive extraction, Trash, and FileChooser portal |
| **Terminal** | `umi-terminal` | Fast terminal emulator with tabbed interface and partial `wl_shm` updates |
| **Notes** | `umi-notes` | Lightweight notes app with live theme sync and search |
| **Preview** | `umi-preview` | Image and multi-page PDF viewer with GPU-friendly pan and zoom |
| **TextEdit** | `umi-textedit` | Text editor with syntax highlighting, tabs, and find/replace |
| **Calculator** | `umi-calc` | Standard, scientific, and programmer calculator with history |
| **System Monitor** | `umi-monitor` | Real-time process list and CPU, memory, disk, and network graphs |
| **Software Store** | `umi-store` | AppStream catalog via PackageKit and Flathub (Flatpak) |
| **Installer** | `umi-installer` | Guided package installer with polkit elevation |
| **CLI Control** | `umictl` | Command-line control interface over D-Bus |

> **Note on Transition:** Umi is undergoing a phased rebrand. Binary, D-Bus, and crate names are currently being migrated cleanly to `umi-*` / `org.umi.*` in a dedicated phase so existing builds and packages remain stable.

---

## Architecture

Umi is organized as a single Cargo workspace:

```text
.
├── src/                  # Wayland compositor, shell, input, DRM/KMS, rendering, portals
├── crates/
│   ├── umi-ui/       # Shared UI toolkit, theming, text input, i18n, process helpers
│   └── umi-api/      # D-Bus API definitions and client library
├── files/                # File manager
├── terminal/             # Terminal emulator
├── notes/                # Notes app
├── preview/              # Image & PDF viewer
├── textedit/             # Text editor
├── calc/                 # Calculator
├── monitor/              # System monitor
├── installer/            # Package installer
├── store/                # Software store
├── assets/               # Fonts, GTK theme, wallpapers, bundled Bibata-Modern-Ice cursor
├── protocols/            # Wayland protocol XML definitions
├── session/              # Session startup scripts, PAM, greetd configs
├── packaging/            # Installers, PKGBUILD, .deb build scripts, desktop entries
└── docs/                 # Engineering specifications, roadmap, and guides
```

---

## Building & Running

### Prerequisites

- Stable Rust toolchain (`cargo`, `rustc`)
- Wayland, DRM/KMS, EGL/GLES, libinput, udev, libseat, PipeWire, and font development libraries (see [packaging/install-ubuntu.sh](packaging/install-ubuntu.sh) for the full dependency list)

### Build

```bash
cargo build --release --workspace
```

### Run Nested (Inside an Existing Wayland Session)

```bash
target/release/umi --windowed
```

### Run Tests

```bash
cargo test --release --workspace
```

### Install

```bash
# User-local install
./packaging/install.sh --user

# System-wide install
sudo ./packaging/install.sh
```

---

## Core Engineering Rules

1. **Zero Idle Cost** — 0% CPU when idle; no polling loops or unnecessary redraws.
2. **Non-Blocking Event Loop** — No blocking I/O, D-Bus calls, or sleeps on the compositor thread.
3. **Damage-Driven Rendering** — Redraw CPU buffers only on real state changes; animate via GPU transforms.
4. **Input & Focus Safety** — Update keyboard focus exclusively through `refresh_focus()` outside input filters to prevent deadlocks.
5. **Measure, Don't Guess** — Profile frame pacing and memory usage before optimizing.

---

## Documentation

- [Engineering Spec](docs/SPEC.md) — Architecture, performance budgets, and invariants
- [Roadmap](docs/ROADMAP.md) — Current feature status and remaining milestones
- [Contributing](CONTRIBUTING.md) — Development workflow and contribution guidelines
- [Security Policy](SECURITY.md) — Vulnerability reporting and trust boundaries
- [Changelog](CHANGELOG.md) — Release history

---

## License

Umi is licensed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). See [LICENSE](LICENSE) for details.
