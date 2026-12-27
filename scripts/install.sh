#!/usr/bin/env bash
set -euo pipefail

# Nokyma v1.2.0 one-line installer with SHA-256 verification and multi-arch support.
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/nokyma-lang/nokyma/main/scripts/install.sh | bash
#   NOKYMA_VERSION=v1.2.0 curl -fsSL https://raw.githubusercontent.com/nokyma-lang/nokyma/main/scripts/install.sh | bash

REPO="nokyma-lang/nokyma"
INSTALL_DIR="${NOKYMA_INSTALL_DIR:-$HOME/.local/bin}"
LIB_DIR="${NOKYMA_LIB_DIR:-$(dirname "$INSTALL_DIR")/lib}"
VERSION="${NOKYMA_VERSION:-latest}"

OS="$(uname -s)"
ARCH="$(uname -m)"

case "${OS}/${ARCH}" in
  Linux/x86_64)
    TARGET_TRIPLE="x86_64-unknown-linux-gnu"
    ;;
  Linux/aarch64|Linux/arm64)
    TARGET_TRIPLE="aarch64-unknown-linux-gnu"
    ;;
  *)
    echo "Prebuilt binaries currently target Linux x86_64 and aarch64 (detected: ${OS}/${ARCH})." >&2
    echo "Build from source: cargo install --git https://github.com/${REPO} nokymac" >&2
    exit 1
    ;;
esac

if [ "$VERSION" = "latest" ]; then
  EFFECTIVE_URL="$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/${REPO}/releases/latest")"
  VERSION="${EFFECTIVE_URL##*/}"
  if [ -z "$VERSION" ] || [ "$VERSION" = "releases" ]; then
    echo "Could not resolve latest release tag from GitHub." >&2
    exit 1
  fi
fi

BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
ARCHIVE="nokymac-${VERSION}-${TARGET_TRIPLE}.tar.gz"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Downloading ${ARCHIVE} (${VERSION}) from ${BASE_URL}..."
curl -fsSL "${BASE_URL}/${ARCHIVE}" -o "${TMP_DIR}/${ARCHIVE}"
curl -fsSL "${BASE_URL}/${ARCHIVE}.sha256" -o "${TMP_DIR}/${ARCHIVE}.sha256"

echo "Verifying SHA-256 checksum..."
(cd "$TMP_DIR" && sha256sum -c "${ARCHIVE}.sha256")

mkdir -p "$INSTALL_DIR"
tar -xzf "${TMP_DIR}/${ARCHIVE}" -C "$TMP_DIR"
install -m 755 "${TMP_DIR}/nokymac" "${INSTALL_DIR}/nokymac"

if [ -f "${TMP_DIR}/libnokyma_rt_cabi.a" ]; then
  mkdir -p "$LIB_DIR"
  install -m 644 "${TMP_DIR}/libnokyma_rt_cabi.a" "${LIB_DIR}/libnokyma_rt_cabi.a"
  echo "Installed AOT runtime to ${LIB_DIR}/libnokyma_rt_cabi.a"
fi

echo "Installed nokymac to ${INSTALL_DIR}/nokymac"
"${INSTALL_DIR}/nokymac" version
if ! command -v nokymac >/dev/null 2>&1; then
  echo "Tip: add ${INSTALL_DIR} to your PATH: export PATH=\"${INSTALL_DIR}:\$PATH\""
fi
