#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n1)"
if [[ -z "$VERSION" ]]; then
  echo "Failed to read workspace version from Cargo.toml" >&2
  exit 1
fi

ARCH="$(uname -m)"
if [[ "$ARCH" == "arm64" ]]; then
  ARCH_LABEL="aarch64"
else
  ARCH_LABEL="$ARCH"
fi

OS_NAME="$(uname -s)"
if [[ "$OS_NAME" != "Darwin" ]]; then
  echo "package-release.sh currently stages macOS release bundles; on $OS_NAME use Cargo/Tauri output directly." >&2
  exit 1
fi

OUT_DIR="$ROOT/target/release/dist-v${VERSION}"
rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"

DMG_SRC="$ROOT/target/release/bundle/dmg/minRasterPDF_${VERSION}_${ARCH_LABEL}.dmg"
APP_SRC="$ROOT/target/release/bundle/macos/minRasterPDF.app"
CLI_SRC="$ROOT/target/release/minrasterpdf"

if [[ ! -f "$DMG_SRC" ]]; then
  echo "Missing DMG bundle: $DMG_SRC (run 'pnpm exec tauri build' first)" >&2
  exit 1
fi
if [[ ! -d "$APP_SRC" ]]; then
  echo "Missing .app bundle: $APP_SRC (run 'pnpm exec tauri build' first)" >&2
  exit 1
fi
if [[ ! -x "$CLI_SRC" ]]; then
  echo "Missing CLI binary: $CLI_SRC (run 'cargo build --release -p minrasterpdf-cli' first)" >&2
  exit 1
fi

DMG_OUT="minRasterPDF_${VERSION}_macos_${ARCH_LABEL}.dmg"
APP_ZIP_OUT="minRasterPDF_${VERSION}_macos_${ARCH_LABEL}.app.zip"
CLI_TAR_OUT="minrasterpdf_${VERSION}_cli_macos_${ARCH_LABEL}.tar.gz"
SUMS_OUT="minRasterPDF_${VERSION}_SHA256SUMS.txt"

cp -f "$DMG_SRC" "$OUT_DIR/$DMG_OUT"
ditto -c -k --sequesterRsrc --keepParent "$APP_SRC" "$OUT_DIR/$APP_ZIP_OUT"

STAGE_CLI="$(mktemp -d)"
trap 'rm -rf "$STAGE_CLI"' EXIT
mkdir -p "$STAGE_CLI/minrasterpdf-${VERSION}-macos-${ARCH_LABEL}"
cp -f "$CLI_SRC" "$STAGE_CLI/minrasterpdf-${VERSION}-macos-${ARCH_LABEL}/minrasterpdf"
cp -f "$ROOT/LICENSE" "$STAGE_CLI/minrasterpdf-${VERSION}-macos-${ARCH_LABEL}/LICENSE"
cp -f "$ROOT/README.md" "$STAGE_CLI/minrasterpdf-${VERSION}-macos-${ARCH_LABEL}/README.md"
tar -czf "$OUT_DIR/$CLI_TAR_OUT" -C "$STAGE_CLI" "minrasterpdf-${VERSION}-macos-${ARCH_LABEL}"

(
  cd "$OUT_DIR"
  shasum -a 256 "$DMG_OUT" "$APP_ZIP_OUT" "$CLI_TAR_OUT" > "$SUMS_OUT"
  shasum -a 256 -c "$SUMS_OUT"
)

ls -lh "$OUT_DIR"
