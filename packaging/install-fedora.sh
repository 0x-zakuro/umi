#!/usr/bin/env bash
# Umi installer for Fedora (dnf)
# Usage:
#   ./packaging/install-fedora.sh          # system-wide install (requires sudo)
#   ./packaging/install-fedora.sh --user   # user-local install (~/.local)
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

USER_MODE=0
INSTALL_ARGS=()
for arg in "$@"; do
    case "$arg" in
        --user)
            USER_MODE=1
            INSTALL_ARGS+=(--user)
            ;;
        *)
            INSTALL_ARGS+=("$arg")
            ;;
    esac
done

echo "==> Installing Fedora build and runtime dependencies..."
sudo dnf install -y \
    gcc gcc-c++ make pkgconf-pkg-config clang-devel \
    wayland-devel wayland-protocols-devel \
    libdrm-devel mesa-libgbm-devel mesa-libEGL-devel mesa-libGLES-devel \
    libinput-devel systemd-devel libseat-devel libxkbcommon-devel \
    pipewire-devel \
    dbus-daemon fontconfig google-noto-sans-fonts google-noto-emoji-fonts \
    libarchive unar desktop-file-utils xdg-user-dirs xdg-desktop-portal

if ! command -v cargo >/dev/null 2>&1; then
    echo "==> Installing Rust toolchain via rustup..."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    # shellcheck disable=SC1091
    [[ -f "$HOME/.cargo/env" ]] && source "$HOME/.cargo/env"
fi

echo "==> Building Umi (release workspace)..."
(cd "$ROOT_DIR" && cargo build --release --locked --workspace)

echo "==> Installing Umi..."
if (( USER_MODE )); then
    "$SCRIPT_DIR/install.sh" --no-build "${INSTALL_ARGS[@]}"
else
    sudo "$SCRIPT_DIR/install.sh" --no-build "${INSTALL_ARGS[@]}"
fi

echo "==> Done! Log out and select 'Umi (direct DRM/KMS output)' from your display manager."
