#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
OUT_BIN="/tmp/nokyma_order_pricing_aot"

echo "1. Building release nokymac + libnokyma_rt_cabi.a..."
cargo build --release -p nokyma-rt-cabi -p nokymac --manifest-path "$ROOT_DIR/Cargo.toml"

echo "2. Compiling order_pricing_aot.nk -> native ELF (-O3 SIMD)..."
"$ROOT_DIR/target/release/nokymac" build --native -o "$OUT_BIN" "$ROOT_DIR/benchmarks/microservice_aot/order_pricing_aot.nk"
strip "$OUT_BIN" || true

BIN_SIZE=$(stat -c%s "$OUT_BIN")
BIN_HUMAN=$(ls -lh "$OUT_BIN" | awk '{print $5}')

echo "3. Executing 1,000 full enterprise quote iterations (JSON + Map + Money + ISO-8601)..."
START_NS=$(date +%s%N)
if command -v /usr/bin/time >/dev/null 2>&1; then
  /usr/bin/time -f "Peak RSS: %M KB" "$OUT_BIN"
else
  "$OUT_BIN"
fi
END_NS=$(date +%s%N)
ELAPSED_MS=$(( (END_NS - START_NS) / 1000000 ))

echo "Stripped ELF size: ${BIN_HUMAN} (${BIN_SIZE} bytes)"
echo "Total elapsed (1,000 iterations): ${ELAPSED_MS} ms"
rm -f "$OUT_BIN"
