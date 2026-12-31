# Task: Multi-Module HTTP Origin & Public-Bind Security Gate

Implement a two-module fail-closed HTTP security policy gate (matching MCP/A2A DNS-rebinding and public-bind guards):

1. Module `policy_rules`:
   - `classify_origin(origin, allowlist) -> string`:
     - If `origin` is empty (`""`), return `"CLI"` (non-browser client).
     - If `origin` is `"*"`, return `"DENIED"`.
     - If `origin` matches an exact entry in `allowlist` (ignoring any `"*"` wildcard entries in `allowlist`), return `"ALLOWED"`.
     - Otherwise return `"DENIED"` (fail-closed).
2. Module `gate` (must import from `policy_rules`):
   - `evaluate_http_request(bind_host, has_auth_key, origin, allowlist) -> string`:
     - If (`bind_host == "0.0.0.0"` or `bind_host == "::"`) and `!has_auth_key`, return `"BLOCK:PUBLIC_NO_AUTH"`.
     - Call `classify_origin(origin, allowlist)`:
       - `"DENIED"` -> return `"BLOCK:ORIGIN"`
       - `"CLI"` -> return `"ALLOW:CLI"`
       - `"ALLOWED"` -> return `"ALLOW:CORS:" + origin`

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `policy_rules.nk`, `gate.nk`
- **TypeScript**: `policy_rules.ts`, `gate.ts`
- **Python**: `policy_rules.py`, `gate.py`
- **Rust**: `src/lib.rs`, `src/policy_rules.rs`, `src/gate.rs`
