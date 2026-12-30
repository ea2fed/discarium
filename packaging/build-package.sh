#!/usr/bin/env bash
# Construye el paquete binario de Discarium para GNU/Linux x86-64.
#
# Uso: packaging/build-package.sh [directorio_de_salida]
#   TARGET_DIR  directorio con los binarios compilados (por defecto target/release)
#   VERSION     versión del paquete (por defecto, la de Cargo.toml)
#
# Requiere haber ejecutado antes: cargo build --release --locked
# El resultado es reproducible en su procedimiento: archivos ordenados, fechas
# fijas, propietario 0 y gzip sin marca de tiempo (misma entrada → mismo hash).
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
VERSION=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)}
TARGET_DIR=${TARGET_DIR:-$ROOT/target/release}
OUT_DIR=${1:-$ROOT/dist}
NAME="discarium-${VERSION}-linux-x86_64"
PKG_DIR="$OUT_DIR/$NAME"
TARBALL="$OUT_DIR/$NAME.tar.gz"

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
)

TAR_MTIME=${SOURCE_DATE_EPOCH:-1798675200} # 2026-12-30T00:00:00Z
tar --sort=name --mtime="@${TAR_MTIME}" --owner=0 --group=0 --numeric-owner \
  -C "$OUT_DIR" -cf - "$NAME" | gzip -9n > "$TARBALL"
(cd "$OUT_DIR" && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256")

echo "Paquete: $TARBALL"
echo "SHA-256: $(cut -d' ' -f1 "$TARBALL.sha256")"
