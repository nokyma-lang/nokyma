> [🇬🇧 English](security_checklist_v1_1.md) | 🇪🇸 **Español**

# Nokyma `v0.10.0-alpha.2` — Checklist Interno de Evidencia de Ingeniería y Seguridad

> [!IMPORTANT]
> **Estado: Evidencia Interna de Ingeniería (Sin Auditoría Externa Aún).**
> Todavía no se ha realizado ninguna auditoría externa independiente de criptografía, seguridad de memoria ni pentesting. Este documento registra los controles internos autogestionados, las dependencias y funciones exactas cubiertas, y los gates automatizados en CI en `nokyma-lang/nokyma`, `nokyma-lang/nokyma-examples` y `nokyma-lang/nokyma-playground` (actualizado hasta la Fase 22 / Gate A).

## 1. Triaje de Issues, Higiene y Gates en CI
- **Cero issues abiertas Critical (`P0`) o High (`P1`)** en `nokyma`, `nokyma-examples` y `nokyma-playground`.
- **Gates obligatorios de higiene y coherencia en CI** (`.github/workflows/ci_and_apidocs.yml`):
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `REQUIRE_DB_TESTS=1 cargo test --workspace --locked`
  - `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`
  - Verificación determinista de `docs/api` (`nokymac doc --out docs/api std`)
  - Detector automático de deriva de manifiesto y documentación (`python3 scripts/check_docs_drift.py` contra [`docs/manifest.json`](../manifest.json))

## 2. Controles Criptográficos y de Transporte (Dependencias y Funciones Cubiertas)
- **TLS 1.3 / 1.2 (`nokyma-http`, `nokyma-postgres`, `nokyma-mongodb`)**:
  - **Dependencias cubiertas**: `rustls 0.23.48` (`ring 0.17.14`), `rustls-webpki 0.103.17`, `webpki-roots 0.26.11`, `rustls-pemfile 2.2.0`.
  - **Funciones cubiertas**: handshake TLS de cliente HTTPS y verificación de hostname RFC 6125 (`nokyma-http`), `SSLRequest` + upgrade TLS en PostgreSQL (`nokyma-postgres`), transporte TLS en MongoDB (`nokyma-mongodb`), todos con timeouts explícitos de conexión/lectura/escritura.
- **Autenticación en Bases de Datos**:
  - **Funciones cubiertas**: intercambio `SCRAM-SHA-256` (`saslStart` / `saslContinue` + verificación de firma del servidor) en `nokyma-postgres` y `nokyma-mongodb`.
- **Firmas Ed25519, Hashing y Borrado Seguro (`nokyma-sec`)**:
  - **Dependencias cubiertas**: `ed25519-dalek 2.2.0` (`verify_strict`), `zeroize 1.9.2`, `getrandom 0.2.17`.
  - **Funciones cubiertas**: `ed25519_public_from_seed`, `ed25519_sign_bytes`, `ed25519_verify_bytes`, `sha256_bytes`, `hmac_sha256_bytes`, `constant_time_eq_bytes`, `seal_envelope`, `verify_envelope`.
  - **Frontera experimental opt-in**: Los módulos opcionales `--features zero-dep-crypto` y `--features zero-dep-tls` son estrictamente `EXPERIMENTAL / UNAUDITED` solo opt-in y **no** se activan en compilaciones por defecto o de release. El test de tiempos en `tests/p17_01_ct_ed25519_wycheproof_and_dudect.rs` es un *smoke check* informal en CI para el módulo experimental y **no** constituye verificación formal de tiempo constante ni sustituye un análisis `dudect`/`ctgrind` en hardware dedicado.
- **JWT y Hash de Contraseñas (`nokyma-sec` / `std/auth.nk`)**:
  - **Funciones cubiertas**: `jwt_sign_hs256`, `jwt_verify_hs256`, `jwt_sign_eddsa`, `jwt_verify_eddsa` (verificación fail-closed exigiendo coincidencia exacta de `alg` y `exp > 0`), `pbkdf2_hash_password`, `pbkdf2_verify_password` (PBKDF2-HMAC-SHA256 con ≥600,000 iteraciones OWASP y tope anti-DoS).
- **Prevención de Inyección de Cabeceras HTTP**:
  - **Funciones cubiertas**: constructor centralizado HTTP/1.1 que rechaza CRLF/NUL en `nokyma-http` (`tests/p14_02_rustls_and_crlf.rs`).

## 3. Compilador, Solidez de Tipos y Endurecimiento AOT Nativo (Evidencia Interna)
- **Solidez de Tipos y Linealidad (`tests/p14_01_typed_fn_and_soundness.rs`, `tests/p20_hygiene_gaps_and_parity.rs`)**: Firmas `Fn(T1, ...) -> R`, ADTs genéricos de usuario (`type Res[T] = Ok(T) | Err(String)`), prohibición de captura `unique` en closures multi-llamada y de `borrow` en `spawn`.
- **Confinamiento de `import` (`NK0203`, `src/frontend/loader.rs`)**: Rutas `import` confinadas estrictamente a la raíz del proyecto / dependencias de política; 14 módulos embebidos `std/*.nk` compilados dentro de binarios standalone.
- **Endurecimiento de Memoria, Aislamiento de Tareas y UB en AOT C11 (`tests/p14_04_*`, `tests/p14_06_*`, `tests/p20_*`)**:
  - Cero UB por overflow en `i64` ni SIGFPE en `INT64_MIN / -1` (`__builtin_*_overflow` activo por defecto).
  - Aislamiento real `setjmp(nk_task_jmp)` activado en trampolines `pthread` del AOT, propagando fallos de contrato y aritméticos limpiamente a `sync`.
  - Flags de seguridad portables: `-fstack-protector-strong -D_FORTIFY_SOURCE=2 -fPIE`.
  - Verificado con **ASan/UBSan** y **TSan** en CI + testing diferencial VM vs Bytecode vs AOT.
- **Aislamiento de Workers HTTP en VM (`tests/p14_05_http_worker_contract_isolation.rs`)**: Los workers HTTP aíslan fallos de contrato disparando `ROLLBACK` + HTTP 500 automático vía `PERCEUS_DROP` sin tumbar el servidor.

## 4. Controles de Playground y Cadena de Suministro
- **Sandbox a Nivel de Kernel y Endurecimiento HTTP (`nokyma-playground`, `THREAT_MODEL.md`, `src/isolation.rs`, `src/sandbox.rs`, `src/http.rs`)**:
  - **Funciones cubiertas**: `IsolationProfile::UntrustedJob` uniforme aplicado tanto a VM (`run`) como a AOT (`native`); `apply_kernel_rlimits` fail-closed (`RLIMIT_CPU`, `RLIMIT_AS`, `RLIMIT_FSIZE`, `RLIMIT_NOFILE=64`) y rechazo explícito en plataformas no Linux-x86_64; cierre de `execve` post-arranque mediante lanzador confiable `execveat(EXEC_FD=250, AT_EMPTY_PATH)` + `O_CLOEXEC` + `apply_seccomp_untrusted_filter` (default-deny `EPERM`); cierre de fuga `openat` mediante namespaces Linux sin privilegios (`CLONE_NEWUSER|NEWNS|NEWNET|NEWPID`) con rootfs mínimo de solo lectura vía `pivot_root` y/o Landlock LSM (fail-closed si ninguno está disponible) más cgroup v2 `pids.max` por job; `REQUEST_DEADLINE` real por lectura (`408`), `Transfer-Encoding`/trailers RFC 9112 estrictos e `IpRateLimiter` LRU+TTL acotado, verificados por la suite red-team automatizada (`tests/redteam_phase23.rs`; `native` desactivado por defecto).
- **Fijación de Cadena de Suministro (`nokyma-examples`, `nokyma-playground`)**: Todos los Dockerfiles y workflows descargan releases fijadas de `nokymac v1.1.0` verificadas con `sha256sum -c`; PetShop fija `NOKYMA_STAGE` por defecto a `prod` (fail-closed) y confirma el *claim* de PostgreSQL antes de la E/S remota a MongoDB.

## 5. Evidencia Empírica y Vía de Escape Enterprise
- **Harness de Evaluación LLM de 60 Tareas**: [`evals/RESULTS.md`](../../evals/RESULTS.md) + `evals/run_eval.py` (60/60 soluciones de referencia verificadas en CI; distinguidas explícitamente de ejecuciones `pass@1` en vivo con modelos externos, ampliadas en la Fase 25 / Gate C).
- **Benchmarks Reproducibles Multi-Lenguaje**: [`docs/human_ready/benchmarks.es.md`](benchmarks.es.md) con medición de RSS aislado vía `/usr/bin/time -f '%M'` y fronteras explícitas AOT vs. VM.
- **Vía de Escape Sin Lock-In**: `nokymac build --emit-rust` (`tests/p16_05_emit_rust.rs`, `tests/p20_hygiene_gaps_and_parity.rs`) emitiendo proyectos Cargo sin dependencias verificados con `cargo clippy --all-targets -- -D warnings`.
