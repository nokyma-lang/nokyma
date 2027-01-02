# Multi-File Failure Reproduction & Shareable Reports / Reproducción Multiarchivo e Informes Compartibles

[Core #298](https://github.com/nokyma-lang/nokyma/issues/298) · Available on beta source checkouts (after `v0.10.0-beta.4`). Disponible en compilaciones desde fuente posteriores a `v0.10.0-beta.4`. Complements [#287](https://github.com/nokyma-lang/nokyma/issues/287) with a consumer of its causal task/call trace model.

---

## Private Local Bundles vs. Shareable Redacted Reports

Nokyma strictly separates **explicit local reproduction** from **source-free shareable diagnostics**:

| Property | Local Private Bundle (`--repro-dir <dir>`) | Shareable Report (`--repro-shareable <file>` or `shareable_report.json`) |
| :--- | :--- | :--- |
| **Schema / Mode** | `nokyma.repro_manifest.v2` (`local_private`) | `nokyma.shareable_report.v1` (`shareable_redacted`) |
| **Source files** | Captured under `files/<rel_path>` with SHA-256 checksums | **Omitted by default** (`sources_included: false`, `included: false` per file) |
| **Environment vars** | Not captured (`env_captured: false`) | Not captured (`env_captured: false`) |
| **Secret redaction** | Raw local diagnostic kept for local debugging | Redacts host paths, quoted literals, user assertion/contract messages, auth headers, token prefixes, key/value secrets, and DB URLs |
| **Replayable?** | `reproducible: true` when all local imports were captured | `reproducible: false`, `insufficient_for_replay: true` (refused by `nokymac repro replay`) |

---

## Failure Classification

Both manifests and shareable reports distinguish **external data errors** from **VM invariants**:

- `external_data_error`: runtime input/data errors (`NK2401` division by zero, `NK2402` out of bounds, `jdoc_*` / `json_parse` / `parse_int` / `parse_float` mismatches).
- `budget_or_capability`: `NK2201` step budget, `NK2202` memory budget, `NK2301` capability denial.
- `contract_violation`: `NK2101` / `assert` / `requires` / `ensures` / `where` violations.
- `static_diagnostic`: compile-time lex, parse, module, typecheck, or backend errors (`NK0xxx`, `NK1xxx`, `NK26xx`).
- `vm_invariant`: unexpected internal VM invariant failures (`NK2900`).

---

## Safe Replay Guarantees (`nokymac repro replay`)

- **Cross-directory replay:** A local multi-file bundle can be moved to another machine or directory and replayed with `nokymac repro replay --json <bundle_dir>`.
- **Fail-closed on missing or tampered dependencies:** Missing files or SHA-256 checksum mismatches abort replay explicitly instead of simulating success.
- **No network, credentials, or business writes:** Replay executes strictly in pure VM mode with zero host capabilities (`FsCap`, `NetCap`, `EnvCap`, `PgCap` are never granted).
- **Refuses shareable reports:** Passing a `shareable_redacted` report to `nokymac repro replay` exits non-zero with `"Insufficient evidence to replay"`.

---

EN — When an imported file fails to parse, `check` keeps the entry point in `repro.nk` and both files under `files/`. Replay and the shareable report identify the imported file as the failure location.

ES — Si falla el análisis de un archivo importado, `check` conserva la entrada en `repro.nk` y ambos archivos en `files/`. La reproducción y el informe compartible sitúan el error en el archivo importado.

## CLI Usage & Executable Example / Uso y Ejemplo Ejecutable

```bash
# 1. Capture an explicit local multi-file bundle (also writes shareable_report.json)
nokymac run --json --repro-dir ./repro_bundle main.nk

# 2. Emit ONLY a source-free redacted shareable report
nokymac run --json --repro-shareable ./report.json main.nk

# 3. Replay a local bundle from any directory (pure, no network/credentials)
nokymac repro replay --json ./repro_bundle
```

Valid pure entry example verified by `nokymac check`:

```nokyma
fn compute(x: Int, d: Int) -> Int {
    if d == 0 {
        return 0
    }
    return x / d
}

fn main() -> Int {
    return compute(42, 7)
}
```
