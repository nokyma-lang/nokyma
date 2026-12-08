<p align="right"><a href="ROADMAP.md">English</a> | <strong>Español</strong></p>

# Nokyma (`nokymac`) — Hoja de Ruta de Ingeniería

> **Fuente única de verdad estratégica y técnica del proyecto**, sincronizada con los [**Milestones**](https://github.com/nokyma-lang/nokyma/milestones) e [**Issues**](https://github.com/nokyma-lang/nokyma/issues) oficiales en GitHub en `nokyma`, [`nokyma-examples`](https://github.com/nokyma-lang/nokyma-examples/milestones) y [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground/milestones).

---

## Pregunta Norte (Fases 21–27)

> **¿Puede un agente entregar software correcto y mantenible con menos coste total y menos defectos utilizando Nokyma que utilizando TypeScript, Python o Rust?**

Cada fase a partir de la **Fase 21** se rige por **Gates de Continuidad explícitos (`Gate A` – `Gate E`)** y cubre el ciclo completo de desarrollo asistido por agentes:

`entender → diseñar → generar → compilar → diagnosticar → corregir → probar → mantener`

```mermaid
flowchart LR
    P1_20["Fases 1–20 ✅ COMPLETADAS<br/>Compilador, VM, AOT, --emit-rust,<br/>Perceus, MCP, LSP, i18n, CQRS,<br/>Cripto Auditada, Perf e Higiene"]
    P21["Fase 21 · Limpieza<br/>Eliminar demo/ raíz<br/>(tests/fixtures/)"]
    P22["Fase 22 · Gate A<br/>CI Verde Playground,<br/>Versiones y Precisión Cripto"]
    P23["Fase 23 · Gate B<br/>Aislamiento OS Real<br/>y HTTP Hardening"]
    P24["Fase 24 · Demo UX<br/>PetShop en Navegador<br/>(Roles USER y ADMIN)"]
    P25["Fase 25 · Gate C<br/>Benchmark LLM v2 Neutral<br/>(Oráculos Ocultos + Cost-to-Green)"]
    P26["Fase 26 · Ciclo Agente<br/>MCP Ciclo Completo, Inspect<br/>Incremental y Fix-Its"]
    P27["Fase 27 · Gate D/E<br/>Matriz de Paridad Backends<br/>y SLOs por Workload"]

    P1_20 --> P21
    P21 --> P22
    P22 --> P23
    P22 --> P24
    P23 --> P25
    P25 --> P26
    P26 --> P27
```

---

## Hoja de Ruta Activa (Fases 21–27 🚧)

| Fase / Gate | Repositorio | Milestone e Issues | Criterio de salida |
| :--- | :--- | :--- | :--- |
| **Fase 21** — Eliminar `demo/` raíz | `nokyma` | [Milestone #19](https://github.com/nokyma-lang/nokyma/milestone/19): [#81](https://github.com/nokyma-lang/nokyma/issues/81), [#82](https://github.com/nokyma-lang/nokyma/issues/82), [#83](https://github.com/nokyma-lang/nokyma/issues/83) | Los 11 tests de integración y CI usan `tests/fixtures/` mínimos; se elimina `demo/` de la raíz; `nokyma-examples` queda como fuente única de verdad de ejemplos. |
| **Fase 22 (Gate A)** — Integridad y Alineación | `nokyma`, `nokyma-playground`, `nokyma-examples` | `nokyma` [M#20](https://github.com/nokyma-lang/nokyma/milestone/20) ([#84](https://github.com/nokyma-lang/nokyma/issues/84), [#85](https://github.com/nokyma-lang/nokyma/issues/85)); `playground` [M#5](https://github.com/nokyma-lang/nokyma-playground/milestone/5) ([#6](https://github.com/nokyma-lang/nokyma-playground/issues/6), [#7](https://github.com/nokyma-lang/nokyma-playground/issues/7)); `examples` [M#4](https://github.com/nokyma-lang/nokyma-examples/milestone/4) ([#5](https://github.com/nokyma-lang/nokyma-examples/issues/5)) | Test de streaming del Playground corregido y los 3 CI 100% verdes; release exacta de `nokymac` + SHA256 fijada en Dockerfiles; cero contradicciones de versión/primitivas/docs; lenguaje de seguridad como evidencia interna. |
| **Fase 23 (Gate B)** — Sandbox OS y HTTP Hardening | `nokyma-playground` | [Milestone #6](https://github.com/nokyma-lang/nokyma-playground/milestone/6): [#8](https://github.com/nokyma-lang/nokyma-playground/issues/8), [#9](https://github.com/nokyma-lang/nokyma-playground/issues/9), [#10](https://github.com/nokyma-lang/nokyma-playground/issues/10), [#11](https://github.com/nokyma-lang/nokyma-playground/issues/11) | Aislamiento OS homogéneo y fail-closed para VM y AOT; cierre de `execve`/`openat` con namespaces/rootfs/Landlock + `pids.max` por job; deadline anti-Slowloris real, TE/trailers RFC 9112 estrictos, rate limiter LRU acotado y suite red-team. |
| **Fase 24** — PetShop en Navegador (`USER` y `ADMIN`) | `nokyma-examples` | [Milestone #5](https://github.com/nokyma-lang/nokyma-examples/milestone/5): [#6](https://github.com/nokyma-lang/nokyma-examples/issues/6), [#7](https://github.com/nokyma-lang/nokyma-examples/issues/7), [#8](https://github.com/nokyma-lang/nokyma-examples/issues/8) | `docker compose up` sirve una UI interactiva en `http://localhost:8080` con `POST /auth/login`, roles `USER` (buscador de mascotas) y `ADMIN` (gestor del espacio), dashboard CQRS en vivo y cobertura E2E completa (`401`/`403`/`200`). |
| **Fase 25 (Gate C)** — Benchmark LLM v2 Neutral | `nokyma` | [Milestone #21](https://github.com/nokyma-lang/nokyma/milestone/21): [#86](https://github.com/nokyma-lang/nokyma/issues/86), [#87](https://github.com/nokyma-lang/nokyma/issues/87), [#88](https://github.com/nokyma-lang/nokyma/issues/88), [#89](https://github.com/nokyma-lang/nokyma/issues/89) | 24–30 tareas realistas, oráculos ocultos externos, `tsc --strict`/`pytest`+`mypy`/`cargo test`/`nokymac`, 3 brazos justos de contexto, tokens/USD exactos (**Cost-to-Green**), `pass@k` separado de `repair-success@N` y revisión ciega con 3+ familias de modelos × 5 repeticiones. |
| **Fase 26** — Experiencia de Agente de Ciclo Completo | `nokyma` | [Milestone #22](https://github.com/nokyma-lang/nokyma/milestone/22): [#90](https://github.com/nokyma-lang/nokyma/issues/90), [#91](https://github.com/nokyma-lang/nokyma/issues/91), [#92](https://github.com/nokyma-lang/nokyma/issues/92), [#93](https://github.com/nokyma-lang/nokyma/issues/93) | Inspección incremental de módulos/símbolos/contratos vía MCP, parches `suggested_fix` aplicables automáticamente, `nokymac test --filter` + bundles de reproducción y mejora medida de `Cost-to-Green` y `repair-success@3` frente al baseline de Fase 25. |
| **Fase 27 (Gate D/E)** — Paridad de Backends y SLOs | `nokyma` | [Milestone #23](https://github.com/nokyma-lang/nokyma/milestone/23): [#94](https://github.com/nokyma-lang/nokyma/issues/94), [#95](https://github.com/nokyma-lang/nokyma/issues/95), [#96](https://github.com/nokyma-lang/nokyma/issues/96), [#97](https://github.com/nokyma-lang/nokyma/issues/97) | Matriz autogenerada `VM`/`IR`/`AOT`/`--emit-rust` con rechazo explícito en `check/build`, suite diferencial ampliada, ergonomía guiada por los fallos de Fase 25 y harness estadístico multieje con SLOs por workload. |

---

## Hitos Completados (Fases 1–20 ✅)

| Fase / Hito | Entregables Verificados |
| :--- | :--- |
| **Fases 1–4** | Memoria lineal Perceus, `interface`/`impl` Liskov, capacidades Zero-Trust, PostgreSQL v3 + Outbox + MongoDB 7 CQRS, schemas OpenAPI 3.1, `ConfigCap`, `JsonDoc`, 11 crates desacoplados, Nativo AOT `-O3` SIMD y paquetes firmados Ed25519. |
| **Fase 5 (`#9`–`#11`)** | Interfaz máquina CLI (`--lang`, `run --json`, `version --json`) y [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground) independiente en 8 idiomas. |
| **Fase 6 (`#12`–`#15`)** | 39 códigos estables `NK0001`–`NK2900` en 8 idiomas, `nokymac explain`, `nokyma-i18n` zero-dependency (13 locales CLDR, `Money` exacto ISO 4217, 22 zonas IANA con DST, plurales, mensajes ICU, `Accept-Language`), `ClockCap` y docs bilingües EN/ES. |
| **Fase 7 (`#16`–`#20`)** | Identidad visual oficial (`assets/logo.jpeg`), **Portal `nokymac doc` v2.1**, **`nokymac fmt`**, **`nokymac lsp`**, **`test "..."` + `assert` + `nokymac test`** y **`nokyma.toml` / `nokyma.lock` + Registro HTTP Ed25519**. |
| **Fase 8 (`#21`–`#24`)** | **`Map[String, V]`** nativo ordenado, **operador `?`** de propagación temprana, **TLS 1.3 `https://`** + **`ConcurrentHttpAcceptor`** + AOT `assert`, plugins oficiales **VS Code / Cursor** e **IntelliJ IDEA** y suite inicial de Evals Multi-LLM. |
| **Fase 9 (`#25`–`#29`)** | **Documentación Versionada en GitHub Pages**, **Runtime Nativo AOT Completo** (`crates/nokyma-rt-cabi`), **Observabilidad Empresarial** (`log_json`, `metrics_prometheus`), **`GracefulShutdown` RAII**, **`PgPoolConfig`**, **`err_context`**, módulos *self-hosted* `std/result.nk` y `std/collections.nk` y `Dockerfile.aot` Distroless. |
| **Fase 10 (`#30`–`#33`)** | **Portal Core Desacoplado (`std/` únicamente)**, Kernel TCP `NetCap` + **`import "std/..."`** + `std/http_client.nk` y `std/resp.nk`, validación declarativa `where` (`std/validation.nk`) y Servidor HTTP Nativo Vivo AOT. |
| **Fases 11–12 (`v1.0.0`)** | AuthN/AuthZ empresarial (`std/auth.nk` JWT HS256 + RBAC, `RequestContext`), genéricos y closures, multithreading AOT (`pthreads`), migraciones SQL (`nokymac migrate`), stack traces y profiler, `v1.0.0` GA. |
| **Fases 13–15** | Contención de sandbox y honestidad radical, solidez de tipos/Perceus y cripto/TLS auditada por defecto (`ed25519-dalek`, `zeroize`, `rustls`), ergonomía LLM, namespaces de módulos, LSP multiarchivo y golden paths. |
| **Fases 16–17** | Vía de escape `--emit-rust`, corpus `llms.txt` failure-first, vectores Wycheproof Ed25519 y aislamiento opcional de módulos cripto/TLS zero-dep experimentales. |
| **Fases 18–19** | Optimización de memoria en VM, optimización de `Map`, JSON AOT zero-copy, medición aislada de RSS con `/usr/bin/time` y gates de regresión de rendimiento. |
| **Fase 20 (`v1.1.0+`)** | Higiene de ingeniería (`rustfmt` + `clippy -D warnings` en CI), ADTs genéricos de usuario y `Result[T, E]`, aislamiento por tarea `setjmp` en AOT, autenticación SCRAM-SHA-256 en MongoDB, diagnóstico `NK0203` para imports fuera de raíz, mejoras en `suggested_fix`, PetShop fail-closed (`NOKYMA_STAGE=prod`) + relay desacoplado y estandarización bilingüe EN/ES de `docs/`. |
