#!/usr/bin/env bash
set -euo pipefail

# Nokyma v1.0.0 GA one-line installer with SHA-256 verification.
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/nokyma-lang/nokyma/main/scripts/install.sh | sh
#   NOKYMA_VERSION=v1.0.0 curl -fsSL https://raw.githubusercontent.com/nokyma-lang/nokyma/main/scripts/install.sh | sh

REPO="nokyma-lang/nokyma"
INSTALL_DIR="${NOKYMA_INSTALL_DIR:-$HOME/.local/bin}"
VERSION="${NOKYMA_VERSION:-latest}"

OS="$(uname -s)"
ARCH="$(uname -m)"

if [ "$OS" != "Linux" ] || [ "$ARCH" != "x86_64" ]; then
  echo "Prebuilt binaries currently target Linux x86_64 (detected: ${OS}/${ARCH})." >&2
  echo "Build from source: cargo install --git https://github.com/${REPO} nokymac" >&2
  exit 1
fi

if [ "$VERSION" = "latest" ]; then
  BASE_URL="https://github.com/${REPO}/releases/latest/download"
  ARCHIVE="nokymac-linux-x86_64.tar.gz"
else
  BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
  ARCHIVE="nokymac-${VERSION}-x86_64-unknown-linux-gnu.tar.gz"
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Downloading ${ARCHIVE} from ${BASE_URL}..."
curl -fsSL "${BASE_URL}/${ARCHIVE}" -o "${TMP_DIR}/${ARCHIVE}"
curl -fsSL "${BASE_URL}/${ARCHIVE}.sha256" -o "${TMP_DIR}/${ARCHIVE}.sha256"

echo "Verifying SHA-256 checksum..."
(cd "$TMP_DIR" && sha256sum -c "${ARCHIVE}.sha256")

mkdir -p "$INSTALL_DIR"
tar -xzf "${TMP_DIR}/${ARCHIVE}" -C "$TMP_DIR"
install -m 755 "${TMP_DIR}/nokymac" "${INSTALL_DIR}/nokymac"

echo "Installed nokymac to ${INSTALL_DIR}/nokymac"
"${INSTALL_DIR}/nokymac" version
if ! command -v nokymac >/dev/null 2>&1; then
  echo "Tip: add ${INSTALL_DIR} to your PATH: export PATH=\"${INSTALL_DIR}:\$PATH\""
fi
