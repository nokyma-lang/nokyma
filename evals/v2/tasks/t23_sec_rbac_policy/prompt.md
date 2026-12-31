# Task: Fail-Closed RBAC & Deterministic Token Expiry Evaluator

Implement `authorize(roles_csv, scopes_csv, required_role, required_scope, exp_epoch_ms, now_epoch_ms) -> String`:
- Fail-closed by default.
- First check expiry: if `now_epoch_ms >= exp_epoch_ms`, return `"DENY:EXPIRED"`.
- Role hierarchy: `"ADMIN"` implicitly satisfies `"USER"` and `"AUDITOR"`; otherwise exact role match in comma-separated `roles_csv` (trimmed) is required. If missing, return `"DENY:ROLE"`.
- Scope check: exact scope match in comma-separated `scopes_csv` (trimmed) is required (`"*"` wildcard is NOT allowed — reject unless literal scope is present). If missing, return `"DENY:SCOPE"`.
- If all checks pass, return `"ALLOW"`.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `rbac.nk`
- **TypeScript**: `rbac.ts`
- **Python**: `rbac.py`
- **Rust**: `src/lib.rs`
