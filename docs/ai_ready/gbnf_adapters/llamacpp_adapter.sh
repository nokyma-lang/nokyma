#!/usr/bin/env bash
# Constrained-decoding adapter for llama.cpp using docs/ai_ready/nokyma.gbnf.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
GBNF_FILE="${GBNF_FILE:-${SCRIPT_DIR}/../nokyma.gbnf}"
LLAMA_BIN="${LLAMA_BIN:-llama-cli}"
MODEL="${MODEL:?Set MODEL=/path/to/model.gguf}"
PROMPT="${1:-Write a Nokyma program with a refined type Age = Int where value >= 13 and main().}"

OUT_FILE="$(mktemp /tmp/nokyma_llamacpp_XXXXXX.nk)"
trap 'rm -f "$OUT_FILE"' EXIT

"${LLAMA_BIN}" \
  -m "${MODEL}" \
  --grammar-file "${GBNF_FILE}" \
  --temp 0.1 \
  -n 512 \
  -p "${PROMPT}" \
  --no-display-prompt > "${OUT_FILE}"

cat "${OUT_FILE}"
if command -v nokymac >/dev/null 2>&1; then
  nokymac check --json "${OUT_FILE}"
fi
