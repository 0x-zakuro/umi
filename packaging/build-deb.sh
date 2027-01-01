#!/usr/bin/env bash
# Сборка пакета umi_<версия>_<арх>.deb для Ubuntu/Debian (без root).
#
#   ./packaging/build-deb.sh                 # cargo build --release, затем пакет в dist/
#   ./packaging/build-deb.sh --no-build      # упаковать уже собранные target/release
#   ./packaging/build-deb.sh --out КАТАЛОГ   # куда положить .deb (по умолчанию dist/)
#
# Версия: из Cargo.toml; если HEAD не помечен тегом v<версия>, к ней добавляется
# +git<дата UTC>.<коммит>: так каждая сборка новее предыдущей и apt её обновляет.
# Файлы раскладывает packaging/install.sh (как при установке из исходников), затем
# PAM-правило заменяется на стек Debian, а зависимости от библиотек считает dpkg-shlibdeps.
# В пакет входят своя сборка xwayland-satellite (в Ubuntu 26.04 его нет), setup-desktop
# (экран входа и локали для get.sh) и ключ APT-репозитория: пакет, поставленный файлом,
# сам подключает репозиторий, как Chrome, и дальше Umi обновляется через apt.
# Рядом — метапакет umisktop_<версия>_all.deb (Umi + программы из desktop-set.list).
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
OUT_DIR="$ROOT_DIR/dist"
NO_BUILD=0
while (( $# )); do
    case "$1" in
        --no-build) NO_BUILD=1; shift ;;
        --out) OUT_DIR="${2:?Укажите каталог для --out}"; shift 2 ;;
        -h|--help) sed -n '2,11p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "Неизвестный параметр: $1 (см. --help)" >&2; exit 1 ;;
    esac
done

for tool in dpkg-deb dpkg-shlibdeps; do
    command -v "$tool" >/dev/null || { echo "Нужна программа $tool (пакет dpkg-dev)" >&2; exit 1; }
done

BASE_VERSION="$(awk -F'"' '/^version = / { print $2; exit }' "$ROOT_DIR/Cargo.toml")"
if git -C "$ROOT_DIR" describe --exact-match --tags --match "v$BASE_VERSION" HEAD >/dev/null 2>&1; then
    VERSION="$BASE_VERSION"
else
    VERSION="$BASE_VERSION+git$(date -u +%Y%m%d%H%M).$(git -C "$ROOT_DIR" rev-parse --short HEAD)"
fi
ARCH="$(dpkg --print-architecture)"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release"
# shellcheck source=versions.sh
. "$ROOT_DIR/packaging/versions.sh"
XWLS_BIN="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/xwayland-satellite/bin/xwayland-satellite"

if (( ! NO_BUILD )); then
    echo "==> Сборка release (все программы окружения)…"
    (cd "$ROOT_DIR" && cargo build --release --locked --workspace)
    # Нужны libxcb1-dev, libxcb-cursor-dev и clang; повторный запуск с той же версией мгновенный
    echo "==> Сборка xwayland-satellite $XWLS_TAG…"
    cargo install --locked --git https://github.com/Supreeeme/xwayland-satellite --tag "$XWLS_TAG" \
        --root "$(dirname "$(dirname "$XWLS_BIN")")" xwayland-satellite
fi
[[ -x "$XWLS_BIN" ]] || { echo "Нет $XWLS_BIN: соберите без --no-build" >&2; exit 1; }

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
PKG="$WORK/pkg"

echo "==> Раскладка файлов…"
DESTDIR="$PKG" PREFIX=/usr SYSCONFDIR=/etc "$ROOT_DIR/packaging/install.sh" --no-build --target-dir "$TARGET_DIR" >/dev/null

# Конфиг greetd из репозитория — личный пример разработчика; экран входа настраивает
# дистрибутив или install-ubuntu.sh
rm -f "$PKG/etc/greetd/feather-greeter.toml"
rmdir --ignore-fail-on-non-empty "$PKG/etc/greetd"
LIBEXEC="$PKG/usr/libexec/umi"
install -Dm755 "$XWLS_BIN" "$LIBEXEC/xwayland-satellite"
install -Dm755 "$ROOT_DIR/packaging/setup-desktop.sh" "$LIBEXEC/setup-desktop"
install -Dm644 "$ROOT_DIR/packaging/apt/umi.asc" "$PKG/usr/share/keyrings/umi.asc"
# Экран блокировки: общий стек Debian. system-auth не включаем — на Debian/Astra
# этого файла нет, и include отсутствующего файла отклоняет любой пароль.
# pam_parsec_mac.so обязателен на Astra и пропускается, если модуля нет.
cat > "$PKG/etc/pam.d/feather-lock" <<'EOF'
#%PAM-1.0
auth [success=ok module_unknown=ignore default=bad] pam_parsec_mac.so
@include common-auth
account [success=ok module_unknown=ignore default=bad] pam_parsec_mac.so labelselect=appset
@include common-account
EOF

DOC="$PKG/usr/share/doc/umi"
cat > "$DOC/copyright" <<EOF
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: umi
Source: https://github.com/0x-zakuro/umi

Files: *
Copyright: $(date -u +%Y) 0x-zakuro
License: GPL-3.0+
 This program is free software: you can redistribute it and/or modify
 it under the terms of the GNU General Public License as published by
 the Free Software Foundation, either version 3 of the License, or
 (at your option) any later version.
 .
 This program is distributed in the hope that it will be useful,
 but WITHOUT ANY WARRANTY; without even the implied warranty of
 MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 GNU General Public License for more details.
 .
 On Debian systems the full text is in /usr/share/common-licenses/GPL-3.

Files: usr/libexec/umi/xwayland-satellite
Copyright: xwayland-satellite contributors
License: MPL-2.0
 Source: https://github.com/Supreeeme/xwayland-satellite ($XWLS_TAG).
 On Debian systems the full text is in /usr/share/common-licenses/MPL-2.0.

Files: usr/share/umi/fonts/*
Copyright: The Inter Project Authors; JetBrains s.r.o.; Google LLC
License: OFL-1.1 or Apache-2.0
 See the *.copyright files in /usr/share/umi/fonts.

Files: src/typing_packs.pcm
Copyright: Mechvibes contributors (hainguyents13/mechvibes); Ying Dev (yingDev/Tickeys)
License: MIT
 Permission is hereby granted, free of charge, to any person obtaining a copy
 of this software and associated documentation files to deal in the Software
 without restriction, subject to the MIT License notice.
EOF
gzip -9n -c "$ROOT_DIR/CHANGELOG.md" > "$DOC/changelog.gz" && rm -f "$DOC/CHANGELOG.md"

echo "==> Зависимости от библиотек…"
# dpkg-shlibdeps ищет debian/control в текущем каталоге
mkdir -p "$WORK/src/debian"
printf 'Source: umi\n\nPackage: umi\nArchitecture: any\n' > "$WORK/src/debian/control"
ELF_ARGS=()
for bin in "$PKG"/usr/bin/feather-* "$LIBEXEC/xwayland-satellite"; do
    # umi-session is a shell script
    [[ "$(head -c 4 "$bin")" == $'\x7fELF' ]] && ELF_ARGS+=("-e$bin")
done
SHLIBS="$(cd "$WORK/src" && dpkg-shlibdeps -O "${ELF_ARGS[@]}" 2>/dev/null | sed -n 's/^shlibs:Depends=//p')"
[[ -n "$SHLIBS" ]] || { echo "dpkg-shlibdeps не смог посчитать зависимости" >&2; exit 1; }

# Программы, которые окружение вызывает само; Recommends — то, без чего работает, но беднее
DEPENDS="$SHLIBS, dbus-user-session, fontconfig, pkexec, polkitd, xdg-user-dirs, xdg-utils, locales, desktop-file-utils, shared-mime-info, libarchive-tools, unar"
RECOMMENDS="udisks2, packagekit, appstream, breeze-cursor-theme, libfuse2t64 | libfuse2, xwayland, xdg-desktop-portal, xdg-desktop-portal-gtk, pipewire-pulse, wireplumber, pulseaudio-utils, network-manager, bluez, poppler-utils, ffmpeg, ddcutil, fonts-noto-core, fonts-noto-color-emoji, fonts-noto-cjk, fonts-dejavu-core"
INSTALLED_KB="$(du -sk --exclude=DEBIAN "$PKG" | cut -f1)"

mkdir -p "$PKG/DEBIAN"
cat > "$PKG/DEBIAN/control" <<EOF
Package: umi
Version: $VERSION
Architecture: $ARCH
Maintainer: 0x-zakuro <0x-zakuro@users.noreply.github.com>
Installed-Size: $INSTALLED_KB
Depends: $DEPENDS
Recommends: $RECOMMENDS
Section: x11
Priority: optional
Homepage: https://github.com/0x-zakuro/umi
Description: Umi — a macOS-style Wayland desktop
 A fast, lightweight desktop environment written in Rust: a Wayland
 compositor with a Dock, Launchpad, Control Center and menu bar, plus its
 own Files, Terminal, Notes, Preview, TextEdit, Calculator, App Store and
 package installer.
 Start it from the login screen (the Umi session) or with the
 umi-session command.
EOF
echo "/etc/pam.d/feather-lock" > "$PKG/DEBIAN/conffiles"
cat > "$PKG/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
# Новые ярлыки и тип .deb → «Установка программ»
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
# Как Chrome: пакет, поставленный файлом, сам подключает свой репозиторий, и дальше Umi
# обновляется через apt. Уже подключённый (образ Umi OS, инструкция с сайта, get.sh) не
# трогаем. Отключить обновления: строка «Enabled: no» в этом файле (он не перезаписывается).
SOURCES=/etc/apt/sources.list.d/umi.sources
if [ "$1" = configure ] && [ ! -e "$SOURCES" ] \
    && ! grep -qs '0x-zakuro\.github\.io/umi' /etc/apt/sources.list \
        /etc/apt/sources.list.d/*.list /etc/apt/sources.list.d/*.sources; then
    cat > "$SOURCES" <<'SRC'
# Подключено пакетом umi: новые версии Umi приходят с «sudo apt upgrade».
# Отключить: Enabled: no
Types: deb
URIs: https://0x-zakuro.github.io/umi
Suites: stable
Components: main
Signed-By: /usr/share/keyrings/umi.asc
SRC
fi
EOF
cat > "$PKG/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
# Репозиторий, который подключил postinst, убираем вместе с настройками (purge)
SOURCES=/etc/apt/sources.list.d/umi.sources
if [ "$1" = purge ] && grep -qs '^# Подключено пакетом umi' "$SOURCES"; then
    rm -f "$SOURCES"
fi
EOF
chmod 755 "$PKG/DEBIAN/postinst" "$PKG/DEBIAN/postrm"

mkdir -p "$OUT_DIR"
DEB="$OUT_DIR/umi_${VERSION}_${ARCH}.deb"
# Права как у системных пакетов, что бы ни было в umask; владелец — root, без fakeroot
chmod -R u+rwX,go+rX,go-w "$PKG"
dpkg-deb --root-owner-group -Zxz --build "$PKG" "$DEB" >/dev/null
echo "==> Готово: $DEB ($(du -h "$DEB" | cut -f1))"

# Метапакет umisktop: Umi и набор программ как в Ubuntu Desktop (desktop-set.list).
# Его ставят get.sh и образ Umi OS; новые программы в наборе приходят с apt upgrade.
META="$WORK/meta"
mkdir -p "$META/DEBIAN" "$META/usr/share/doc/umisktop"
cp "$DOC/copyright" "$META/usr/share/doc/umisktop/copyright"
DESKTOP_SET="$(sed 's/#.*//; s/^[[:space:]]*//; s/[[:space:]]*$//; /^$/d' "$ROOT_DIR/packaging/desktop-set.list" \
    | sed 's/[[:space:]]*|[[:space:]]*/ | /g' | paste -sd, - | sed 's/,/, /g')"
cat > "$META/DEBIAN/control" <<CTRL
Package: umisktop
Version: $VERSION
Architecture: all
Maintainer: 0x-zakuro <0x-zakuro@users.noreply.github.com>
Installed-Size: 8
Depends: umi (>= $BASE_VERSION)
Recommends: $DESKTOP_SET
Section: metapackages
Priority: optional
Homepage: https://github.com/0x-zakuro/umi
Description: Umi with the app set of Ubuntu Desktop
 Metapackage: the Umi desktop, LibreOffice, video, music, camera, an
 app store with Snap, printing and scanning, disks, a password keyring,
 codecs and drivers. Any program of the set can be removed separately.
CTRL
chmod -R u+rwX,go+rX,go-w "$META"
META_DEB="$OUT_DIR/umisktop_${VERSION}_all.deb"
dpkg-deb --root-owner-group -Zxz --build "$META" "$META_DEB" >/dev/null
echo "==> Готово: $META_DEB"
