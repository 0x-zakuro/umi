<div align="center">

# Umi

**A fast, lightweight Wayland desktop environment written in Rust.**

Built on **Smithay 0.7** with GPU-accelerated Liquid Glass rendering, per-workspace layout modes, and a suite of native Wayland applications.

[![CI](https://github.com/0x-zakuro/umi/actions/workflows/ci.yml/badge.svg)](https://github.com/0x-zakuro/umi/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/rust-stable-000000.svg?logo=rust)](https://www.rust-lang.org/)
[![Wayland](https://img.shields.io/badge/display-Wayland-blue.svg)](https://wayland.freedesktop.org/)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-green.svg)](LICENSE)

</div>

---

## Overview

Umi is a cohesive desktop environment designed around predictable performance budgets (**0% idle CPU**, **≤ 1 ms compositor work per frame**, **≤ 60 MB private memory**). Every core surface — from the compositor and shell chrome to the terminal, file manager, and settings app — is built in Rust with damage-driven rendering and zero blocking I/O on the event loop.

## Key Features

- **Custom Wayland Compositor (`umi`)**
  - Direct DRM/KMS backend with multi-GPU support and nested windowed mode (`--windowed`).
  - GPU-accelerated **Liquid Glass** compositing, rounded corners, and spring animations.
  - XWayland integration for legacy X11 applications.
  - Damage-driven rendering — idle desktops perform zero unnecessary redraws or copies.
- **Workspaces & Layout Modes**
  - Up to **16 independent Spaces**, each persisted with its own layout mode: **Floating**, **BSP Auto-Tiling**, or **Scrollable Horizontal Ribbon**.
  - Tiled **backing layer** (`scratch`) that floats above every workspace for instant terminal/tool access.
- **Desktop Shell**
  - Top **Menu Bar** with global menus (`DBusMenu` & `org.gtk.Menus`) and searchable **Menu HUD** (`Super+/`).
  - **Dock** with pinning, drag-to-reorder, resizing, and Trash.
  - **App Ring** (solo `Super` tap), **Launchpad**, **Spotlight**, **Mission Control**, and **Drop Shelf**.
  - **Control Center** with Wi-Fi (NetworkManager), Bluetooth (BlueZ + pairing agent), Audio & per-app mixer, Brightness, Night Shift, MPRIS2 Now Playing, and Battery.
  - **StatusNotifierItem** system tray with macOS-style monochrome template icon extraction.
  - **Notification Center** (`org.freedesktop.Notifications`) with Do Not Disturb and critical-alert handling.
  - **Ghost PiP** — floating Picture-in-Picture with optional click-through transparency.
- **Session, Security & Capture**
  - Built-in login screen, boot splash, `ext-session-lock-v1` + PAM lock screen, and polkit authentication agent.
  - Screenshot & video recording toolbar (`Super+Shift+5`) with VAAPI/x264 encoding and **PipeWire** screencast portal streaming (OBS, browsers, conferencing apps).
- **Scripting & IPC**
  - `org.umi.Shell1` D-Bus desktop control API and `umictl` CLI tool.

## Native Applications

| Binary | Crate | Description |
|---|---|---|
| `umi-files` | `files/` | File manager — grid/list views, Quick Look, Open With, Trash, archives, volumes, portal file picker |
| `umi-terminal` | `terminal/` | Native VT/xterm terminal — PTY, scrollback search, OSC 52 clipboard |
| `umi-notes` | `notes/` | Native notes app |
| `umi-preview` | `preview/` | Image and PDF viewer |
| `umi-textedit` | `textedit/` | Text and code editor — tabs, undo, find/replace |
| `umi-calc` | `calc/` | Calculator — Basic, Scientific, and Programmer modes |
| `umi-monitor` | `monitor/` | System Monitor — live CPU/memory metrics, process list, End Task |
| `umi-installer` | `installer/` | `.deb` package installer |
| `umi-store` | `store/` | Software catalog & updater — APT/AppStream and Flatpak |

Shared workspace libraries:
- **`crates/umi-ui/`** — `tiny-skia` UI toolkit, font discovery/caching, i18n, theme sync, and file operations
- **`crates/umi-api/`** — shared `org.umi.Shell1` D-Bus contract and `umictl` CLI

## Architecture

```mermaid
flowchart TB
    subgraph Compositor["umi (Wayland Compositor)"]
        DRM["DRM/KMS & Multi-GPU / Winit"]
        Render["Damage-Driven GLES + Liquid Glass"]
        Shell["Menu Bar · Dock · Spaces · Control Center"]
        Portal["PipeWire ScreenCast & FileChooser Portals"]
    end

    subgraph Shared["Shared Crates"]
        UI["umi-ui (tiny-skia, fonts, i18n)"]
        API["umi-api (org.umi.Shell1 & umictl)"]
    end

    subgraph Apps["Native Wayland Apps"]
        Files["umi-files"]
        Term["umi-terminal"]
        Edit["umi-textedit"]
        Other["notes · preview · calc · monitor · store · installer"]
    end

    Apps --> UI
    Shell --> API
    Compositor --> DRM
    Compositor --> Render
    Compositor --> Shell
    Compositor --> Portal
```

## Installing Dependencies

### Debian / Ubuntu

```bash
sudo apt-get update
sudo apt-get install -y \
  pkg-config clang libwayland-dev libxkbcommon-dev \
  libudev-dev libinput-dev libseat-dev libgbm-dev \
  libdrm-dev libegl1-mesa-dev libgles2-mesa-dev \
  libpipewire-0.3-dev libspa-0.2-dev libdbus-1-dev \
  libpam0g-dev libx11-dev libxcb1-dev \
  libarchive-tools unar
```

### Arch Linux

```bash
sudo pacman -S --needed \
  pkgconf clang wayland libxkbcommon \
  systemd-libs libinput seatd mesa \
  libdrm pipewire dbus pam libx11 libxcb \
  libarchive unarchiver
```

### Fedora

```bash
sudo dnf install -y \
  pkgconf-pkg-config clang wayland-devel libxkbcommon-devel \
  systemd-devel libinput-devel libseat-devel mesa-libgbm-devel \
  libdrm-devel mesa-libEGL-devel mesa-libGLES-devel \
  pipewire-devel dbus-devel pam-devel libX11-devel libxcb-devel \
  bsdtar unar
```

## Building & Running

```bash
# Clone
git clone https://github.com/0x-zakuro/umi.git
cd umi

# Build the entire workspace in release mode
cargo build --release --workspace

# Run nested inside an existing desktop session
target/release/umi --windowed
```

For a direct DRM/KMS TTY session, install and launch the session scripts under `session/`.

## Development & Verification

```bash
# Format check
cargo fmt --all -- --check

# Clippy (matching CI)
cargo clippy --workspace --all-targets -- \
  -A clippy::chunks_exact_to_as_chunks \
  -A clippy::too_many_arguments \
  -A clippy::type_complexity \
  -A clippy::field_reassign_with_default

# Full test suite
cargo test --workspace
```

## Key Shortcuts

| Shortcut | Action |
|---|---|
| `Super` (tap) | Open App Ring |
| `Super + /` | Menu HUD (search active app's menu commands) |
| `Super + 1…9` | Jump to Space `1…9` |
| `Super + F` | Toggle tile zoom (backing layer) |
| `Super + Shift + 5` | Screenshot & video recording toolbar |
| `Super + Shift + /` or `Super + F1` | Built-in Keyboard Shortcuts cheat sheet |
| `Super + Alt + P` | Toggle Ghost PiP (click-through) |
| `Ctrl + Alt + Del` | System Monitor (`umi-monitor`) |

## Repository Layout

```text
umi/
├── src/                  # Wayland compositor, shell chrome, portals, IPC
├── crates/
│   ├── umi-ui/           # Shared UI toolkit, fonts, i18n, file operations
│   └── umi-api/          # D-Bus API contract & umictl CLI
├── files/                # umi-files
├── terminal/             # umi-terminal
├── notes/                # umi-notes
├── preview/              # umi-preview
├── textedit/             # umi-textedit
├── calc/                 # umi-calc
├── monitor/              # umi-monitor
├── installer/            # umi-installer
├── store/                # umi-store
├── assets/               # Bundled fonts, wallpapers, icons, GTK theme
├── packaging/            # Debian & Arch packaging scripts
├── session/              # DRM & nested session launch scripts
└── tools/wallpaper-gen/  # Procedural wallpaper generator
```

## License

Umi is free software licensed under the **GNU General Public License v3.0 or later**. See [LICENSE](LICENSE) for full details.
