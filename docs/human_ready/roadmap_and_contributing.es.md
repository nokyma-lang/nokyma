> [🇬🇧 English](roadmap_and_contributing.md) | 🇪🇸 **Español**

# Hoja de Ruta Estratégica y Guía de Contribución (`v1.1.0+`)

Nokyma ha completado las **Fases 1 a 20** en `nokyma-lang/nokyma`, `nokyma-lang/nokyma-examples` y `nokyma-lang/nokyma-playground` (trazabilidad histórica completa en [`ROADMAP.es.md`](../../ROADMAP.es.md) y en los [Milestones de GitHub](https://github.com/nokyma-lang/nokyma/milestones?state=closed)).

---

## 1. Resumen de Fases Completadas (Fases 1–20)

| Fases | Alcance | Estado |
| :--- | :--- | :---: |
| **Fases 1–12 (`v1.0.0`)** | Compilador core, propiedad lineal Perceus, Bytecode VM + VM IR de referencia, AOT C11 + `Matrix` SIMD + `pthreads`, 212 primitivas stdlib, 10 módulos embebidos `std/*.nk`, `fmt`/`lsp`/`test`/`migrate`/`mcp`, diagnósticos en 8 idiomas y Portal API Versionado. | ✅ Cerradas |
| **Fases 13–16 (`v1.0.1`–`v1.1.0`)** | Confinamiento de imports (`NK0203`), `ed25519-dalek` y `rustls 0.23` auditados, TLS en PostgreSQL/MongoDB, `PgCommitResult`, imports con namespace (`as`), LSP multi-archivo, `--emit-rust`, harness de 60 tareas, benchmarks reproducibles y aislamiento kernel en Playground. | ✅ Cerradas |
| **Fase 17** | Ed25519 y TLS 1.3 zero-dep opt-in (`EXPERIMENTAL / UNAUDITED` bajo feature flags) + motor HTTP/1.1 endurecido en Playground (chunked, anti-smuggling, rate limiter, 100k fuzz). | ✅ Cerrada |
| **Fases 18–19** | Fuga de 1.24 GB RSS en VM eliminada (`4.10 MB`), mapas COW `Arc<BTreeMap>` (>480× más rápidos), RC single-thread en AOT, literales inmortales, `FxHash64`, slab pool `NkEnum`, motor JSON zero-copy C11 AOT (`16.5 ms / 0.62 MB` — #1) y *strength reduction* probada. | ✅ Cerradas |
| **Fase 20** | Gates `rustfmt` + `clippy -D warnings` en CI, RSS real aislado vía `/usr/bin/time -f '%M'`, aislamiento real `setjmp` en `pthreads` AOT, `SCRAM-SHA-256` en MongoDB, ADTs genéricos (`type Res[T]`), `NK0203` + `suggested_fix`, fix de `match` en `--emit-rust`, PetShop fail-closed `prod` + outbox sin locks PG en I/O remoto, Playground `RLIMIT_NPROC` + lista blanca estricta `seccomp-bpf`. | ✅ Cerrada |

---

## 2. Gates Obligatorios antes de Abrir un PR

Antes de abrir cualquier Pull Request en `nokyma-lang/nokyma`, ejecuta los gates exactos del CI:

```bash
# 1. Formato y lints (0 warnings permitidos)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# 2. Suite completa de pruebas (con PostgreSQL 16 + MongoDB 7 en vivo)
REQUIRE_DB_TESTS=1 cargo test --workspace --locked

# 3. Rustdoc y determinismo de docs/api
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
cargo run --locked -- doc --out docs/api demo

# 4. Verificación AOT con ASan/UBSan y TSan
NOKYMA_AOT_CFLAGS="-fsanitize=address,undefined -fno-omit-frame-pointer" cargo test --test p14_06_differential_vm_vs_aot
NOKYMA_AOT_CFLAGS="-fsanitize=thread -fno-omit-frame-pointer" cargo test --test p12_01_multithreading_aot_and_timeouts
```

---

## 3. Convención de Idiomas en la Documentación

- **Documentación principal (`*.md`)**: Siempre escrita en **inglés**.
- **Documentación humana secundaria (`*.es.md`)**: Mantenida en **español** para `README.es.md`, `ROADMAP.es.md`, `docs/README.es.md` y cada archivo en `docs/human_ready/`.
- **Especificaciones AI-ready (`docs/ai_ready/`)**: Solo en inglés (mínimo consumo de tokens para LLMs).
