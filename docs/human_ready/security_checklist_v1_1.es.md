> [🇬🇧 English](security_checklist_v1_1.md) | 🇪🇸 **Español**

# Nokyma `v1.1.0+` — Checklist de Seguridad Externa y Gate de Release Verificado

Este checklist registra los gates verificados de ingeniería y seguridad cumplidos en `nokyma-lang/nokyma`, `nokyma-lang/nokyma-examples` y `nokyma-lang/nokyma-playground` (actualizado hasta la Fase 20).

## 1. Triaje de Issues, Higiene y Gate en CI
- **Cero issues abiertas Critical (`P0`) o High (`P1`)** en los 3 repositorios (`nokyma`, `nokyma-examples`, `nokyma-playground`).
- **Gates obligatorios de higiene en CI** (`.github/workflows/ci_and_apidocs.yml`): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `REQUIRE_DB_TESTS=1 cargo test --workspace --locked`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` y verificación determinista de `docs/api`.

## 2. Gate de Seguridad Criptográfica y Transporte
- **TLS 1.3 / 1.2 (`nokyma-http`, `nokyma-postgres`, `nokyma-mongodb`)**: `rustls 0.23` (`ring`) + `webpki-roots` + `rustls-pemfile` auditados en proceso con verificación estricta RFC 6125 y timeouts explícitos.
- **Autenticación en Bases de Datos**: `SCRAM-SHA-256` implementado tanto en `nokyma-postgres` como en `nokyma-mongodb` (`saslStart` / `saslContinue` + verificación de firma del servidor).
- **Ed25519 y Borrado Seguro (`nokyma-sec`)**: `ed25519-dalek` auditado en tiempo constante (`verify_strict`), borrado de claves con `zeroize` y CSPRNG vía `getrandom`. *(Los módulos opcionales `--features zero-dep-crypto` / `--features zero-dep-tls` son estrictamente `EXPERIMENTAL / UNAUDITED` solo opt-in.)*
- **JWT y Hash de Contraseñas (`nokyma-sec` / `std/auth.nk`)**: Verificación fail-closed HS256/EdDSA exigiendo coincidencia exacta de `alg` y `exp > 0`; PBKDF2-HMAC-SHA256 con ≥600,000 iteraciones OWASP y tope anti-DoS.
- **Prevención de Inyección de Cabeceras HTTP**: Constructor centralizado HTTP/1.1 que rechaza CRLF/NUL (`tests/p14_02_rustls_and_crlf.rs`).

## 3. Gate de Compilador, Solidez de Tipos y Endurecimiento AOT Nativo
- **Solidez de Tipos y Linealidad (`tests/p14_01_typed_fn_and_soundness.rs`, `tests/p20_hygiene_gaps_and_parity.rs`)**: Firmas `Fn(T1, ...) -> R`, ADTs genéricos de usuario (`type Res[T] = Ok(T) | Err(String)`), prohibición de captura `unique` en closures multi-llamada y de `borrow` en `spawn`.
- **Confinamiento de `import` (`NK0203`)**: Rutas `import` confinadas estrictamente a la raíz del proyecto / dependencias de política; módulos `std/*.nk` embebidos en binarios standalone.
- **Endurecimiento de Memoria, Aislamiento de Tareas y UB en AOT C11 (`tests/p14_04_*`, `tests/p14_06_*`, `tests/p20_*`)**:
  - Cero UB por overflow en `i64` ni SIGFPE en `INT64_MIN / -1` (`__builtin_*_overflow` activo por defecto).
  - Aislamiento real `setjmp(nk_task_jmp)` activado en trampolines `pthread` del AOT, propagando fallos de contrato y aritméticos limpiamente a `sync`.
  - Flags de seguridad portables: `-fstack-protector-strong -D_FORTIFY_SOURCE=2 -fPIE`.
  - Verificado con **ASan/UBSan** y **TSan** en CI + testing diferencial VM vs Bytecode vs AOT.
- **Aislamiento de Workers HTTP en VM (`tests/p14_05_http_worker_contract_isolation.rs`)**: Los workers HTTP aíslan fallos de contrato disparando `ROLLBACK` + HTTP 500 automático vía `PERCEUS_DROP` sin tumbar el servidor.

## 4. Gate de Aislamiento de Playground y Cadena de Suministro
- **Sandbox a Nivel de Kernel (`nokyma-playground`, `src/isolation.rs`)**: `setrlimit` Linux (`RLIMIT_CPU`, `RLIMIT_AS`, `RLIMIT_FSIZE`, `RLIMIT_NOFILE`, `RLIMIT_NPROC`), `PR_SET_NO_NEW_PRIVS` y **lista blanca estricta `seccomp-bpf` (default-deny `EPERM`)**, verificados con tests red-team de kernel (`native` desactivado por defecto; `nsjail.cfg` muerto eliminado de la imagen).
- **Fijación de Cadena de Suministro (`nokyma-examples`, `nokyma-playground`)**: Todos los Dockerfiles y workflows descargan releases fijadas de `nokymac` verificadas con `sha256sum -c`; PetShop fija `NOKYMA_STAGE` por defecto a `prod` (fail-closed) y confirma el *claim* de PostgreSQL antes de la E/S remota a MongoDB.

## 5. Evidencia Empírica y Vía de Escape Enterprise
- **Harness de Evaluación LLM de 60 Tareas**: [`evals/RESULTS.md`](../../evals/RESULTS.md) + `evals/run_eval.py` (60/60 soluciones de referencia verificadas en CI; distinguidas explícitamente de ejecuciones `pass@1` en vivo con modelos externos).
- **Benchmarks Reproducibles Multi-Lenguaje**: [`docs/human_ready/benchmarks.es.md`](benchmarks.es.md) con medición de RSS aislado vía `/usr/bin/time -f '%M'` y fronteras honestas AOT vs. VM.
- **Vía de Escape Sin Lock-In**: `nokymac build --emit-rust` (`tests/p16_05_emit_rust.rs`, `tests/p20_hygiene_gaps_and_parity.rs`) emitiendo proyectos Cargo sin dependencias verificados con `cargo clippy --all-targets -- -D warnings`.
