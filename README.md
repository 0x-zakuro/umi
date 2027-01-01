<div align="center">

# Umi

**A fast, lightweight Wayland desktop environment written in Rust.**

Built on **Smithay 0.7** with GPU-accelerated Liquid Glass, per-workspace layout modes, and native Wayland apps.

[![CI](https://github.com/0x-zakuro/umi/actions/workflows/ci.yml/badge.svg)](https://github.com/0x-zakuro/umi/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/rust-stable-000000.svg?logo=rust)](https://www.rust-lang.org/)
[![Wayland](https://img.shields.io/badge/display-Wayland-blue.svg)](https://wayland.freedesktop.org/)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-green.svg)](LICENSE)

<br />

<img src="umi.png" alt="Umi Desktop" width="100%" />

</div>

## Overview

Umi is engineered around strict performance budgets: **0% idle CPU**, **≤ 1 ms compositor work per frame**, and **≤ 60 MB private memory**. Every core surface — compositor, shell chrome, settings, and bundled apps — is written in Rust with damage-driven rendering and zero blocking I/O on the event loop.

## Key Features

- **Compositor (`umi`)** — Direct DRM/KMS backend with multi-GPU support, nested `--windowed` mode, GPU Liquid Glass, rounded corners, spring animations, and XWayland.
- **Workspaces & Layouts** — Up to 16 Spaces, each with its own persisted mode (**Floating**, **BSP Auto-Tiling**, or **Scrollable Ribbon**), plus a tiled backing layer above every workspace.
- **Shell Chrome** — Global menu bar (`DBusMenu` / `org.gtk.Menus`) with searchable Menu HUD (`Super+/`), Dock, App Ring (solo `Super` tap), Launchpad, Spotlight, Mission Control, Drop Shelf, Control Center (Wi-Fi, Bluetooth, audio/per-app mixer, brightness, Night Shift, MPRIS2, battery), template-tinted tray icons, Notification Center, and Ghost PiP.
- **Session & Capture** — Built-in login screen, boot splash, `ext-session-lock-v1` + PAM lock screen, polkit agent, screenshot/recording toolbar (`Super+Shift+5`) with VAAPI/x264, and PipeWire screencast streaming.
- **IPC & Automation** — `org.umi.Shell1` D-Bus API and `umictl` CLI.

## Native Applications

| Binary | Crate | Description |
| :--- | :--- | :--- |
| `umi‑files` | `files/` | File manager, Quick Look, Trash, archives, portal picker |
| `umi‑terminal` | `terminal/` | VT/xterm terminal, PTY, scrollback search, OSC 52 |
| `umi‑notes` | `notes/` | Native notes app |
| `umi‑preview` | `preview/` | Image and PDF viewer |
| `umi‑textedit` | `textedit/` | Text and code editor with tabs, undo, find/replace |
| `umi‑calc` | `calc/` | Basic, Scientific, and Programmer calculator |
| `umi‑monitor` | `monitor/` | Process list, CPU/memory metrics, End Task |
| `umi‑installer` | `installer/` | `.deb` package installer |
| `umi‑store` | `store/` | APT/AppStream and Flatpak software catalog |

Shared libraries: `crates/umi-ui/` (`tiny-skia` toolkit, fonts, i18n, theme sync) and `crates/umi-api/` (`org.umi.Shell1` D-Bus contract & `umictl`).

## Architecture

```text
┌─────────────────────────────────────────────────────────────────┐
│                    umi (Wayland Compositor)                     │
│  DRM/KMS · Multi-GPU · GLES Liquid Glass · Shell · Portals      │
└───────────────────┬──────────────────────────┬──────────────────┘
                    │                          │
        ┌───────────▼───────────┐   ┌──────────▼──────────┐
        │    crates/umi-ui      │   │    crates/umi-api   │
        │  tiny-skia · fonts    │   │  org.umi.Shell1     │
        │  i18n · theme · ops   │   │  umictl CLI         │
        └───────────┬───────────┘   └─────────────────────┘
                    │
    ┌───────────────┴───────────────────────────────────────┐
    │  umi-files · umi-terminal · umi-textedit · umi-notes  │
    │  umi-preview · umi-calc · umi-monitor · umi-store     │
    └───────────────────────────────────────────────────────┘
```

## Quick Install

The installer scripts automatically install required build/runtime dependencies, compile the release workspace, and set up the desktop session:

```bash
git clone https://github.com/0x-zakuro/umi.git
cd umi

# Debian / Ubuntu
./packaging/install-ubuntu.sh

# Fedora
./packaging/install-fedora.sh

# Arch Linux
sudo pacman -S --needed base-devel && (cd packaging && makepkg -si -f)
```

Run `./packaging/install-fedora.sh --user` (or `./packaging/install-ubuntu.sh --user`) for a user-local install under `~/.local`.

<details>
<summary><b>Manual dependency installation</b></summary>

### Debian / Ubuntu

```bash
sudo apt-get update && sudo apt-get install -y \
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
  libarchive unar
```

</details>

## Running Nested

```bash
cargo build --release --workspace
target/release/umi --windowed
```

## Development & Verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- \
  -A clippy::chunks_exact_to_as_chunks \
  -A clippy::too_many_arguments \
  -A clippy::type_complexity \
  -A clippy::field_reassign_with_default
cargo test --workspace
```

## Key Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Super` (tap) | Open App Ring |
| `Super + /` | Menu HUD (search active app menus) |
| `Super + 1…9` | Jump to Space `1…9` |
| `Super + F` | Toggle tile zoom (backing layer) |
| `Super + Shift + 5` | Screenshot & video recording toolbar |
| `Super + Shift + /` or `Super + F1` | Keyboard Shortcuts cheat sheet |
| `Super + Alt + P` | Toggle Ghost PiP (click-through) |
| `Ctrl + Alt + Del` | System Monitor (`umi-monitor`) |

## License

Umi is licensed under the **GNU General Public License v3.0 or later**. See [LICENSE](LICENSE).
