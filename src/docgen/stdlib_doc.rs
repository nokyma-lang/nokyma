//! Generador de referencia de la librería estándar (`stdlib_reference.md`) enriquecido con
//! nombres semánticos de parámetros, explicaciones de comportamiento y ejemplos `.nk` compilados.

use crate::mcp::introspect::format_type_expr;
use crate::stdlib::docs_catalog::lookup_primitive_doc;
use crate::stdlib::{self, StdlibSignature};

pub struct StdlibCategory {
    pub domain: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub functions: Vec<StdlibFnDoc>,
}

pub struct StdlibFnDoc {
    pub name: String,
    pub signature: String,
    pub linear_note: &'static str,
    pub summary: &'static str,
    pub example: &'static str,
}

fn categorize_fn(name: &str) -> &'static str {
    if name.starts_with("pg_") {
        "PostgreSQL v3.0 & Linear Outbox (PgCap / unique PgTx)"
    } else if name.starts_with("mongo_") {
        "MongoDB 7 CQRS Read Model (MongoCap / OP_MSG + BSON)"
    } else if name.starts_with("config_") {
        "Multi-Stage CI/CD Configuration (ConfigCap)"
    } else if name.starts_with("http_") {
        "HTTP/1.1 REST Server & Client (NetCap / unique HttpReply)"
    } else if name.starts_with("tcp_") {
        "Raw NetCap TCP Kernel (Native Protocols)"
    } else if matches!(
        name,
        "fs_sandbox"
            | "fs_narrow"
            | "fs_readonly"
            | "fs_is_readonly"
            | "net_sandbox"
            | "net_narrow"
            | "net_allows"
            | "env_sandbox"
            | "env_get_or"
    ) {
        "Zero-Trust Capabilities (FsCap, NetCap, EnvCap)"
    } else if name.starts_with("jwt_") || name.starts_with("password_") || name.starts_with("auth_")
    {
        "Authentication & Authorization (JWT, PBKDF2 & RBAC)"
    } else if name.starts_with("ed25519_")
        || matches!(
            name,
            "sha256" | "hmac_sha256" | "constant_time_eq" | "seal_envelope" | "verify_envelope"
        )
    {
        "Cryptography & Multi-Agent Integrity (Ed25519 / SHA-256 / HMAC)"
    } else if name.starts_with("matrix_") {
        "2D Contiguous Matrix & Perceus Zero-Copy (unique Matrix)"
    } else if name.starts_with("fs_") {
        "Atomic Sandboxed Filesystem (FsCap)"
    } else if name.starts_with("json_") || name.starts_with("jdoc_") {
        "Canonical JSON & Single-Pass JsonDoc Tree (RFC 8259)"
    } else if name.starts_with("kv_") {
        "Transactional In-Memory KV Store (KvStore / unique KvTx)"
    } else if name.starts_with("queue_") {
        "Multi-Agent Queues with Drop Requeue & DLQ (QueueCap)"
    } else if name.starts_with("sftp_") || name.starts_with("email_") {
        "Secure Enterprise Protocols (SftpCap / EmailCap)"
    } else if name.starts_with("clock_") || name.starts_with("money_") || name.starts_with("i18n_")
    {
        "Global i18n, Exact ISO 4217 Money & ClockCap"
    } else if name.starts_with("val_") || name.starts_with("str_is_") {
        "Declarative Validation & 8-Language i18n Errors"
    } else if name.starts_with("log_") || name.starts_with("metric") {
        "Enterprise Observability (Structured JSON Logs & Prometheus)"
    } else {
        "Core Primitives, Strings & Concurrency"
    }
}

fn category_description(cat: &str) -> &'static str {
    match cat {
        "Declarative Validation & 8-Language i18n Errors" => {
            "Zero-reflection accumulating DTO validators (Hibernate Validator equivalent) with automatic 8-language i18n HTTP 400 JSON formatting and OpenAPI 3.1 schema constraints."
        }
        "Raw NetCap TCP Kernel (Native Protocols)" => {
            "Minimal OS TCP socket kernel strictly confined by NetCap, enabling real wire protocols (HTTP/1.1, Redis RESP, SMTP) to be written 100% natively in Nokyma."
        }
        "Enterprise Observability (Structured JSON Logs & Prometheus)" => {
            "Production-grade structured JSON logging with automatic trace_id correlation and in-process Prometheus counters/summaries ready for /metrics scraping."
        }
        "Global i18n, Exact ISO 4217 Money & ClockCap" => {
            "CLDR locales, exact integer minor-unit ISO 4217 Money (zero Float drift), 22 IANA time zones with DST, deterministic ClockCap, CLDR plurals, ICU messages, and RFC 4647 Accept-Language negotiation."
        }
        "Multi-Stage CI/CD Configuration (ConfigCap)" => {
            "Deterministic hierarchical merge (default.json + <stage>.json + EnvCap overrides) with strict schema validation across CI/CD stages (dev, staging, prod)."
        }
        "PostgreSQL v3.0 & Linear Outbox (PgCap / unique PgTx)" => {
            "Native PostgreSQL v3.0 wire-protocol driver with SCRAM-SHA-256, parameterized anti-SQLi queries ($1..$n), and automatic ROLLBACK when Perceus drops unique PgTx without pg_commit."
        }
        "MongoDB 7 CQRS Read Model (MongoCap / OP_MSG + BSON)" => {
            "Native BSON + OP_MSG (opCode 2013) driver confined by NetCap for idempotent CQRS read projections (_id upsert)."
        }
        "HTTP/1.1 REST Server & Client (NetCap / unique HttpReply)" => {
            "Real TCP sockets confined by NetCap. unique HttpReply guarantees automatic HTTP 500 on Drop if a handler returns early without replying."
        }
        "Zero-Trust Capabilities (FsCap, NetCap, EnvCap)" => {
            "Object-capability security with zero ambient authority: no module can access files, sockets, or environment variables without an explicit capability token."
        }
        "Cryptography & Multi-Agent Integrity (Ed25519 / SHA-256 / HMAC)" => {
            "Deterministic pure-Rust cryptographic primitives for constant-time authentication and anti-replay signed envelopes between agents."
        }
        "2D Contiguous Matrix & Perceus Zero-Copy (unique Matrix)" => {
            "2D linear algebra over contiguous f64 buffers with in-place Perceus zero-copy mutation when Arc::strong_count == 1."
        }
        "Atomic Sandboxed Filesystem (FsCap)" => {
            "Atomic read/write (tmp + rename) resistant to path traversal (..) and symlink escapes."
        }
        "Canonical JSON & Single-Pass JsonDoc Tree (RFC 8259)" => {
            "Single-pass O(|raw|) parser into immutable JsonDoc with O(log K) / O(1) in-memory accessors (jdoc_*, zero re-parse) and canonical BTreeMap serialization."
        }
        "Transactional In-Memory KV Store (KvStore / unique KvTx)" => {
            "In-memory ACID transactions with automatic rollback on PERCEUS_DROP and verified FsCap snapshots."
        }
        "Multi-Agent Queues with Drop Requeue & DLQ (QueueCap)" => {
            "Linear-lease messaging (unique QueueMsg): any failure before queue_ack automatically requeues until routed to the Dead-Letter Queue."
        }
        "Secure Enterprise Protocols (SftpCap / EmailCap)" => {
            "SHA-256 sidecar verified file transfers and anti-exfiltration SMTP gateway with strict recipient domain allowlists."
        }
        _ => "Polymorphic core primitives, string routing helpers, and Share-Nothing channels.",
    }
}

fn format_sig(sig: &StdlibSignature) -> StdlibFnDoc {
    let meta = lookup_primitive_doc(sig.name);
    let params_str: Vec<String> = sig
        .params
        .iter()
        .enumerate()
        .map(|(i, ty)| {
            let ty_s = format_type_expr(ty);
            if let Some(pname) = meta.and_then(|m| m.param_names.get(i).copied()) {
                format!("{}: {}", pname, ty_s)
            } else {
                format!("arg{}: {}", i, ty_s)
            }
        })
        .collect();
    let ret_str = format_type_expr(&sig.return_type);
    let full = format!("fn {}({}) -> {}", sig.name, params_str.join(", "), ret_str);
    let has_unique = full.contains("unique ");
    let has_mutable_borrow = full.contains("borrow mut ");
    let linear_note = if has_unique {
        "Linear (`unique` — moved/consumed or automatic Perceus Drop)"
    } else if has_mutable_borrow {
        "Mutable borrowed (`borrow mut` — exclusive call-scoped loan)"
    } else if full.contains("borrow ") {
        "Borrowed (`borrow` — no ownership transfer)"
    } else {
        "Pure / immutable value"
    };
    StdlibFnDoc {
        name: sig.name.to_string(),
        signature: full,
        linear_note,
        summary: meta
            .map(|m| m.summary)
            .unwrap_or("Native standard library primitive."),
        example: meta.map(|m| m.example).unwrap_or(""),
    }
}

fn build_poly_doc(name: &'static str, sig: &'static str, linear_note: &'static str) -> StdlibFnDoc {
    let meta = lookup_primitive_doc(name);
    StdlibFnDoc {
        name: name.into(),
        signature: sig.into(),
        linear_note,
        summary: meta.map(|m| m.summary).unwrap_or("Polymorphic primitive."),
        example: meta.map(|m| m.example).unwrap_or(""),
    }
}

fn category_domain(cat: &str) -> &'static str {
    match cat {
        "Core Primitives, Strings & Concurrency"
        | "2D Contiguous Matrix & Perceus Zero-Copy (unique Matrix)" => {
            "Core, Collections & Concurrency"
        }
        "Canonical JSON & Single-Pass JsonDoc Tree (RFC 8259)"
        | "Declarative Validation & 8-Language i18n Errors" => "Data, JSON & Validation",
        "PostgreSQL v3.0 & Linear Outbox (PgCap / unique PgTx)"
        | "MongoDB 7 CQRS Read Model (MongoCap / OP_MSG + BSON)"
        | "Transactional In-Memory KV Store (KvStore / unique KvTx)"
        | "Atomic Sandboxed Filesystem (FsCap)" => "Databases & Storage",
        "HTTP/1.1 REST Server & Client (NetCap / unique HttpReply)"
        | "Raw NetCap TCP Kernel (Native Protocols)"
        | "Multi-Agent Queues with Drop Requeue & DLQ (QueueCap)"
        | "Secure Enterprise Protocols (SftpCap / EmailCap)" => "Web, APIs & Protocols",
        "Zero-Trust Capabilities (FsCap, NetCap, EnvCap)"
        | "Authentication & Authorization (JWT, PBKDF2 & RBAC)"
        | "Cryptography & Multi-Agent Integrity (Ed25519 / SHA-256 / HMAC)"
        | "Multi-Stage CI/CD Configuration (ConfigCap)" => "Security, Capabilities & Config",
        _ => "Observability & Global i18n",
    }
}

pub fn collect_stdlib_categories() -> Vec<StdlibCategory> {
    let ordered_cats = [
        "Core Primitives, Strings & Concurrency",
        "2D Contiguous Matrix & Perceus Zero-Copy (unique Matrix)",
        "Canonical JSON & Single-Pass JsonDoc Tree (RFC 8259)",
        "Declarative Validation & 8-Language i18n Errors",
        "PostgreSQL v3.0 & Linear Outbox (PgCap / unique PgTx)",
        "MongoDB 7 CQRS Read Model (MongoCap / OP_MSG + BSON)",
        "Transactional In-Memory KV Store (KvStore / unique KvTx)",
        "Atomic Sandboxed Filesystem (FsCap)",
        "HTTP/1.1 REST Server & Client (NetCap / unique HttpReply)",
        "Raw NetCap TCP Kernel (Native Protocols)",
        "Multi-Agent Queues with Drop Requeue & DLQ (QueueCap)",
        "Secure Enterprise Protocols (SftpCap / EmailCap)",
        "Zero-Trust Capabilities (FsCap, NetCap, EnvCap)",
        "Authentication & Authorization (JWT, PBKDF2 & RBAC)",
        "Cryptography & Multi-Agent Integrity (Ed25519 / SHA-256 / HMAC)",
        "Multi-Stage CI/CD Configuration (ConfigCap)",
        "Enterprise Observability (Structured JSON Logs & Prometheus)",
        "Global i18n, Exact ISO 4217 Money & ClockCap",
    ];

    let all_sigs = stdlib::fixed_signatures();
    let mut out = Vec::new();

    for cat in ordered_cats {
        let mut fns: Vec<StdlibFnDoc> = all_sigs
            .iter()
            .filter(|s| categorize_fn(s.name) == cat)
            .map(format_sig)
            .collect();

        if cat == "HTTP/1.1 REST Server & Client (NetCap / unique HttpReply)" {
            fns.insert(
                0,
                build_poly_doc(
                    "http_json",
                    "fn http_json(reply: unique HttpReply, status: Int, payload: Struct | List[Struct]) -> Unit",
                    "Linear + Polymorphic (consumes unique HttpReply, serializes struct to canonical JSON & OpenAPI 3.1 schema)",
                ),
            );
        }

        if cat == "Core Primitives, Strings & Concurrency" {
            let polymorphic = [
                (
                    "err_context",
                    "fn err_context(result: R, context: String) -> R",
                    "Enriches Err/JsonInvalid before ? propagation",
                ),
                (
                    "map_new",
                    "fn map_new() -> Map[String, V]",
                    "Deterministic ordered BTreeMap",
                ),
                (
                    "map_set",
                    "fn map_set(map: Map[String, V], key: String, value: V) -> Map[String, V]",
                    "Immutable copy-on-write update",
                ),
                (
                    "map_get",
                    "fn map_get(map: Map[String, V], key: String, default: V) -> V",
                    "Typed lookup with default (alias of map_get_or)",
                ),
                (
                    "map_get_or",
                    "fn map_get_or(map: Map[String, V], key: String, default: V) -> V",
                    "Canonical typed lookup with fallback default (uniform *_or convention)",
                ),
                (
                    "map_has",
                    "fn map_has(map: Map[String, V], key: String) -> Bool",
                    "Key membership check",
                ),
                (
                    "map_remove",
                    "fn map_remove(map: Map[String, V], key: String) -> Map[String, V]",
                    "Immutable key removal",
                ),
                (
                    "map_keys",
                    "fn map_keys(map: Map[String, V]) -> List[String]",
                    "Sorted key list",
                ),
                (
                    "map_len",
                    "fn map_len(map: Map[String, V]) -> Int",
                    "Map entry count",
                ),
                (
                    "assert",
                    "fn assert(cond: Bool, msg: String) -> Unit",
                    "Core testing assertion",
                ),
                ("print", "fn print(value: T) -> Unit", "Polymorphic"),
                (
                    "to_string",
                    "fn to_string(value: T) -> String",
                    "Polymorphic",
                ),
                (
                    "json_stringify",
                    "fn json_stringify(value: T) -> String",
                    "Canonical deterministic JSON",
                ),
                (
                    "json_encode",
                    "fn json_encode(value: T) -> String",
                    "Canonical deterministic JSON (alias of json_stringify)",
                ),
                (
                    "json_decode",
                    "fn json_decode[T](raw: String) -> Result[T, DecodeError]",
                    "Typed JSON decoder with non-aborting where-refinement validation",
                ),
                (
                    "abs",
                    "fn abs(x: Int | Float) -> Int | Float",
                    "Polymorphic numeric absolute value",
                ),
                (
                    "min",
                    "fn min(a: Int | Float, b: Int | Float) -> Int | Float",
                    "Polymorphic minimum",
                ),
                (
                    "max",
                    "fn max(a: Int | Float, b: Int | Float) -> Int | Float",
                    "Polymorphic maximum",
                ),
                (
                    "clamp",
                    "fn clamp(value: Int | Float, lo: Int | Float, hi: Int | Float) -> Int | Float",
                    "Polymorphic range clamp",
                ),
                (
                    "map_get_opt",
                    "fn map_get_opt(map: Map[String, V], key: String) -> Option[V]",
                    "Optional map lookup",
                ),
                (
                    "map_values",
                    "fn map_values(map: Map[String, V]) -> List[V]",
                    "Sorted-key map values",
                ),
                (
                    "list_get",
                    "fn list_get(list: List[T], index: Int) -> Option[T]",
                    "Bounds-safe optional list indexing",
                ),
                (
                    "list_slice",
                    "fn list_slice(list: List[T], start: Int, end: Int) -> List[T]",
                    "Clamped sublist copy",
                ),
                (
                    "list_concat",
                    "fn list_concat(a: List[T], b: List[T]) -> List[T]",
                    "Concatenates two lists",
                ),
                (
                    "list_reverse",
                    "fn list_reverse(list: List[T]) -> List[T]",
                    "Reversed copy of list",
                ),
                (
                    "list_contains",
                    "fn list_contains(list: List[T], item: T) -> Bool",
                    "Element membership test",
                ),
                (
                    "list_index_of",
                    "fn list_index_of(list: List[T], item: T) -> Int",
                    "First 0-based index or -1",
                ),
                (
                    "list_sort",
                    "fn list_sort(list: List[Int | Float | String | Bool]) -> List[T]",
                    "Deterministic ascending sort",
                ),
                (
                    "list_dedup",
                    "fn list_dedup(list: List[T]) -> List[T]",
                    "Deduplicates preserving first-seen order",
                ),
                (
                    "to_int",
                    "fn to_int(value: Int | Float | Bool | String) -> Int",
                    "Explicit conversion",
                ),
                (
                    "to_float",
                    "fn to_float(value: Int | Float | String) -> Float",
                    "Explicit conversion",
                ),
                (
                    "channel",
                    "fn channel[T]() -> Channel[T]",
                    "Share-Nothing channel between tasks",
                ),
                (
                    "channel_bounded",
                    "fn channel_bounded[T](cap: Int) -> Channel[T]",
                    "Bounded Share-Nothing channel with backpressure",
                ),
                (
                    "send",
                    "fn send(channel: Channel[T], msg: unique T) -> Unit",
                    "Transfers ownership into channel",
                ),
                (
                    "recv",
                    "fn recv(channel: Channel[T]) -> T",
                    "Typed blocking receive",
                ),
                (
                    "recv_timeout_or",
                    "fn recv_timeout_or(channel: Channel[T], timeout_ms: Int, default: T) -> T",
                    "Typed receive with millisecond timeout fallback",
                ),
            ];
            for (n, s, note) in polymorphic.into_iter().rev() {
                fns.insert(0, build_poly_doc(n, s, note));
            }
        }

        if !fns.is_empty() {
            out.push(StdlibCategory {
                domain: category_domain(cat),
                title: cat,
                description: category_description(cat),
                functions: fns,
            });
        }
    }

    out
}

pub fn render_stdlib_markdown() -> String {
    let mut md = String::with_capacity(65536);
    md.push_str("# Referencia Completa de la Librería Estándar (`nokymac stdlib`)\n\n");
    md.push_str("> Documento autogenerado desde la tabla de símbolos del compilador y el catálogo semántico verificado (`nokymac doc`). Todas las firmas incluyen nombres explícitos de parámetros, semántica de memoria Perceus y ejemplos `.nk` compilados.\n\n");

    md.push_str("## 1. Capacidades y Recursos Lineales Opacos\n\n");
    md.push_str("| Tipo Opaco | Rol de Seguridad / Memoria |\n| :--- | :--- |\n");
    for ty in stdlib::builtin_opaque_types() {
        let desc = match *ty {
            "FsCap" => "Capacidad de sistema de ficheros confinada a un directorio raíz canónico.",
            "NetCap" => "Capacidad de red confinada a una lista blanca explícita de `host:puerto`.",
            "EnvCap" => {
                "Capacidad de lectura de variables de entorno restringida por lista blanca."
            }
            "ConfigCap" => {
                "Capacidad de configuración multi-stage (`default.json` + `<stage>.json` + overrides `EnvCap`)."
            }
            "JsonDoc" => {
                "Árbol JSON inmutable pre-parseado en una sola pasada (`Arc<JsonVal>`) con acceso `O(log K)` / `O(1)`."
            }
            "PgCap" => "Capacidad de conexión autenticada (SCRAM-SHA-256) a PostgreSQL v3.0.",
            "PgTx" => {
                "Transacción SQL lineal (`unique PgTx`) con `ROLLBACK` automático en `PERCEUS_DROP`."
            }
            "MongoCap" => {
                "Capacidad de proyección y lectura CQRS sobre MongoDB (`OP_MSG` + `BSON`)."
            }
            "HttpListener" => "Socket servidor HTTP/1.1 activo autorizado por `NetCap`.",
            "HttpReply" => {
                "Token lineal de respuesta HTTP (`unique HttpReply`) con auto-500 en `Drop`."
            }
            "QueueCap" => {
                "Cola transaccional multi-agente con soporte integrado de Dead-Letter Queue."
            }
            "QueueMsg" => {
                "Lease lineal de mensaje (`unique QueueMsg`) con reencolado automático en `Drop`."
            }
            "KvStore" => "Almacén clave-valor transaccional en memoria.",
            "KvTx" => {
                "Transacción lineal en memoria (`unique KvTx`) con `ROLLBACK` automático en `Drop`."
            }
            "Matrix" => "Matriz 2D contigua `f64` con reutilización de buffer in-place Perceus.",
            "SftpCap" => "Cliente SFTP confinado con verificación criptográfica lateral `.sha256`.",
            "EmailCap" => {
                "Pasarela de correo anti-exfiltración con dominios destinatarios restringidos."
            }
            _ => "Recurso nativo gestionado por el runtime.",
        };
        md.push_str(&format!("| `{}` | {} |\n", ty, desc));
    }

    md.push_str("\n## 2. Tipos Suma Predeclarados (ADTs sin Excepciones)\n\n");
    let builtin_generics: std::collections::HashMap<&str, Vec<String>> =
        stdlib::builtin_enum_generics().into_iter().collect();
    for (enum_name, variants) in stdlib::builtin_enums() {
        let vars: Vec<String> = variants
            .iter()
            .map(|v| {
                if v.parameters.is_empty() {
                    v.name.clone()
                } else {
                    let ps: Vec<String> = v.parameters.iter().map(format_type_expr).collect();
                    format!("{}({})", v.name, ps.join(", "))
                }
            })
            .collect();
        let display_name = match builtin_generics.get(enum_name) {
            Some(g) if !g.is_empty() => format!("{}[{}]", enum_name, g.join(", ")),
            _ => enum_name.to_string(),
        };
        md.push_str(&format!(
            "- **`{}`** = `{}`\n",
            display_name,
            vars.join(" | ")
        ));
    }

    md.push_str("\n## 3. Catálogo Detallado de Primitivas y Ejemplos de Uso\n\n");
    for cat in collect_stdlib_categories() {
        md.push_str(&format!("### {}\n\n{}\n\n", cat.title, cat.description));
        for f in cat.functions {
            md.push_str(&format!("#### `{}`\n\n", f.signature));
            md.push_str(&format!("- **Descripción:** {}\n", f.summary));
            md.push_str(&format!("- **Memoria / Perceus:** {}\n\n", f.linear_note));
            if !f.example.is_empty() {
                md.push_str("```nokyma\n");
                md.push_str(f.example);
                md.push_str("\n```\n\n");
            }
        }
    }

    md
}
