> [🇬🇧 English](philosophy.md) | 🇪🇸 **Español**

# Filosofía de Nokyma (*AI-First*, Andamiaje Vertical y Honestidad Radical)

Nokyma está diseñado para una era en la que **ingenieros humanos y agentes IA autónomos co-escriben software de producción**. Los ecosistemas tradicionales dependen de frameworks implícitos, reflexión, inyección de dependencias mágica y excepciones en tiempo de ejecución — todo ello infla la ventana de contexto de los LLMs, oculta efectos secundarios y facilita fugas silenciosas de recursos.

Nokyma adopta el enfoque opuesto: **hacer explícitos cada efecto, contrato, transferencia de propiedad y error en la firma de tipos**, manteniendo una sintaxis mínima, determinista y libre de anotaciones manuales de *lifetimes*.

---

## 1. Principios Fundamentales de Diseño

1. **Cero Autoridad Ambiental (*Object Capabilities*):**
   Ninguna función puede acceder al disco, abrir un socket TCP, leer una variable de entorno o consultar una base de datos salvo que reciba explícitamente la capacidad correspondiente (`FsCap`, `NetCap`, `EnvCap`, `ConfigCap`, `PgCap`, `MongoCap`, `QueueCap`, `SftpCap`, `EmailCap`, `ClockCap`). La introspección estática (`nokymac inspect --json`) expone la superficie exacta de capacidades sin leer el cuerpo de la implementación.
2. **Propiedad Lineal sin Anotaciones de *Lifetimes* (Perceus):**
   Recursos como `unique PgTx`, `unique KvTx`, `unique HttpReply` y `unique QueueMsg` se verifican estáticamente frente a *use-after-move* (`NK1201`) y descarte ilegal (`NK1203`). Si una función hace `return` temprano sin confirmar una transacción o responder una petición HTTP, Perceus emite determinísticamente `PERCEUS_DROP` — disparando `ROLLBACK` SQL, HTTP `500` o reencolado automático sin GC de trazado.
3. **Errores Explícitos y Contratos Ejecutables:**
   Sin `try/catch/throw`, sin `null` y sin `Float` para dinero. Los fallos recuperables usan tipos suma exhaustivos (`PgCommitResult`, `JsonParseResult`, `HttpResult`, ADTs genéricos de usuario `type Res[T] = Ok(T) | Err(String)`) y propagación `?`. Precondiciones, postcondiciones e invariantes (`requires`, `ensures`, `where`) son sintaxis de primera clase.
4. **Herramientas Estructuradas LLM-a-LLM:**
   `nokymac check --json`, `nokymac explain --json`, `nokymac inspect --json`, `nokymac lsp` y `nokymac mcp` emiten diagnósticos estructurados con códigos estables `NKxxxx` en 8 idiomas y parches aplicables `suggested_fix`.
5. **Honestidad Radical sobre Fronteras:**
   Nokyma distingue explícitamente **garantías en compilación** de **aserciones en runtime** (los contratos son chequeos en runtime, no pruebas SMT), **cripto/TLS auditado en producción** (`ed25519-dalek` + `rustls`) de los módulos opt-in experimentales zero-dep, y **AOT C11 (`--native`)** (cómputo, `Map`, JSON zero-copy, `Matrix` SIMD, `pthreads` en `~0.5 MB` RSS) de **Bytecode VM (`run`)** (runtime enterprise completo de 212 primitivas) y **`--emit-rust`** (vía de escape a Rust nativo).

---

## 2. Andamiaje Vertical frente a Capas Horizontales

En lugar de dispersar una operación de negocio en 8 archivos repetitivos (controladores, DTOs, mappers, entidades ORM, repositorios, servicios, validadores y middlewares), Nokyma favorece **cortes verticales por funcionalidad** usando pipelines (`|>`), parseo JSON en una sola pasada (`JsonDoc`), `Money` exacto en unidades menores enteras y handlers explícitos con `PgTx` + Transactional Outbox.
