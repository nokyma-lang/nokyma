# Crates Oficiales Desacoplados del Ecosistema Nokyma (`crates/nokyma-*`)

Cada directorio bajo `crates/` es un crate Rust autónomo con **cero dependencias externas (`0` crates de terceros)** y grafo acíclico estricto, diseñado para poder publicarse en `crates.io` o extraerse directamente bajo la organización [`nokyma-lang`](https://github.com/nokyma-lang) sin tocar una sola línea de lógica:

| Crate | Dependencias Internas | Responsabilidad |
| :--- | :--- | :--- |
| `nokyma-json` | *(ninguna)* | Parser de pasada única y serializador canónico RFC 8259 (`JsonVal`, `BTreeMap`). |
| `nokyma-sec` | `nokyma-json` | Capacidades Zero-Trust (`FsCapData`, `NetCapData`, `EnvCapData`, `ConfigCapData`), `SHA-256`, `HMAC-SHA256`, `Ed25519` y sobres `NKE1:`. |
| `nokyma-tensor` | *(ninguna)* | `MatrixData` 2D (reutilización cero-copia Perceus + *cache tiling* 32x32 + SIMD 4x paralelo) y tensores N-dimensionales `TensorNd`. |
| `nokyma-postgres` | `nokyma-sec`, `nokyma-json` | Driver binario PostgreSQL v3.0 con `SCRAM-SHA-256`, **pool de conexiones autenticadas**, consultas asíncronas y `PgTxHandle` (`ROLLBACK` automático en `Drop`). |
| `nokyma-mongodb` | `nokyma-sec`, `nokyma-json` | Driver binario MongoDB `OP_MSG` + `BSON` con **pool de sockets TCP** y comandos asíncronos CQRS. |
| `nokyma-http` | `nokyma-sec` | Servidor/cliente HTTP/1.1 sobre TCP con `HttpReplyHandle` (auto-HTTP 500 en `Drop`). |
| `nokyma-queue` | *(ninguna)* | Cola multi-agente con lease lineal `QueueMsgHandle` (auto-reencolado en `Drop`) y *Dead-Letter Queue*. |
| `nokyma-sftp` | `nokyma-sec` | Transferencia confinada con verificación de integridad lateral `.sha256`. |
| `nokyma-email` | `nokyma-sec` | Pasarela SMTP/spool anti-exfiltración con lista blanca de dominios y bloqueo CRLF. |
| `nokyma-kv` | `nokyma-sec`, `nokyma-json` | Almacén clave-valor transaccional con `KvTxHandle` (`ROLLBACK` en `Drop`) y snapshots verificados. |
| `nokyma-i18n` | *(ninguna)* | Internacionalización CLDR (13 locales), `Money` exacto ISO 4217, fechas/22 zonas IANA con DST, plurales CLDR, mensajes ICU, negociación `Accept-Language` y Unicode. |
| [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground) | *(extraído a repo propio)* | Servidor HTTP/1.1 embebido (UI 8 idiomas) con sandbox de compilador (`nokymac`), comparativa Native AOT vs VM, i18n Studio y proxy inverso hacia PetShop CQRS. |
