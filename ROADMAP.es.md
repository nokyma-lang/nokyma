<p align="right"><a href="ROADMAP.md">English</a> | <strong>Español</strong></p>

# Nokyma (`nokymac`) — Hoja de Ruta de Ingeniería

> **Fuente única de verdad estratégica y técnica del proyecto**, sincronizada con los [**Milestones**](https://github.com/nokyma-lang/nokyma/milestones) e [**Issues**](https://github.com/nokyma-lang/nokyma/issues) oficiales en GitHub en `nokyma`, [`nokyma-examples`](https://github.com/nokyma-lang/nokyma-examples/milestones) y [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground/milestones).

---

## Pregunta Norte (Fases 21–29)

> **¿Puede un agente entregar software correcto y mantenible con menos coste total y menos defectos utilizando Nokyma que utilizando TypeScript, Python o Rust?**

Cada fase a partir de la **Fase 21** se rige por **Gates de Continuidad explícitos (`Gate A` – `Gate E`)** y cubre el ciclo completo de desarrollo asistido por agentes:

`entender → diseñar → generar → compilar → diagnosticar → corregir → probar → mantener`

```mermaid
flowchart LR
    P1_25["Fases 1–25 ✅ COMPLETADAS<br/>Compilador, VM, AOT, --emit-rust,<br/>Perceus, MCP, LSP, i18n, CQRS,<br/>Gate A, Sandbox OS Gate B,<br/>UI PetShop y Evals LLM v2 Gate C"]
    P26["Fase 26 · Ciclo Agente<br/>MCP Ciclo Completo, Inspect<br/>Incremental y Fix-Its"]
    P27["Fase 27 · Gate D/E<br/>Matriz de Paridad Backends<br/>y SLOs por Workload"]
    P28["Fase 28 · Núcleo Semántico<br/>Contratos de Error, Concurrencia<br/>y Conformidad de Drivers"]
    P29["Fase 29 · Drivers Nativos<br/>Migración Progresiva a .nk<br/>bajo Contratos Compartidos"]

    P1_25 --> P26
    P26 --> P27
    P1_25 --> P28
    P28 --> P29
```

---

## Hoja de Ruta Activa (Fases 26–29 🚧)

| Fase / Gate | Repositorio | Milestone e Issues | Criterio de salida |
| :--- | :--- | :--- | :--- |
| **Fase 26** — Experiencia de Agente de Ciclo Completo | `nokyma` | [Milestone #22](https://github.com/nokyma-lang/nokyma/milestone/22): [#90](https://github.com/nokyma-lang/nokyma/issues/90), [#91](https://github.com/nokyma-lang/nokyma/issues/91), [#92](https://github.com/nokyma-lang/nokyma/issues/92), [#93](https://github.com/nokyma-lang/nokyma/issues/93) | Inspección incremental de módulos/símbolos/contratos vía MCP, parches `suggested_fix` aplicables automáticamente, `nokymac test --filter` + bundles de reproducción y mejora medida de `Cost-to-Green` y `repair-success@3` frente al baseline de Fase 25. |
| **Fase 27 (Gate D/E)** — Paridad de Backends y SLOs | `nokyma` | [Milestone #23](https://github.com/nokyma-lang/nokyma/milestone/23): [#94](https://github.com/nokyma-lang/nokyma/issues/94), [#95](https://github.com/nokyma-lang/nokyma/issues/95), [#96](https://github.com/nokyma-lang/nokyma/issues/96), [#97](https://github.com/nokyma-lang/nokyma/issues/97) | Matriz autogenerada `VM`/`IR`/`AOT`/`--emit-rust` con rechazo explícito en `check/build`, suite diferencial ampliada, ergonomía guiada por los fallos de Fase 25 y harness estadístico multieje con SLOs por workload. |
| **Fase 28** — Núcleo Semántico y Garantías de Fallo | `nokyma` | [Milestone #24](https://github.com/nokyma-lang/nokyma/milestone/24): [#108](https://github.com/nokyma-lang/nokyma/issues/108) (tracking), [#109](https://github.com/nokyma-lang/nokyma/issues/109) ✅, [#110](https://github.com/nokyma-lang/nokyma/issues/110), [#111](https://github.com/nokyma-lang/nokyma/issues/111), [#112](https://github.com/nokyma-lang/nokyma/issues/112), [#113](https://github.com/nokyma-lang/nokyma/issues/113), [#114](https://github.com/nokyma-lang/nokyma/issues/114) | Auditoría ([#109](https://github.com/nokyma-lang/nokyma/issues/109)) y propagación `?` (PR [#116](https://github.com/nokyma-lang/nokyma/pull/116)) fusionadas; contratos normativos de error/`Result`, semántica de fallos/cancelación en tareas concurrentes, APIs de drivers externos alineadas, suite de conformidad independiente de implementación y diagnósticos accionables. |
| **Fase 29** — Conformidad y Migración de Drivers Nativos | `nokyma` | [Milestone #25](https://github.com/nokyma-lang/nokyma/milestone/25): [#115](https://github.com/nokyma-lang/nokyma/issues/115) (tracking) | Migración progresiva de drivers Rust externos a implementaciones nativas `.nk` que superen la suite de conformidad de Fase 28 sin romper contratos públicos (issues hijas por definir tras cerrar Fase 28). |

---

## Hitos Completados (Fases 1–25 ✅)

| Fase / Hito | Entregables Verificados |
| :--- | :--- |
| **Fases 1–4** | Memoria lineal Perceus, `interface`/`impl` Liskov, capacidades Zero-Trust, PostgreSQL v3 + Outbox + MongoDB 7 CQRS, schemas OpenAPI 3.1, `ConfigCap`, `JsonDoc`, 11 crates desacoplados, Nativo AOT `-O3` SIMD y paquetes firmados Ed25519. |
| **Fase 5 (`#9`–`#11`)** | Interfaz máquina CLI (`--lang`, `run --json`, `version --json`) y [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground) independiente en 8 idiomas. |
| **Fase 6 (`#12`–`#15`)** | 44 códigos estables `NK0001`–`NK2900` en 8 idiomas, `nokymac explain`, `nokyma-i18n` zero-dependency (13 locales CLDR, `Money` exacto ISO 4217, 22 zonas IANA con DST, plurales, mensajes ICU, `Accept-Language`), `ClockCap` y docs bilingües EN/ES. |
| **Fase 7 (`#16`–`#20`)** | Identidad visual oficial (`assets/logo.jpeg`), **Portal `nokymac doc` v2.1**, **`nokymac fmt`**, **`nokymac lsp`**, **`test "..."` + `assert` + `nokymac test`** y **`nokyma.toml` / `nokyma.lock` + Registro HTTP Ed25519**. |
| **Fase 8 (`#21`–`#24`)** | **`Map[String, V]`** nativo ordenado, **operador `?`** de propagación temprana, **TLS 1.3 `https://`** + **`ConcurrentHttpAcceptor`** + AOT `assert`, plugins oficiales **VS Code / Cursor** e **IntelliJ IDEA** y suite inicial de Evals Multi-LLM. |
| **Fase 9 (`#25`–`#29`)** | **Documentación Versionada en GitHub Pages**, **Runtime Nativo AOT Completo** (`crates/nokyma-rt-cabi`), **Observabilidad Empresarial** (`log_json`, `metrics_prometheus`), **`GracefulShutdown` RAII**, **`PgPoolConfig`**, **`err_context`**, módulos *self-hosted* `std/result.nk` y `std/collections.nk` y `Dockerfile.aot` Distroless. |
| **Fase 10 (`#30`–`#33`)** | **Portal Core Desacoplado (`std/` únicamente)**, Kernel TCP `NetCap` + **`import "std/..."`** + `std/http_client.nk` y `std/resp.nk`, validación declarativa `where` (`std/validation.nk`) y Servidor HTTP Nativo Vivo AOT. |
| **Fases 11–12 (`v1.0.0`)** | AuthN/AuthZ empresarial (`std/auth.nk` JWT HS256 + RBAC, `RequestContext`), genéricos y closures, multithreading AOT (`pthreads`), migraciones SQL (`nokymac migrate`), stack traces y profiler, `v1.0.0` GA. |
| **Fases 13–15** | Contención de sandbox y honestidad radical, solidez de tipos/Perceus y cripto/TLS auditada por defecto (`ed25519-dalek`, `zeroize`, `rustls`), ergonomía LLM, namespaces de módulos, LSP multiarchivo y golden paths. |
| **Fases 16–17** | Vía de escape `--emit-rust`, corpus `llms.txt` failure-first, vectores Wycheproof Ed25519 y aislamiento opcional de módulos cripto/TLS zero-dep experimentales. |
| **Fases 18–19** | Optimización de memoria en VM, optimización de `Map`, JSON AOT zero-copy, medición aislada de RSS con `/usr/bin/time` y gates de regresión de rendimiento. |
| **Fase 20 (`v1.1.0`)** | Higiene de ingeniería (`rustfmt` + `clippy -D warnings` en CI), ADTs genéricos de usuario y `Result[T, E]`, aislamiento por tarea `setjmp` en AOT, autenticación SCRAM-SHA-256 en MongoDB, diagnóstico `NK0203` para imports fuera de raíz, mejoras en `suggested_fix`, PetShop fail-closed (`NOKYMA_STAGE=prod`) + relay desacoplado y estandarización bilingüe EN/ES de `docs/`. |
| **Fase 21 (`#81`–`#83`)** | Migración de todas las suites de integración y CI desde `demo/` raíz a `tests/fixtures/` mínimos, eliminación de `demo/` raíz y consolidación de `nokyma-examples` como fuente única de verdad de ejemplos. |
| **Fase 22 — Gate A (`#84`–`#85`, `playground#6`–`#7`, `examples#5`)** | Restauración de CI verde en Playground (fix `RLIMIT_NPROC` por UID, `pre_exec` async-signal-safe, tests de streaming simultáneo stdout/stderr y `-pgid` kill), fijación de `nokymac v1.1.0` + SHA-256 en Dockerfiles/CI/READMEs, manifiesto único `nokymac manifest` (`docs/manifest.json`) + detector automático de deriva en CI (`scripts/check_docs_drift.py`), y reencuadre de `security_checklist_v1_1*.md` como evidencia interna de ingeniería con test de tiempos experimental acotado. |
| **Fase 23 — Gate B (`playground#8`–`#11`)** | Publicado `nokyma-playground/THREAT_MODEL.md` separando auditoría estática de aislamiento OS; `setrlimit`/`seccomp` fail-closed y `IsolationProfile::UntrustedJob` uniforme para VM (`run`) y AOT (`native`); cierre de `execve` post-arranque (`execveat` en FD 250 `O_CLOEXEC` > `RLIMIT_NOFILE=64`) y fuga `openat` vía namespaces Linux sin privilegios (`pivot_root` rootfs RO mínimo) + Landlock LSM + cgroup v2 `pids.max` opcional; HTTP/1.1 endurecido con `REQUEST_DEADLINE` real por lectura (`408`), TE/trailers RFC 9112 estrictos, `IpRateLimiter` LRU+TTL acotado y suite red-team automatizada (`tests/redteam_phase23.rs`). |
| **Fase 24 (`examples#6`–`#8`)** | UI web interactiva de PetShop en `http://localhost:8080` vía `docker compose up` con `POST /auth/login` emitiendo JWTs HS256, RBAC `USER` (buscador de mascotas) y `ADMIN` (gestor del espacio), dashboard CQRS en vivo y cobertura E2E completa (`401`/`403`/`200`/`201`). |
| **Fase 25 — Gate C (`#86`–`#89`)** | Benchmark LLM v2 neutral multilenguaje (`evals/v2/`): 24 tareas realistas (multi-archivo, bugfix, refactor, manejo de errores, validación, concurrencia y seguridad) con oráculos ocultos externos en Nokyma, TypeScript, Python y Rust (96/96 verificadas en CI); verificadores estrictos reales (`nokymac`, `tsc --strict` + `node --test`, `mypy --strict` + `pytest`, `cargo test`); 3 brazos experimentales justos (Brazo A sin prompt, Brazo B con docs igualadas en ±5% de tokens, Brazo C con bucle de reparación comparable); telemetría JSONL de tokens/USD exactos de API separando `pass@1`/`pass@3` insesgados de `repair-success@3`, `Cost-to-Green`, `Time-to-Green` y `Context Overhead`; flujo de revisión ciega y rúbrica de *Defect Escape Rate* (`evals/v2/RUBRIC.md`) con veredicto honesto en [`evals/v2/RESULTS.md`](evals/v2/RESULTS.md). |
