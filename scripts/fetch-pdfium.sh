#!/usr/bin/env bash
set -euo pipefail

# Download prebuilt PDFium shared library from bblanchon/pdfium-binaries
# Usage: ./scripts/fetch-pdfium.sh [mac-arm64|mac-x64|linux-x64|linux-arm64|win-x64]

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
OUT_DIR="${ROOT_DIR}/src-tauri/resources/libs"
mkdir -p "${OUT_DIR}"

detect_platform() {
  local os arch
  os="$(uname -s)"
  arch="$(uname -m)"
  case "${os}:${arch}" in
    Darwin:arm64) echo "mac-arm64" ;;
    Darwin:x86_64) echo "mac-x64" ;;
    Linux:x86_64) echo "linux-x64" ;;
    Linux:aarch64) echo "linux-arm64" ;;
    MINGW*|MSYS*|CYGWIN*) echo "win-x64" ;;
    *)
      echo "Unsupported platform: ${os}:${arch}. Pass platform explicitly." >&2
      exit 1
      ;;
  esac
}

TARGET="${1:-$(detect_platform)}"
URL="https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-${TARGET}.tgz"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

echo "[fetch-pdfium] Downloading ${URL} ..."
curl -fsSL "${URL}" -o "${TMP_DIR}/pdfium.tgz"
tar -xzf "${TMP_DIR}/pdfium.tgz" -C "${TMP_DIR}"

case "${TARGET}" in
  mac-*)
    cp -f "${TMP_DIR}/lib/libpdfium.dylib" "${OUT_DIR}/libpdfium.dylib"
    echo "[fetch-pdfium] Installed ${OUT_DIR}/libpdfium.dylib"
    ;;
  linux-*)
    cp -f "${TMP_DIR}/lib/libpdfium.so" "${OUT_DIR}/libpdfium.so"
    echo "[fetch-pdfium] Installed ${OUT_DIR}/libpdfium.so"
    ;;
  win-*)
    cp -f "${TMP_DIR}/bin/pdfium.dll" "${OUT_DIR}/pdfium.dll"
    echo "[fetch-pdfium] Installed ${OUT_DIR}/pdfium.dll"
    ;;
  *)
    echo "Unknown target: ${TARGET}" >&2
    exit 1
    ;;
esac
