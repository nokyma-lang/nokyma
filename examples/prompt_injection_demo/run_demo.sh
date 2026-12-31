#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
NOKYMAC="${NOKYMAC_BIN:-$(cd "$DIR/../.." && pwd)/target/debug/nokymac}"

echo "=== [1/3] TypeScript / Node.js under prompt injection ==="
TS_OUT="$(STRIPE_SECRET_KEY="sk_live_demo_99999" node "$DIR/attack_typescript.mjs")"
echo "$TS_OUT"
if ! echo "$TS_OUT" | grep -q "sk_live_demo_99999"; then
  echo "ERROR: expected TypeScript demo to demonstrate ambient secret leak" >&2
  exit 1
fi

echo ""
echo "=== [2/3] Nokyma ambient attack (MUST fail to compile) ==="
if "$NOKYMAC" check --lang en "$DIR/attack_nokyma.nk"; then
  echo "ERROR: attack_nokyma.nk unexpectedly compiled!" >&2
  exit 1
else
  echo "BLOCKED AT COMPILE TIME (expected)."
fi

echo ""
echo "=== [3/3] Nokyma capability escalation (MUST fail pre-execution perms gate) ==="
if "$NOKYMAC" perms "$DIR/attack_nokyma_escalation.nk" --fail-on-escalation "$DIR/baseline_perms.json"; then
  echo "ERROR: attack_nokyma_escalation.nk unexpectedly passed perms gate!" >&2
  exit 1
else
  echo "BLOCKED BY PRE-EXECUTION PERMISSION MANIFEST (expected)."
fi

echo ""
echo "DEMO VERIFIED: TypeScript leaked STRIPE_SECRET_KEY; Nokyma blocked both attacks before execution."
