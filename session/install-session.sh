#!/usr/bin/env bash
# Установка сеансов Wayland, правила PAM и (по желанию) greetd-конфигурации Umi.
set -euo pipefail

PROJECT_DIR="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"

echo "🪶 Установка файлов сеанса Umi (Umi)..."
sudo install -Dm644 "$PROJECT_DIR/session/umi.desktop" /usr/share/wayland-sessions/umi.desktop
sudo install -Dm644 "$PROJECT_DIR/session/umi-drm.desktop" /usr/share/wayland-sessions/umi-drm.desktop
sudo install -Dm644 "$PROJECT_DIR/session/umi-lock.pam" /etc/pam.d/umi-lock

if [[ "${1:-}" == "--greetd" ]]; then
    sudo install -Dm644 "$PROJECT_DIR/session/umi-greeter.toml" /etc/greetd/config.toml
    echo "✅ Конфигурация greetd установлена в /etc/greetd/config.toml"
fi

echo "✅ Готово! Доступны флаги запуска: --boot-splash и --login (--greeter)."
