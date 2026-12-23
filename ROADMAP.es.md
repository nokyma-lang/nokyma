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
    S0["Paso 0 · Estabilización Inmediata<br/>Sync docs AI, códigos NK ownership,<br/>fix LSP, Playground y Examples"]
    P28["Paso 1 · Cerrar Fase 28<br/>Drivers Result[T,DriverError],<br/>Conformidad, Diagnósticos y rust_emit IR"]
    P26["Paso 2 · Fase 26 · Agent UX<br/>MCP Completo, Inspect Incremental,<br/>Fix-Its y Delta Evals v2"]
    P27["Paso 3 · Fase 27 · Gate D/E<br/>Matriz de Paridad Backends, Ergonomía<br/>y SLOs por Workload"]
    V12["Hito · Base Sólida v1.2<br/>Construir apps reales en Nokyma<br/>de extremo a extremo con agentes IA"]
    P29["Fase 29 · DIFERIDA / Post-v1.2<br/>Drivers Nativos en .nk (#115)<br/>(tras validar v1.2 en producción)"]

    P1_25 --> S0
    S0 --> P28
    P28 --> P26
    P26 --> P27
    P27 --> V12
    V12 -.-> P29
```

---

## Hoja de Ruta Activa (Orden Secuencial de Ejecución 🚧)

| Orden / Fase | Repositorio | Milestone e Issues | Criterio de salida |
| :--- | :--- | :--- | :--- |
| **Paso 0** — Estabilización Inmediata | `nokyma`, `nokyma-examples`, `nokyma-playground` | `nokyma`: [#160](https://github.com/nokyma-lang/nokyma/issues/160), [#161](https://github.com/nokyma-lang/nokyma/issues/161)<br/>`examples`: [#14](https://github.com/nokyma-lang/nokyma-examples/issues/14), [#15](https://github.com/nokyma-lang/nokyma-examples/issues/15), [#16](https://github.com/nokyma-lang/nokyma-examples/issues/16)<br/>`playground`: [#16](https://github.com/nokyma-lang/nokyma-playground/issues/16), [#18](https://github.com/nokyma-lang/nokyma-playground/issues/18), [#19](https://github.com/nokyma-lang/nokyma-playground/issues/19) | Documentación AI-first (`llms.txt`, `system_prompt_compact.md`, `grammar.ebnf`) sincronizada con `Result[T,E]`/`Option[T]`/`borrow mut`; errores de ownership clasificados con códigos `NKxxxx` y fix de `NK0000` en LSP; corregidos la UI web de solo lectura, límites del proxy, código muerto, snippets y `nightly_compat.yml` en Playground; higiene de seguridad/env/centavos en PetShop y docs/CI en Examples. |
| **Paso 1 — Fase 28** — Núcleo Semántico y Garantías de Fallo | `nokyma` | [Milestone #24](https://github.com/nokyma-lang/nokyma/milestone/24): [#108](https://github.com/nokyma-lang/nokyma/issues/108) (tracking), [#109](https://github.com/nokyma-lang/nokyma/issues/109) ✅, [#110](https://github.com/nokyma-lang/nokyma/issues/110) ✅, [#111](https://github.com/nokyma-lang/nokyma/issues/111) ✅, [#156](https://github.com/nokyma-lang/nokyma/issues/156) ✅, [#112](https://github.com/nokyma-lang/nokyma/issues/112), [#113](https://github.com/nokyma-lang/nokyma/issues/113), [#114](https://github.com/nokyma-lang/nokyma/issues/114), [#150](https://github.com/nokyma-lang/nokyma/issues/150), [#162](https://github.com/nokyma-lang/nokyma/issues/162) | Auditoría, specs normativas de error/concurrencia, `Option[T]` (`#148`), ownership lineal en ADTs (`#149`), fundaciones internas de `driver-error`/PG (`#151`–`#155`) y `borrow`/`borrow mut` sólido (`#156`–`#159`) ya están fusionados; completar conexión de `Result[T, DriverError]` en drivers externos (`#112`), suite de conformidad independiente (`#113`), diagnósticos accionables (`#114`), IR compartido con ownership para `--emit-rust` (`#150`) y `?` para `Option[T]` / `std/option.nk` / ergonomía unificada de `Result` (`#162`). |
| **Paso 2 — Fase 26** — Experiencia de Agente de Ciclo Completo | `nokyma` | [Milestone #22](https://github.com/nokyma-lang/nokyma/milestone/22): [#90](https://github.com/nokyma-lang/nokyma/issues/90), [#91](https://github.com/nokyma-lang/nokyma/issues/91), [#92](https://github.com/nokyma-lang/nokyma/issues/92), [#93](https://github.com/nokyma-lang/nokyma/issues/93), [#163](https://github.com/nokyma-lang/nokyma/issues/163) | Corregir imports `std/` inline en MCP y eliminar hack `Tensor(100)` añadiendo `nokyma_test`, `nokyma_fmt` y `nokyma_stdlib` (`#163`); inspección incremental de módulos/símbolos/contratos vía MCP (`#90`), parches `suggested_fix` aplicables automáticamente (`#91`), `nokymac test --filter` + bundles de reproducción (`#92`), mapa compacto de arquitectura (`Next.md`) y mejora medida de `Cost-to-Green` y `repair-success@3` frente al baseline de Fase 25 (`#93`). |
| **Paso 3 — Fase 27 (Gate D/E)** — Paridad de Backends, SLOs y `v1.2.0` | `nokyma`, `nokyma-playground` | [Milestone #23](https://github.com/nokyma-lang/nokyma/milestone/23): [#94](https://github.com/nokyma-lang/nokyma/issues/94), [#95](https://github.com/nokyma-lang/nokyma/issues/95), [#96](https://github.com/nokyma-lang/nokyma/issues/96), [#97](https://github.com/nokyma-lang/nokyma/issues/97)<br/>`playground`: [#17](https://github.com/nokyma-lang/nokyma-playground/issues/17) | Matriz autogenerada `VM`/`IR`/`AOT`/`--emit-rust` con rechazo explícito en `check/build`, suite diferencial ampliada, ergonomía guiada por los fallos de Fase 25, harness estadístico multieje con SLOs por workload y aislamiento seccomp-bpf para Linux `aarch64` (`playground#17`, desbloqueando PR `#14`) alineado en `v1.2.0`. |
| **Fase 29 (Diferida — Post-`v1.2`)** — Conformidad y Migración de Drivers Nativos | `nokyma` | [Milestone #25](https://github.com/nokyma-lang/nokyma/milestone/25): [#115](https://github.com/nokyma-lang/nokyma/issues/115) (tracking) | **Pausada intencionalmente hasta completar `v1.2` y validarla con aplicaciones reales.** Migración progresiva de drivers Rust externos a implementaciones nativas `.nk` que superen la suite de conformidad de Fase 28 sin romper contratos públicos. |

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
