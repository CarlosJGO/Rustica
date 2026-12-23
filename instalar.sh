#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

programas="${XDG_BIN_HOME:-$HOME/.local/bin}"
datos="${XDG_DATA_HOME:-$HOME/.local/share}"

command -v cargo >/dev/null || source "$HOME/.cargo/env"
cargo build --release --locked

install -Dm755 target/release/rustica "$programas/rustica"
install -Dm644 recursos/rustica.svg "$datos/icons/hicolor/scalable/apps/rustica.svg"
install -Dm644 recursos/rustica.desktop "$datos/applications/rustica.desktop"
sed -i "s|^Exec=.*|Exec=\"$programas/rustica\"|" "$datos/applications/rustica.desktop"

if command -v update-desktop-database >/dev/null; then
    update-desktop-database -q "$datos/applications"
fi
if command -v gtk-update-icon-cache >/dev/null; then
    gtk-update-icon-cache -qtf "$datos/icons/hicolor"
fi

echo "Rustica instalada en $programas/rustica"
