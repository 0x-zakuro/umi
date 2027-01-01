#!/usr/bin/env bash
# Удаление установленных файлов Umi (Umi)
set -euo pipefail

# Messages: Russian under a Russian locale, English otherwise
case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in ru*) _L=ru ;; *) _L=en ;; esac
t() { if [[ $_L == ru ]]; then printf '%s' "$1"; else printf '%s' "$2"; fi; }

PREFIX="${PREFIX:-/usr}"
SYSCONFDIR="${SYSCONFDIR:-/etc}"
DESTDIR="${DESTDIR:-}"

USER_MODE=0
if [[ "${1:-}" == "--user" ]]; then
    PREFIX="$HOME/.local"
    USER_MODE=1
fi

BIN_DEST="${DESTDIR}${PREFIX}/bin"
APP_DEST="${DESTDIR}${PREFIX}/share/applications"
PORTAL_DEST="${DESTDIR}${PREFIX}/share/xdg-desktop-portal/portals"
PORTAL_CONF_DEST="${DESTDIR}${PREFIX}/share/xdg-desktop-portal"
WSESSIONS_DEST="${DESTDIR}${PREFIX}/share/wayland-sessions"
DOC_DEST="${DESTDIR}${PREFIX}/share/doc/umi"

for bin in umi umi-files umi-terminal umi-notes umi-preview umi-textedit umi-calc umi-monitor umi-installer umi-store umictl umi-session; do
    rm -f "$BIN_DEST/$bin"
done

for app in umi-files umi-terminal umi-notes umi-preview umi-textedit umi-calc umi-monitor umi-installer umi-store; do
    rm -f "$APP_DEST/$app.desktop"
done
rm -f "$APP_DEST/featherde-mimeapps.list" "${DESTDIR}${PREFIX}/share/polkit-1/actions/org.umi.install-deb.policy"
rm -rf "${DESTDIR}${PREFIX}/libexec/umi"

rm -f "$PORTAL_DEST/feather.portal" "$PORTAL_CONF_DEST/featherde-portals.conf"
rm -f "$WSESSIONS_DEST/umi-drm.desktop"
rm -rf "$DOC_DEST" "${DESTDIR}${PREFIX}/share/umi" "${DESTDIR}${PREFIX}/share/icons/Bibata-Modern-Ice"
if (( ! USER_MODE )); then
    rm -f "${DESTDIR}${SYSCONFDIR}/pam.d/feather-lock"
    rm -f "${DESTDIR}${SYSCONFDIR}/greetd/feather-greeter.toml"
    # install-ubuntu.sh мог настроить greetd на umi-session: без этого вход сломается.
    GREETD_CONF="${DESTDIR}${SYSCONFDIR}/greetd/config.toml"
    if [[ -f "$GREETD_CONF" ]] && grep -q umi-session "$GREETD_CONF"; then
        if [[ -f "$GREETD_CONF.before-feather" ]]; then
            mv -f "$GREETD_CONF.before-feather" "$GREETD_CONF"
            echo "$(t "==> Восстановлен прежний $GREETD_CONF." "==> The previous $GREETD_CONF was restored.")"
        else
            echo "$(t "[!] $GREETD_CONF запускает umi-session; укажите в нём другую команду." "[!] $GREETD_CONF runs umi-session; set another command in it.")" >&2
        fi
    fi
fi

echo "$(t "==> Umi (Umi) удалено из ${DESTDIR}${PREFIX}." "==> Umi was removed from ${DESTDIR}${PREFIX}.")"
