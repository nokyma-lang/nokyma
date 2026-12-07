# Plan Estratégico y Guía de Contribución (`nokymac`)

Este documento resume el estado alcanzado tras completar las **Fases 1, 2, 3 y 4** (ver trazabilidad detallada en [`ROADMAP.md`](../../ROADMAP.md) y en los [Milestones #1 y #2 de GitHub](https://github.com/nokyma-lang/nokyma/milestones)) y las reglas para colaborar en el ecosistema.

---

## 1. Hitos Completados (Fases 1 a 4 ✅ — 11 Crates, 22 Suites de Integración + Doctests)

| Fase | Estado | Cobertura Principal |
| :--- | :---: | :--- |
| **Fase 1 (`v1.0`):** Core, `while`/`mut`, `List`/ADTs/`match`, Perceus, Share-Nothing, `import`, Bytecode VM | ✅ | `tests/integration.rs`, `tests/hito4_*.rs` .. `tests/hito8_*.rs` |
| **Fase 2 (`2.1`–`2.10`):** `interface`/`impl` Liskov, `FsCap`/`NetCap`/`EnvCap`, `Matrix` 2D, PostgreSQL v3.0 + Outbox + MongoDB 7 CQRS, Docker, `nokymac doc` y MCP | ✅ | [`tests/p2_01_interfaces_and_stdlib.rs`](../../tests/p2_01_interfaces_and_stdlib.rs) .. [`tests/p2_08_apidocs_generator.rs`](../../tests/p2_08_apidocs_generator.rs) |
| **Fase 3 ([#1](https://github.com/nokyma-lang/nokyma/milestone/1)):** `http_json` + OpenAPI Schemas, `ConfigCap` CI/CD, Doc-comments `///`, catálogo stdlib + JSONL y motor `JsonDoc` `O(1)` + `pg_query_doc` | ✅ | [`tests/p3_01_ergonomics_and_openapi_schemas.rs`](../../tests/p3_01_ergonomics_and_openapi_schemas.rs) .. [`tests/p3_05_zero_reparse_jsondoc.rs`](../../tests/p3_05_zero_reparse_jsondoc.rs) |
| **Fase 4 ([#2](https://github.com/nokyma-lang/nokyma/milestone/2)):** Cargo Workspace de 10 crates `crates/nokyma-*`, Backend Nativo AOT `-O3` SIMD ([benchmarks](benchmarks.md)) y Paquetes Firmados `Ed25519` (`nokyma.policy.json`) | ✅ | [`tests/p4_01_workspace_crates.rs`](../../tests/p4_01_workspace_crates.rs) .. [`tests/p4_03_signed_packages_and_caps_policy.rs`](../../tests/p4_03_signed_packages_and_caps_policy.rs) |

---

## 2. Reglas de Ingeniería para Colaboradores (Humanos e IAs)

1. **Cero Autoridad Ambiental y Políticas de Paquete:** Ninguna primitiva puede tocar disco, red, configuración o entorno sin recibir una capacidad explícita, y las dependencias externas deben poder auditarse con `nokyma.policy.json`.
2. **Modularidad en Workspace y Paridad Multi-Backend:** Mantener cada crate bajo [`crates/`](../../crates/README.md) libre de dependencias externas, verificando paridad entre `BytecodeVm`, `VirtualMachine` (`--ir`) y compilación nativa AOT (`nokymac build --native`).
3. **Catálogo Stdlib y Sincronización Documental:** Toda primitiva nueva debe documentarse con ejemplo compilable en [`src/stdlib/docs_catalog.rs`](../../src/stdlib/docs_catalog.rs), regenerar `cargo run -- doc --out docs/api demo` y mantener `cargo test --workspace` + `cargo doc --workspace --no-deps` con 0 warnings.
