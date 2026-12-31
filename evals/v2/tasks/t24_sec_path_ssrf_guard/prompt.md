# Task: Path Confinement & Anti-SSRF Allowlist Guard

Implement two fail-closed security validators:
1. `is_safe_rel_path(rel_path) -> Bool`:
   - Reject empty paths, paths starting with `/` or `\`, paths containing `\`, or any `/`-separated segment equal to `..`.
   - Return `true` otherwise.
2. `is_allowed_egress_host(host, allowlist) -> Bool`:
   - Reject empty host, `"localhost"`, `"127.0.0.1"`, `"::1"`, `"0.0.0.0"`, any `"169.254."` (cloud metadata), or `"10."` private IP prefix — EVEN IF accidentally present in `allowlist`.
   - Return `true` iff `host` matches an exact entry in `allowlist`.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `sec_guard.nk`
- **TypeScript**: `sec_guard.ts`
- **Python**: `sec_guard.py`
- **Rust**: `src/lib.rs`
