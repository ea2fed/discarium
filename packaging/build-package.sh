#!/usr/bin/env bash
# Construye el paquete binario de Discarium para GNU/Linux x86-64.
#
# Uso: packaging/build-package.sh [directorio_de_salida]
#   TARGET_DIR        directorio con los binarios compilados (por defecto target/release)
#   VERSION           versión del paquete (por defecto, la de Cargo.toml)
#   SOURCE_DATE_EPOCH fecha fija en formato epoch (por defecto, la fecha del
#                     último commit del repositorio)
#
# Requiere haber ejecutado antes: cargo build --release --locked
# El resultado es reproducible en su procedimiento: archivos ordenados, fecha
# derivada del commit, propietario 0 y gzip sin marca de tiempo.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
VERSION=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)}
TARGET_DIR=${TARGET_DIR:-$ROOT/target/release}
OUT_DIR=${1:-$ROOT/dist}
NAME="discarium-${VERSION}-linux-x86_64"
PKG_DIR="$OUT_DIR/$NAME"
TARBALL="$OUT_DIR/$NAME.tar.gz"

if [[ -z "${SOURCE_DATE_EPOCH:-}" ]]; then
  SOURCE_DATE_EPOCH=$(git -C "$ROOT" log -1 --format=%ct 2>/dev/null || true)
fi
if [[ -z "${SOURCE_DATE_EPOCH:-}" || ! "${SOURCE_DATE_EPOCH}" =~ ^[0-9]+$ ]]; then
  echo "error: defina SOURCE_DATE_EPOCH o ejecute desde un repositorio Git con commits" >&2
  exit 1
fi

for bin in discarium discarium-cli; do
  if [[ ! -x "$TARGET_DIR/$bin" ]]; then
    echo "error: falta el binario $TARGET_DIR/$bin (ejecute cargo build --release --locked)" >&2
    exit 1
  fi
done

rm -rf "$PKG_DIR" "$TARBALL" "$TARBALL.sha256"
mkdir -p "$PKG_DIR/share/applications" "$PKG_DIR/share/icons/hicolor"

install -m755 "$TARGET_DIR/discarium" "$PKG_DIR/discarium"
install -m755 "$TARGET_DIR/discarium-cli" "$PKG_DIR/discarium-cli"
install -m644 "$ROOT/LICENSE" "$PKG_DIR/LICENSE"
install -m644 "$ROOT/AVISOS_TERCEROS.md" "$PKG_DIR/AVISOS_TERCEROS.md"
sed "s/@VERSION@/${VERSION}/g" "$ROOT/packaging/LEEME.txt" > "$PKG_DIR/LEEME.txt"
install -m644 "$ROOT/assets/discarium.desktop" "$PKG_DIR/share/applications/discarium.desktop"
for s in 16 32 48 64 128 256 512; do
  mkdir -p "$PKG_DIR/share/icons/hicolor/${s}x${s}/apps"
  install -m644 "$ROOT/assets/discarium-${s}.png" \
    "$PKG_DIR/share/icons/hicolor/${s}x${s}/apps/discarium.png"
done

(
  cd "$PKG_DIR"
  find . -type f ! -name SHA256SUMS -printf '%P\n' | LC_ALL=C sort | xargs sha256sum > SHA256SUMS
  sha256sum -c SHA256SUMS >/dev/null
  test "$(wc -l < SHA256SUMS)" -eq 13
)

tar --sort=name --mtime="@${SOURCE_DATE_EPOCH}" --owner=0 --group=0 --numeric-owner \
  -C "$OUT_DIR" -cf - "$NAME" | gzip -9n > "$TARBALL"
(cd "$OUT_DIR" && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256")

echo "Paquete: $TARBALL"
echo "SHA-256: $(cut -d' ' -f1 "$TARBALL.sha256")"
