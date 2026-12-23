#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

if command -v pacman >/dev/null; then
    columna=2
    instalar=(sudo pacman -S --needed)
elif command -v apt-get >/dev/null; then
    columna=3
    instalar=(sudo apt-get install)
elif command -v dnf >/dev/null; then
    columna=4
    instalar=(sudo dnf install)
else
    echo "Distribución no soportada: instala a mano lo que lista dependencias.txt" >&2
    exit 1
fi

if [[ ${1:-} == --si ]]; then
    case $columna in
        2) instalar+=(--noconfirm) ;;
        *) instalar+=(-y) ;;
    esac
fi

presente() {
    case "$1" in
        cmd:*) command -v "${1#cmd:}" >/dev/null ;;
        lib:*) pkg-config --exists "${1#lib:}" 2>/dev/null ;;
        font:*) [[ -n "$(find /usr/share/fonts -name "${1#font:}*" -print -quit 2>/dev/null)" ]] ;;
    esac
}

faltan=()
while read -r -a fila; do
    [[ ${#fila[@]} -eq 0 || ${fila[0]} == \#* ]] && continue
    presente "${fila[0]}" || faltan+=("${fila[columna - 1]}")
done < dependencias.txt

if ((${#faltan[@]})); then
    echo "Faltan en el sistema: ${faltan[*]}"
    [[ ${1:-} == --comprobar ]] || "${instalar[@]}" "${faltan[@]}"
else
    echo "Sistema: completo"
fi

export PATH="$HOME/.cargo/bin:$PATH"
if cargo --version >/dev/null 2>&1; then
    echo "Rust: $(rustc --version)"
elif [[ ${1:-} == --comprobar ]]; then
    echo "Falta: Rust"
else
    tmp="$(mktemp)"
    trap 'rm -f "$tmp"' EXIT
    curl --proto '=https' --tlsv1.2 -sSf --connect-timeout 10 --max-time 60 --retry 5 -o "$tmp" https://sh.rustup.rs
    sh "$tmp" -y --profile minimal -c clippy -c rustfmt
fi

if [[ ${1:-} != --comprobar ]]; then
    CARGO_NET_RETRY=10 cargo fetch --locked --target "$(rustc -vV | sed -n 's/^host: //p')"
    echo "Listo. Compila con: cargo build --release"
fi
